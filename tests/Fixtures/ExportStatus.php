<?php

namespace InertiaUI\Notifications\Tests\Fixtures;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;
use InertiaUI\Notifications\Concerns\InteractsWithInbox;
use InertiaUI\Notifications\InboxMessage;

class ExportStatus extends Notification implements ShouldQueue
{
    use InteractsWithInbox, Queueable;

    /**
     * Create a new notification instance.
     *
     * @param  string  $title  The status of the export, such as "Your files are ready".
     * @param  string|null  $once  The key that the notifiable model receives the status under only once.
     * @param  list<string>  $channels  The channels that the notification is sent through.
     * @param  string|null  $category  The category of the inbox message.
     * @param  list<string>  $waiting  The channels that wait ten minutes for the notification to be read.
     * @param  bool  $push  Whether the notification is pushed to the devices of the notifiable model.
     */
    public function __construct(
        public string $title,
        public ?string $once = null,
        public array $channels = ['inbox', 'sms'],
        public ?string $category = null,
        public array $waiting = [],
        public bool $push = false,
    ) {}

    /**
     * Get the notification's delivery channels.
     *
     * @return list<string>
     */
    public function via(object $notifiable): array
    {
        return $this->channels;
    }

    /**
     * Get the inbox representation of the notification.
     */
    public function toInbox(object $notifiable): InboxMessage
    {
        return InboxMessage::make($this->title)
            ->key('export-7')
            ->once($this->once)
            ->category($this->category)
            ->unlessReadWithin(minutes: 10, channels: $this->waiting)
            ->push($this->push);
    }
}
