//! One-time data import. Normal runtime paths never fall back to an old installation.
use crate::{error::SkerryError, infra::sqlite_store::SqliteStore};
use rusqlite::{Connection, DatabaseName, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};

const REPORT: &str = ".skerry-migration.json";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MigrationReport {
    pub version: u32,
    pub id: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub archive: PathBuf,
    pub copied_files: usize,
    pub copied_bytes: u64,
    pub records: BTreeMap<String, i64>,
    files: Vec<CopiedFile>,
    database_hash: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct CopiedFile {
    source: PathBuf,
    target: PathBuf,
    hash: String,
    bytes: u64,
}
#[derive(Serialize, Deserialize)]
struct Pending {
    report: MigrationReport,
    stage: PathBuf,
    placeholder: PathBuf,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum MigrationPoint {
    Copied,
    Archived,
    Published,
}
fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::ConfigError(message.into())
}
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}
fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}
fn private_dir(path: &Path) -> Result<(), SkerryError> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn sync_file(path: &Path) -> Result<(), SkerryError> {
    // Win32 FlushFileBuffers requires GENERIC_WRITE; File::open (read-only) fails with
    // ERROR_ACCESS_DENIED on Windows.
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => file.sync_all()?,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            let mut perms = fs::metadata(path)?.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                fs::set_permissions(path, perms)?;
                let flush_result = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(path)
                    .and_then(|file| file.sync_all());
                let mut readonly = fs::metadata(path)?.permissions();
                readonly.set_readonly(true);
                let _ = fs::set_permissions(path, readonly);
                flush_result?;
            } else {
                return Err(err.into());
            }
        }
        Err(err) => return Err(err.into()),
    }
    Ok(())
}
#[cfg(not(windows))]
fn sync_file(path: &Path) -> Result<(), SkerryError> {
    File::open(path)?.sync_all()?;
    Ok(())
}
fn sync_dir(path: &Path) -> Result<(), SkerryError> {
    #[cfg(unix)]
    {
        File::open(path)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
fn write_json(path: &Path, value: &impl Serialize) -> Result<(), SkerryError> {
    let parent = path.parent().ok_or_else(|| invalid("迁移记录父目录无效"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    serde_json::to_writer_pretty(temp.as_file_mut(), value)
        .map_err(|e| invalid(format!("迁移记录写入失败: {e}")))?;
    temp.write_all(b"\n")?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .map_err(|e| SkerryError::IoError(e.error))?;
    sync_dir(parent)
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, SkerryError> {
    serde_json::from_reader(File::open(path)?)
        .map_err(|e| invalid(format!("迁移记录损坏 {}: {e}", path.display())))
}
fn hash(path: &Path) -> Result<String, SkerryError> {
    let mut file = File::open(path)?;
    let mut result = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        result.update(&buf[..n]);
    }
    Ok(hex::encode(result.finalize()))
}
fn empty_tree(path: &Path) -> Result<bool, SkerryError> {
    if !path.exists() {
        return Ok(true);
    }
    if fs::symlink_metadata(path)?.file_type().is_symlink() || !path.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(path)? {
        if !empty_tree_entry(&entry?.path())? {
            return Ok(false);
        }
    }
    Ok(true)
}
fn empty_tree_entry(path: &Path) -> Result<bool, SkerryError> {
    let kind = fs::symlink_metadata(path)?.file_type();
    if kind.is_symlink() || !kind.is_dir() {
        return Ok(false);
    }
    empty_tree(path)
}
fn remove_empty_tree(path: &Path) -> Result<(), SkerryError> {
    if !path.exists() {
        return Ok(());
    }
    if !empty_tree(path)? {
        return Err(invalid("迁移占位目录出现新文件，已保留，请人工检查"));
    }
    for entry in fs::read_dir(path)? {
        remove_empty_tree(&entry?.path())?;
    }
    fs::remove_dir(path)?;
    Ok(())
}
fn ensure_stopped(source: &Path, running: &dyn Fn(i32) -> bool) -> Result<(), SkerryError> {
    for name in ["obsidian-brain.pid", "skerry.pid"] {
        let pid = match fs::read_to_string(source.join(name)) {
            Ok(value) => value,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let pid = pid
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|pid| *pid > 0)
            .ok_or_else(|| {
                invalid(format!(
                    "旧服务 PID 记录无效，请先退出旧版本并检查 {}",
                    source.join(name).display()
                ))
            })?;
        if running(pid) {
            return Err(invalid(format!(
                "旧服务仍在运行（PID {pid}），请先退出旧版本后重试；尚未迁移数据"
            )));
        }
    }
    Ok(())
}
fn mapped(relative: &Path) -> PathBuf {
    let mut parts = relative.components();
    let Some(first) = parts.next() else {
        return relative.to_path_buf();
    };
    let first = match first.as_os_str().to_str() {
        Some("brain.db") => "skerry.db".into(),
        Some("brain.offline-instance") => "skerry.offline-instance".into(),
        Some("brain.offline-exports") => "skerry.offline-exports".into(),
        Some("obsidian-brain.log") => "upgrade-history.log".into(),
        _ => first.as_os_str().to_owned(),
    };
    if parts.as_path().as_os_str().is_empty() {
        PathBuf::from(first)
    } else {
        PathBuf::from(first).join(parts.as_path())
    }
}
fn skipped_source_file(relative: &Path) -> bool {
    matches!(
        relative.to_str(),
        Some("brain.db" | "brain.db-wal" | "brain.db-shm" | "obsidian-brain.pid" | "skerry.pid")
    )
}
fn source_inventory(
    source: &Path,
    relative: &Path,
    result: &mut BTreeSet<PathBuf>,
) -> Result<(), SkerryError> {
    if relative.components().count() > 64 {
        return Err(invalid("旧目录层级过深"));
    }
    for entry in fs::read_dir(source.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid("复制期间出现链接文件，已停止迁移"));
        }
        if skipped_source_file(&path) {
            continue;
        }
        if kind.is_dir() {
            source_inventory(source, &path, result)?
        } else if kind.is_file() {
            result.insert(path);
        } else {
            return Err(invalid("复制期间出现不支持的文件，已停止迁移"));
        }
    }
    Ok(())
}
fn copy_tree(
    source: &Path,
    relative: &Path,
    stage: &Path,
    files: &mut BTreeMap<PathBuf, CopiedFile>,
) -> Result<(), SkerryError> {
    if relative.components().count() > 64 {
        return Err(invalid("旧数据目录层级过深，请手动整理后迁移"));
    }
    for entry in fs::read_dir(source.join(relative))? {
        let entry = entry?;
        let rel = relative.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid(format!(
                "旧数据包含链接，需人工处理后重试: {}",
                entry.path().display()
            )));
        }
        if skipped_source_file(&rel) {
            continue;
        }
        let dest = mapped(&rel);
        if dest == Path::new(REPORT) {
            return Err(invalid("源目录已包含 Skerry 迁移记录，拒绝混合导入"));
        }
        if kind.is_dir() {
            private_dir(&stage.join(&dest))?;
            copy_tree(source, &rel, stage, files)?;
            continue;
        }
        if !kind.is_file() {
            return Err(invalid(format!(
                "旧数据包含不支持的文件: {}",
                entry.path().display()
            )));
        }
        if files.contains_key(&dest) || stage.join(&dest).exists() {
            return Err(invalid(format!("迁移文件名冲突: {}", dest.display())));
        }
        if let Some(parent) = stage.join(&dest).parent() {
            private_dir(parent)?;
        }
        let bytes = fs::copy(entry.path(), stage.join(&dest)).map_err(|error| {
            invalid(format!(
                "无法复制 {}：{error}；原数据已保留",
                entry.path().display()
            ))
        })?;
        #[cfg(unix)]
        if dest == Path::new("model-credentials.json")
            || dest == Path::new("model-credentials.lock")
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(stage.join(&dest), fs::Permissions::from_mode(0o600))?;
        }
        sync_file(&stage.join(&dest))?;
        let entry = CopiedFile {
            source: rel,
            target: dest.clone(),
            hash: hash(&entry.path())?,
            bytes,
        };
        if hash(&stage.join(&dest))? != entry.hash {
            return Err(invalid("迁移副本校验失败，原数据未修改"));
        }
        files.insert(dest, entry);
    }
    sync_dir(&stage.join(mapped(relative)))
}
fn tables(db: &Connection) -> Result<Vec<String>, SkerryError> {
    let mut query=db.prepare("SELECT name FROM pragma_table_list WHERE schema='main' AND type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
    let rows = query.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}
fn counts(db: &Connection) -> Result<BTreeMap<String, i64>, SkerryError> {
    let mut result = BTreeMap::new();
    for table in tables(db)? {
        let n = db.query_row(
            &format!("SELECT COUNT(*) FROM {}", quoted(&table)),
            [],
            |row| row.get(0),
        )?;
        result.insert(table, n);
    }
    Ok(result)
}
fn relocate(value: &str, source: &Path, target: &Path) -> String {
    Path::new(value)
        .strip_prefix(source)
        .map(|relative| target.join(mapped(relative)).to_string_lossy().into_owned())
        .unwrap_or_else(|_| value.to_string())
}
fn path_field(name: &str) -> bool {
    let name = name.replace('_', "").to_ascii_lowercase();
    name.ends_with("path")
        || name.ends_with("paths")
        || name.ends_with("directory")
        || name.ends_with("directories")
        || name.ends_with("dir")
        || name.ends_with("root")
        || name.ends_with("roots")
        || matches!(name.as_str(), "lastfile" | "files")
}
fn relocate_json(
    value: serde_json::Value,
    source: &Path,
    target: &Path,
    path_value: bool,
) -> Result<serde_json::Value, SkerryError> {
    Ok(match value {
        serde_json::Value::String(value) => serde_json::Value::String(if path_value {
            relocate(&value, source, target)
        } else {
            value
        }),
        serde_json::Value::Array(values) => serde_json::Value::Array(
            values
                .into_iter()
                .map(|value| relocate_json(value, source, target, path_value))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        serde_json::Value::Object(values) => {
            let mut result = serde_json::Map::new();
            for (key, value) in values {
                let value = relocate_json(value, source, target, path_field(&key))?;
                let key = relocate(&key, source, target);
                if result.insert(key, value).is_some() {
                    return Err(invalid("路径迁移产生重复配置键，已停止，未覆盖旧数据"));
                }
            }
            serde_json::Value::Object(result)
        }
        value => value,
    })
}

fn rewrite_paths(path: &Path, source: &Path, target: &Path) -> Result<(), SkerryError> {
    let mut db = Connection::open(path)?;
    let before = counts(&db)?;
    let transaction = db.transaction()?;
    for table in tables(&transaction)? {
        let columns = {
            let mut query =
                transaction.prepare(&format!("PRAGMA table_info({})", quoted(&table)))?;
            let rows = query.query_map([], |r| r.get::<_, String>(1))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for column in columns.into_iter().filter(|c| {
            c.contains("path")
                || c.ends_with("_dir")
                || c.ends_with("_json")
                || matches!(c.as_str(), "value" | "metadata" | "directory")
        }) {
            let values = {
                let mut query = transaction.prepare(&format!(
                    "SELECT DISTINCT {0} FROM {1} WHERE typeof({0})='text'",
                    quoted(&column),
                    quoted(&table)
                ))?;
                let rows = query.query_map([], |r| r.get::<_, String>(0))?;
                rows.collect::<Result<Vec<_>, _>>()?
            };
            for value in values {
                let changed = match serde_json::from_str::<serde_json::Value>(&value) {
                    Ok(json) => {
                        let changed =
                            relocate_json(json.clone(), source, target, path_field(&column))?;
                        if changed == json {
                            value.clone()
                        } else {
                            serde_json::to_string(&changed).map_err(|e| invalid(e.to_string()))?
                        }
                    }
                    Err(_) => relocate(&value, source, target),
                };
                if changed != value {
                    transaction.execute(
                        &format!(
                            "UPDATE {} SET {}=?1 WHERE {}=?2",
                            quoted(&table),
                            quoted(&column),
                            quoted(&column)
                        ),
                        [changed, value],
                    )?;
                }
            }
        }
    }
    if counts(&transaction)? != before {
        return Err(invalid("迁移路径更新改变了记录数量，已停止"));
    }
    transaction.commit()?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    Ok(())
}
fn checked_database(path: &Path) -> Result<BTreeMap<String, i64>, SkerryError> {
    let report = SqliteStore::validate_database_file(path)?;
    if !report.integrity_ok || report.foreign_key_violations > 0 || report.migration_version == 0 {
        return Err(invalid("迁移数据库完整性、外键或版本校验失败"));
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let counts = counts(&db)?;
    if !["reader_books", "memos", "code_repos"]
        .iter()
        .any(|t| counts.contains_key(*t))
    {
        return Err(invalid("指定的文件不是可识别的应用数据库"));
    }
    Ok(counts)
}
fn control_path(target: &Path, suffix: &str) -> Result<PathBuf, SkerryError> {
    let name = target
        .file_name()
        .ok_or_else(|| invalid("迁移目标不能是根目录"))?
        .to_string_lossy();
    Ok(target.with_file_name(format!(
        ".{}.upgrade.{suffix}",
        name.trim_start_matches('.')
    )))
}
fn relative_safe(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}
fn validate_pending(pending: &Pending, target: &Path) -> Result<(), SkerryError> {
    let r = &pending.report;
    if [&pending.stage, &pending.placeholder, &r.archive]
        .iter()
        .any(|path| fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()))
    {
        return Err(invalid("迁移日志引用了链接目录，拒绝恢复"));
    }
    if !r.source.is_absolute() || r.source.starts_with(&r.target) || r.target.starts_with(&r.source)
    {
        return Err(invalid("迁移日志的来源与目标不合法"));
    }
    if r.version != 1
        || r.target != target
        || uuid::Uuid::parse_str(&r.id).is_err()
        || pending.stage.parent() != target.parent()
        || pending.placeholder.parent() != target.parent()
        || r.archive.parent() != r.source.parent()
        || !pending
            .stage
            .file_name()
            .is_some_and(|v| v.to_string_lossy().starts_with(".skerry-upgrade-stage-"))
        || !r
            .archive
            .file_name()
            .is_some_and(|v| v.to_string_lossy().starts_with("skerry-upgrade-backup-"))
        || !pending
            .placeholder
            .file_name()
            .is_some_and(|v| v.to_string_lossy().starts_with(".skerry-upgrade-empty-"))
        || r.files
            .iter()
            .any(|f| !relative_safe(&f.source) || !relative_safe(&f.target))
    {
        return Err(invalid("迁移日志的目录或版本不合法，请保留记录并人工检查"));
    }
    Ok(())
}
fn published(pending: &Pending) -> Result<bool, SkerryError> {
    let path = pending.report.target.join(REPORT);
    if !path.exists() {
        return Ok(false);
    }
    let report: MigrationReport = read_json(&path)?;
    Ok(report.id == pending.report.id && pending.report.target.join("skerry.db").is_file())
}
fn finish(
    pending: &Pending,
    journal: &Path,
    observer: &mut dyn FnMut(MigrationPoint) -> Result<(), SkerryError>,
) -> Result<MigrationReport, SkerryError> {
    if !published(pending)? {
        if pending.report.source.exists() || !pending.report.archive.is_dir() {
            return Err(invalid("迁移源与归档状态不一致，未覆盖任何目录"));
        }
        if hash(&pending.stage.join("skerry.db"))? != pending.report.database_hash {
            return Err(invalid("待发布数据库校验失败，请从归档恢复"));
        }
        for f in &pending.report.files {
            if hash(&pending.stage.join(&f.target))? != f.hash {
                return Err(invalid("待发布文件校验失败，请保留归档并重试"));
            }
        }
        observer(MigrationPoint::Archived)?;
        if pending.report.target.exists() {
            if !empty_tree(&pending.report.target)? {
                return Err(invalid("新目录已有数据，拒绝覆盖；旧数据保存在迁移归档"));
            }
            fs::rename(&pending.report.target, &pending.placeholder)?;
            if !empty_tree(&pending.placeholder)? {
                return Err(invalid("目标目录在迁移时发生变化，已停止发布"));
            }
        }
        fs::rename(&pending.stage, &pending.report.target)?;
        sync_dir(
            pending
                .report
                .target
                .parent()
                .ok_or_else(|| invalid("目标父目录无效"))?,
        )?;
    }
    observer(MigrationPoint::Published)?;
    remove_empty_tree(&pending.placeholder)?;
    fs::remove_file(journal)?;
    sync_dir(journal.parent().ok_or_else(|| invalid("记录父目录无效"))?)?;
    Ok(pending.report.clone())
}
fn restore_unpublished(pending: &Pending) -> Result<(), SkerryError> {
    if !published(pending)? {
        if !pending.report.source.exists() && pending.report.archive.exists() {
            fs::rename(&pending.report.archive, &pending.report.source)?;
        }
        if !pending.report.target.exists() && pending.placeholder.exists() {
            fs::rename(&pending.placeholder, &pending.report.target)?;
        }
    }
    Ok(())
}

fn source_location(source: &Path) -> Result<PathBuf, SkerryError> {
    if source.exists() {
        return Ok(crate::paths::canonicalize_clean(source)?);
    }
    let parent = source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(crate::paths::canonicalize_clean(parent)?
        .join(source.file_name().ok_or_else(|| invalid("来源目录无效"))?))
}
fn finish_or_restore(
    pending: &Pending,
    journal: &Path,
    observer: &mut dyn FnMut(MigrationPoint) -> Result<(), SkerryError>,
) -> Result<MigrationReport, SkerryError> {
    let result = (|| {
        if !published(pending)? && pending.report.source.exists() {
            if pending.report.archive.exists() {
                return Err(invalid("原目录与归档同时存在，拒绝覆盖"));
            }
            if fs::symlink_metadata(&pending.report.source)?
                .file_type()
                .is_symlink()
            {
                return Err(invalid("迁移来源变成链接，已停止"));
            }
            fs::rename(&pending.report.source, &pending.report.archive)?;
            private_dir(&pending.report.archive)?;
            sync_dir(
                pending
                    .report
                    .source
                    .parent()
                    .ok_or_else(|| invalid("来源父目录无效"))?,
            )?;
        }
        finish(pending, journal, observer)
    })();
    match result {
        Ok(report) => Ok(report),
        Err(error) => {
            if let Err(restore) = restore_unpublished(pending) {
                return Err(invalid(format!(
                    "迁移失败：{error}；恢复原目录也失败：{restore}。请保留 {}",
                    journal.display()
                )));
            }
            Err(error)
        }
    }
}

pub fn migrate(source: &Path, target: &Path) -> Result<MigrationReport, SkerryError> {
    migrate_with(
        source,
        target,
        &crate::daemon::is_process_running,
        &mut |_| Ok(()),
    )
}
fn migrate_with(
    source: &Path,
    target: &Path,
    running: &dyn Fn(i32) -> bool,
    observer: &mut dyn FnMut(MigrationPoint) -> Result<(), SkerryError>,
) -> Result<MigrationReport, SkerryError> {
    if fs::symlink_metadata(target).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("迁移目标不能是链接"));
    }
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let target = crate::paths::canonicalize_clean(parent)?
        .join(target.file_name().ok_or_else(|| invalid("迁移目标无效"))?);
    let lock = private_options().open(control_path(&target, "lock")?)?;
    lock.try_lock()
        .map_err(|_| invalid("另一个进程正在迁移数据，请稍后重试"))?;
    let journal = control_path(&target, "json")?;
    if journal.exists() {
        let pending: Pending = read_json(&journal)?;
        validate_pending(&pending, &target)?;
        if pending.report.source != source_location(source)? {
            return Err(invalid("迁移日志对应另一来源，请勿混合迁移"));
        }
        if published(&pending)?
            || (!pending.report.source.exists() && pending.report.archive.exists())
        {
            return finish_or_restore(&pending, &journal, observer);
        }
        if pending.report.archive.exists() {
            return Err(invalid("新旧来源与归档同时存在，请人工确认数据"));
        }
        if !pending.report.source.is_dir() {
            return Err(invalid("迁移源丢失，请保留暂存和日志"));
        }
        if pending.stage.exists() {
            fs::remove_dir_all(&pending.stage)?;
        }
        remove_empty_tree(&pending.placeholder)?;
        fs::remove_file(&journal)?;
    }
    if !source.exists() && target.join(REPORT).exists() {
        let report: MigrationReport = read_json(&target.join(REPORT))?;
        if report.version == 1
            && report.source == source_location(source)?
            && report.target == target
            && target.join("skerry.db").is_file()
        {
            return Ok(report);
        }
    }
    if !source.is_dir() || fs::symlink_metadata(source)?.file_type().is_symlink() {
        return Err(invalid("迁移来源必须是已存在的普通目录"));
    }
    let source_alias = crate::paths::strip_windows_verbatim(std::path::absolute(source)?);
    let source = crate::paths::canonicalize_clean(source)?;
    if target.starts_with(&source) || source.starts_with(&target) {
        return Err(invalid("迁移来源与目标不能相同或相互嵌套"));
    }
    if !empty_tree(&target)? {
        return Err(invalid(format!(
            "新目录已有数据，拒绝覆盖：{}。请备份并人工选择保留的数据",
            target.display()
        )));
    }
    ensure_stopped(&source, running)?;
    let source_db = source.join("brain.db");
    if !source_db.is_file() || fs::symlink_metadata(&source_db)?.file_type().is_symlink() {
        return Err(invalid(
            "旧目录缺少普通 brain.db 文件；自定义数据库需先人工确认位置",
        ));
    }
    let source_guard = Connection::open_with_flags(&source_db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    source_guard.busy_timeout(Duration::from_secs(3))?;
    source_guard.execute_batch("BEGIN IMMEDIATE")?;
    let staging = tempfile::Builder::new()
        .prefix(".skerry-upgrade-stage-")
        .tempdir_in(target.parent().ok_or_else(|| invalid("目标父目录无效"))?)?;
    private_dir(staging.path())?;
    let destination = staging.path().join("skerry.db");
    drop(private_options().create_new(true).open(&destination)?);
    let snapshot = Connection::open_with_flags(&source_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    snapshot.backup(DatabaseName::Main, &destination, None)?;
    drop(snapshot);
    let records = checked_database(&destination)?;
    let mut files = BTreeMap::new();
    copy_tree(&source, Path::new(""), staging.path(), &mut files)?;
    rewrite_paths(&destination, &source, &target)?;
    if source_alias != source {
        rewrite_paths(&destination, &source_alias, &target)?;
    }
    if checked_database(&destination)? != records {
        return Err(invalid("迁移后的数据库记录数量不一致"));
    }
    observer(MigrationPoint::Copied)?;
    let mut inventory = BTreeSet::new();
    source_inventory(&source, Path::new(""), &mut inventory)?;
    if inventory != files.values().map(|f| f.source.clone()).collect() {
        return Err(invalid(
            "复制期间旧目录新增或删除了文件，未迁移原目录，请退出旧版本后重试",
        ));
    }

    for f in files.values() {
        if hash(&source.join(&f.source))? != f.hash
            || hash(&staging.path().join(&f.target))? != f.hash
        {
            return Err(invalid(
                "复制期间源文件发生变化，未迁移原目录，请退出旧版本后重试",
            ));
        }
    }
    ensure_stopped(&source, running)?;
    let id = uuid::Uuid::new_v4().to_string();
    let archive = source.with_file_name(format!(
        "skerry-upgrade-backup-{}-{id}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S")
    ));
    let report = MigrationReport {
        version: 1,
        id: id.clone(),
        source: source.clone(),
        target: target.clone(),
        archive,
        copied_files: files.len() + 1,
        copied_bytes: files.values().map(|f| f.bytes).sum::<u64>()
            + fs::metadata(&destination)?.len(),
        records,
        files: files.into_values().collect(),
        database_hash: hash(&destination)?,
    };
    write_json(&staging.path().join(REPORT), &report)?;
    sync_file(&destination)?;
    sync_dir(staging.path())?;
    let pending = Pending {
        report,
        stage: staging.path().to_path_buf(),
        placeholder: target.with_file_name(format!(".skerry-upgrade-empty-{id}")),
    };
    write_json(&journal, &pending)?;
    let _stage = staging.keep();
    source_guard.execute_batch("ROLLBACK")?;
    drop(source_guard);
    ensure_stopped(&source, running)?;
    finish_or_restore(&pending, &journal, observer)
}

/// Called before daemonization or any command that opens the default database.
pub fn prepare_startup(
    config: &crate::config::AppConfig,
) -> Result<Option<MigrationReport>, SkerryError> {
    let target = crate::paths::data_dir();
    let explicit =
        std::env::var_os("SKERRY_DATA_DIR").is_some_and(|v| !v.to_string_lossy().trim().is_empty());
    let home = crate::paths::home_dir();
    let legacy = std::env::var_os("OBRAIN_DATA_DIR")
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from);
    let legacy_db = std::env::var_os("OBRAIN__STORAGE__DB_PATH")
        .or_else(|| std::env::var_os("OBRAIN_STORAGE__DB_PATH"))
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from);
    prepare_at_home(
        &home,
        &target,
        &config.storage.db_path,
        explicit,
        legacy.as_deref(),
        legacy_db.as_deref(),
    )
}
fn prepare_at_home(
    home: &Path,
    target: &Path,
    database: &Path,
    explicit: bool,
    legacy: Option<&Path>,
    legacy_db: Option<&Path>,
) -> Result<Option<MigrationReport>, SkerryError> {
    let source = automatic_source(home, target, database, explicit, legacy);
    let report = match source {
        Some(source) => {
            let pending = control_path(target, "json")?.exists();
            if !pending && !target.join("skerry.db").exists() {
                if legacy.is_some() && !source.is_dir() {
                    return Err(invalid("旧数据目录暂不可用，请接入原磁盘或使用 migrate-data 明确指定来源；尚未创建新数据库"));
                }
                validate_legacy_database(&source, legacy_db)?;
            }
            prepare_auto(&source, target, &crate::daemon::is_process_running)?
        }
        None => None,
    };
    fs::create_dir_all(target)?;
    Ok(report)
}

fn validate_legacy_database(source: &Path, configured: Option<&Path>) -> Result<(), SkerryError> {
    if let Some(database) = configured {
        let expected = source.join("brain.db");
        let actual = crate::paths::canonicalize_clean(database)
            .or_else(|_| std::path::absolute(database).map(crate::paths::strip_windows_verbatim))?;
        let expected = crate::paths::canonicalize_clean(&expected).or_else(|_| {
            std::path::absolute(&expected).map(crate::paths::strip_windows_verbatim)
        })?;
        if actual != expected {
            return Err(invalid("检测到旧版自定义数据库位置，无法安全自动归并；请先备份并人工确认来源，再使用 migrate-data。尚未创建新数据库"));
        }
    }
    Ok(())
}
fn automatic_source(
    home: &Path,
    target: &Path,
    database: &Path,
    explicit: bool,
    legacy: Option<&Path>,
) -> Option<PathBuf> {
    if explicit || database != target.join("skerry.db") {
        None
    } else {
        Some(
            legacy
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.join(".obsidian-brain")),
        )
    }
}
fn prepare_auto(
    source: &Path,
    target: &Path,
    running: &dyn Fn(i32) -> bool,
) -> Result<Option<MigrationReport>, SkerryError> {
    if control_path(target, "json")?.exists() {
        let pending: Pending = read_json(&control_path(target, "json")?)?;
        return migrate_with(&pending.report.source, target, running, &mut |_| Ok(())).map(Some);
    }
    if target.join(REPORT).exists() {
        let report: MigrationReport = read_json(&target.join(REPORT))?;
        if report.version != 1 || !target.join("skerry.db").is_file() {
            return Err(invalid(
                "迁移记录存在但新数据库缺失或版本不合法，请从归档恢复",
            ));
        }
        return Ok(None);
    }
    if !source.exists() || empty_tree(source)? {
        return Ok(None);
    }
    eprintln!(
        "发现旧版数据，正在备份并迁移至 {}；请勿同时启动旧版本。",
        target.display()
    );
    migrate_with(source, target, running, &mut |_| Ok(())).map(Some)
}

#[cfg(test)]
#[path = "startup_migration_tests.rs"]
mod tests;
