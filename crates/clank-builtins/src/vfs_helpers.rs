use crate::cd_cmd::virtual_cwd;

/// Resolve a potentially relative path to an absolute path.
///
/// Uses the virtual CWD if set, otherwise the real CWD.
/// Handles `.` and `..` components.
pub fn resolve_path(path: &str) -> String {
    if path.starts_with('/') {
        normalize_abs_path(path)
    } else {
        let base = if let Some(vcwd) = virtual_cwd() {
            vcwd
        } else {
            std::env::var("PWD").unwrap_or_else(|_| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| "/".to_string())
            })
        };
        let combined = format!("{base}/{path}");
        normalize_abs_path(&combined)
    }
}

/// Normalize an absolute path: resolve `.` and `..` components.
fn normalize_abs_path(path: &str) -> String {
    let mut components: Vec<&str> = Vec::new();
    for part in path.split('/').filter(|c| !c.is_empty()) {
        match part {
            "." => {}
            ".." => {
                components.pop();
            }
            _ => {
                components.push(part);
            }
        }
    }
    if components.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", components.join("/"))
    }
}
