<?php

namespace InertiaUI\Notifications\Tests\Fixtures;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;
use InertiaUI\Notifications\InboxMessage;

class ExportStatus extends Notification implements ShouldQueue
{
    use Queueable;

    /**
     * Create a new notification instance.
     *
     * @param  string  $title  The status of the export, such as "Your files are ready".
     * @param  string|null  $once  The key that the notifiable model receives the status under only once.
     * @param  list<string>  $channels  The channels that the notification is sent through.
     * @param  string|null  $category  The category of the inbox message.
     */
    public function __construct(
        public string $title,
        public ?string $once = null,
        public array $channels = ['inbox', 'sms'],
        public ?string $category = null,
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
            ->category($this->category);
    }
}
