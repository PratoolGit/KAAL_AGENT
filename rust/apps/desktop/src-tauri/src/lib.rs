//! KAAL desktop shell: starts the Rust application server in-process, opens a
//! native window on it, and owns the tray / single-instance lifecycle.

use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use kaal_api::{AppState, default_data_dir, router_with_dist};
use tauri::{
    Manager, WebviewUrl, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

const LOCK_FILE_NAME: &str = "kaal.lock";

/// Holds the single-instance PID lockfile for the lifetime of the process.
/// Removes the lockfile automatically when dropped.
#[derive(Debug)]
struct InstanceGuard {
    path: PathBuf,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Managed wrapper allowing `shutdown_core` to release the lock before exit.
struct InstanceLock(Mutex<Option<InstanceGuard>>);

impl InstanceLock {
    fn release(&self) {
        if let Ok(mut slot) = self.0.lock() {
            slot.take();
        }
    }
}

/// Acquire `data_dir/kaal.lock` containing the current PID.
/// Returns `Ok(None)` when another live instance already holds the lock.
/// Stale or unparseable lockfiles are reclaimed and retried once.
fn acquire_single_instance_lock(data_dir: &Path) -> std::io::Result<Option<InstanceGuard>> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join(LOCK_FILE_NAME);
    let pid = std::process::id();

    for attempt in 0..2 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                writeln!(file, "{pid}")?;
                return Ok(Some(InstanceGuard { path }));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = std::fs::read_to_string(&path).unwrap_or_default();
                let is_live = existing
                    .trim()
                    .parse::<u32>()
                    .map(is_process_alive)
                    .unwrap_or(false);
                if is_live {
                    return Ok(None);
                }
                if attempt == 0 {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                return Ok(None);
            }
            Err(err) => return Err(err),
        }
    }

    Ok(None)
}

#[cfg(unix)]
fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if Path::new("/proc").is_dir() {
        return Path::new(&format!("/proc/{pid}")).exists();
    }
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
fn is_process_alive(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if pid == 0 {
        return false;
    }
    let filter = format!("PID eq {pid}");
    let output = match std::process::Command::new("tasklist")
        .args(["/FI", &filter, "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return false,
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    csv_row_matches_pid(&stdout, pid)
}

#[cfg(not(any(unix, windows)))]
fn is_process_alive(_pid: u32) -> bool {
    false
}

#[cfg(any(windows, test))]
fn csv_row_matches_pid(stdout: &str, pid: u32) -> bool {
    let target = pid.to_string();
    stdout.lines().any(|line| {
        line.split(',')
            .nth(1)
            .map(|field| field.trim().trim_matches('"') == target)
            .unwrap_or(false)
    })
}

fn free_port() -> std::io::Result<(std::net::TcpListener, u16)> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    Ok((listener, port))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = default_data_dir();
    let instance_guard = match acquire_single_instance_lock(&data_dir) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            write_startup_log(
                &data_dir,
                "Another KAAL instance is already running; exiting duplicate launch.",
            );
            return;
        }
        Err(error) => {
            let message = format!("KAAL failed to acquire single-instance lock: {error}");
            write_startup_log(&data_dir, &message);
            show_startup_error(&message);
            return;
        }
    };

    let token = uuid::Uuid::new_v4().to_string();
    let shell_token = token.clone();

    tauri::Builder::default()
        .setup(move |app| {
            // Transfer lock ownership into managed state immediately so it is
            // always released on shutdown or setup failure.
            app.manage(InstanceLock(Mutex::new(Some(instance_guard))));

            // Resolve assets from the installed Tauri resource directory. Never
            // rely on the process working directory (which differs for shortcuts).
            let web_dist = app
                .path()
                .resolve("web-dist", tauri::path::BaseDirectory::Resource)?;
            if !web_dist.join("index.html").is_file() {
                let message = format!("Packaged KAAL frontend is missing: {}", web_dist.display());
                write_startup_log(&data_dir, &message);
                show_startup_error(&message);
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, message).into());
            }

            // Complete core initialization and bind the loopback listener before
            // showing the window. This prevents WebView from racing the server
            // startup and displaying a dead 127.0.0.1 page.
            let (listener, port) = free_port()?;
            let state = match tauri::async_runtime::block_on(AppState::bootstrap(
                data_dir.clone(),
                token,
            )) {
                Ok(state) => state,
                Err(error) => {
                    let message = format!("KAAL core failed to start: {error}");
                    write_startup_log(&data_dir, &message);
                    show_startup_error(&message);
                    return Err(std::io::Error::other(message).into());
                }
            };
            app.manage(Arc::clone(&state));
            let server_router = router_with_dist(Arc::clone(&state), web_dist);
            let log_dir = data_dir.clone();
            tauri::async_runtime::spawn(async move {
                // Tokio's listener conversion must happen inside its runtime.
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(listener) => listener,
                    Err(error) => {
                        write_startup_log(
                            &log_dir,
                            &format!("KAAL listener setup failed: {error}"),
                        );
                        return;
                    }
                };
                if let Err(error) = axum::serve(listener, server_router).await {
                    write_startup_log(&log_dir, &format!("KAAL HTTP server stopped: {error}"));
                }
            });

            let url: tauri::Url = format!("http://127.0.0.1:{port}/?token={shell_token}")
                .parse()
                .expect("valid loopback url");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("KAAL")
                .inner_size(1440.0, 920.0)
                .min_inner_size(1040.0, 680.0)
                .center()
                .build()?;

            let show = MenuItem::with_id(app, "show", "Show KAAL", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Emergency Stop", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit KAAL", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &stop, &quit])?;
            if let Some(icon) = app.default_window_icon().cloned() {
                TrayIconBuilder::new()
                    .icon(icon)
                    .tooltip("KAAL")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                        "stop" => {
                            emergency_stop_core(app);
                        }
                        "quit" => {
                            shutdown_core(app);
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let tauri::tray::TrayIconEvent::DoubleClick { .. } = event {
                            if let Some(window) = tray.app_handle().get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Keep the agent and scheduler alive in the tray when the user
                // asked for background operation; otherwise close normally.
                if minimize_to_tray(window.app_handle()) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building KAAL")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                shutdown_core(app);
            }
        });
}

/// Immediately cancel active agent runs, stop MCP servers, and close any
/// managed browser process without depending on the webview being open.
fn emergency_stop_core(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        let state = Arc::clone(state.inner());
        let cancelled_runs = state.cancel_all_runs();
        let stopped_mcp = tauri::async_runtime::block_on(async {
            let stopped = state.stop_all_mcp_servers().await;
            state.browser.close().await;
            stopped
        });
        write_startup_log(
            &state.data_dir,
            &format!(
                "Tray Emergency Stop invoked: cancelled_runs={cancelled_runs}, stopped_mcp={stopped_mcp}"
            ),
        );
    }
}

/// Stop the background scheduler, any running MCP child processes, and release
/// the single-instance lockfile before the desktop process terminates.
/// Safe to call more than once (idempotent).
fn shutdown_core(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        let state = Arc::clone(state.inner());
        tauri::async_runtime::block_on(state.shutdown());
    }
    if let Some(lock) = app.try_state::<InstanceLock>() {
        lock.release();
    }
}

/// Reads the persisted preference directly from the managed in-process state
/// instead of parsing the URL token or blocking on loopback HTTP.
fn minimize_to_tray(app: &tauri::AppHandle) -> bool {
    app.try_state::<Arc<AppState>>()
        .map(|state| state.settings.read().minimize_to_tray)
        .unwrap_or(false)
}

/// Display a concise native error dialog on Windows without adding `windows-sys`
/// to `Cargo.toml`. Passes the message through an environment variable to avoid
/// shell-escaping issues.
#[cfg(windows)]
fn show_startup_error(message: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "Add-Type -AssemblyName PresentationFramework; \
        [System.Windows.MessageBox]::Show($env:KAAL_ERR_MSG, 'KAAL Startup Error', 'OK', 'Error') | Out-Null";
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
        .env("KAAL_ERR_MSG", message)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn show_startup_error(message: &str) {
    eprintln!("KAAL startup error: {message}");
}

/// Persist startup diagnostics without opening a console window.
fn write_startup_log(data_dir: &Path, message: &str) {
    let log_dir = data_dir.join("logs");
    if std::fs::create_dir_all(&log_dir).is_err() {
        return;
    }
    let path = log_dir.join("desktop.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{}] {}", chrono::Utc::now().to_rfc3339(), message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("kaal-desktop-{label}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn single_instance_lock_blocks_duplicate_and_releases_on_drop() {
        let dir = temp_dir("single-instance");
        let lock_path = dir.join(LOCK_FILE_NAME);

        let guard = acquire_single_instance_lock(&dir)
            .expect("first lock acquire should succeed")
            .expect("lock should not be held");
        let recorded = std::fs::read_to_string(&lock_path).expect("lockfile should exist");
        assert_eq!(recorded.trim(), std::process::id().to_string());

        let duplicate =
            acquire_single_instance_lock(&dir).expect("second acquire should not error");
        assert!(duplicate.is_none(), "live instance must block duplicate");

        drop(guard);
        assert!(!lock_path.exists(), "drop must remove lockfile");

        let reacquired =
            acquire_single_instance_lock(&dir).expect("reacquire after drop should succeed");
        assert!(reacquired.is_some());
        drop(reacquired);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_instance_lock_reclaims_corrupt_and_stale_lockfiles() {
        let dir = temp_dir("stale-lock");
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let lock_path = dir.join(LOCK_FILE_NAME);

        std::fs::write(&lock_path, "not-a-pid").expect("write corrupt lock");
        let guard = acquire_single_instance_lock(&dir)
            .expect("corrupt lock should be reclaimed")
            .expect("lock should be acquired");
        drop(guard);

        std::fs::write(&lock_path, "99999999\n").expect("write stale pid");
        let guard = acquire_single_instance_lock(&dir)
            .expect("stale lock should be reclaimed")
            .expect("lock should be acquired");
        drop(guard);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_row_matches_exact_pid() {
        let sample = "\"kaal-desktop.exe\",\"4242\",\"Console\",\"1\",\"54,120 K\"\r\n";
        assert!(csv_row_matches_pid(sample, 4242));
        assert!(!csv_row_matches_pid(sample, 424));
        assert!(!csv_row_matches_pid(
            "INFO: No tasks are running which match the specified criteria.",
            4242
        ));
    }
}
