//! Recovers the window when the system webview's processes die.
//!
//! Without this, a crashed WebView2 (for example killed when Windows runs out of virtual memory)
//! leaves a permanently white window while the backend keeps running, so MCP requests still arrive
//! but can never be confirmed.

use tauri::AppHandle;

/// The app must have run this long before a dead browser process triggers a restart, so a webview
/// that dies again right after launch (memory still exhausted) can't cause a restart loop.
#[cfg_attr(not(windows), allow(dead_code))]
const MIN_UPTIME_BEFORE_RESTART_SECS: u64 = 60;

/// What to do after a webview process failure.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Recovery {
    /// Only the page's renderer is gone or hung; the webview can reload it.
    Reload,
    /// The browser process is gone, so the webview is unusable and only a new one helps.
    Restart,
    Ignore,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn recovery_for(render_failed: bool, browser_exited: bool, uptime_secs: u64) -> Recovery {
    if browser_exited {
        if uptime_secs >= MIN_UPTIME_BEFORE_RESTART_SECS {
            Recovery::Restart
        } else {
            Recovery::Ignore
        }
    } else if render_failed {
        Recovery::Reload
    } else {
        // GPU and utility processes are relaunched by WebView2 itself.
        Recovery::Ignore
    }
}

#[cfg(windows)]
pub fn install(app: &AppHandle) {
    use std::time::Instant;
    use tauri::Manager;
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        },
        ProcessFailedEventHandler,
    };

    let started = Instant::now();
    for webview in app.webview_windows().into_values() {
        let handle = app.clone();
        let result = webview.with_webview(move |platform| {
            let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                unsafe { args.ProcessFailedKind(&mut kind)? };
                let action = recovery_for(
                    kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                        || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
                    kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
                    started.elapsed().as_secs(),
                );
                eprintln!("SecretHub: webview process failed (kind {}), recovery {action:?}", kind.0);
                match action {
                    Recovery::Reload => {
                        if let Some(sender) = sender {
                            unsafe { sender.Reload()? };
                        }
                    }
                    Recovery::Restart => handle.request_restart(),
                    Recovery::Ignore => {}
                }
                Ok(())
            }));
            let mut token = 0i64;
            let registered = unsafe {
                platform
                    .controller()
                    .CoreWebView2()
                    .and_then(|core| core.add_ProcessFailed(&handler, &mut token))
            };
            if let Err(error) = registered {
                eprintln!("SecretHub: could not watch webview process failures: {error}");
            }
        });
        if let Err(error) = result {
            eprintln!("SecretHub: could not access webview for crash recovery: {error}");
        }
    }
}

#[cfg(not(windows))]
pub fn install(_app: &AppHandle) {
    // Not handled on macOS yet (would hook WKWebView's web-content-process-terminated callback).
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_failures_reload_the_page() {
        assert_eq!(recovery_for(true, false, 0), Recovery::Reload);
    }

    #[test]
    fn dead_browser_process_restarts_after_startup() {
        assert_eq!(recovery_for(false, true, MIN_UPTIME_BEFORE_RESTART_SECS), Recovery::Restart);
    }

    #[test]
    fn dead_browser_process_right_after_launch_does_not_loop() {
        assert_eq!(recovery_for(false, true, MIN_UPTIME_BEFORE_RESTART_SECS - 1), Recovery::Ignore);
    }

    #[test]
    fn other_process_failures_are_left_to_webview2() {
        assert_eq!(recovery_for(false, false, 3600), Recovery::Ignore);
    }
}
