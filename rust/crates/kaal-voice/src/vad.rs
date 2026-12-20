//! Energy-based voice activity detection with hangover, so short pauses do not
//! cut the user off mid-sentence.

#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    pub threshold: f32,
    pub min_speech_frames: u32,
    pub hangover_frames: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.012,
            min_speech_frames: 3,
            hangover_frames: 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    Silence,
    SpeechStart,
    Speech,
    SpeechEnd,
}

#[derive(Debug, Clone)]
pub struct Vad {
    config: VadConfig,
    speaking: bool,
    speech_frames: u32,
    silence_frames: u32,
}

impl Vad {
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            speaking: false,
            speech_frames: 0,
            silence_frames: 0,
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub fn process(&mut self, rms: f32) -> VadEvent {
        let loud = rms >= self.config.threshold;
        if loud {
            self.silence_frames = 0;
            self.speech_frames += 1;
            if !self.speaking && self.speech_frames >= self.config.min_speech_frames {
                self.speaking = true;
                return VadEvent::SpeechStart;
            }
            return if self.speaking {
                VadEvent::Speech
            } else {
                VadEvent::Silence
            };
        }

        self.speech_frames = 0;
        if self.speaking {
            self.silence_frames += 1;
            if self.silence_frames >= self.config.hangover_frames {
                self.speaking = false;
                self.silence_frames = 0;
                return VadEvent::SpeechEnd;
            }
            return VadEvent::Speech;
        }
        VadEvent::Silence
    }

    pub fn reset(&mut self) {
        self.speaking = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
    }
}

/// Root-mean-square level of a PCM frame in `0.0..=1.0`.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_speech_with_hangover() {
        let mut vad = Vad::new(VadConfig {
            threshold: 0.01,
            min_speech_frames: 2,
            hangover_frames: 3,
        });
        assert_eq!(vad.process(0.0), VadEvent::Silence);
        assert_eq!(vad.process(0.2), VadEvent::Silence);
        assert_eq!(vad.process(0.2), VadEvent::SpeechStart);
        assert_eq!(vad.process(0.2), VadEvent::Speech);
        assert_eq!(vad.process(0.0), VadEvent::Speech);
        assert_eq!(vad.process(0.0), VadEvent::Speech);
        assert_eq!(vad.process(0.0), VadEvent::SpeechEnd);
        assert!(!vad.is_speaking());
    }

    #[test]
    fn brief_noise_does_not_trigger() {
        let mut vad = Vad::new(VadConfig {
            threshold: 0.01,
            min_speech_frames: 3,
            hangover_frames: 2,
        });
        assert_eq!(vad.process(0.5), VadEvent::Silence);
        assert_eq!(vad.process(0.0), VadEvent::Silence);
        assert!(!vad.is_speaking());
    }

    #[test]
    fn rms_reflects_amplitude() {
        assert!(rms(&[0.5, -0.5, 0.5, -0.5]) > rms(&[0.01, -0.01]));
        assert_eq!(rms(&[]), 0.0);
    }
}
