// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // webkit2gtk's DMA-BUF renderer crashes GTK on Wayland with the NVIDIA driver
    // ("Error 71 (Protocol error) dispatching to Wayland display"). Respects an explicit user override.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        #[expect(unsafe_code, reason = "set_var before any thread exists")]
        // SAFETY: first statement of `main`; no other thread exists yet to read the environment.
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    #[cfg(all(target_os = "linux", debug_assertions))]
    drop_cargo_library_path();
    caldr_lib::run();
}

/// `cargo run` (and so `cargo tauri dev`) puts the target folder and the Rust toolchain's libraries on
/// `LD_LIBRARY_PATH`, and every program caldr starts inherits them: the browser for a link or a map
/// then fails to start (an app image's launcher does, silently). caldr itself is loaded by now, so only
/// the entries cargo added go; anything the user set stays.
#[cfg(all(target_os = "linux", debug_assertions))]
fn drop_cargo_library_path() {
    use std::path::Path;
    let Some(value) = std::env::var_os("LD_LIBRARY_PATH") else {
        return;
    };
    let target = std::env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .find(|dir| dir.ends_with("target"))
            .map(Path::to_path_buf)
    });
    let is_cargos = |entry: &Path| {
        target
            .as_deref()
            .is_some_and(|target| entry.starts_with(target))
            || entry
                .components()
                .any(|part| part.as_os_str() == "toolchains")
    };
    let kept: Vec<_> = std::env::split_paths(&value)
        .filter(|entry| !is_cargos(entry))
        .collect();
    #[expect(
        unsafe_code,
        reason = "set_var and remove_var before any thread exists"
    )]
    // SAFETY: called from the start of `main`; no other thread exists yet to read the environment.
    unsafe {
        match std::env::join_paths(&kept) {
            Ok(joined) if !kept.is_empty() => std::env::set_var("LD_LIBRARY_PATH", joined),
            _ => std::env::remove_var("LD_LIBRARY_PATH"),
        }
    }
}
