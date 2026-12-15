<?php

use Illuminate\Notifications\Events\NotificationSent;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Notification;
use Illuminate\Support\Facades\Schema;
use InertiaUI\Notifications\Announcement;
use InertiaUI\Notifications\Inbox;
use InertiaUI\Notifications\Models\InboxNotification;
use InertiaUI\Notifications\NotificationPreferences;
use InertiaUI\Notifications\Testing\InteractsWithNotificationCenter;
use InertiaUI\Notifications\Tests\Fixtures\IssueCommented;
use InertiaUI\Notifications\Tests\Fixtures\ReplyPosted;
use InertiaUI\Notifications\Tests\Fixtures\User;

uses(InteractsWithNotificationCenter::class);

beforeEach(function (): void {
    // The tables stay on the database of the tests, like the central database of a multi-tenant
    // application, while inTenant() switches the default connection to a tenant's database.
    config([
        'inertia-notifications.connection' => config('database.default'),
        'inertia-notifications.preferences.categories' => [
            'comments' => ['label' => 'Comments', 'digest' => true],
        ],
    ]);

    registerNotificationRoutes();

    $this->user = User::named('Pascal');
    $this->sent = [];

    Event::listen(NotificationSent::class, function (NotificationSent $event): void {
        $this->sent[] = $event->channel;
    });
});

it('applies the preferences and mutes that the user saves in a tenant to the notifications sent there', function (): void {
    inTenant(function (): void {
        NotificationPreferences::update($this->user, categories: ['comments' => ['mail' => false]]);
        Inbox::mute($this->user, 'thread:8');

        $this->user->notify(new ReplyPosted(thread: 7));
        $this->user->notify(new ReplyPosted(thread: 8));
    });

    expect($this->sent)
        ->toBe(['inbox'])
        ->and($this->user->inbox()->pluck('group_key')->all())
        ->toBe(['thread:7']);
});

it('lists and reads the notifications and announcements of the user in a tenant', function (): void {
    $this->user->notify(new ReplyPosted);
    $announcement = Announcement::make('Scheduled maintenance')->publish();

    inTenant(function () use ($announcement): void {
        $this->actingAs($this->user)
            ->getJson('/_inertia-notifications')
            ->assertOk()
            ->assertJsonCount(2, 'items')
            ->assertJsonPath('counts.unread', 2);

        $this->postJson("/_inertia-notifications/{$announcement->id}/read")
            ->assertOk()
            ->assertJsonPath('counts.unread', 1);
    });
});

it('holds the mail of a notification sent in a tenant for the digest that the command sends outside of it', function (): void {
    $this->travelTo(Carbon::parse('2026-11-16 15:00', 'UTC'));

    inTenant(function (): void {
        NotificationPreferences::update($this->user, frequencies: ['comments' => 'daily']);

        $this->user->notify(new IssueCommented);
    });

    expect($this->sent)->toBe(['inbox']);

    Notification::fake();

    $this->travelTo(Carbon::parse('2026-11-17 08:00', 'UTC'));
    $this->artisan('inertia-notifications:send-digests')->assertSuccessful();

    $this->assertDigestSent($this->user, 'Sophie commented on issue #42');
});

it('creates the tables on the configured connection', function (): void {
    config([
        'inertia-notifications.connection' => 'central',
        'database.connections.central' => ['driver' => 'sqlite', 'database' => ':memory:', 'prefix' => ''],
    ]);

    // The migrator keeps the migrations table on the default connection, which is the
    // tenant's database here, and runs each migration on the connection it names.
    inTenant(fn () => $this->artisan('migrate', [
        '--path' => realpath(__DIR__.'/../database/migrations'),
        '--realpath' => true,
    ])->assertSuccessful()->run());

    expect(array_column(Schema::connection('central')->getTables(), 'name'))
        ->toEqualCanonicalizing([
            'inbox_notifications',
            'inbox_mutes',
            'inbox_announcements',
            'inbox_announcement_states',
            'notification_digest_items',
            'notification_preferences',
            'push_subscriptions',
        ])
        ->and(array_column(Schema::connection('tenant')->getTables(), 'name'))
        ->toBe(['migrations']);
});

it('keeps the connection that a model names of its own, such as the model of the inbox.model option', function (): void {
    config(['inertia-notifications.connection' => 'central']);

    $property = new class extends InboxNotification
    {
        protected $connection = 'tenant';
    };

    // Tenancy for Laravel's CentralConnection trait overrides the method without a return type,
    // which PHP only allows while the package's models declare none either.
    $method = new class extends InboxNotification
    {
        public function getConnectionName()
        {
            return 'tenant';
        }
    };

    expect($property->getConnectionName())
        ->toBe('tenant')
        ->and($method->getConnectionName())
        ->toBe('tenant')
        ->and((new InboxNotification)->getConnectionName())
        ->toBe('central');
});
