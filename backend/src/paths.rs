//! Data directory resolution — all runtime data lives in one place.

use std::path::PathBuf;

/// Returns SKERRY_DATA_DIR when set, otherwise ~/.skerry.
///
/// Creates the directory if it doesn't exist. Image storage is colocated with the configured DB.
pub fn data_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    let dir = resolve_data_dir(
        std::path::Path::new(&home),
        std::env::var("SKERRY_DATA_DIR").ok().as_deref(),
    );
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn resolve_data_dir(home: &std::path::Path, current: Option<&str>) -> PathBuf {
    if let Some(dir) = current.filter(|s| !s.trim().is_empty()) {
        return PathBuf::from(dir);
    }
    home.join(".skerry")
}

/// Path to the SQLite database file.
pub fn db_path() -> PathBuf {
    data_dir().join("skerry.db")
}

/// Originals/GC must never be shared by distinct databases in the same directory.
pub fn timeline_dir(database: &std::path::Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let parent = database
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let filename = database.file_name().unwrap_or_default();
    let directory = if filename == "skerry.db" {
        "timeline".to_string()
    } else {
        format!(
            "timeline-{}",
            &hex::encode(Sha256::digest(filename.to_string_lossy().as_bytes()))[..16]
        )
    };
    parent.join(directory)
}

/// Path to the Tantivy index directory.
pub fn index_path() -> PathBuf {
    data_dir().join("tantivy_index")
}

/// Directory containing generated knowledge deliverables such as PPTX files.
pub fn artifacts_dir() -> PathBuf {
    let dir = data_dir().join("artifacts");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Path to the PID file (for daemon management).
pub fn pid_file() -> PathBuf {
    resolve_pid_file(&data_dir())
}

fn resolve_pid_file(dir: &std::path::Path) -> PathBuf {
    dir.join("skerry.pid")
}

/// Path to the log file (for daemon mode).
pub fn log_file() -> PathBuf {
    data_dir().join("skerry.log")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_brand_data_dir_uses_only_skerry_default_and_override() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve_data_dir(home.path(), None),
            home.path().join(".skerry")
        );
        assert_eq!(
            resolve_data_dir(home.path(), Some("/new")),
            PathBuf::from("/new")
        );
        assert_eq!(
            resolve_data_dir(home.path(), Some(" ")),
            home.path().join(".skerry")
        );
    }

    #[test]
    fn test_brand_data_dir_never_selects_retired_directory() {
        let home = tempfile::tempdir().unwrap();
        let old = home.path().join(".obsidian-brain");
        let new = home.path().join(".skerry");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("skerry.db"), b"existing database").unwrap();
        assert_eq!(resolve_data_dir(home.path(), None), new);
        std::fs::create_dir_all(&new).unwrap();
        assert_eq!(resolve_data_dir(home.path(), None), new);
        std::fs::write(new.join("skerry.db"), b"new installation").unwrap();
        assert_eq!(resolve_data_dir(home.path(), None), new);
    }

    #[test]
    fn test_brand_pid_file_ignores_retired_pid_file() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("obsidian-brain.pid");
        assert_eq!(resolve_pid_file(dir.path()), dir.path().join("skerry.pid"));
        std::fs::write(&old, b"123").unwrap();
        assert_eq!(resolve_pid_file(dir.path()), dir.path().join("skerry.pid"));
        std::fs::write(dir.path().join("skerry.pid"), b"456").unwrap();
        assert_eq!(resolve_pid_file(dir.path()), dir.path().join("skerry.pid"));
    }
    #[test]
    fn test_timeline_directory_follows_database_and_isolates_siblings() {
        assert_eq!(
            timeline_dir(std::path::Path::new("/data/skerry.db")),
            PathBuf::from("/data/timeline")
        );
        let a = timeline_dir(std::path::Path::new("/data/preview-a.db"));
        let b = timeline_dir(std::path::Path::new("/data/preview-b.db"));
        assert_ne!(a, b);
        assert_ne!(a, PathBuf::from("/data/timeline"));
        assert_eq!(a.parent(), Some(std::path::Path::new("/data")));
    }
    #[test]
    fn test_relative_database_does_not_use_global_user_storage() {
        assert_eq!(
            timeline_dir(std::path::Path::new("skerry.db")),
            PathBuf::from("./timeline")
        );
        assert_eq!(
            timeline_dir(std::path::Path::new("preview.db")).parent(),
            Some(std::path::Path::new("."))
        );
    }
}
