-- Immutable attachment identities outlive physical cleanup and lost DELETE replies.
CREATE TABLE IF NOT EXISTS sync_task_file_hashes (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    progress_id TEXT,
    sha256 TEXT NOT NULL CHECK(length(sha256)=64),
    retired INTEGER NOT NULL DEFAULT 0 CHECK(retired IN (0,1))
);
CREATE TRIGGER IF NOT EXISTS sync_task_file_retired AFTER UPDATE OF state ON task_attachments
WHEN OLD.state='active' AND NEW.state='deleted'
BEGIN
    UPDATE sync_task_file_hashes SET retired=1 WHERE id=OLD.id;
END;
