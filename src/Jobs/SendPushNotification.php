<?php

namespace InertiaUI\Notifications\Jobs;

use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Foundation\Queue\Queueable;
use InertiaUI\Notifications\Inbox;
use InertiaUI\Notifications\Models\InboxNotification;
use InertiaUI\Notifications\Models\PushSubscription;
use InertiaUI\Notifications\WebPush\PushPayload;
use InertiaUI\Notifications\WebPush\PushSender;

/**
 * Sends the push of a stored notification to every browser of a notifiable model. The `inbox` channel dispatches it
 * on the connection and queue of the `push` config, so the requests to the push services do not slow down the
 * notification.
 */
class SendPushNotification implements ShouldQueue
{
    use Queueable;

    /**
     * Delete the job if its models no longer exist.
     *
     * A notifiable model that was deleted while the push waited in the queue has no devices to push to.
     *
     * @var bool
     */
    public $deleteWhenMissingModels = true;

    /**
     * Create a new job instance.
     *
     * @param  PushPayload  $payload  The push, whose ID is the ID of the stored notification that it shows.
     * @param  string|null  $notificationId  The ID of the notification that the push delivers.
     */
    public function __construct(
        public Model $notifiable,
        public PushPayload $payload,
        public ?string $notificationId = null,
    ) {}

    /**
     * Execute the job.
     *
     * The job drops the push of a notification that was removed, read, or archived while it waited in the queue.
     * The `inbox` channel decided whether the notification arrived quietly or over the throttle when it dispatched
     * the job. The job does not read these flags again, as a later notification that collapses into the same row,
     * or replaces it, sets them with its own.
     */
    public function handle(PushSender $sender): void
    {
        $stored = Inbox::query($this->notifiable)->find($this->payload->id);

        if (! $stored instanceof InboxNotification || $stored->isReadOrArchived()) {
            return;
        }

        if ($this->replacedWhileQueued($stored)) {
            return;
        }

        $sender->send(PushSubscription::of($this->notifiable)->get(), $this->payload);
    }

    /**
     * Determine if a later notification with the key of the pushed notification replaced it while the push waited.
     *
     * The later notification sends its own push with the same tag, which this older push would replace on the device.
     * A job that was queued before the package gave it the ID of its notification is unserialized without the property,
     * which `??` reads without an error, so it pushes as before.
     */
    protected function replacedWhileQueued(InboxNotification $stored): bool
    {
        $notificationId = $this->notificationId ?? null;

        return $notificationId !== null && $stored->supersedes($notificationId);
    }
}
