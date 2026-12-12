use super::*;
use crate::models::sync::{SyncCommand, SyncEntityChange, SyncIdentity};
use serde_json::json;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

fn setup() -> (SyncStore, tempfile::TempDir, SyncIdentity, String) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(SqliteStore::new(&dir.path().join("sync.db")).unwrap());
    let identity = SyncIdentity {
        dataset_id: uuid::Uuid::new_v4().to_string(),
        generation: uuid::Uuid::new_v4().to_string(),
    };
    db.set_state("offline_dataset_id", &identity.dataset_id)
        .unwrap();
    db.set_state("offline_generation", &identity.generation)
        .unwrap();
    (
        SyncStore::new(db),
        dir,
        identity,
        uuid::Uuid::new_v4().to_string(),
    )
}

fn command() -> SyncCommand {
    SyncCommand::decode(&json!({"operation_id":uuid::Uuid::new_v4(),"kind":"memo.create","entity_id":"memo-a","aggregate_id":"memo-a","base":null,"depends_on":[],"preconditions":{},"patch":{"content":"离线记录"},"client_time":"2026-12-11T10:00:00+08:00"}).to_string()).unwrap()
}

fn effect(conn: &rusqlite::Connection, op: &SyncCommand) -> Result<SyncMutation, SkerryError> {
    conn.execute(
        "INSERT INTO app_state(key,value) VALUES('sync-test-effect','saved')",
        [],
    )?;
    Ok(SyncMutation {
        result: json!({"id":op.entity_id}),
        changes: vec![SyncEntityChange {
            kind: "memo".into(),
            entity_id: op.entity_id.clone(),
            revision: 1,
            deleted: false,
            payload: json!({"content":"离线记录"}),
        }],
    })
}

#[test]
fn sync_commit_and_receipt_survive_restart_and_lost_reply() {
    let (store, dir, identity, device) = setup();
    let op = command();
    let first = store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
    drop(store);
    let store = SyncStore::new(Arc::new(
        SqliteStore::new(&dir.path().join("sync.db")).unwrap(),
    ));
    let repeated = store
        .apply(&identity, &device, &op, |_| {
            panic!("duplicate business execution")
        })
        .unwrap();
    assert_eq!(first, repeated);
    assert_eq!(
        store.receipt(&identity, &device, &op.operation_id).unwrap(),
        Some(first)
    );
    assert_eq!(
        store
            .db
            .with_connection(|c| Ok(c.query_row(
                "SELECT COUNT(*) FROM sync_change_log",
                [],
                |r| r.get::<_, i64>(0)
            )?))
            .unwrap(),
        1
    );
}

#[test]
fn sync_failed_business_write_rolls_back_effect_log_and_receipt() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    assert!(store
        .apply(&identity, &device, &op, |c| {
            effect(c, &op)?;
            Err(SkerryError::Internal("injected failure".into()))
        })
        .is_err());
    assert_eq!(store.db.get_state("sync-test-effect").unwrap(), None);
    assert_eq!(
        store.receipt(&identity, &device, &op.operation_id).unwrap(),
        None
    );
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
}

#[test]
fn sync_same_id_with_changed_request_never_executes_again() {
    let (store, _dir, identity, device) = setup();
    let mut op = command();
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
    op.patch = json!({"content":"different"});
    let err = store
        .apply(&identity, &device, &op, |_| {
            panic!("must reject before mutation")
        })
        .unwrap_err();
    assert_eq!(err.error_code(), "OPERATION_ID_REUSED");
}

#[test]
fn sync_restored_generation_blocks_writes_and_receipt_reads() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
    store
        .db
        .set_state("offline_generation", &uuid::Uuid::new_v4().to_string())
        .unwrap();
    assert_eq!(
        store
            .apply(&identity, &device, &op, |_| panic!("wrong generation"))
            .unwrap_err()
            .error_code(),
        "IDENTITY_MISMATCH"
    );
    assert_eq!(
        store
            .receipt(&identity, &device, &op.operation_id)
            .unwrap_err()
            .error_code(),
        "IDENTITY_MISMATCH"
    );
}

#[test]
fn sync_concurrent_retries_commit_exactly_once() {
    let (store, _dir, identity, device) = setup();
    let store = Arc::new(store);
    let op = command();
    let calls = Arc::new(AtomicUsize::new(0));
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let (store, identity, device, op, calls) = (
                store.clone(),
                identity.clone(),
                device.clone(),
                op.clone(),
                calls.clone(),
            );
            std::thread::spawn(move || {
                store
                    .apply(&identity, &device, &op, |c| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        effect(c, &op)
                    })
                    .unwrap()
            })
        })
        .collect();
    let results: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert!(results.iter().all(|r| r == &results[0]));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn sync_panic_rolls_back_and_does_not_poison_database() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = store.apply(&identity, &device, &op, |c| {
            effect(c, &op)?;
            panic!("injected crash")
        });
    }));
    assert!(caught.is_err());
    assert_eq!(store.db.get_state("sync-test-effect").unwrap(), None);
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
}

#[test]
fn sync_receipts_are_isolated_by_device_and_request_identity() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
    assert_eq!(
        store
            .receipt(
                &identity,
                &uuid::Uuid::new_v4().to_string(),
                &op.operation_id
            )
            .unwrap(),
        None
    );
    let wrong = SyncIdentity {
        dataset_id: uuid::Uuid::new_v4().to_string(),
        generation: identity.generation,
    };
    assert!(store.receipt(&wrong, &device, &op.operation_id).is_err());
}

#[test]
fn sync_dependency_receipt_is_required_in_the_same_identity_and_device() {
    let (store, _dir, identity, device) = setup();
    let mut op = command();
    op.depends_on.push(uuid::Uuid::new_v4().to_string());
    assert_eq!(
        store
            .apply(&identity, &device, &op, |_| panic!(
                "dependency not committed"
            ))
            .unwrap_err()
            .error_code(),
        "DEPENDENCY_PENDING"
    );
}

#[test]
fn sync_canonical_hash_matches_javascript_and_rejects_duplicate_keys() {
    let mut op = command();
    let raw = serde_json::to_string(&op).unwrap();
    let reordered = raw.replace("离线记录", "\\u79bb\\u7ebf\\u8bb0\\u5f55");
    assert_eq!(
        op.request_hash().unwrap(),
        SyncCommand::decode(&reordered)
            .unwrap()
            .request_hash()
            .unwrap()
    );
    op.patch = json!({"z":1e-7,"\u{e000}":1,"😀":2,"a":"中文"});
    assert_eq!(
        op.canonical_patch().unwrap(),
        "{\"a\":\"中文\",\"z\":1e-7,\"😀\":2,\"\u{e000}\":1}"
    );
    assert!(SyncCommand::decode(
        &raw.replace("\"content\":", "\"content\":\"hidden\",\"content\":")
    )
    .is_err());
    assert!(
        SyncCommand::decode(&raw.replace("\"kind\":", "\"kind\":\"memo.delete\",\"kind\":"))
            .is_err()
    );
}

#[test]
fn sync_invalid_change_rolls_back_the_entire_business_transaction() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    assert!(store
        .apply(&identity, &device, &op, |c| {
            let mut m = effect(c, &op)?;
            m.changes[0].revision = 0;
            Ok(m)
        })
        .is_err());
    assert_eq!(store.db.get_state("sync-test-effect").unwrap(), None);
}

#[test]
fn sync_fixture_canonical_bytes_and_hash_match_the_shared_contract() {
    use sha2::{Digest, Sha256};
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contracts/sync/canonical-vectors.json"
    ))
    .unwrap();
    for vector in vectors.as_array().unwrap() {
        let canonical = serde_json_canonicalizer::to_string(&vector["input"]).unwrap();
        assert_eq!(canonical, vector["canonical"].as_str().unwrap());
        assert_eq!(
            hex::encode(Sha256::digest(canonical.as_bytes())),
            vector["sha256"].as_str().unwrap()
        );
    }
}

#[test]
fn sync_receipt_insert_failure_rolls_back_business_heads_and_change_log() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    store.db.with_connection(|c|{c.execute_batch("CREATE TRIGGER fail_sync_receipt BEFORE INSERT ON sync_operation_receipts BEGIN SELECT RAISE(ABORT,'injected receipt failure'); END;")?;Ok(())}).unwrap();
    assert!(store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .is_err());
    assert_eq!(store.db.get_state("sync-test-effect").unwrap(), None);
    store
        .db
        .with_connection(|c| {
            for table in [
                "sync_entity_heads",
                "sync_change_log",
                "sync_operation_receipts",
            ] {
                assert_eq!(
                    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                        .get::<_, i64>(0))?,
                    0
                );
            }
            c.execute_batch("DROP TRIGGER fail_sync_receipt;")?;
            Ok(())
        })
        .unwrap();
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
}

#[test]
fn sync_tombstones_reject_resurrection_without_leaving_a_partial_effect() {
    let (store, _dir, identity, device) = setup();
    let op = command();
    store
        .apply(&identity, &device, &op, |c| effect(c, &op))
        .unwrap();
    let mut removed = op.clone();
    removed.operation_id = uuid::Uuid::new_v4().to_string();
    removed.kind = "memo.delete".into();
    store
        .apply(&identity, &device, &removed, |_| {
            Ok(SyncMutation {
                result: json!({}),
                changes: vec![SyncEntityChange {
                    kind: "memo".into(),
                    entity_id: op.entity_id.clone(),
                    revision: 2,
                    deleted: true,
                    payload: serde_json::Value::Null,
                }],
            })
        })
        .unwrap();
    let mut stale = op.clone();
    stale.operation_id = uuid::Uuid::new_v4().to_string();
    let error = store
        .apply(&identity, &device, &stale, |c| {
            c.execute(
                "UPDATE app_state SET value='wrong' WHERE key='sync-test-effect'",
                [],
            )?;
            Ok(SyncMutation {
                result: json!({}),
                changes: vec![SyncEntityChange {
                    kind: "memo".into(),
                    entity_id: op.entity_id.clone(),
                    revision: 3,
                    deleted: false,
                    payload: json!({}),
                }],
            })
        })
        .unwrap_err();
    assert_eq!(error.error_code(), "ENTITY_DELETED");
    assert_eq!(
        store.db.get_state("sync-test-effect").unwrap().as_deref(),
        Some("saved")
    );
}

#[test]
fn sync_base_dependency_cannot_refer_to_another_aggregate() {
    let (store, _dir, identity, device) = setup();
    let parent = command();
    store
        .apply(&identity, &device, &parent, |c| effect(c, &parent))
        .unwrap();
    let mut child = command();
    child.entity_id = "memo-child".into();
    child.depends_on = vec![parent.operation_id.clone()];
    child.base = Some(crate::models::sync::SyncBase::Operation {
        operation_id: parent.operation_id,
    });
    child.aggregate_id = "different".into();
    assert_eq!(
        store
            .apply(&identity, &device, &child, |_| panic!("wrong aggregate"))
            .unwrap_err()
            .error_code(),
        "VALIDATION_FAILED"
    );
    child.aggregate_id = parent.aggregate_id;
    store
        .apply(&identity, &device, &child, |_| {
            Ok(SyncMutation {
                result: json!({}),
                changes: vec![SyncEntityChange {
                    kind: "memo".into(),
                    entity_id: child.entity_id.clone(),
                    revision: 1,
                    deleted: false,
                    payload: json!({}),
                }],
            })
        })
        .unwrap();
}
