CREATE TABLE IF NOT EXISTS sync_feed_devices (
 dataset_id TEXT NOT NULL,generation TEXT NOT NULL,device_id TEXT NOT NULL,
 acked_seq INTEGER NOT NULL DEFAULT 0,seen_at INTEGER NOT NULL,
 PRIMARY KEY(dataset_id,generation,device_id)
);
CREATE TABLE IF NOT EXISTS sync_feed_cursors (
 token TEXT PRIMARY KEY,dataset_id TEXT NOT NULL,generation TEXT NOT NULL,
 device_id TEXT NOT NULL,scope TEXT NOT NULL,seq INTEGER NOT NULL CHECK(seq>=0),
 expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sync_feed_cursor_lookup ON sync_feed_cursors(dataset_id,generation,device_id,seq);
CREATE TABLE IF NOT EXISTS sync_feed_snapshots (
 id TEXT PRIMARY KEY,dataset_id TEXT NOT NULL,generation TEXT NOT NULL,device_id TEXT NOT NULL,
 cursor TEXT NOT NULL,record_count INTEGER NOT NULL,chunk_count INTEGER NOT NULL,
 byte_count INTEGER NOT NULL,sha256 TEXT NOT NULL,expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_feed_snapshot_pages (
 snapshot_id TEXT NOT NULL REFERENCES sync_feed_snapshots(id) ON DELETE CASCADE,
 page_index INTEGER NOT NULL,fragment TEXT NOT NULL,sha256 TEXT NOT NULL,
 PRIMARY KEY(snapshot_id,page_index)
);
