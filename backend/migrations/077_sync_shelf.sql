-- A separate cursor keeps older bookmark clients compatible. Only shelf
-- mutations advance this sequence. Reading progress has its own stream.
CREATE TABLE IF NOT EXISTS sync_shelf_versions (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id TEXT NOT NULL,
    payload TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sync_shelf_book ON sync_shelf_versions(book_id,seq);
INSERT INTO sync_shelf_versions(book_id,payload)
SELECT b.id,json_object('id',b.id,'path',b.path,'kind',b.kind,'addedAt',b.added_at,
        'name',b.name,'description',b.description,'category',b.category,
        'removed',json(CASE WHEN b.shelf_state='removed' THEN 'true' ELSE 'false' END)) FROM reader_books b
WHERE NOT EXISTS (SELECT 1 FROM sync_shelf_versions v WHERE v.book_id=b.id);
CREATE TRIGGER IF NOT EXISTS sync_shelf_insert AFTER INSERT ON reader_books BEGIN
    INSERT INTO sync_shelf_versions(book_id,payload) VALUES (NEW.id,json_object('id',NEW.id,'path',NEW.path,'kind',NEW.kind,'addedAt',NEW.added_at,
        'name',NEW.name,'description',NEW.description,'category',NEW.category,
        'removed',json(CASE WHEN NEW.shelf_state='removed' THEN 'true' ELSE 'false' END)));
END;
CREATE TRIGGER IF NOT EXISTS sync_shelf_update AFTER UPDATE OF path,kind,name,description,category,added_at,shelf_state,revision ON reader_books BEGIN
    INSERT INTO sync_shelf_versions(book_id,payload) VALUES (NEW.id,json_object('id',NEW.id,'path',NEW.path,'kind',NEW.kind,'addedAt',NEW.added_at,
        'name',NEW.name,'description',NEW.description,'category',NEW.category,
        'removed',json(CASE WHEN NEW.shelf_state='removed' THEN 'true' ELSE 'false' END)));
END;
CREATE TRIGGER IF NOT EXISTS sync_shelf_delete AFTER DELETE ON reader_books BEGIN
    INSERT INTO sync_shelf_versions(book_id,payload) VALUES (OLD.id,json_object('id',OLD.id,'path',OLD.path,'kind',OLD.kind,'addedAt',OLD.added_at,
        'name',OLD.name,'description',OLD.description,'category',OLD.category,
        'removed',json('true')));
END;
