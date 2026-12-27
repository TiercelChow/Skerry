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
        let icon_path = std::path::Path::new("../packaging/assets/skerry.ico");
        if icon_path.exists() {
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
            res.set_icon(icon_path.to_str().unwrap());
            res.set("ProductName", "Skerry");
            res.set(
                "FileDescription",
                "Skerry — Your private sanctuary of clarity.",
            );
            res.set("LegalCopyright", "Copyright (c) Skerry");
            if let Err(err) = res.compile() {
                println!("cargo:warning=Failed to embed Windows icon resource: {err}");
            }
        }
    }
}
