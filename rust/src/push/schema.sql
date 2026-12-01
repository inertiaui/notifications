CREATE TABLE IF NOT EXISTS inertiaui_push_devices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner TEXT NOT NULL,
    endpoint_hash TEXT NOT NULL UNIQUE,
    endpoint TEXT NOT NULL,
    p256dh BLOB NOT NULL,
    auth BLOB NOT NULL,
    expires_at INTEGER,
    user_agent TEXT,
    vapid_key TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS inertiaui_push_owner ON inertiaui_push_devices(owner, updated_at, id);
CREATE TABLE IF NOT EXISTS inertiaui_push_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner TEXT NOT NULL,
    delivery_id TEXT NOT NULL,
    payload TEXT,
    due_at INTEGER NOT NULL,
    lease_until INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    UNIQUE(owner,delivery_id),
    FOREIGN KEY (owner,delivery_id) REFERENCES iun_delivery_ids(owner,delivery) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS inertiaui_push_due ON inertiaui_push_jobs(due_at, lease_until) WHERE payload IS NOT NULL;
