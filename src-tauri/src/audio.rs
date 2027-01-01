use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use std::sync::{Arc, Mutex};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Returns a list of available audio input device names.
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices.filter_map(|d| d.name().ok()).collect()
}

pub struct CaptureOutput {
    pub pcm_i16: Vec<i16>,
    pub max_rms: f32,
}

/// Captures microphone audio on a dedicated thread as 16 kHz, 16-bit mono PCM.
pub struct CaptureSession {
    stop_tx: Option<std::sync::mpsc::Sender<()>>,
    result_rx: Option<std::sync::mpsc::Receiver<CaptureOutput>>,
}

impl CaptureSession {
    pub fn start<F, C>(
        preferred_device: Option<String>,
        on_level: F,
        on_pcm_chunk: C,
    ) -> Result<Self, String>
    where
        F: Fn(f32) + Send + Sync + 'static,
        C: Fn(Vec<u8>) + Send + Sync + 'static,
    {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let (result_tx, result_rx) = std::sync::mpsc::channel::<CaptureOutput>();

        let on_level = Arc::new(on_level);
        let on_pcm_chunk = Arc::new(on_pcm_chunk);

        std::thread::Builder::new()
            .name("aquagemini-audio-capture".to_string())
            .spawn(move || {
                let host = cpal::default_host();
                let device = if let Some(ref target_name) = preferred_device {
                    host.input_devices()
                        .ok()
                        .and_then(|mut ds| {
                            ds.find(|d| d.name().ok().as_deref() == Some(target_name.as_str()))
                        })
                        .or_else(|| host.default_input_device())
                } else {
                    host.default_input_device()
                };

                let Some(device) = device else {
                    let _ = ready_tx.send(Err(
                        "使用可能なマイクが見つかりません。Windows のサウンド設定を確認してください。"
                            .to_string(),
                    ));
                    return;
                };

                let default_cfg = match device.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("マイク設定の取得に失敗しました: {e}")));
                        return;
                    }
                };

                let sample_format = default_cfg.sample_format();
                let config: StreamConfig = default_cfg.into();
                let src_rate = config.sample_rate.0;
                let channels = config.channels as usize;

                let samples =
                    Arc::new(Mutex::new(Vec::<i16>::with_capacity(TARGET_SAMPLE_RATE as usize * 15)));
                let max_rms = Arc::new(Mutex::new(0.0_f32));
                let resampler_pos = Arc::new(Mutex::new(0.0_f64));
                let level_acc = Arc::new(Mutex::new((0.0_f32, 0_usize)));

                let samples_cb = Arc::clone(&samples);
                let max_rms_cb = Arc::clone(&max_rms);
                let pos_cb = Arc::clone(&resampler_pos);
                let level_cb = Arc::clone(&level_acc);
                let on_level_cb = Arc::clone(&on_level);
                let on_chunk_cb = Arc::clone(&on_pcm_chunk);

                let process_mono = move |mono: &[f32]| {
                    if mono.is_empty() {
                        return;
                    }

                    let step = src_rate as f64 / TARGET_SAMPLE_RATE as f64;
                    let mut pos = *pos_cb.lock().unwrap();
                    let mut out_i16 =
                        Vec::with_capacity(((mono.len() as f64 / step) as usize) + 2);
                    while (pos as usize) < mono.len() {
                        let idx = pos as usize;
                        let s = mono[idx].clamp(-1.0, 1.0);
                        out_i16.push((s * i16::MAX as f32) as i16);
                        pos += step;
                    }
                    pos -= mono.len() as f64;
                    if pos < 0.0 {
                        pos = 0.0;
                    }
                    *pos_cb.lock().unwrap() = pos;

                    if out_i16.is_empty() {
                        return;
                    }

                    let sum_sq: f32 = mono.iter().map(|s| s * s).sum();
                    let rms = (sum_sq / mono.len() as f32).sqrt();
                    {
                        let mut mr = max_rms_cb.lock().unwrap();
                        if rms > *mr {
                            *mr = rms;
                        }
                    }

                    {
                        let mut acc = level_cb.lock().unwrap();
                        acc.0 += rms;
                        acc.1 += 1;
                        if acc.1 >= 2 {
                            let avg = acc.0 / acc.1 as f32;
                            acc.0 = 0.0;
                            acc.1 = 0;
                            on_level_cb((avg * 8.0).clamp(0.0, 1.0));
                        }
                    }

                    let mut pcm_bytes = Vec::with_capacity(out_i16.len() * 2);
                    for s in &out_i16 {
                        pcm_bytes.extend_from_slice(&s.to_le_bytes());
                    }
                    samples_cb.lock().unwrap().extend_from_slice(&out_i16);
                    on_chunk_cb(pcm_bytes);
                };

                let err_fn = |err| {
                    eprintln!("[AquaGemini audio] stream error: {err}");
                };

                let stream_res = match sample_format {
                    SampleFormat::F32 => {
                        let p = process_mono.clone();
                        device.build_input_stream(
                            &config,
                            move |data: &[f32], _| {
                                let mono = mix_to_mono_f32(data, channels);
                                p(&mono);
                            },
                            err_fn,
                            None,
                        )
                    }
                    SampleFormat::I16 => {
                        let p = process_mono.clone();
                        device.build_input_stream(
                            &config,
                            move |data: &[i16], _| {
                                let mono = mix_to_mono_i16(data, channels);
                                p(&mono);
                            },
                            err_fn,
                            None,
                        )
                    }
                    SampleFormat::U16 => {
                        let p = process_mono.clone();
                        device.build_input_stream(
                            &config,
                            move |data: &[u16], _| {
                                let mono = mix_to_mono_u16(data, channels);
                                p(&mono);
                            },
                            err_fn,
                            None,
                        )
                    }
                    other => {
                        let _ = ready_tx
                            .send(Err(format!("未対応のマイクサンプル形式です: {other:?}")));
                        return;
                    }
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx
                            .send(Err(format!("マイクストリーム作成に失敗しました: {e}")));
                        return;
                    }
                };

                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(format!("マイク録音開始エラー: {e}")));
                    return;
                }

                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv();

                drop(stream);
                let pcm_i16 = std::mem::take(&mut *samples.lock().unwrap());
                let max_rms_val = *max_rms.lock().unwrap();
                let _ = result_tx.send(CaptureOutput {
                    pcm_i16,
                    max_rms: max_rms_val,
                });
            })
            .map_err(|e| format!("録音スレッドの起動に失敗しました: {e}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop_tx: Some(stop_tx),
                result_rx: Some(result_rx),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("録音スレッドが予期せず終了しました。".to_string()),
        }
    }

    pub fn stop(mut self) -> CaptureOutput {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(rx) = self.result_rx.take() {
            rx.recv_timeout(std::time::Duration::from_millis(1_500))
                .unwrap_or(CaptureOutput {
                    pcm_i16: Vec::new(),
                    max_rms: 0.0,
                })
        } else {
            CaptureOutput {
                pcm_i16: Vec::new(),
                max_rms: 0.0,
            }
        }
    }
}

fn mix_to_mono_f32(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    data.chunks_exact(channels)
        .map(|frame| frame.iter().copied().sum::<f32>() / channels as f32)
        .collect()
}

fn mix_to_mono_i16(data: &[i16], channels: usize) -> Vec<f32> {
    let ch = channels.max(1);
    data.chunks_exact(ch)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|&s| s as f32 / i16::MAX as f32).sum();
            sum / ch as f32
        })
        .collect()
}

fn mix_to_mono_u16(data: &[u16], channels: usize) -> Vec<f32> {
    let ch = channels.max(1);
    data.chunks_exact(ch)
        .map(|frame| {
            let sum: f32 = frame
                .iter()
                .map(|&s| (s as f32 - 32768.0) / 32768.0)
                .sum();
            sum / ch as f32
        })
        .collect()
}

/// Encodes 16 kHz, 16-bit signed mono PCM samples into a RIFF WAV byte vector.
pub fn encode_wav_16k_mono(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let file_len = 36 + data_len;
    let byte_rate = TARGET_SAMPLE_RATE * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&TARGET_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());

    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Returns true if the 16 kHz mono PCM recording contains meaningful speech
/// (at least ~100 ms of 20 ms frames whose RMS exceeds `threshold`),
/// ignoring silence and tiny single-frame mic clicks or ambient noise.
pub fn has_speech(samples: &[i16], threshold: f32) -> bool {
    const FRAME_SAMPLES: usize = 320; // 20 ms at 16 kHz
    const MIN_VOICED_FRAMES: usize = 5; // >= 100 ms of speech

    if samples.len() < FRAME_SAMPLES * MIN_VOICED_FRAMES {
        return false;
    }
    let effective_threshold = threshold.max(0.004);
    let mut voiced_frames = 0_usize;
    for frame in samples.chunks_exact(FRAME_SAMPLES) {
        let sum_sq: f32 = frame
            .iter()
            .map(|&s| {
                let norm = s as f32 / i16::MAX as f32;
                norm * norm
            })
            .sum();
        let rms = (sum_sq / FRAME_SAMPLES as f32).sqrt();
        if rms >= effective_threshold {
            voiced_frames += 1;
            if voiced_frames >= MIN_VOICED_FRAMES {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_valid_16k_mono() {
        let samples = vec![0_i16, 1000, -1000, 2000];
        let wav = encode_wav_16k_mono(&samples);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn has_speech_rejects_silence_and_brief_clicks() {
        let silence = vec![0_i16; 16_000];
        assert!(!has_speech(&silence, 0.012));

        // 1 frame (20ms) loud click should not trigger speech
        let mut click = vec![0_i16; 16_000];
        for s in &mut click[0..300] {
            *s = 12_000;
        }
        assert!(!has_speech(&click, 0.012));

        // 200ms sustained tone should trigger speech
        let mut tone = vec![0_i16; 16_000];
        for (i, s) in tone[0..3_200].iter_mut().enumerate() {
            *s = if i % 20 < 10 { 3_000 } else { -3_000 };
        }
        assert!(has_speech(&tone, 0.012));
    }
}
