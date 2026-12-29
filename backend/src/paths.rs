//! Data directory resolution — all runtime data lives in one place.

use std::path::PathBuf;

/// Returns the current user's home directory, preferring USERPROFILE over HOME
/// on Windows (Git Bash / MSYS2 often sets POSIX-style HOME).
pub fn home_dir() -> PathBuf {
    PathBuf::from(resolve_home_dir(
        std::env::var("HOME").ok().as_deref(),
        std::env::var("USERPROFILE").ok().as_deref(),
        cfg!(windows),
    ))
}

/// Returns SKERRY_DATA_DIR when set, otherwise ~/.skerry.
///
/// Resolution is read-only; startup prepares directories after any one-time import.
pub fn data_dir() -> PathBuf {
    let home = home_dir();
    resolve_data_dir(&home, std::env::var("SKERRY_DATA_DIR").ok().as_deref())
}

fn non_empty_trimmed(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|s| !s.is_empty())
}

fn resolve_home_dir(home: Option<&str>, userprofile: Option<&str>, is_windows: bool) -> String {
    if is_windows {
        non_empty_trimmed(userprofile)
            .or_else(|| non_empty_trimmed(home))
            .unwrap_or(".")
            .to_string()
    } else {
        non_empty_trimmed(home)
            .or_else(|| non_empty_trimmed(userprofile))
            .unwrap_or(".")
            .to_string()
    }
}

/// Strip Windows extended-length verbatim prefixes (`\\?\C:\...` -> `C:\...`,
/// `\\?\UNC\server\share\...` -> `\\server\share\...`) returned by `std::fs::canonicalize`
/// on Windows, keeping paths compatible with UI display and Node.js / dsh.
pub fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    let Some(raw) = path.to_str() else {
        return path;
    };
    if let Some(unc) = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\?\unc\"))
    {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return PathBuf::from(rest);
        }
    }
    path
}

/// Canonicalize an existing path and strip Windows `\\?\` verbatim prefixes.
pub fn canonicalize_clean(path: &std::path::Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(strip_windows_verbatim)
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

    #[test]
    fn test_strip_windows_verbatim_removes_drive_and_unc_prefixes_only() {
        assert_eq!(
            strip_windows_verbatim(PathBuf::from(
                r"\\?\C:\Users\demo\.skerry\workspaces\Skerry"
            )),
            PathBuf::from(r"C:\Users\demo\.skerry\workspaces\Skerry")
        );
        assert_eq!(
            strip_windows_verbatim(PathBuf::from(r"\\?\UNC\server\share\docs")),
            PathBuf::from(r"\\server\share\docs")
        );
        assert_eq!(
            strip_windows_verbatim(PathBuf::from(r"\\?\Volume{1234}\foo")),
            PathBuf::from(r"\\?\Volume{1234}\foo")
        );
        assert_eq!(
            strip_windows_verbatim(PathBuf::from("/Users/demo/.skerry/workspaces/Skerry")),
            PathBuf::from("/Users/demo/.skerry/workspaces/Skerry")
        );
    }

    #[test]
    fn test_resolve_home_dir_prefers_userprofile_on_windows() {
        assert_eq!(
            resolve_home_dir(Some("/c/Users/demo"), Some(r"C:\Users\demo"), true),
            r"C:\Users\demo"
        );
        assert_eq!(
            resolve_home_dir(Some("/Users/demo"), Some(r"C:\Users\demo"), false),
            "/Users/demo"
        );
        assert_eq!(
            resolve_home_dir(Some("  "), Some(r"C:\Users\demo"), false),
            r"C:\Users\demo"
        );
        assert_eq!(resolve_home_dir(None, None, true), ".");
    }
}
