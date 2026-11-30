<?php

namespace InertiaUI\Notifications\Concerns;

use Illuminate\Database\Eloquent\Model;
use InertiaUI\Notifications\InboxMessage;
use InertiaUI\Notifications\Models\InboxNotification;

/**
 * Replaces the stored notification with the key of a message's `key()`, so the notifiable model keeps one row
 * per key, such as one per export, that each later notification with the key brings back to the top.
 */
trait ReplacesNotifications
{
    /**
     * Replace the stored notification with the message's key by the given unsaved notification.
     *
     * The stored notification keeps its ID and takes the message of the given notification. Returns null when
     * no notification has the key. A notification that doesn't replace it, such as one that replaced it
     * already through another channel, gets the stored notification unchanged.
     */
    protected static function replace(
        Model $notifiable,
        InboxNotification $notification,
        InboxMessage $message,
        bool $quiet,
    ): ?InboxNotification {
        $query = self::query($notifiable)->where('unique_key', $message->getKey());

        // We will lock the row while the notification replaces it, so the other channels of the notification,
        // which may store it at the same time, find that it replaced the row and don't replace it again.
        return $query->getConnection()->transaction(
            function () use ($query, $notifiable, $notification, $message, $quiet): ?InboxNotification {
                $row = $query->lockForUpdate()->first();

                if (! $row instanceof InboxNotification) {
                    return null;
                }

                // The pages keep the copy of a notification with the newest revision, so we will read it once
                // the row is locked, and two replacements in the same second show in the order they saved.
                $row->revision = self::revision();

                if (! $row->acceptsReplacement($notification->id, $message)) {
                    return $row;
                }

                $row->fillReplacement($notification->id, $notification->type, $message)->forceFill(['quiet' => $quiet]);

                // An observer that cancels the update replaces nothing, so the delivery doesn't count against
                // the throttle, and we will return the row as it is stored instead of the unsaved changes.
                if (! $row->save()) {
                    return $row->refresh();
                }

                self::addDeliveryFlags($notifiable, $row, $message, $quiet);

                if ($row->isDirty()) {
                    $row->save();
                }

                return $row;
            },
        );
    }
}
