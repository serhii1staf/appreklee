//! Запись с микрофона и воспроизведение через cpal.

use std::io::Write;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};

use crate::player::{resample, Player, Take};

// ---------- Преобразования семплов ----------

fn in_f32(v: f32) -> f32 {
    v
}
fn in_f64(v: f64) -> f32 {
    v as f32
}
fn in_i16(v: i16) -> f32 {
    v as f32 / 32768.0
}
fn in_i32(v: i32) -> f32 {
    v as f32 / 2147483648.0
}
fn in_u16(v: u16) -> f32 {
    (v as f32 - 32768.0) / 32768.0
}
fn in_u32(v: u32) -> f32 {
    (v as f32 - 2147483648.0) / 2147483648.0
}

fn out_f32(v: f32) -> f32 {
    v
}
fn out_f64(v: f32) -> f64 {
    v as f64
}
fn out_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}
fn out_i32(v: f32) -> i32 {
    (v.clamp(-1.0, 1.0) * 2147483647.0).round() as i32
}
fn out_u16(v: f32) -> u16 {
    ((v.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0).round() as u16
}
fn out_u32(v: f32) -> u32 {
    ((v.clamp(-1.0, 1.0) * 0.5 + 0.5) * 4294967295.0).round() as u32
}

/// Пишет ошибки в stderr, не паникуя, если stderr недоступен
/// (в Windows-приложении без консоли).
fn log_err(msg: String) {
    let _ = writeln!(std::io::stderr(), "{msg}");
}

// ---------- Запись ----------

fn build_in<T>(
    device: &Device,
    config: StreamConfig,
    buf: Arc<Mutex<Vec<f32>>>,
    conv: fn(T) -> f32,
) -> Result<Stream, cpal::Error>
where
    T: cpal::SizedSample + 'static,
{
    let channels = config.channels.max(1) as usize;
    device.build_input_stream::<T, _, _>(
        config,
        move |data: &[T], _info: &cpal::InputCallbackInfo| {
            let mut guard = buf.lock().unwrap_or_else(|e| e.into_inner());
            let frames = data.len() / channels;
            guard.reserve(frames);
            for f in 0..frames {
                let base = f * channels;
                let mut acc = 0.0f32;
                for c in 0..channels {
                    acc += conv(data[base + c]);
                }
                // Сводим всё к моно.
                guard.push(acc / channels as f32);
            }
        },
        move |err: cpal::Error| log_err(format!("Ошибка записи: {err}")),
        None,
    )
}

pub struct Recorder {
    stream: Option<Stream>,
    buf: Arc<Mutex<Vec<f32>>>,
    rate: u32,
}

impl Recorder {
    /// Останавливает запись и возвращает моно-сэмплы и частоту.
    pub fn stop(mut self) -> (Vec<f32>, u32) {
        drop(self.stream.take());
        let samples = {
            let mut guard = self.buf.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        };
        (samples, self.rate)
    }

    /// Сколько секунд уже записано.
    pub fn seconds(&self) -> f64 {
        let guard = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        if self.rate == 0 {
            0.0
        } else {
            guard.len() as f64 / self.rate as f64
        }
    }
}

pub fn start_recording() -> Result<Recorder, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "не найден микрофон (устройство ввода)".to_string())?;
    let config = device
        .default_input_config()
        .map_err(|e| format!("микрофон недоступен: {e}"))?;
    let rate = config.sample_rate();
    let format = config.sample_format();
    let cfg = config.config();
    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));

    let stream = match format {
        SampleFormat::F32 => build_in::<f32>(&device, cfg, buf.clone(), in_f32),
        SampleFormat::F64 => build_in::<f64>(&device, cfg, buf.clone(), in_f64),
        SampleFormat::I16 => build_in::<i16>(&device, cfg, buf.clone(), in_i16),
        SampleFormat::I32 => build_in::<i32>(&device, cfg, buf.clone(), in_i32),
        SampleFormat::U16 => build_in::<u16>(&device, cfg, buf.clone(), in_u16),
        SampleFormat::U32 => build_in::<u32>(&device, cfg, buf.clone(), in_u32),
        other => return Err(format!("неподдерживаемый формат аудио: {other}")),
    }
    .map_err(|e| format!("не удалось открыть микрофон: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("не удалось запустить запись: {e}"))?;

    Ok(Recorder {
        stream: Some(stream),
        buf,
        rate,
    })
}

// ---------- Воспроизведение ----------

fn build_out<T>(
    device: &Device,
    config: StreamConfig,
    player: Arc<Mutex<Player>>,
    conv: fn(f32) -> T,
) -> Result<Stream, cpal::Error>
where
    T: cpal::SizedSample + 'static,
{
    let channels = config.channels.max(1) as usize;
    let mut mono: Vec<f32> = Vec::new();
    device.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _info: &cpal::OutputCallbackInfo| {
            let frames = data.len() / channels;
            if mono.len() < frames {
                mono.resize(frames, 0.0);
            }
            {
                let mut p = player.lock().unwrap_or_else(|e| e.into_inner());
                p.fill(&mut mono[..frames]);
            }
            let mut i = 0;
            for f in 0..frames {
                let v = mono[f];
                for _ in 0..channels {
                    data[i] = conv(v);
                    i += 1;
                }
            }
            for rest in data[i..].iter_mut() {
                *rest = conv(0.0);
            }
        },
        move |err: cpal::Error| log_err(format!("Ошибка воспроизведения: {err}")),
        None,
    )
}

pub struct Playback {
    stream: Stream,
    player: Arc<Mutex<Player>>,
}

impl Playback {
    pub fn stop(self) {
        drop(self.stream);
    }

    /// (номер текущего дубля с 1, всего дублей).
    pub fn current_take(&self) -> (usize, usize) {
        let p = self.player.lock().unwrap_or_else(|e| e.into_inner());
        (p.current(), p.count())
    }
}

/// Запускает очередь дублей: по очереди, зацикленно, с интервалом.
pub fn start_playback(takes: &[Take], interval_secs: f64) -> Result<Playback, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "не найдено устройство вывода (колонки/наушники)".to_string())?;
    let config = device
        .default_output_config()
        .map_err(|e| format!("устройство вывода недоступно: {e}"))?;
    let rate = config.sample_rate();
    let format = config.sample_format();
    let cfg = config.config();

    let mono: Vec<Vec<f32>> = takes
        .iter()
        .map(|t| resample(&t.samples, t.rate, rate))
        .filter(|v| !v.is_empty())
        .collect();
    if mono.is_empty() {
        return Err("нет дублей для воспроизведения".to_string());
    }

    let interval_frames = (interval_secs.max(0.0) * rate as f64).round() as u64;
    let player = Arc::new(Mutex::new(Player::new(mono, interval_frames)));

    let stream = match format {
        SampleFormat::F32 => build_out::<f32>(&device, cfg, player.clone(), out_f32),
        SampleFormat::F64 => build_out::<f64>(&device, cfg, player.clone(), out_f64),
        SampleFormat::I16 => build_out::<i16>(&device, cfg, player.clone(), out_i16),
        SampleFormat::I32 => build_out::<i32>(&device, cfg, player.clone(), out_i32),
        SampleFormat::U16 => build_out::<u16>(&device, cfg, player.clone(), out_u16),
        SampleFormat::U32 => build_out::<u32>(&device, cfg, player.clone(), out_u32),
        other => return Err(format!("неподдерживаемый формат аудио: {other}")),
    }
    .map_err(|e| format!("не удалось открыть устройство вывода: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("не удалось запустить воспроизведение: {e}"))?;

    Ok(Playback { stream, player })
}
