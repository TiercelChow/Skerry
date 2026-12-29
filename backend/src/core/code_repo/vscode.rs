//! VSCode 集成

use std::path::Path;

use crate::models::repo::VscodeResult;

/// VSCode 打开器
pub struct VscodeOpener;

impl VscodeOpener {
    /// 生成 vscode:// URI（兼容 Unix 路径、Windows 盘符路径与 `\\?\` 扩展路径）
    pub fn make_uri(repo_path: &Path) -> String {
        let cleaned = crate::paths::strip_windows_verbatim(repo_path.to_path_buf());
        let raw = cleaned.to_string_lossy().replace('\\', "/");
        if raw.starts_with('/') {
            format!("vscode://file{raw}")
        } else {
            format!("vscode://file/{raw}")
        }
    }

    /// 打开仓库（返回 URI，实际打开是 best-effort）
    pub fn open(repo_name: &str, repo_path: &Path) -> VscodeResult {
        let uri = Self::make_uri(repo_path);

        // 尝试通过系统命令打开
        #[cfg(target_os = "macos")]
        let opened = std::process::Command::new("open").arg(&uri).spawn().is_ok();

        #[cfg(target_os = "linux")]
        let opened = std::process::Command::new("xdg-open")
            .arg(&uri)
            .spawn()
            .is_ok();

        #[cfg(target_os = "windows")]
        let opened = {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &uri])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok()
        };

        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        let opened = false;

        VscodeResult {
            repo_name: repo_name.to_string(),
            vscode_uri: uri,
            opened,
            message: if opened {
                "VSCode 已打开".to_string()
            } else {
                "请手动打开 VSCode".to_string()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_make_uri() {
        let path = PathBuf::from("/Users/test/project");
        let uri = VscodeOpener::make_uri(&path);
        assert_eq!(uri, "vscode://file/Users/test/project");
    }

    #[test]
    fn test_make_uri_windows_drive_and_verbatim_paths() {
        assert_eq!(
            VscodeOpener::make_uri(Path::new(r"C:\Users\demo\Skerry")),
            "vscode://file/C:/Users/demo/Skerry"
        );
        assert_eq!(
            VscodeOpener::make_uri(Path::new(r"\\?\D:\Code\Skerry")),
            "vscode://file/D:/Code/Skerry"
        );
    }
}
