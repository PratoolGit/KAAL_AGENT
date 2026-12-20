//! KAAL desktop shell: starts the Rust application server in-process, opens a
//! native window on it, and owns the tray / single-instance lifecycle.

use std::sync::Arc;

use kaal_api::{AppState, default_data_dir, router_with_dist};
use tauri::{
    Manager, WebviewUrl, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

fn free_port() -> std::io::Result<(std::net::TcpListener, u16)> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    Ok((listener, port))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let token = uuid::Uuid::new_v4().to_string();
    let shell_token = token.clone();

    tauri::Builder::default()
        .setup(move |app| {
            // Resolve assets from the installed Tauri resource directory. Never
            // rely on the process working directory (which differs for shortcuts).
            let web_dist = app
                .path()
                .resolve("web-dist", tauri::path::BaseDirectory::Resource)?;
            if !web_dist.join("index.html").is_file() {
                let message = format!("Packaged KAAL frontend is missing: {}", web_dist.display());
                write_startup_log(&default_data_dir(), &message);
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, message).into());
            }

            // Complete core initialization and bind the loopback listener before
            // showing the window. This prevents WebView from racing the server
            // startup and displaying a dead 127.0.0.1 page.
            let (listener, port) = free_port()?;
            let data_dir = default_data_dir();
            let state = match tauri::async_runtime::block_on(AppState::bootstrap(
                data_dir.clone(),
                token,
            )) {
                Ok(state) => state,
                Err(error) => {
                    let message = format!("KAAL core failed to start: {error}");
                    write_startup_log(&data_dir, &message);
                    return Err(std::io::Error::other(message).into());
                }
            };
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
            let quit = MenuItem::with_id(app, "quit", "Quit KAAL", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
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
                        "quit" => app.exit(0),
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
        .run(tauri::generate_context!())
        .expect("error while running KAAL");
}

/// Reads the persisted preference from the local core. On any failure the
/// window closes normally rather than trapping the user in a hidden process.
fn minimize_to_tray(app: &tauri::AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let Ok(url) = window.url() else { return false };
    let token = url
        .query_pairs()
        .find(|(key, _)| key == "token")
        .map(|(_, value)| value.to_string());
    let Some(token) = token else { return false };
    let settings_url = format!(
        "http://{}:{}/api/settings",
        url.host_str().unwrap_or("127.0.0.1"),
        url.port().unwrap_or(80)
    );
    let Ok(response) = reqwest::blocking::Client::new()
        .get(settings_url)
        .bearer_auth(token)
        .timeout(std::time::Duration::from_millis(600))
        .send()
    else {
        return false;
    };
    let Ok(payload) = response.json::<serde_json::Value>() else {
        return false;
    };
    payload
        .get("settings")
        .and_then(|settings| settings.get("minimizeToTray"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Persist startup diagnostics without opening a console window.
fn write_startup_log(data_dir: &std::path::Path, message: &str) {
    use std::io::Write;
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
