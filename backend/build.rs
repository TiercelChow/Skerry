const WINDOWS_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#;

fn find_on_path(name: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=../packaging/assets/skerry.ico");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let mut res = winresource::WindowsResource::new();
        // When cross-compiling from macOS/Linux via mingw-w64, resolve full paths on PATH.
        if std::env::consts::OS != "windows" {
            let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
            let prefix = if target_arch == "aarch64" {
                "aarch64-w64-mingw32"
            } else {
                "x86_64-w64-mingw32"
            };
            if let Some(windres) = find_on_path(&format!("{prefix}-windres")) {
                if let Some(dir) = windres.parent() {
                    res.set_toolkit_path(dir.to_string_lossy().as_ref());
                }
                res.set_windres_path(windres.to_string_lossy().as_ref());
            }
            if let Some(ar) = find_on_path(&format!("{prefix}-ar")) {
                res.set_ar_path(ar.to_string_lossy().as_ref());
            }
        }
        let icon_path = std::path::Path::new("../packaging/assets/skerry.ico");
        if icon_path.exists() {
            if let Some(icon_str) = icon_path.to_str() {
                res.set_icon(icon_str);
            }
        }
        res.set_manifest(WINDOWS_MANIFEST);
        res.set("ProductName", "Skerry");
        res.set(
            "FileDescription",
            "Skerry — Your private sanctuary of clarity.",
        );
        res.set("LegalCopyright", "Copyright (c) Skerry");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resource: {err}");
        }
    }
}
