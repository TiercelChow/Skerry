use super::*;
use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
};
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("old");
    let target = root.path().join("new");
    fs::create_dir(&source).unwrap();
    let db = Connection::open(source.join("brain.db")).unwrap();
    db.execute_batch("CREATE TABLE _migrations(version INTEGER PRIMARY KEY); INSERT INTO _migrations VALUES(1); CREATE TABLE reader_books(id TEXT PRIMARY KEY,path TEXT,progress_json TEXT); CREATE TABLE app_state(key TEXT PRIMARY KEY,value TEXT); INSERT INTO reader_books VALUES('book','/books/book',NULL);").unwrap();
    for (name, body) in [
        ("timeline/images/photo.png", b"photo".as_slice()),
        ("tasks/attachments/attachment", b"attachment".as_slice()),
        (
            "model-credentials.json",
            br#"{"test":"fictional-test-secret"}"#.as_slice(),
        ),
        (
            "brain.offline-instance",
            b"installation-identity".as_slice(),
        ),
    ] {
        let path = source.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    (root, source, target)
}
fn run(source: &Path, target: &Path) -> Result<MigrationReport, crate::error::SkerryError> {
    migrate_with(source, target, &|_| false, &mut |_| Ok(()))
}
#[test]
fn test_upgrade_preserves_data_credentials_files_and_archives_source() {
    let (_root, source, target) = fixture();
    let report = run(&source, &target).unwrap();
    assert!(!source.exists());
    assert!(report.archive.join("brain.db").exists());
    for name in [
        "timeline/images/photo.png",
        "tasks/attachments/attachment",
        "model-credentials.json",
    ] {
        assert_eq!(
            fs::read(target.join(name)).unwrap(),
            fs::read(report.archive.join(name)).unwrap()
        );
    }
    assert_eq!(
        fs::read(target.join("skerry.offline-instance")).unwrap(),
        b"installation-identity"
    );
    let db = Connection::open(target.join("skerry.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM reader_books", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}
#[test]
fn test_upgrade_conflict_never_overwrites_either_database() {
    let (_root, source, target) = fixture();
    fs::create_dir(&target).unwrap();
    fs::write(target.join("skerry.db"), b"existing data").unwrap();
    assert!(run(&source, &target).is_err());
    assert_eq!(
        fs::read(target.join("skerry.db")).unwrap(),
        b"existing data"
    );
    assert!(source.join("brain.db").exists());
}
#[test]
fn test_upgrade_allows_empty_target_subdirectories() {
    let (_root, source, target) = fixture();
    fs::create_dir_all(target.join("artifacts/empty")).unwrap();
    assert!(run(&source, &target).is_ok());
}
#[test]
fn test_upgrade_live_old_pid_blocks_before_changes() {
    let (_root, source, target) = fixture();
    fs::write(source.join("obsidian-brain.pid"), b"123").unwrap();
    assert!(migrate_with(&source, &target, &|pid| pid == 123, &mut |_| Ok(())).is_err());
    assert!(source.join("brain.db").exists());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_includes_wal_only_records() {
    const CHILD: &str = "SKERRY_TEST_MIGRATION_WAL_SOURCE";
    if let Some(directory) = std::env::var_os(CHILD) {
        let db = Connection::open(PathBuf::from(directory).join("brain.db")).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; INSERT INTO reader_books VALUES('wal','/books/wal',NULL)").unwrap();
        // Simulate an old process exit without a close-time checkpoint, on every OS.
        std::process::exit(0);
    }
    let (root, source, target) = fixture();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "startup_migration::tests::test_upgrade_includes_wal_only_records",
        ])
        .env(CHILD, &source)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(fs::metadata(source.join("brain.db-wal")).unwrap().len() > 0);
    let main_only = root.path().join("main-only.db");
    fs::copy(source.join("brain.db"), &main_only).unwrap();
    let main = Connection::open(main_only).unwrap();
    assert_eq!(
        main.query_row("SELECT COUNT(*) FROM reader_books", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop(main);
    run(&source, &target).unwrap();
    let migrated = Connection::open(target.join("skerry.db")).unwrap();
    assert_eq!(
        migrated
            .query_row("SELECT COUNT(*) FROM reader_books", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn test_upgrade_relocates_paths_and_json_keys_but_preserves_prose() {
    let (_root, source, target) = fixture();
    let source = crate::paths::canonicalize_clean(&source).unwrap();
    let old_file = source.join("book.md").to_string_lossy().into_owned();
    fs::write(&old_file, b"book").unwrap();
    let db = Connection::open(source.join("brain.db")).unwrap();
    let progress =
        serde_json::json!({"lastFile":old_file,"byFile":{old_file.clone():{"position":0.5}}})
            .to_string();
    db.execute(
        "UPDATE reader_books SET path=?1,progress_json=?2",
        [&old_file, &progress],
    )
    .unwrap();
    db.execute("INSERT INTO app_state VALUES('system_config',?1)",[serde_json::json!({"storage":{"db_path":source.join("brain.db")},"description":format!("notes about {}",source.display())}).to_string()]).unwrap();
    drop(db);
    run(&source, &target).unwrap();
    let target = crate::paths::canonicalize_clean(&target).unwrap();
    let db = Connection::open(target.join("skerry.db")).unwrap();
    let (path, progress): (String, String) = db
        .query_row("SELECT path,progress_json FROM reader_books", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(path, target.join("book.md").to_string_lossy());
    assert!(
        serde_json::from_str::<serde_json::Value>(&progress).unwrap()["byFile"]
            .get(target.join("book.md").to_str().unwrap())
            .is_some()
    );
    let config: String = db
        .query_row("SELECT value FROM app_state", [], |r| r.get(0))
        .unwrap();
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    assert_eq!(
        config["storage"]["db_path"],
        target.join("skerry.db").to_string_lossy().as_ref()
    );
    assert!(config["description"]
        .as_str()
        .unwrap()
        .contains(source.to_str().unwrap()));
}
#[test]
fn test_upgrade_crash_after_archive_resumes_from_journal() {
    let (_root, source, target) = fixture();
    let crashed = std::panic::catch_unwind(|| {
        migrate_with(&source, &target, &|_| false, &mut |p| {
            if p == MigrationPoint::Archived {
                panic!("simulated crash")
            };
            Ok(())
        })
    });
    assert!(crashed.is_err());
    assert!(!source.exists());
    assert!(!target.exists());
    let report = run(&source, &target).unwrap();
    assert!(target.join("skerry.db").exists());
    assert!(report.archive.exists());
}
#[test]
fn test_upgrade_publication_failure_restores_source_and_retries() {
    let (_root, source, target) = fixture();
    let failed = migrate_with(&source, &target, &|_| false, &mut |p| {
        if p == MigrationPoint::Archived {
            return Err(crate::error::SkerryError::Internal(
                "simulated failure".into(),
            ));
        };
        Ok(())
    });
    assert!(failed.is_err());
    assert!(source.join("brain.db").exists());
    assert!(!target.exists());
    assert!(run(&source, &target).is_ok());
}
#[test]
fn test_upgrade_source_change_is_detected_before_publication() {
    let (_root, source, target) = fixture();
    let failed = migrate_with(&source, &target, &|_| false, &mut |p| {
        if p == MigrationPoint::Copied {
            fs::write(source.join("timeline/images/photo.png"), b"changed").unwrap()
        };
        Ok(())
    });
    assert!(failed.is_err());
    assert!(source.exists());
    assert!(!target.exists());
}
#[cfg(unix)]
#[test]
fn test_upgrade_rejects_symlinks_without_reading_external_files() {
    let (root, source, target) = fixture();
    fs::write(root.path().join("outside"), b"unrelated").unwrap();
    std::os::unix::fs::symlink(root.path().join("outside"), source.join("linked")).unwrap();
    assert!(run(&source, &target).is_err());
    assert!(source.exists());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_invalid_database_is_not_published() {
    let (_root, source, target) = fixture();
    fs::write(source.join("brain.db"), b"invalid").unwrap();
    assert!(run(&source, &target).is_err());
    assert!(source.exists());
    assert!(!target.exists());
}

#[test]
fn test_upgrade_automatic_first_start_and_repeat_are_idempotent() {
    let (_root, source, target) = fixture();
    assert!(prepare_auto(&source, &target, &|_| false)
        .unwrap()
        .is_some());
    let original = fs::read(target.join("skerry.db")).unwrap();
    assert!(prepare_auto(&source, &target, &|_| false)
        .unwrap()
        .is_none());
    assert_eq!(fs::read(target.join("skerry.db")).unwrap(), original);
}
#[test]
fn test_upgrade_fresh_install_does_not_create_or_scan_other_data() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("missing");
    let target = root.path().join("new");
    assert!(prepare_auto(&source, &target, &|_| false)
        .unwrap()
        .is_none());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_explicit_configuration_disables_automatic_source_discovery() {
    let home = Path::new("/fixture");
    let target = home.join(".skerry");
    let db = target.join("skerry.db");
    assert_eq!(
        automatic_source(home, &target, &db, false, None),
        Some(home.join(".obsidian-brain"))
    );
    assert!(automatic_source(home, &target, &db, true, None).is_none());
    assert!(automatic_source(home, &target, &home.join("custom.db"), false, None).is_none());
}
#[test]
fn test_upgrade_concurrent_lock_is_not_ignored() {
    let (_root, source, target) = fixture();
    let lock = private_options()
        .open(control_path(&target, "lock").unwrap())
        .unwrap();
    lock.lock().unwrap();
    assert!(run(&source, &target).is_err());
    assert!(source.join("brain.db").exists());
    assert!(!target.exists());
}

#[test]
fn test_upgrade_new_source_file_during_copy_is_not_lost() {
    let (_root, source, target) = fixture();
    let failed = migrate_with(&source, &target, &|_| false, &mut |p| {
        if p == MigrationPoint::Copied {
            fs::write(source.join("new-photo.png"), b"new").unwrap()
        };
        Ok(())
    });
    assert!(failed.is_err());
    assert!(source.join("new-photo.png").exists());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_json_key_collision_refuses_instead_of_losing_progress() {
    let (_root, source, target) = fixture();
    let source = crate::paths::canonicalize_clean(&source).unwrap();
    let target = crate::paths::canonicalize_clean(target.parent().unwrap())
        .unwrap()
        .join("new");
    let old = source.join("book.md").to_string_lossy().into_owned();
    let new = target.join("book.md").to_string_lossy().into_owned();
    let db = Connection::open(source.join("brain.db")).unwrap();
    db.execute(
        "UPDATE reader_books SET progress_json=?1",
        [serde_json::json!({"byFile":{old:{"position":0.4},new:{"position":0.7}}}).to_string()],
    )
    .unwrap();
    drop(db);
    assert!(run(&source, &target).is_err());
    assert!(source.join("brain.db").exists());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_repeating_explicit_import_does_not_overwrite_current_data() {
    let (_root, source, target) = fixture();
    let first = run(&source, &target).unwrap();
    let db = Connection::open(target.join("skerry.db")).unwrap();
    db.execute(
        "INSERT INTO reader_books VALUES('after','/new/book',NULL)",
        [],
    )
    .unwrap();
    drop(db);
    let again = run(&source, &target).unwrap();
    assert_eq!(first.id, again.id);
    let db = Connection::open(target.join("skerry.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM reader_books", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn test_upgrade_corrupted_staging_after_crash_restores_original_source() {
    let (_root, source, target) = fixture();
    let _ = std::panic::catch_unwind(|| {
        migrate_with(&source, &target, &|_| false, &mut |p| {
            if p == MigrationPoint::Archived {
                panic!("crash")
            };
            Ok(())
        })
    });
    let target_canonical = crate::paths::canonicalize_clean(target.parent().unwrap())
        .unwrap()
        .join("new");
    let pending: Pending = read_json(&control_path(&target_canonical, "json").unwrap()).unwrap();
    fs::write(pending.stage.join("timeline/images/photo.png"), b"corrupt").unwrap();
    assert!(run(&source, &target).is_err());
    assert!(source.join("brain.db").exists());
    assert_eq!(
        fs::read(source.join("timeline/images/photo.png")).unwrap(),
        b"photo"
    );
    assert!(run(&source, &target).is_ok());
}
#[test]
fn test_upgrade_matching_target_file_names_refuse_before_source_changes() {
    let (_root, source, target) = fixture();
    fs::write(source.join("skerry.offline-instance"), b"second identity").unwrap();
    assert!(run(&source, &target).is_err());
    assert!(source.join("brain.db").exists());
    assert!(!target.exists());
}
#[test]
fn test_upgrade_pending_automatic_import_uses_original_source_from_journal() {
    let (root, source, target) = fixture();
    let _ = std::panic::catch_unwind(|| {
        migrate_with(&source, &target, &|_| false, &mut |p| {
            if p == MigrationPoint::Archived {
                panic!("crash")
            };
            Ok(())
        })
    });
    assert!(
        prepare_auto(&root.path().join("different-default"), &target, &|_| false)
            .unwrap()
            .is_some()
    );
    assert!(target.join("skerry.db").exists());
}
#[test]
fn test_upgrade_runtime_record_missing_database_blocks_empty_replacement() {
    let (_root, source, target) = fixture();
    run(&source, &target).unwrap();
    fs::remove_file(target.join("skerry.db")).unwrap();
    assert!(prepare_auto(&source, &target, &|_| false).is_err());
    assert!(!target.join("skerry.db").exists());
}

#[test]
fn test_upgrade_crash_after_publication_preserves_new_data_on_restart() {
    let (_root, source, target) = fixture();
    let crashed = std::panic::catch_unwind(|| {
        migrate_with(&source, &target, &|_| false, &mut |point| {
            if point == MigrationPoint::Published {
                panic!("crash after publication")
            };
            Ok(())
        })
    });
    assert!(crashed.is_err());
    assert!(target.join("skerry.db").exists());
    let db = Connection::open(target.join("skerry.db")).unwrap();
    db.execute("INSERT INTO reader_books VALUES('new','/new',NULL)", [])
        .unwrap();
    drop(db);
    run(&source, &target).unwrap();
    let db = Connection::open(target.join("skerry.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM reader_books", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn test_upgrade_legacy_database_override_cannot_silently_open_an_empty_library() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("old");
    assert!(validate_legacy_database(&source, Some(&source.join("brain.db"))).is_ok());
    assert!(validate_legacy_database(&source, Some(&root.path().join("custom.db"))).is_err());
    assert!(!source.exists());
}

#[test]
fn test_upgrade_does_not_rewrite_user_text_that_is_itself_an_old_path() {
    let (_root, source, target) = fixture();
    let source = crate::paths::canonicalize_clean(&source).unwrap();
    let old = source.join("book.md").to_string_lossy().into_owned();
    let db = Connection::open(source.join("brain.db")).unwrap();
    db.execute(
        "INSERT INTO app_state VALUES('system_config',?1)",
        [serde_json::json!({"description":old,"note":old,"path":old,"paths":[old]}).to_string()],
    )
    .unwrap();
    drop(db);
    run(&source, &target).unwrap();
    let target = crate::paths::canonicalize_clean(&target).unwrap();
    let db = Connection::open(target.join("skerry.db")).unwrap();
    let raw: String = db
        .query_row("SELECT value FROM app_state", [], |r| r.get(0))
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["description"], old);
    assert_eq!(value["note"], old);
    assert_eq!(
        value["path"],
        target.join("book.md").to_string_lossy().as_ref()
    );
    assert_eq!(
        value["paths"][0],
        target.join("book.md").to_string_lossy().as_ref()
    );
}

#[test]
fn test_upgrade_complete_first_boot_with_default_home_layout() {
    let (root, source, _target) = fixture();
    let source_default = root.path().join(".obsidian-brain");
    fs::rename(&source, &source_default).unwrap();
    let target = root.path().join(".skerry");
    assert!(!target.exists());
    let report = prepare_at_home(
        root.path(),
        &target,
        &target.join("skerry.db"),
        false,
        None,
        None,
    )
    .unwrap()
    .unwrap();
    assert!(!source_default.exists());
    assert!(target.join("skerry.db").exists());
    assert_eq!(report.records["reader_books"], 1);
    assert!(prepare_at_home(
        root.path(),
        &target,
        &target.join("skerry.db"),
        false,
        None,
        None
    )
    .unwrap()
    .is_none());
}
#[test]
fn test_upgrade_unavailable_explicit_old_location_blocks_before_empty_library() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("offline");
    let target = root.path().join(".skerry");
    assert!(prepare_at_home(
        root.path(),
        &target,
        &target.join("skerry.db"),
        false,
        Some(&source),
        None
    )
    .is_err());
    assert!(!target.exists());
}
