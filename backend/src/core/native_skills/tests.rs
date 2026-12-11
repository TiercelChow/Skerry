use super::*;

#[test]
fn test_bundle_roundtrip_preserves_binary_scripts_and_history() {
    let temp = tempfile::tempdir().unwrap();
    let store = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes, mode) in [
        (
            "demo/SKILL.md",
            b"---\nname: demo\ndescription: test\n---\nOriginal".as_slice(),
            0o644,
        ),
        (
            "demo/scripts/build.sh",
            b"#!/bin/sh\ntrue\n".as_slice(),
            0o755,
        ),
        ("demo/assets/pixel.bin", &[0, 255, 1, 128][..], 0o644),
    ] {
        zip.start_file(
            path,
            zip::write::SimpleFileOptions::default().unix_permissions(mode),
        )
        .unwrap();
        zip.write_all(bytes).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let original = store.import_archive(&bytes, None).unwrap();
    let original_hash = original.skill.revision.clone();
    let updated = store
        .save(
            "demo",
            SaveNativeSkillRequest {
                content: Some("---\nname: demo\ndescription: test\n---\nEdited".into()),
                files: vec![],
                expected_revision: Some(original_hash.clone()),
            },
        )
        .unwrap();
    assert_ne!(original_hash, updated.skill.revision);
    assert_eq!(
        std::fs::read(store.root().join("demo/assets/pixel.bin")).unwrap(),
        vec![0, 255, 1, 128]
    );
    assert!(
        updated
            .files
            .iter()
            .find(|f| f.path == "scripts/build.sh")
            .unwrap()
            .executable
    );
    assert!(
        !updated
            .files
            .iter()
            .find(|f| f.path == "assets/pixel.bin")
            .unwrap()
            .editable
    );
    assert!(store
        .save(
            "demo",
            SaveNativeSkillRequest {
                content: Some("stale".into()),
                files: vec![],
                expected_revision: Some(original_hash.clone())
            }
        )
        .is_err());
    let restored = store.rollback("demo", &original_hash).unwrap();
    assert_eq!(restored.skill.revision, original_hash);
    assert!(restored.content.ends_with("Original"));
    assert!(!store.export_archive("demo").unwrap().is_empty());
    assert!(store.import_archive(&bytes, None).is_err());
}

#[test]
fn test_archive_rejects_traversal_symlinks_and_duplicate_paths() {
    let temp = tempfile::tempdir().unwrap();
    let store = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    for name in ["../evil", "/tmp/evil", "demo/../../evil", "demo\\..\\evil"] {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"evil").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(store.import_archive(&bytes, None).is_err(), "{name}");
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_symlink(
        "demo/SKILL.md",
        "/tmp/secret",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    assert!(store
        .import_archive(&zip.finish().unwrap().into_inner(), None)
        .is_err());
}

#[cfg(unix)]
#[test]
fn test_external_symlink_edit_rejected_without_touching_target() {
    let temp = tempfile::tempdir().unwrap();
    let store = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    let victim = temp.path().join("victim");
    std::fs::write(&victim, b"original").unwrap();
    std::fs::create_dir(store.root().join("external")).unwrap();
    std::os::unix::fs::symlink(&victim, store.root().join("external/SKILL.md")).unwrap();
    assert!(store.detail("external").is_err());
    assert_eq!(std::fs::read(victim).unwrap(), b"original");
}

#[test]
fn test_legacy_migration_preserves_resources_revisions_and_keeps_archives_out_of_discovery() {
    use crate::infra::{book_wiki_store::BookWikiStore, sqlite_store::SqliteStore};
    use std::sync::Arc;
    let temp = tempfile::tempdir().unwrap();
    let db = BookWikiStore::new(Arc::new(
        SqliteStore::new(&temp.path().join("legacy.db")).unwrap(),
    ));
    let imported=db.import_custom_wiki_skill("legacy-example","Legacy example","An imported package",&[
      ("SKILL.md".into(),"---\nname: legacy-example\ndescription: preserve custom instructions\n---\nOriginal".into()),
      ("references/notes.md".into(),"Original reference".into()),
      ("scripts/helper.sh".into(),"#!/bin/sh\nprintf 'preserved'\n".into()),
    ]).unwrap();
    let before = db.get_wiki_skill_detail(&imported.id, None).unwrap();
    let native = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    native.migrate_legacy(&db).unwrap();
    let details = native.detail("legacy-example").unwrap();
    assert_eq!(details.files.len(), 3);
    assert_eq!(
        std::fs::read_to_string(native.root().join("legacy-example/scripts/helper.sh")).unwrap(),
        "#!/bin/sh\nprintf 'preserved'\n"
    );
    assert_eq!(details.skill.source, "legacy-custom");
    assert!(native
        .state
        .join("legacy/legacy-example/metadata.json")
        .exists());
    assert!(!native.root().join(".history").exists());
    assert!(!native.root().join(".legacy").exists());
    for skill in db
        .list_wiki_skills(None)
        .unwrap()
        .into_iter()
        .filter(|s| s.source_type == "builtin")
    {
        assert!(!native.root().join(&skill.slug).exists());
        assert!(native.state.join("legacy").join(skill.slug).exists());
    }
    std::fs::write(
        native.root().join("legacy-example/references/notes.md"),
        "User's filesystem edit",
    )
    .unwrap();
    native.migrate_legacy(&db).unwrap();
    assert_eq!(
        std::fs::read_to_string(native.root().join("legacy-example/references/notes.md")).unwrap(),
        "User's filesystem edit"
    );
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(db.get_wiki_skill_detail(&imported.id, None).unwrap()).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn test_history_and_metadata_symlinks_never_follow_external_targets() {
    let temp = tempfile::tempdir().unwrap();
    let store = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    let revision = store.detail("skerry-knowledge").unwrap().skill.revision;
    let archive = store.history("skerry-knowledge").unwrap().join(&revision);
    let external = temp.path().join("outside-history");
    std::fs::rename(&archive, &external).unwrap();
    std::os::unix::fs::symlink(&external, &archive).unwrap();
    assert!(store.rollback("skerry-knowledge", &revision).is_err());
    let victim = temp.path().join("metadata-victim");
    std::fs::write(&victim, "original").unwrap();
    std::os::unix::fs::symlink(&victim, store.state.join("metadata/new-package.source")).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "new-package/SKILL.md",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"---\nname: new-package\ndescription: test\n---\nContent")
        .unwrap();
    let _ = store.import_archive(&zip.finish().unwrap().into_inner(), None);
    assert_eq!(std::fs::read_to_string(victim).unwrap(), "original");
}

#[test]
fn test_native_frontmatter_crlf_folded_description_and_invalid_yaml() {
    let temp = tempfile::tempdir().unwrap();
    let store = NativeSkillStore::new(temp.path().join("skills")).unwrap();
    let bundle = store.root().join("native-format");
    std::fs::create_dir(&bundle).unwrap();
    let content="---\r\nname: native-format\r\ndescription: >\r\n  Read native files\r\n  and preserve resources.\r\n---\r\nBody\r\n";
    std::fs::write(bundle.join("SKILL.md"), content).unwrap();
    let detail = store.detail("native-format").unwrap();
    assert_eq!(detail.content, content);
    assert_eq!(
        detail.skill.description.trim(),
        "Read native files and preserve resources."
    );
    let invalid = "---\nname: [not closed\ndescription: value\n---\nBody";
    assert!(store
        .save(
            "native-format",
            SaveNativeSkillRequest {
                content: Some(invalid.into()),
                files: vec![],
                expected_revision: Some(detail.skill.revision)
            }
        )
        .is_err());
    assert_eq!(
        std::fs::read_to_string(bundle.join("SKILL.md")).unwrap(),
        content
    );
}
