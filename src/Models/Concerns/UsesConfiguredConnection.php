<?php

namespace InertiaUI\Notifications\Models\Concerns;

/**
 * Keeps the package's models on the `connection` of the configuration, such as the central database of a
 * multi-tenant application whose default connection is the database of the current tenant.
 */
trait UsesConfiguredConnection
{
    /**
     * Get the current connection name for the model.
     *
     * A connection that the model has of its own, such as one that a subclass sets or `on()` gives it, comes
     * first. The method has no return type, like Eloquent's, so a subclass may still override it without one.
     *
     * @return string|null
     */
    public function getConnectionName()
    {
        return parent::getConnectionName() ?? config('inertia-notifications.connection');
    }
}
