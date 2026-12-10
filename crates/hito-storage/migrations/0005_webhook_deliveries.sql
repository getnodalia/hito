-- A durable outbox for webhook deliveries. A delivery is written in the same process that saw
-- the activity and sent later by a worker, so a receiver that is down, a restart or a crash does
-- not lose it: it is retried with a growing delay and kept in a log the administrators can read.
-- `body` is the signed payload exactly as it was built: metadata only, never sealed text.
CREATE TABLE webhook_deliveries (
    id              INTEGER PRIMARY KEY,
    webhook_id      INTEGER NOT NULL REFERENCES webhooks(id) ON DELETE CASCADE,
    -- Stable across retries and sent in a header, so a receiver can ignore a repeat.
    delivery_id     TEXT    NOT NULL,
    event           TEXT    NOT NULL,
    body            BLOB    NOT NULL,
    created_at      INTEGER NOT NULL,
    -- 'pending' (will be tried), 'delivered', 'failed' (given up).
    state           TEXT    NOT NULL DEFAULT 'pending',
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL,
    delivered_at    INTEGER,
    last_status     INTEGER,
    last_error      TEXT
);
CREATE INDEX webhook_deliveries_due ON webhook_deliveries(state, next_attempt_at);
CREATE INDEX webhook_deliveries_hook ON webhook_deliveries(webhook_id, id);
