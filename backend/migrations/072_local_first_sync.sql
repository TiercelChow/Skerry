-- Transactional foundation only: domain adapters activate sync in later batches.
CREATE TABLE IF NOT EXISTS sync_entity_heads (
    dataset_id TEXT NOT NULL,
    generation TEXT NOT NULL,
    kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    aggregate_id TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    deleted INTEGER NOT NULL CHECK(deleted IN (0,1)),
    server_seq INTEGER NOT NULL CHECK(server_seq > 0),
    PRIMARY KEY(dataset_id,generation,kind,entity_id)
);
CREATE TABLE IF NOT EXISTS sync_change_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    dataset_id TEXT NOT NULL,
    generation TEXT NOT NULL,
    transaction_id TEXT NOT NULL UNIQUE,
    device_id TEXT NOT NULL,
    operation_id TEXT NOT NULL,
    aggregate_id TEXT NOT NULL,
    changes_json TEXT NOT NULL CHECK(json_valid(changes_json)),
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sync_changes_identity ON sync_change_log(dataset_id,generation,seq);
CREATE TABLE IF NOT EXISTS sync_operation_receipts (
    dataset_id TEXT NOT NULL,
    generation TEXT NOT NULL,
    device_id TEXT NOT NULL,
    operation_id TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    aggregate_id TEXT NOT NULL,
    receipt_json TEXT NOT NULL CHECK(json_valid(receipt_json)),
    created_at TEXT NOT NULL,
    PRIMARY KEY(dataset_id,generation,device_id,operation_id)
);
-- No FK to change_log: receipts and minimal deleted heads outlive feed retention.
