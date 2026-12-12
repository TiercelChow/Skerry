-- Immutable editing bases for both the legacy API and device commands.
CREATE TABLE IF NOT EXISTS sync_memo_versions (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    memo_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    payload TEXT,
    UNIQUE(memo_id, revision)
);
CREATE VIEW IF NOT EXISTS sync_memo_snapshot AS
SELECT id, revision, json_object(
    'id',id,'revision',revision,'timestamp',timestamp,'date',date,'content',content,
    'images',json(CASE WHEN json_valid(images) THEN images ELSE '[]' END),
    'tags',json(CASE WHEN json_valid(tags) THEN tags ELSE '[]' END),
    'file_path','','created_at',created_at
) AS payload FROM memos;
INSERT OR IGNORE INTO sync_memo_versions(memo_id,revision,payload)
SELECT id,revision,payload FROM sync_memo_snapshot;

CREATE TRIGGER IF NOT EXISTS sync_memo_insert AFTER INSERT ON memos BEGIN
    INSERT INTO sync_memo_versions(memo_id,revision,payload)
    SELECT id,revision,payload FROM sync_memo_snapshot WHERE id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_memo_update AFTER UPDATE OF revision ON memos
WHEN NEW.revision != OLD.revision BEGIN
    INSERT INTO sync_memo_versions(memo_id,revision,payload)
    SELECT id,revision,payload FROM sync_memo_snapshot WHERE id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_memo_delete AFTER DELETE ON memos BEGIN
    INSERT INTO sync_memo_versions(memo_id,revision,payload) VALUES(OLD.id,OLD.revision+1,NULL);
END;
