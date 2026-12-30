//! Local semantic waits and multi-monitor DPI coordinate helpers.
//!
//! Polling the UI Automation tree or downsampled luma frames locally avoids
//! burning extra LLM turns while waiting for UI state transitions.

use std::future::Future;
use std::io::Cursor;
use std::time::{Duration, Instant};

use kaal_core::{KaalError, Result};

use crate::compact::{CompactUiNode, compact_tree};
use crate::motion::{LumaFrame, SettleDetector};
use crate::{ComputerBackend, Screenshot};

/// Maximum UIA traversal depth used by local semantic wait helpers.
const WAIT_UIA_DEPTH: u32 = 12;

/// Configuration for local polling waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitConfig {
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for WaitConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(5),
            poll_interval: Duration::from_millis(150),
        }
    }
}

fn timeout_ms(config: WaitConfig) -> u64 {
    config.timeout.as_millis().min(u64::MAX as u128) as u64
}

fn remaining_or_timeout(started: Instant, config: WaitConfig) -> Result<Duration> {
    let elapsed = started.elapsed();
    if elapsed >= config.timeout {
        Err(KaalError::Timeout(timeout_ms(config)))
    } else {
        Ok(config.timeout - elapsed)
    }
}

fn matches_element(node: &CompactUiNode, needle: &str) -> bool {
    node.name.to_lowercase().contains(needle) || node.automation_id.to_lowercase().contains(needle)
}

/// Wait until a UI element whose `name` or `automation_id` contains `query`
/// (case-insensitive) appears in the compacted UIA tree.
pub async fn wait_for_element(
    backend: &dyn ComputerBackend,
    handle: Option<u64>,
    query: &str,
    config: WaitConfig,
) -> Result<CompactUiNode> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err(KaalError::InvalidInput(
            "wait_for_element query is empty".into(),
        ));
    }

    let started = Instant::now();
    loop {
        let tree = backend.uia_snapshot(handle, WAIT_UIA_DEPTH).await?;
        if let Some(node) = compact_tree(&tree)
            .into_iter()
            .find(|node| matches_element(node, &needle))
        {
            return Ok(node);
        }
        let remaining = remaining_or_timeout(started, config)?;
        tokio::time::sleep(config.poll_interval.min(remaining)).await;
    }
}

/// Wait until a UI element whose `name` contains `phrase` (case-insensitive)
/// appears in the compacted UIA tree.
pub async fn wait_for_text(
    backend: &dyn ComputerBackend,
    handle: Option<u64>,
    phrase: &str,
    config: WaitConfig,
) -> Result<CompactUiNode> {
    let needle = phrase.trim().to_lowercase();
    if needle.is_empty() {
        return Err(KaalError::InvalidInput(
            "wait_for_text phrase is empty".into(),
        ));
    }

    let started = Instant::now();
    loop {
        let tree = backend.uia_snapshot(handle, WAIT_UIA_DEPTH).await?;
        if let Some(node) = compact_tree(&tree)
            .into_iter()
            .find(|node| node.name.to_lowercase().contains(&needle))
        {
            return Ok(node);
        }
        let remaining = remaining_or_timeout(started, config)?;
        tokio::time::sleep(config.poll_interval.min(remaining)).await;
    }
}

/// Wait until no UI element matching `query` (case-insensitive substring match
/// on `name` or `automation_id`) remains in the compacted UIA tree.
pub async fn wait_for_gone(
    backend: &dyn ComputerBackend,
    handle: Option<u64>,
    query: &str,
    config: WaitConfig,
) -> Result<()> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err(KaalError::InvalidInput(
            "wait_for_gone query is empty".into(),
        ));
    }

    let started = Instant::now();
    loop {
        let tree = backend.uia_snapshot(handle, WAIT_UIA_DEPTH).await?;
        let still_present = compact_tree(&tree)
            .iter()
            .any(|node| matches_element(node, &needle));
        if !still_present {
            return Ok(());
        }
        let remaining = remaining_or_timeout(started, config)?;
        tokio::time::sleep(config.poll_interval.min(remaining)).await;
    }
}

/// Wait until consecutive frames produced by `capture` stay within `threshold`
/// for `required_quiet_frames` transitions, returning the final frame delta.
pub async fn wait_until_settled_with<F, Fut>(
    mut capture: F,
    threshold: f32,
    required_quiet_frames: u32,
    config: WaitConfig,
) -> Result<f32>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<LumaFrame>>,
{
    let mut detector = SettleDetector::new(threshold, required_quiet_frames);
    let started = Instant::now();
    loop {
        let frame = capture().await?;
        let (delta, settled) = detector.observe(&frame);
        if settled {
            return Ok(delta);
        }
        let remaining = remaining_or_timeout(started, config)?;
        tokio::time::sleep(config.poll_interval.min(remaining)).await;
    }
}

/// Wait until consecutive screenshots from `backend` settle visually, decoding
/// each PNG screenshot into a downsampled [`LumaFrame`].
pub async fn wait_until_settled(
    backend: &dyn ComputerBackend,
    threshold: f32,
    required_quiet_frames: u32,
    config: WaitConfig,
) -> Result<f32> {
    wait_until_settled_with(
        || async {
            let shot = backend.screenshot().await?;
            decode_screenshot_luma(&shot)
        },
        threshold,
        required_quiet_frames,
        config,
    )
    .await
}

fn decode_screenshot_luma(shot: &Screenshot) -> Result<LumaFrame> {
    let bytes = shot.png_bytes()?;
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| KaalError::Internal(format!("failed to decode screenshot PNG: {e}")))?;
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| KaalError::Internal("screenshot PNG output buffer size overflow".into()))?;
    let mut buf = vec![0; buffer_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| KaalError::Internal(format!("failed to read screenshot PNG frame: {e}")))?;
    let data = &buf[..info.buffer_size()];
    let width = info.width as usize;
    let height = info.height as usize;

    match info.color_type {
        png::ColorType::Rgba => LumaFrame::from_rgba(data, width, height),
        png::ColorType::Rgb => LumaFrame::from_rgb(data, width, height),
        png::ColorType::Grayscale => LumaFrame::from_gray(data, width, height),
        png::ColorType::GrayscaleAlpha => {
            let gray: Vec<u8> = data.chunks_exact(2).map(|px| px[0]).collect();
            LumaFrame::from_gray(&gray, width, height)
        }
        png::ColorType::Indexed => Err(KaalError::Internal(
            "unexpected indexed PNG after EXPAND transformation".into(),
        )),
    }
}

/// Physical bounding rectangle and DPI scale factor for a single display.
///
/// `x` and `y` may be negative for monitors positioned left of or above the
/// primary display in the virtual desktop coordinate space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale_factor: f32,
}

impl MonitorRect {
    /// Exclusive right edge (`x + width`) in physical pixels.
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom edge (`y + height`) in physical pixels.
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Returns `true` if the physical point `(x, y)` lies inside this monitor.
    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    fn effective_scale(&self) -> f64 {
        if self.scale_factor.is_finite() && self.scale_factor > 0.0 {
            self.scale_factor as f64
        } else {
            1.0
        }
    }
}

/// Convert monitor-local logical coordinates `(lx, ly)` into virtual-desktop
/// physical pixels using `monitor`'s origin and DPI scale factor.
pub fn logical_to_physical(monitor: &MonitorRect, lx: i32, ly: i32) -> (i32, i32) {
    let scale = monitor.effective_scale();
    let px = monitor.x.saturating_add((lx as f64 * scale).round() as i32);
    let py = monitor.y.saturating_add((ly as f64 * scale).round() as i32);
    (px, py)
}

/// Convert virtual-desktop physical pixels `(px, py)` into monitor-local
/// logical coordinates using `monitor`'s origin and DPI scale factor.
pub fn physical_to_logical(monitor: &MonitorRect, px: i32, py: i32) -> (i32, i32) {
    let scale = monitor.effective_scale();
    let dx = (px as i64 - monitor.x as i64) as f64;
    let dy = (py as i64 - monitor.y as i64) as f64;
    let lx = (dx / scale).round() as i32;
    let ly = (dy / scale).round() as i32;
    (lx, ly)
}

/// Clamp physical coordinates `(x, y)` to the bounding box of all `monitors`,
/// preserving negative virtual-desktop coordinates.
///
/// If `monitors` is empty, `(x, y)` is returned unchanged.
pub fn clamp_to_virtual_desktop(monitors: &[MonitorRect], x: i32, y: i32) -> (i32, i32) {
    let Some(first) = monitors.first() else {
        return (x, y);
    };
    let mut min_x = first.x;
    let mut min_y = first.y;
    let mut max_x = first.right().saturating_sub(1).max(first.x);
    let mut max_y = first.bottom().saturating_sub(1).max(first.y);

    for m in &monitors[1..] {
        min_x = min_x.min(m.x);
        min_y = min_y.min(m.y);
        max_x = max_x.max(m.right().saturating_sub(1).max(m.x));
        max_y = max_y.max(m.bottom().saturating_sub(1).max(m.y));
    }

    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MouseButton, UiBounds, UiNode, WindowInfo};
    use async_trait::async_trait;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct SequenceBackend {
        snapshots: Mutex<VecDeque<UiNode>>,
        calls: AtomicUsize,
    }

    impl SequenceBackend {
        fn new(snapshots: Vec<UiNode>) -> Self {
            Self {
                snapshots: Mutex::new(VecDeque::from(snapshots)),
                calls: AtomicUsize::new(0),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ComputerBackend for SequenceBackend {
        fn platform(&self) -> &'static str {
            "sequence-mock"
        }
        fn available(&self) -> bool {
            true
        }
        async fn screenshot(&self) -> Result<Screenshot> {
            Err(KaalError::Unsupported("not used".into()))
        }
        async fn list_windows(&self) -> Result<Vec<WindowInfo>> {
            Ok(Vec::new())
        }
        async fn focus_window(&self, _handle: u64) -> Result<()> {
            Ok(())
        }
        async fn launch(&self, _target: &str, _args: &[String]) -> Result<u32> {
            Ok(0)
        }
        async fn send_keys(&self, _keys: &str) -> Result<()> {
            Ok(())
        }
        async fn type_text(&self, _text: &str) -> Result<()> {
            Ok(())
        }
        async fn mouse_move(&self, _x: i32, _y: i32) -> Result<()> {
            Ok(())
        }
        async fn mouse_click(&self, _x: i32, _y: i32, _button: MouseButton) -> Result<()> {
            Ok(())
        }
        async fn clipboard_read(&self) -> Result<String> {
            Ok(String::new())
        }
        async fn clipboard_write(&self, _text: &str) -> Result<()> {
            Ok(())
        }
        async fn uia_snapshot(&self, _handle: Option<u64>, _depth: u32) -> Result<UiNode> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let mut q = self.snapshots.lock().unwrap();
            if q.len() > 1 {
                Ok(q.pop_front().unwrap())
            } else {
                Ok(q.front().cloned().unwrap_or_else(|| UiNode {
                    name: String::new(),
                    control_type: "Window".into(),
                    automation_id: String::new(),
                    bounds: None,
                    children: Vec::new(),
                }))
            }
        }
        async fn uia_invoke(&self, _handle: Option<u64>, _name: &str) -> Result<()> {
            Ok(())
        }
    }

    fn window_with(children: Vec<UiNode>) -> UiNode {
        UiNode {
            name: "Main".into(),
            control_type: "Window".into(),
            automation_id: "mainWin".into(),
            bounds: Some(UiBounds {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            }),
            children,
        }
    }

    fn btn(name: &str, id: &str) -> UiNode {
        UiNode {
            name: name.into(),
            control_type: "Button".into(),
            automation_id: id.into(),
            bounds: None,
            children: Vec::new(),
        }
    }

    fn fast_config() -> WaitConfig {
        WaitConfig {
            timeout: Duration::from_millis(80),
            poll_interval: Duration::from_millis(10),
        }
    }

    fn solid_gray(value: u8) -> LumaFrame {
        LumaFrame::from_gray(&vec![value; 96 * 54], 96, 54).unwrap()
    }

    #[tokio::test]
    async fn wait_for_element_immediate() {
        let backend = SequenceBackend::new(vec![window_with(vec![btn("Save Changes", "btnSave")])]);
        let found = wait_for_element(&backend, None, "btnsave", fast_config())
            .await
            .unwrap();
        assert_eq!(found.automation_id, "btnSave");
        assert_eq!(backend.call_count(), 1);
    }

    #[tokio::test]
    async fn wait_for_element_appears_on_poll_two() {
        let backend = SequenceBackend::new(vec![
            window_with(vec![btn("Loading", "spinner")]),
            window_with(vec![btn("Save Changes", "btnSave")]),
        ]);
        let found = wait_for_element(&backend, None, "save changes", fast_config())
            .await
            .unwrap();
        assert_eq!(found.name, "Save Changes");
        assert_eq!(backend.call_count(), 2);
    }

    #[tokio::test]
    async fn wait_for_element_times_out() {
        let backend = SequenceBackend::new(vec![window_with(vec![btn("Cancel", "btnCancel")])]);
        let err = wait_for_element(&backend, None, "btnMissing", fast_config())
            .await
            .unwrap_err();
        assert!(matches!(err, KaalError::Timeout(80)));
    }

    #[tokio::test]
    async fn wait_for_text_matches_name_case_insensitively() {
        let backend = SequenceBackend::new(vec![
            window_with(vec![btn("Working", "status")]),
            window_with(vec![btn("Export Complete", "status")]),
        ]);
        let found = wait_for_text(&backend, None, "export complete", fast_config())
            .await
            .unwrap();
        assert_eq!(found.name, "Export Complete");
        assert_eq!(backend.call_count(), 2);

        // automation_id alone must not satisfy wait_for_text.
        let err = wait_for_text(&backend, None, "status", fast_config())
            .await
            .unwrap_err();
        assert!(matches!(err, KaalError::Timeout(_)));
    }

    #[tokio::test]
    async fn wait_for_gone_disappears_on_poll_two_and_times_out() {
        let backend = SequenceBackend::new(vec![
            window_with(vec![btn("Please Wait", "loading")]),
            window_with(vec![btn("Done", "done")]),
        ]);
        wait_for_gone(&backend, None, "loading", fast_config())
            .await
            .unwrap();
        assert_eq!(backend.call_count(), 2);

        let stuck = SequenceBackend::new(vec![window_with(vec![btn("Please Wait", "loading")])]);
        let err = wait_for_gone(&stuck, None, "please wait", fast_config())
            .await
            .unwrap_err();
        assert!(matches!(err, KaalError::Timeout(80)));
    }

    #[tokio::test]
    async fn wait_until_settled_with_settles_after_quiet_frames() {
        let frames = Mutex::new(VecDeque::from(vec![
            solid_gray(10),
            solid_gray(200),
            solid_gray(200),
            solid_gray(200),
        ]));
        let delta = wait_until_settled_with(
            || async {
                let mut q = frames.lock().unwrap();
                Ok(q.pop_front().unwrap_or_else(|| solid_gray(200)))
            },
            0.01,
            2,
            fast_config(),
        )
        .await
        .unwrap();
        assert_eq!(delta, 0.0);
    }

    #[tokio::test]
    async fn wait_until_settled_with_times_out_during_motion() {
        let step = AtomicUsize::new(0);
        let err = wait_until_settled_with(
            || async {
                let n = step.fetch_add(1, Ordering::SeqCst);
                let val = if n % 2 == 0 { 0 } else { 255 };
                Ok(solid_gray(val))
            },
            0.02,
            2,
            fast_config(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, KaalError::Timeout(80)));
    }

    #[test]
    fn multi_monitor_negative_coordinates_and_dpi_scaling() {
        let left = MonitorRect {
            x: -1920,
            y: -1080,
            width: 1920,
            height: 1080,
            scale_factor: 1.5,
        };
        let primary = MonitorRect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            scale_factor: 2.0,
        };

        assert_eq!(logical_to_physical(&left, 0, 0), (-1920, -1080));
        assert_eq!(logical_to_physical(&left, 200, 100), (-1620, -930));
        assert_eq!(physical_to_logical(&left, -1620, -930), (200, 100));

        assert_eq!(logical_to_physical(&primary, 100, 50), (200, 100));
        assert_eq!(physical_to_logical(&primary, 200, 100), (100, 50));

        assert!(left.contains_point(-1920, -1080));
        assert!(left.contains_point(-1, -1));
        assert!(!left.contains_point(0, 0));

        let desktop = [left, primary];
        assert_eq!(
            clamp_to_virtual_desktop(&desktop, -5000, -2000),
            (-1920, -1080)
        );
        assert_eq!(clamp_to_virtual_desktop(&desktop, 9999, 9999), (2559, 1439));
        assert_eq!(clamp_to_virtual_desktop(&desktop, -500, 200), (-500, 200));
        assert_eq!(clamp_to_virtual_desktop(&[], -42, 7), (-42, 7));
    }
}
