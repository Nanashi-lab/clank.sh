/// Build a tokio runtime appropriate for the current platform.
///
/// On native targets, uses a multi-thread runtime.
/// On wasm32-wasip2, uses a current-thread runtime.
pub fn build_tokio_runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    cfg_if::cfg_if! {
        if #[cfg(target_family = "wasm")] {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
        } else {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
        }
    }
    Ok(rt)
}

/// Returns a string identifying the build target.
pub fn target_name() -> &'static str {
    cfg_if::cfg_if! {
        if #[cfg(target_family = "wasm")] {
            "wasm32-wasip2"
        } else {
            "native"
        }
    }
}
