CREATE TABLE IF NOT EXISTS sync_rejections (
    dataset_id TEXT NOT NULL, generation TEXT NOT NULL, device_id TEXT NOT NULL,
    operation_id TEXT NOT NULL, request_hash TEXT NOT NULL, status TEXT NOT NULL,
    code TEXT NOT NULL, message TEXT NOT NULL,
    PRIMARY KEY(dataset_id,generation,device_id,operation_id)
);
CREATE TRIGGER IF NOT EXISTS sync_no_result_collision BEFORE INSERT ON sync_operation_receipts
WHEN EXISTS(SELECT 1 FROM sync_rejections WHERE dataset_id=NEW.dataset_id AND generation=NEW.generation AND device_id=NEW.device_id AND operation_id=NEW.operation_id)
BEGIN SELECT RAISE(ABORT,'operation already rejected'); END;
