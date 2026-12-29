//! Windows backend: GDI screen capture, SendInput keyboard/mouse, clipboard,
//! window enumeration and UI Automation.
//!
//! All `unsafe` Win32 code lives in this module so the rest of the app stays
//! safe. UI Automation objects are created inside blocking tasks because COM
//! wrappers are not `Send`.

use async_trait::async_trait;
use base64::Engine;
use chrono::Utc;
use kaal_core::{KaalError, Result};
use uiautomation::UIAutomation;
use uiautomation::patterns::UIInvokePattern;
use uiautomation::types::Handle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetDeviceCaps, HORZRES, ReleaseDC,
    SRCCOPY, SelectObject, VERTRES,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, SW_RESTORE, SetCursorPos, SetForegroundWindow, ShowWindow,
};

use std::os::windows::process::CommandExt;

use crate::{ComputerBackend, MouseButton, Screenshot, UiBounds, UiNode, WindowInfo};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WindowsBackend;

impl Default for WindowsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsBackend {
    pub fn new() -> Self {
        // Per-monitor DPI awareness keeps screenshot pixels aligned with input
        // coordinates on scaled displays. Failure is harmless.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Self
    }
}

#[async_trait]
impl ComputerBackend for WindowsBackend {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn available(&self) -> bool {
        true
    }

    async fn screenshot(&self) -> Result<Screenshot> {
        tokio::task::spawn_blocking(capture_screen)
            .await
            .map_err(|e| KaalError::Internal(format!("capture task failed: {e}")))?
    }

    async fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        let mut windows: Vec<WindowInfo> = Vec::new();
        unsafe {
            EnumWindows(
                Some(enum_window),
                &mut windows as *mut Vec<WindowInfo> as LPARAM,
            );
        }
        Ok(windows)
    }

    async fn focus_window(&self, handle: u64) -> Result<()> {
        unsafe {
            let hwnd = handle as HWND;
            ShowWindow(hwnd, SW_RESTORE);
            if SetForegroundWindow(hwnd) == 0 {
                return Err(KaalError::Tool(
                    "Windows refused to focus that window (it may be elevated)".into(),
                ));
            }
        }
        Ok(())
    }

    async fn launch(&self, target: &str, args: &[String]) -> Result<u32> {
        let target = target.to_string();
        let args = args.to_vec();
        tokio::task::spawn_blocking(move || {
            if target.starts_with("http://") || target.starts_with("https://") {
                unsafe {
                    windows_sys::Win32::UI::Shell::ShellExecuteW(
                        std::ptr::null_mut(),
                        wide("open").as_ptr(),
                        wide(&target).as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        1,
                    );
                }
                return Ok(0);
            }
            let child = std::process::Command::new(&target)
                .args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| KaalError::Tool(format!("cannot launch {target}: {e}")))?;
            Ok(child.id())
        })
        .await
        .map_err(|e| KaalError::Internal(format!("launch task failed: {e}")))?
    }

    async fn send_keys(&self, keys: &str) -> Result<()> {
        let virtual_keys = parse_key_combo(keys)?;
        let mut inputs: Vec<INPUT> = Vec::new();
        for vk in &virtual_keys {
            inputs.push(key_input(*vk, false));
        }
        for vk in virtual_keys.iter().rev() {
            inputs.push(key_input(*vk, true));
        }
        send_inputs(&inputs)
    }

    async fn type_text(&self, text: &str) -> Result<()> {
        let mut inputs: Vec<INPUT> = Vec::new();
        for unit in text.encode_utf16() {
            inputs.push(unicode_input(unit, false));
            inputs.push(unicode_input(unit, true));
        }
        send_inputs(&inputs)
    }

    async fn mouse_move(&self, x: i32, y: i32) -> Result<()> {
        unsafe {
            if SetCursorPos(x, y) == 0 {
                return Err(KaalError::Tool("SetCursorPos failed".into()));
            }
        }
        Ok(())
    }

    async fn mouse_click(&self, x: i32, y: i32, button: MouseButton) -> Result<()> {
        self.mouse_move(x, y).await?;
        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        send_inputs(&[mouse_input(down), mouse_input(up)])
    }

    async fn clipboard_read(&self) -> Result<String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err(KaalError::Tool("cannot open clipboard".into()));
            }
            let handle = GetClipboardData(CF_UNICODETEXT as u32);
            if handle.is_null() {
                CloseClipboard();
                return Ok(String::new());
            }
            let pointer = GlobalLock(handle) as *const u16;
            let mut text = String::new();
            if !pointer.is_null() {
                let mut length = 0usize;
                while *pointer.add(length) != 0 && length < 1_000_000 {
                    length += 1;
                }
                text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
                GlobalUnlock(handle);
            }
            CloseClipboard();
            Ok(text)
        }
    }

    async fn clipboard_write(&self, text: &str) -> Result<()> {
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err(KaalError::Tool("cannot open clipboard".into()));
            }
            EmptyClipboard();
            let bytes = utf16.len() * 2;
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if handle.is_null() {
                CloseClipboard();
                return Err(KaalError::Tool("clipboard allocation failed".into()));
            }
            let pointer = GlobalLock(handle) as *mut u16;
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), pointer, utf16.len());
            GlobalUnlock(handle);
            if SetClipboardData(CF_UNICODETEXT as u32, handle).is_null() {
                CloseClipboard();
                return Err(KaalError::Tool("SetClipboardData failed".into()));
            }
            CloseClipboard();
        }
        Ok(())
    }

    async fn uia_snapshot(&self, handle: Option<u64>, depth: u32) -> Result<UiNode> {
        tokio::task::spawn_blocking(move || {
            let automation = UIAutomation::new()
                .map_err(|e| KaalError::Unsupported(format!("UI Automation unavailable: {e}")))?;
            let element = match handle {
                Some(raw) => automation
                    .element_from_handle(Handle::from(raw as isize))
                    .map_err(|e| KaalError::Tool(format!("window {raw} is not accessible: {e}")))?,
                None => automation
                    .get_root_element()
                    .map_err(|e| KaalError::Tool(format!("desktop root unavailable: {e}")))?,
            };
            let walker = automation
                .get_control_view_walker()
                .map_err(|e| KaalError::Tool(format!("UIA walker unavailable: {e}")))?;
            Ok(walk(&walker, &element, depth))
        })
        .await
        .map_err(|e| KaalError::Internal(format!("UIA task failed: {e}")))?
    }

    async fn uia_invoke(&self, handle: Option<u64>, name: &str) -> Result<()> {
        let name = name.to_string();
        tokio::task::spawn_blocking(move || {
            let automation = UIAutomation::new()
                .map_err(|e| KaalError::Unsupported(format!("UI Automation unavailable: {e}")))?;
            let root = match handle {
                Some(raw) => automation
                    .element_from_handle(Handle::from(raw as isize))
                    .map_err(|e| KaalError::Tool(format!("window {raw} is not accessible: {e}")))?,
                None => automation
                    .get_root_element()
                    .map_err(|e| KaalError::Tool(format!("desktop root unavailable: {e}")))?,
            };
            let found = automation
                .create_matcher()
                .from(root)
                .name(name.clone())
                .depth(10)
                .timeout(3_000)
                .find_first()
                .map_err(|e| KaalError::NotFound(format!("no control named \"{name}\": {e}")))?;
            let pattern = found.get_pattern::<UIInvokePattern>().map_err(|e| {
                KaalError::Tool(format!("control \"{name}\" cannot be invoked: {e}"))
            })?;
            pattern
                .invoke()
                .map_err(|e| KaalError::Tool(format!("invoke failed: {e}")))
        })
        .await
        .map_err(|e| KaalError::Internal(format!("UIA task failed: {e}")))?
    }
}

fn walk(
    walker: &uiautomation::UITreeWalker,
    element: &uiautomation::UIElement,
    depth: u32,
) -> UiNode {
    let name = element.get_name().unwrap_or_default();
    let control_type = element
        .get_control_type()
        .map(|t| format!("{t:?}"))
        .unwrap_or_default();
    let automation_id = element.get_automation_id().unwrap_or_default();
    let bounds = element.get_bounding_rectangle().ok().map(|rect| UiBounds {
        x: rect.get_left(),
        y: rect.get_top(),
        width: rect.get_width(),
        height: rect.get_height(),
    });
    let mut children = Vec::new();
    if depth > 0 {
        if let Some(kids) = walker.get_children(element) {
            for child in kids.into_iter().take(80) {
                children.push(walk(walker, &child, depth - 1));
            }
        }
    }
    UiNode {
        name,
        control_type,
        automation_id,
        bounds,
        children,
    }
}

extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    unsafe {
        let windows = &mut *(lparam as *mut Vec<WindowInfo>);
        if IsWindowVisible(hwnd) == 0 {
            return TRUE;
        }
        let length = GetWindowTextLengthW(hwnd);
        if length <= 0 {
            return TRUE;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        if written <= 0 {
            return TRUE;
        }
        let title = String::from_utf16_lossy(&buffer[..written as usize]);
        if title.trim().is_empty() {
            return TRUE;
        }
        let mut class_buffer = vec![0u16; 256];
        let class_length =
            GetClassNameW(hwnd, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
        let class_name = if class_length > 0 {
            String::from_utf16_lossy(&class_buffer[..class_length as usize])
        } else {
            String::new()
        };
        let mut process_id = 0u32;
        GetWindowThreadProcessId(hwnd, &mut process_id);
        windows.push(WindowInfo {
            handle: hwnd as usize as u64,
            title,
            class_name,
            process_id,
            visible: true,
        });
        TRUE
    }
}

fn capture_screen() -> Result<Screenshot> {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err(KaalError::Tool("GetDC failed".into()));
        }
        let width = GetDeviceCaps(screen, HORZRES as i32);
        let height = GetDeviceCaps(screen, VERTRES as i32);
        if width <= 0 || height <= 0 {
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err(KaalError::Tool("screen has no drawable area".into()));
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, width, height, screen, 0, 0, SRCCOPY);

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
        let scanned = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            buffer.as_mut_ptr() as *mut core::ffi::c_void,
            &mut info,
            DIB_RGB_COLORS,
        );

        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);

        if copied == 0 || scanned == 0 {
            return Err(KaalError::Tool("screen capture failed".into()));
        }

        for pixel in buffer.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let mut png_buffer = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_buffer, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| KaalError::Internal(format!("png header: {e}")))?;
            writer
                .write_image_data(&buffer)
                .map_err(|e| KaalError::Internal(format!("png encode: {e}")))?;
        }
        Ok(Screenshot {
            png_base64: base64::engine::general_purpose::STANDARD.encode(&png_buffer),
            width: width as u32,
            height: height as u32,
            captured_at: Utc::now(),
        })
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 } as KEYBD_EVENT_FLAGS,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: (KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 })
                    as KEYBD_EVENT_FLAGS,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent == 0 {
        return Err(KaalError::Tool("SendInput was blocked".into()));
    }
    Ok(())
}

/// Parse `ctrl+shift+s`, `alt+tab`, `enter`, `f5`, `a` into virtual keys.
fn parse_key_combo(keys: &str) -> Result<Vec<VIRTUAL_KEY>> {
    let mut virtual_keys = Vec::new();
    for part in keys.split('+') {
        let name = part.trim().to_ascii_lowercase();
        let vk: VIRTUAL_KEY = match name.as_str() {
            "ctrl" | "control" => 0x11,
            "shift" => 0x10,
            "alt" => 0x12,
            "win" | "meta" => 0x5B,
            "enter" | "return" => 0x0D,
            "esc" | "escape" => 0x1B,
            "tab" => 0x09,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" | "del" => 0x2E,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "up" => 0x26,
            "down" => 0x28,
            "left" => 0x25,
            "right" => 0x27,
            f if f.starts_with('f') && f[1..].parse::<u8>().is_ok() => {
                let number: u8 = f[1..]
                    .parse()
                    .map_err(|_| KaalError::InvalidInput(format!("invalid key `{part}`")))?;
                if !(1..=24).contains(&number) {
                    return Err(KaalError::InvalidInput(format!("invalid key `{part}`")));
                }
                0x70 + number as u16 - 1
            }
            single if single.chars().count() == 1 => {
                let ch = single.chars().next().unwrap().to_ascii_uppercase();
                if ch.is_ascii_alphanumeric() {
                    ch as u16
                } else {
                    return Err(KaalError::InvalidInput(format!("unsupported key `{part}`")));
                }
            }
            _ => return Err(KaalError::InvalidInput(format!("unsupported key `{part}`"))),
        };
        virtual_keys.push(vk);
    }
    if virtual_keys.is_empty() {
        return Err(KaalError::InvalidInput("no keys specified".into()));
    }
    Ok(virtual_keys)
}

/// Whether UI Automation is usable on this machine (used by Settings).
pub fn uia_available() -> bool {
    UIAutomation::new().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_combinations() {
        assert_eq!(parse_key_combo("ctrl+s").unwrap(), vec![0x11, b'S' as u16]);
        assert_eq!(parse_key_combo("alt+tab").unwrap(), vec![0x12, 0x09]);
        assert_eq!(parse_key_combo("f5").unwrap(), vec![0x74]);
        assert_eq!(parse_key_combo("ctrl+shift").unwrap().len(), 2);
        assert!(parse_key_combo("nonsense").is_err());
        assert!(parse_key_combo("").is_err());
    }
}
