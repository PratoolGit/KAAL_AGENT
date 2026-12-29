//! Local 96x54 luma frame motion measurement and UI settle detection.
//!
//! Uses nearest-neighbor downsampling with zero external dependencies so post-
//! action verification stays fast and offline.

use kaal_core::{KaalError, Result};

/// Downsampled grid width for motion comparison.
pub const LUMA_WIDTH: usize = 96;
/// Downsampled grid height for motion comparison.
pub const LUMA_HEIGHT: usize = 54;
/// Total number of luma samples per [`LumaFrame`].
pub const LUMA_LEN: usize = LUMA_WIDTH * LUMA_HEIGHT;

/// Grayscale 96x54 luma grid produced via nearest-neighbor downsampling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LumaFrame {
    pub pixels: Vec<u8>,
}

impl LumaFrame {
    /// Downsample an RGBA (4 bytes/pixel) buffer to a 96x54 luma grid.
    pub fn from_rgba(data: &[u8], width: usize, height: usize) -> Result<Self> {
        downsample(data, width, height, 4, |px| {
            rgb_to_luma(px[0], px[1], px[2])
        })
    }

    /// Downsample an RGB (3 bytes/pixel) buffer to a 96x54 luma grid.
    pub fn from_rgb(data: &[u8], width: usize, height: usize) -> Result<Self> {
        downsample(data, width, height, 3, |px| {
            rgb_to_luma(px[0], px[1], px[2])
        })
    }

    /// Downsample a single-channel grayscale (1 byte/pixel) buffer to 96x54.
    pub fn from_gray(data: &[u8], width: usize, height: usize) -> Result<Self> {
        downsample(data, width, height, 1, |px| px[0])
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.pixels
    }
}

#[inline]
fn rgb_to_luma(r: u8, g: u8, b: u8) -> u8 {
    // Integer BT.601 weights sum to 256, so neutral grays (r == g == b) map identically.
    ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32) >> 8) as u8
}

fn downsample(
    data: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    to_luma: impl Fn(&[u8]) -> u8,
) -> Result<LumaFrame> {
    if width == 0 || height == 0 {
        return Err(KaalError::InvalidInput(
            "frame dimensions must be non-zero".into(),
        ));
    }
    let expected = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or_else(|| KaalError::InvalidInput("frame buffer dimensions overflow".into()))?;
    if data.len() != expected {
        return Err(KaalError::InvalidInput(format!(
            "invalid frame buffer size: expected {expected} bytes for {width}x{height}x{channels}, got {}",
            data.len()
        )));
    }

    let mut pixels = Vec::with_capacity(LUMA_LEN);
    for gy in 0..LUMA_HEIGHT {
        let sy = ((gy as u64 * height as u64) / LUMA_HEIGHT as u64) as usize;
        let row_offset = sy * width;
        for gx in 0..LUMA_WIDTH {
            let sx = ((gx as u64 * width as u64) / LUMA_WIDTH as u64) as usize;
            let idx = (row_offset + sx) * channels;
            pixels.push(to_luma(&data[idx..idx + channels]));
        }
    }
    Ok(LumaFrame { pixels })
}

/// Normalized mean absolute difference between two frames in `0.0..=1.0`.
pub fn frame_delta(prev: &LumaFrame, next: &LumaFrame) -> f32 {
    let count = prev.pixels.len().min(next.pixels.len());
    if count == 0 {
        return 0.0;
    }
    let sum: u64 = prev
        .pixels
        .iter()
        .zip(&next.pixels)
        .map(|(a, b)| a.abs_diff(*b) as u64)
        .sum();
    (sum as f32) / (count as f32 * 255.0)
}

/// Tracks consecutive quiet frame transitions to detect when a UI has settled.
///
/// The first observed frame establishes the baseline and returns `(0.0, false)`.
/// Each subsequent frame whose [`frame_delta`] is `<= threshold` increments
/// `quiet_streak`; any frame above `threshold` resets it to `0`.
#[derive(Debug, Clone)]
pub struct SettleDetector {
    pub threshold: f32,
    pub required_quiet_frames: u32,
    pub quiet_streak: u32,
    last_frame: Option<LumaFrame>,
}

impl SettleDetector {
    pub fn new(threshold: f32, required_quiet_frames: u32) -> Self {
        Self {
            threshold,
            required_quiet_frames,
            quiet_streak: 0,
            last_frame: None,
        }
    }

    pub fn reset(&mut self) {
        self.quiet_streak = 0;
        self.last_frame = None;
    }

    /// Observe a new frame and return `(delta, settled)`.
    pub fn observe(&mut self, frame: &LumaFrame) -> (f32, bool) {
        let Some(prev) = &self.last_frame else {
            self.last_frame = Some(frame.clone());
            self.quiet_streak = 0;
            return (0.0, false);
        };

        let delta = frame_delta(prev, frame);
        if delta <= self.threshold {
            self.quiet_streak = self.quiet_streak.saturating_add(1);
        } else {
            self.quiet_streak = 0;
        }
        self.last_frame = Some(frame.clone());
        let settled = self.quiet_streak >= self.required_quiet_frames;
        (delta, settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_gray(value: u8) -> LumaFrame {
        let data = vec![value; 192 * 108];
        LumaFrame::from_gray(&data, 192, 108).unwrap()
    }

    #[test]
    fn identical_frames_settle_after_required_quiet_frames() {
        let mut detector = SettleDetector::new(0.01, 2);
        let frame = solid_gray(120);

        assert_eq!(detector.observe(&frame), (0.0, false));
        assert_eq!(detector.quiet_streak, 0);

        assert_eq!(detector.observe(&frame), (0.0, false));
        assert_eq!(detector.quiet_streak, 1);

        assert_eq!(detector.observe(&frame), (0.0, true));
        assert_eq!(detector.quiet_streak, 2);
    }

    #[test]
    fn sudden_motion_resets_quiet_streak() {
        let mut detector = SettleDetector::new(0.02, 2);
        let calm = solid_gray(100);
        let flash = solid_gray(255);

        assert_eq!(detector.observe(&calm), (0.0, false));
        assert_eq!(detector.observe(&calm), (0.0, false));
        assert_eq!(detector.quiet_streak, 1);

        let (delta, settled) = detector.observe(&flash);
        assert!(delta > 0.5);
        assert!(!settled);
        assert_eq!(detector.quiet_streak, 0);

        assert_eq!(detector.observe(&flash), (0.0, false));
        assert_eq!(detector.observe(&flash), (0.0, true));
    }

    #[test]
    fn frame_delta_spans_zero_to_one() {
        let black = solid_gray(0);
        let white = solid_gray(255);
        assert_eq!(frame_delta(&black, &black), 0.0);
        assert!((frame_delta(&black, &white) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn invalid_buffer_sizes_return_invalid_input() {
        assert!(matches!(
            LumaFrame::from_rgba(&[0; 12], 0, 10),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            LumaFrame::from_rgb(&[0; 10], 2, 2),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            LumaFrame::from_gray(&[0; 3], 2, 2),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            LumaFrame::from_rgba(&[0; 15], 2, 2),
            Err(KaalError::InvalidInput(_))
        ));
    }

    #[test]
    fn rgb_rgba_and_gray_parity_for_neutral_values() {
        let width = 8;
        let height = 4;
        let mut gray = Vec::with_capacity(width * height);
        let mut rgb = Vec::with_capacity(width * height * 3);
        let mut rgba = Vec::with_capacity(width * height * 4);

        for i in 0..(width * height) {
            let v = ((i * 7) % 256) as u8;
            gray.push(v);
            rgb.extend_from_slice(&[v, v, v]);
            // Alpha must be ignored by luma conversion.
            rgba.extend_from_slice(&[v, v, v, (i % 256) as u8]);
        }

        let from_gray = LumaFrame::from_gray(&gray, width, height).unwrap();
        let from_rgb = LumaFrame::from_rgb(&rgb, width, height).unwrap();
        let from_rgba = LumaFrame::from_rgba(&rgba, width, height).unwrap();

        assert_eq!(from_gray.pixels.len(), LUMA_LEN);
        assert_eq!(from_gray, from_rgb);
        assert_eq!(from_rgb, from_rgba);
    }
}
