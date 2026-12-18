#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::RngCore;
use serde::Serialize;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, RunEvent, State};

struct RuntimeState {
    api_token: String,
    data_dir: PathBuf,
    child: Mutex<Option<Child>>,
}

fn generate_secrets() -> (String, String) {
    let mut token = [0u8; 48];
    let mut encryption_key = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut token);
    rand::rngs::OsRng.fill_bytes(&mut encryption_key);
    (URL_SAFE_NO_PAD.encode(token), STANDARD.encode(encryption_key))
}

fn read_env_value(contents: &str, key: &str) -> Option<String> {
    contents.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name.trim() != key { return None; }
        let value = value.trim();
        Some(value.trim_matches('"').trim_matches('\'').to_string())
    })
}

fn upsert_env_value(contents: &str, key: &str, value: &str) -> String {
    let mut output = String::new();
    let mut replaced = false;
    for line in contents.lines() {
        let matches = line.split_once('=').map(|(name, _)| name.trim() == key).unwrap_or(false);
        if matches {
            if !replaced {
                output.push_str(&format!("{key}={value}\n"));
                replaced = true;
            }
        } else {
            output.push_str(line);
            output.push('\n');
        }
    }
    if !replaced {
        output.push_str(&format!("{key}={value}\n"));
    }
    output
}

fn initialise_config(data_dir: &PathBuf) -> Result<String, String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("Cannot create KAAL data directory: {e}"))?;
    let config_file = data_dir.join(".env");
    if config_file.exists() {
        let contents = fs::read_to_string(&config_file).map_err(|e| format!("Cannot read KAAL local configuration: {e}"))?;
        let token = read_env_value(&contents, "KAAL_API_TOKEN").ok_or_else(|| "The local KAAL API token is missing. Repair the app configuration before starting.".to_string())?;
        if token.len() < 32 { return Err("The local KAAL API token is invalid.".to_string()); }
        return Ok(token);
    }

    let (token, key) = generate_secrets();
    let contents = format!(
        "NODE_ENV=production\nKAAL_API_TOKEN={token}\nKAAL_ENCRYPTION_KEY={key}\nKAAL_API_HOST=127.0.0.1\nKAAL_API_PORT=3001\nKAAL_DATABASE_POOL_MAX=1\nKAAL_ROUTING_MODE=auto\nKAAL_PROVIDERS_JSON=[]\nKAAL_WEB_APP_URL=http://localhost:5173\nKAAL_ALLOWED_ORIGINS=tauri://localhost,http://tauri.localhost,https://tauri.localhost,http://localhost:5173,http://127.0.0.1:5173\n"
    );
    let mut file = OpenOptions::new().write(true).create_new(true).open(&config_file)
        .map_err(|e| format!("Cannot create KAAL local configuration: {e}"))?;
    file.write_all(contents.as_bytes()).map_err(|e| format!("Cannot write KAAL local configuration: {e}"))?;
    file.sync_all().map_err(|e| format!("Cannot persist KAAL local configuration: {e}"))?;
    Ok(token)
}

fn start_runtime(app: &AppHandle, data_dir: &PathBuf) -> Result<Child, String> {
    let resources = app.path().resource_dir().map_err(|e| format!("Cannot locate KAAL packaged resources: {e}"))?;
    let runtime_dir = resources.join("resources").join("runtime");
    let node = runtime_dir.join("node.exe");
    let script = runtime_dir.join("scripts").join("desktop-runtime.mjs");
    if !node.exists() || !script.exists() {
        return Err("The KAAL desktop runtime is missing from the installer. Reinstall the application.".to_string());
    }

    let logs = data_dir.join("logs");
    fs::create_dir_all(&logs).map_err(|e| format!("Cannot create KAAL log folder: {e}"))?;
    let log_file = OpenOptions::new().create(true).append(true).open(logs.join("desktop-runtime.log"))
        .map_err(|e| format!("Cannot open KAAL runtime log: {e}"))?;
    let stderr = log_file.try_clone().map_err(|e| format!("Cannot open KAAL runtime log: {e}"))?;
    let mut command = Command::new(node);
    command
        .arg(script)
        .current_dir(&runtime_dir)
        .env("KAAL_RUNTIME_DIR", &runtime_dir)
        .env("KAAL_DATA_DIR", data_dir)
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(stderr));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }

    command.spawn().map_err(|e| format!("Could not start KAAL's local runtime: {e}"))
}

fn stop_process_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("taskkill");
        command.args(["/PID", &child.id().to_string(), "/T", "/F"]);
        command.creation_flags(0x08000000);
        let _ = command.status();
    }
    #[cfg(not(windows))]
    {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn restart_runtime(app: &AppHandle, state: &RuntimeState) -> Result<(), String> {
    let mut child = state.child.lock().map_err(|_| "KAAL runtime process lock is unavailable.".to_string())?;
    if let Some(current) = child.as_mut() {
        stop_process_tree(current);
    }
    *child = Some(start_runtime(app, &state.data_dir)?);
    Ok(())
}

#[tauri::command]
fn get_bootstrap_token(state: State<'_, RuntimeState>) -> String {
    state.api_token.clone()
}

#[tauri::command(rename_all = "camelCase")]
fn configure_ai_provider(
    app: AppHandle,
    state: State<'_, RuntimeState>,
    provider_id: String,
    api_key: String,
    model: String,
    base_url: Option<String>,
) -> Result<String, String> {
    let api_key = api_key.trim();
    let model = model.trim();
    if api_key.len() < 8 || api_key.len() > 2048 || api_key.contains('\n') || api_key.contains('\r') {
        return Err("Enter a valid provider API key.".to_string());
    }
    if model.is_empty() || model.len() > 200 || model.contains('\n') || model.contains('\r') {
        return Err("Enter a valid model identifier.".to_string());
    }

    let (name, endpoint, env_key, selected_model) = match provider_id.as_str() {
        "groq" => ("Groq", "https://api.groq.com/openai/v1".to_string(), "KAAL_GROQ_API_KEY", model.to_string()),
        "gemini" => ("Google Gemini", "https://generativelanguage.googleapis.com/v1beta/openai".to_string(), "KAAL_GEMINI_API_KEY", model.to_string()),
        "nvidia" => ("NVIDIA NIM", "https://integrate.api.nvidia.com/v1".to_string(), "KAAL_NVIDIA_API_KEY", model.to_string()),
        "custom" => {
            let endpoint = base_url.unwrap_or_default().trim().trim_end_matches('/').to_string();
            if !endpoint.starts_with("https://") || endpoint.contains('\n') || endpoint.contains('\r') {
                return Err("Custom model endpoints must use HTTPS.".to_string());
            }
            ("Custom OpenAI-compatible", endpoint, "KAAL_CUSTOM_API_KEY", model.to_string())
        },
        _ => return Err("Choose Groq, Google Gemini, NVIDIA NIM, or a custom OpenAI-compatible provider.".to_string())
    };

    let descriptor = json!({
        "id": provider_id.clone(),
        "name": name,
        "baseUrl": endpoint,
        "apiKeyEnv": env_key,
        "model": selected_model,
        "priority": 10,
        "capabilities": ["text", "json"],
        "enabled": true
    });
    let config_file = state.data_dir.join(".env");
    let current = fs::read_to_string(&config_file).map_err(|e| format!("Cannot read KAAL local configuration: {e}"))?;
    let existing_json = read_env_value(&current, "KAAL_PROVIDERS_JSON").unwrap_or_else(|| "[]".to_string());
    let mut descriptors: Vec<serde_json::Value> = serde_json::from_str(&existing_json)
        .map_err(|_| "The saved model provider list is invalid. Repair the local configuration before adding a provider.".to_string())?;
    descriptors.retain(|item| item.get("id").and_then(|value| value.as_str()) != Some(provider_id.as_str()));
    descriptors.push(descriptor);
    let providers_json = serde_json::to_string(&descriptors).map_err(|e| format!("Cannot encode provider settings: {e}"))?;
    let encoded_api_key = serde_json::to_string(api_key).map_err(|e| format!("Cannot encode provider API key: {e}"))?;
    let updated = upsert_env_value(&current, env_key, &encoded_api_key);
    let updated = upsert_env_value(&updated, "KAAL_PROVIDERS_JSON", &providers_json);
    fs::write(&config_file, updated).map_err(|e| format!("Cannot save provider settings: {e}"))?;
    restart_runtime(&app, &state)?;
    Ok(format!("{name} configured. KAAL is restarting its local services."))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioDeviceInfo {
    device_id: String,
    label: String,
    kind: String,
    is_default: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioDeviceList {
    inputs: Vec<AudioDeviceInfo>,
    outputs: Vec<AudioDeviceInfo>,
    host: String,
    native: bool,
}

#[cfg(windows)]
fn collect_audio_devices<I>(devices: I, kind: &str, default_id: Option<&cpal::DeviceId>) -> Vec<AudioDeviceInfo>
where
    I: Iterator<Item = cpal::Device>,
{
    use cpal::traits::DeviceTrait;

    let mut seen = std::collections::HashSet::new();
    let mut collected = Vec::new();
    for device in devices {
        let Ok(id) = device.id() else { continue };
        let device_id = id.to_string();
        if device_id.is_empty() || !seen.insert(device_id.clone()) {
            continue;
        }
        let Ok(description) = device.description() else { continue };
        let label = description.name().trim().to_string();
        if label.is_empty() {
            continue;
        }
        collected.push(AudioDeviceInfo {
            is_default: default_id.map(|value| value == &id).unwrap_or(false),
            device_id,
            label,
            kind: kind.to_string(),
        });
    }
    collected
}

#[cfg(windows)]
fn audio_device_snapshot() -> AudioDeviceList {
    use cpal::traits::{DeviceTrait, HostTrait};

    let host = cpal::default_host();
    let default_input = host.default_input_device().and_then(|device| device.id().ok());
    let default_output = host.default_output_device().and_then(|device| device.id().ok());
    let inputs = host
        .input_devices()
        .map(|devices| collect_audio_devices(devices, "audioinput", default_input.as_ref()))
        .unwrap_or_default();
    let outputs = host
        .output_devices()
        .map(|devices| collect_audio_devices(devices, "audiooutput", default_output.as_ref()))
        .unwrap_or_default();

    AudioDeviceList {
        inputs,
        outputs,
        host: format!("{:?}", host.id()),
        native: true,
    }
}

#[cfg(not(windows))]
fn audio_device_snapshot() -> AudioDeviceList {
    AudioDeviceList {
        inputs: Vec::new(),
        outputs: Vec::new(),
        host: "unsupported".to_string(),
        native: false,
    }
}

/// Read-only device inventory. Enumeration failures return an empty list so a
/// machine without audio hardware can still open the voice settings.
#[tauri::command]
fn list_audio_devices() -> AudioDeviceList {
    audio_device_snapshot()
}

fn main() {
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_token,
            configure_ai_provider,
            list_audio_devices
        ])
        .setup(|app| {
            let data_dir = app.path().app_data_dir().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("Cannot locate KAAL app data: {e}"))
            })?;
            let token = initialise_config(&data_dir).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let child = start_runtime(&app.handle(), &data_dir).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(RuntimeState { api_token: token, data_dir, child: Mutex::new(Some(child)) });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build KAAL desktop shell");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = handle.try_state::<RuntimeState>() {
                if let Ok(mut child) = state.child.lock() {
                    if let Some(process) = child.as_mut() {
                        stop_process_tree(process);
                    }
                    *child = None;
                }
            }
        }
    });
}
