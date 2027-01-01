//! Lightweight, zero-dependency Handy-inspired audio feedback chimes.
//! Generates smooth, warm sine+harmonic WAV buffers in memory and plays them
//! asynchronously on Windows via `PlaySoundW(SND_MEMORY | SND_ASYNC)`.

use std::f32::consts::PI;
use std::sync::OnceLock;

const SAMPLE_RATE: u32 = 44_100;

#[derive(Debug, Clone, Copy)]
pub enum SoundCue {
    /// Crisp, welcoming ascending two-note chime when recording starts.
    Start,
    /// Soft, distinct descending two-note chime when recording finishes.
    Stop,
    /// Low, brief muted tone when recording is cancelled.
    Cancel,
}

struct ToneNote {
    freq_hz: f32,
    start_ms: f32,
    duration_ms: f32,
    gain: f32,
}

fn synth_chime_wav(notes: &[ToneNote], total_ms: f32) -> Vec<u8> {
    let total_samples = ((SAMPLE_RATE as f32) * (total_ms / 1000.0)) as usize;
    let mut mix = vec![0.0_f32; total_samples];

    for note in notes {
        let start_idx = ((SAMPLE_RATE as f32) * (note.start_ms / 1000.0)) as usize;
        let len_samples = ((SAMPLE_RATE as f32) * (note.duration_ms / 1000.0)) as usize;
        let end_idx = (start_idx + len_samples).min(total_samples);

        let attack_samples = ((SAMPLE_RATE as f32) * 0.008).max(1.0); // 8ms smooth attack
        let release_samples = ((SAMPLE_RATE as f32) * 0.055).max(1.0); // 55ms soft tail

        for i in start_idx..end_idx {
            let local = (i - start_idx) as f32;
            let remain = (end_idx - i) as f32;
            let t = local / SAMPLE_RATE as f32;

            // Smooth cosine-shaped attack + exponential-like release envelope (no clicks).
            let env_in = (local / attack_samples).min(1.0);
            let env_in = 0.5 - 0.5 * (env_in * PI).cos();
            let env_out = (remain / release_samples).min(1.0);
            let env = env_in * env_out * env_out;

            // Fundamental sine + subtle 2nd harmonic for a pleasant marimba/glass chime feel.
            let fundamental = (2.0 * PI * note.freq_hz * t).sin();
            let overtone = (2.0 * PI * note.freq_hz * 2.0 * t).sin() * 0.16;
            mix[i] += (fundamental + overtone) * env * note.gain;
        }
    }

    encode_wav_mono_i16(&mix)
}

fn encode_wav_mono_i16(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let file_len = 36 + data_len;
    let byte_rate = SAMPLE_RATE * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());

    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-0.98, 0.98);
        let pcm = (clamped * i16::MAX as f32) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

fn start_wav() -> &'static Vec<u8> {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        // Ascending airy interval (D5 -> A5) — clearly signals "listening started".
        synth_chime_wav(
            &[
                ToneNote {
                    freq_hz: 587.33,
                    start_ms: 0.0,
                    duration_ms: 95.0,
                    gain: 0.24,
                },
                ToneNote {
                    freq_hz: 880.00,
                    start_ms: 58.0,
                    duration_ms: 145.0,
                    gain: 0.26,
                },
            ],
            220.0,
        )
    })
}

fn stop_wav() -> &'static Vec<u8> {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        // Descending mellow interval (G5 -> C5) — clearly distinct from Start.
        synth_chime_wav(
            &[
                ToneNote {
                    freq_hz: 783.99,
                    start_ms: 0.0,
                    duration_ms: 85.0,
                    gain: 0.20,
                },
                ToneNote {
                    freq_hz: 523.25,
                    start_ms: 62.0,
                    duration_ms: 135.0,
                    gain: 0.19,
                },
            ],
            215.0,
        )
    })
}

fn cancel_wav() -> &'static Vec<u8> {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        synth_chime_wav(
            &[ToneNote {
                freq_hz: 311.13,
                start_ms: 0.0,
                duration_ms: 110.0,
                gain: 0.18,
            }],
            130.0,
        )
    })
}

pub fn play_cue(cue: SoundCue) {
    play_cue_inner(cue, false);
}

/// Plays a cue synchronously so callers can wait until the chime finishes
/// (for example, before muting the default output device).
pub fn play_cue_sync(cue: SoundCue) {
    play_cue_inner(cue, true);
}

fn play_cue_inner(cue: SoundCue, sync: bool) {
    let wav = match cue {
        SoundCue::Start => start_wav(),
        SoundCue::Stop => stop_wav(),
        SoundCue::Cancel => cancel_wav(),
    };

    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC,
        };
        let mode = if sync { SND_SYNC } else { SND_ASYNC };
        unsafe {
            PlaySoundW(
                wav.as_ptr() as *const u16,
                std::ptr::null_mut(),
                SND_MEMORY | mode | SND_NODEFAULT,
            );
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (wav, sync);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_chimes_are_valid_wavs() {
        for wav in [start_wav(), stop_wav(), cancel_wav()] {
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert!(wav.len() > 44 + 1000);
        }
    }
}
