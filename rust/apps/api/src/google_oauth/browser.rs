//! Opens the user's default browser for an external sign-in.
//!
//! Google refuses to authorise embedded webviews, so KAAL never renders the
//! consent page itself: it hands the authorization URL to the operating system
//! and receives the result on a loopback port.

use std::sync::Arc;

use kaal_core::{KaalError, Result};
use parking_lot::Mutex;

/// Abstraction so tests never launch a real browser.
pub trait BrowserOpener: Send + Sync {
    fn open(&self, url: &str) -> Result<()>;
}

/// The operating system's default handler.
#[derive(Debug, Default)]
pub struct SystemBrowser;

impl BrowserOpener for SystemBrowser {
    fn open(&self, url: &str) -> Result<()> {
        open_external(url)
    }
}

/// An opener that only records the URLs it was asked to open.
#[derive(Debug, Default)]
pub struct RecordingBrowser {
    opened: Mutex<Vec<String>>,
    fail: Mutex<Option<String>>,
}

impl RecordingBrowser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Make the next `open` calls fail with `reason`.
    pub fn fail_with(&self, reason: impl Into<String>) {
        *self.fail.lock() = Some(reason.into());
    }

    pub fn opened(&self) -> Vec<String> {
        self.opened.lock().clone()
    }
}

impl BrowserOpener for RecordingBrowser {
    fn open(&self, url: &str) -> Result<()> {
        if let Some(reason) = self.fail.lock().clone() {
            return Err(KaalError::Unsupported(reason));
        }
        validate_sign_in_url(url)?;
        self.opened.lock().push(url.to_string());
        Ok(())
    }
}

/// Refuse to hand anything but an HTTPS authorization URL to the OS.
pub fn validate_sign_in_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(KaalError::InvalidInput("the sign-in URL is empty".into()));
    }
    if !trimmed.starts_with("https://") {
        return Err(KaalError::InvalidInput(
            "refusing to open a sign-in URL that is not HTTPS".into(),
        ));
    }
    if trimmed.contains(char::is_whitespace) {
        return Err(KaalError::InvalidInput(
            "the sign-in URL contains whitespace".into(),
        ));
    }
    Ok(())
}

/// The program and arguments used for each platform family.
pub fn opener_command(url: &str) -> (String, Vec<String>) {
    if let Ok(program) = std::env::var("KAAL_BROWSER_OPENER") {
        let program = program.trim();
        if !program.is_empty() {
            return (program.to_string(), vec![url.to_string()]);
        }
    }
    #[cfg(windows)]
    {
        (
            "cmd".into(),
            vec!["/C".into(), "start".into(), "".into(), url.to_string()],
        )
    }
    #[cfg(target_os = "macos")]
    {
        ("open".into(), vec![url.to_string()])
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        ("xdg-open".into(), vec![url.to_string()])
    }
}

/// Hand an HTTPS URL to the default browser.
pub fn open_external(url: &str) -> Result<()> {
    validate_sign_in_url(url)?;
    let (program, args) = opener_command(url);
    let mut command = std::process::Command::new(&program);
    command.args(args);
    #[cfg(windows)]
    {
        // The desktop app is a GUI process; never flash a console window.
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command.spawn().map(|_| ()).map_err(|error| {
        KaalError::Unsupported(format!(
            "KAAL could not open your default browser ({error}). Open the sign-in link manually."
        ))
    })
}

/// The opener the application uses.
pub fn default_opener() -> Arc<dyn BrowserOpener> {
    Arc::new(SystemBrowser)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_urls_are_handed_to_the_operating_system() {
        assert!(validate_sign_in_url("https://accounts.google.com/o/oauth2/v2/auth?x=1").is_ok());
        assert!(validate_sign_in_url("http://accounts.google.com").is_err());
        assert!(validate_sign_in_url("file:///etc/passwd").is_err());
        assert!(validate_sign_in_url("javascript:alert(1)").is_err());
        assert!(validate_sign_in_url("").is_err());
        assert!(validate_sign_in_url("https://accounts.google.com/a b").is_err());
    }

    #[test]
    fn the_recording_opener_never_launches_anything() {
        let opener = RecordingBrowser::new();
        opener
            .open("https://accounts.google.com/o/oauth2/v2/auth?state=1")
            .unwrap();
        assert_eq!(opener.opened().len(), 1);
        assert!(opener.open("http://127.0.0.1:1/cb").is_err());
        assert_eq!(opener.opened().len(), 1);
    }

    #[test]
    fn a_failing_opener_reports_why() {
        let opener = RecordingBrowser::new();
        opener.fail_with("no desktop session");
        let error = opener
            .open("https://accounts.google.com/x")
            .expect_err("must fail");
        assert!(error.to_string().contains("no desktop session"));
    }

    #[test]
    fn the_platform_command_keeps_the_url_as_one_argument() {
        let (program, args) = opener_command("https://example.com/?a=1&b=2");
        assert!(!program.is_empty());
        assert_eq!(args.last().unwrap(), "https://example.com/?a=1&b=2");
    }
}
