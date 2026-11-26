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
    caldr_lib::run();
}
