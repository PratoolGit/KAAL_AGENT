//! Windows "start with the OS" registration.

use kaal_core::{KaalError, Result};

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "KAAL";

/// Path of the desktop executable. The Tauri shell passes its own path so the
/// registry entry points at the windowed app, not the helper binary.
#[cfg(windows)]
fn app_exe() -> String {
    std::env::var("KAAL_APP_EXE").unwrap_or_else(|_| {
        std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "kaal.exe".to_string())
    })
}

#[cfg(windows)]
pub fn apply(enabled: bool) -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(RUN_KEY)
        .map_err(|e| KaalError::Internal(format!("cannot open startup registry key: {e}")))?;
    if enabled {
        let command = format!("\"{}\"", app_exe());
        key.set_value(VALUE, &command)
            .map_err(|e| KaalError::Internal(format!("cannot register startup entry: {e}")))?;
    } else {
        match key.delete_value(VALUE) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(KaalError::Internal(format!(
                    "cannot remove startup entry: {error}"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn apply(_enabled: bool) -> Result<()> {
    Err(KaalError::Unsupported(
        "launch at startup is only available in the Windows build".into(),
    ))
}

pub fn supported() -> bool {
    cfg!(windows)
}
