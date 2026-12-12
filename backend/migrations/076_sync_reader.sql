-- A cursor follows replacements, including v1 edits. A delete leaves a tombstone.
CREATE TABLE IF NOT EXISTS sync_reader_heads (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL, entity_id TEXT NOT NULL, book_id TEXT NOT NULL,
    revision INTEGER, payload TEXT, projected INTEGER NOT NULL DEFAULT 0,
    UNIQUE(kind,entity_id)
);
CREATE INDEX IF NOT EXISTS sync_reader_book ON sync_reader_heads(book_id,kind,projected);
CREATE VIEW IF NOT EXISTS sync_reader_bookmarks AS
SELECT 'reader_bookmark' AS kind, id, book_id, revision, json_object(
    'id',id,'book_id',book_id,'revision',revision,'title',title,'note_md',note_md,
    'file_path',file_path,'location',json(location_json),'created_at',created_at,'updated_at',updated_at
) AS payload FROM reader_bookmarks;
INSERT OR IGNORE INTO sync_reader_heads(kind,entity_id,book_id,revision,payload) SELECT * FROM sync_reader_bookmarks;
CREATE TRIGGER IF NOT EXISTS sync_reader_mark_add AFTER INSERT ON reader_bookmarks BEGIN
    INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,revision,payload)
    SELECT * FROM sync_reader_bookmarks WHERE id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_reader_mark_edit AFTER UPDATE ON reader_bookmarks BEGIN
    INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,revision,payload)
    SELECT * FROM sync_reader_bookmarks WHERE id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_reader_mark_remove AFTER DELETE ON reader_bookmarks BEGIN
    INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,revision)
    VALUES('reader_bookmark',OLD.id,OLD.book_id,OLD.revision+1);
END;

-- Transaction-local suppression of the legacy projection echo. SQLite serializes writers.
CREATE TABLE IF NOT EXISTS sync_reader_projecting(book_id TEXT PRIMARY KEY);
INSERT OR IGNORE INTO sync_reader_heads(kind,entity_id,book_id,payload,projected)
SELECT 'reader_position' AS kind, 'legacy:'||b.id AS entity_id,b.id AS book_id,
    json_object('book_id',b.id,'device_id','legacy','session_id','legacy','device_seq',0,
      'observed',0,'file',f.key,'progress',json(f.value)) AS payload, 1 AS projected
FROM reader_books b, json_each(CASE WHEN json_valid(b.progress_json) THEN b.progress_json END,'$.byFile') f
WHERE f.type='object' AND f.key=json_extract(b.progress_json,'$.lastFile') AND NOT EXISTS (SELECT 1 FROM sync_reader_heads h WHERE h.kind='reader_position' AND h.book_id=b.id);
CREATE TRIGGER IF NOT EXISTS sync_reader_legacy_update AFTER UPDATE OF progress_json ON reader_books
WHEN NEW.progress_json IS NOT OLD.progress_json AND NOT EXISTS(SELECT 1 FROM sync_reader_projecting WHERE book_id=NEW.id) BEGIN
    INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,payload,projected)
    SELECT 'reader_position' AS kind, 'legacy:'||b.id AS entity_id,b.id AS book_id,
    json_object('book_id',b.id,'device_id','legacy','session_id','legacy','device_seq',0,
      'observed',0,'file',f.key,'progress',json(f.value)) AS payload, 1 AS projected
FROM reader_books b, json_each(CASE WHEN json_valid(b.progress_json) THEN b.progress_json END,'$.byFile') f
WHERE f.type='object' AND f.key=json_extract(b.progress_json,'$.lastFile') AND b.id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS sync_reader_legacy_insert AFTER INSERT ON reader_books WHEN NEW.progress_json IS NOT NULL BEGIN
    INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,payload,projected)
    SELECT 'reader_position' AS kind, 'legacy:'||b.id AS entity_id,b.id AS book_id,
    json_object('book_id',b.id,'device_id','legacy','session_id','legacy','device_seq',0,
      'observed',0,'file',f.key,'progress',json(f.value)) AS payload, 1 AS projected
FROM reader_books b, json_each(CASE WHEN json_valid(b.progress_json) THEN b.progress_json END,'$.byFile') f
WHERE f.type='object' AND f.key=json_extract(b.progress_json,'$.lastFile') AND b.id=NEW.id;
END;
