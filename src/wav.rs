//! Чтение и запись WAV-файлов (PCM 16 бит и float 32 бит) без внешних зависимостей.

use std::fs;
use std::io;
use std::path::Path;

/// Сохраняет моно-сэмплы в WAV (PCM 16 бит).
pub fn write_wav(path: &Path, samples: &[f32], rate: u32) -> io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + samples.len() * 2);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36u32 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // размер fmt-чанка
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // моно
    buf.extend_from_slice(&rate.to_le_bytes());
    buf.extend_from_slice(&(rate * 2).to_le_bytes()); // байт в секунду
    buf.extend_from_slice(&2u16.to_le_bytes()); // блок выравнивания
    buf.extend_from_slice(&16u16.to_le_bytes()); // бит на семпл
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(path, buf)
}

/// Читает WAV и возвращает моно-сэмплы и частоту.
pub fn read_wav(path: &Path) -> io::Result<(Vec<f32>, u32)> {
    let bytes = fs::read(path)?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "это не WAV-файл"));
    }

    let mut pos = 12usize;
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // (формат, каналы, частота, биты)
    let mut data: Option<(usize, usize)> = None; // (начало, длина)

    while pos + 8 <= bytes.len() {
        let id = std::str::from_utf8(&bytes[pos..pos + 4]).unwrap_or("");
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        let end = (body + size).min(bytes.len());
        match id {
            "fmt " if end - body >= 16 => {
                let format = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
                let channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
                let rate = u32::from_le_bytes([
                    bytes[body + 4],
                    bytes[body + 5],
                    bytes[body + 6],
                    bytes[body + 7],
                ]);
                let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
                fmt = Some((format, channels, rate, bits));
            }
            "data" => {
                data = Some((body, end - body));
                break;
            }
            _ => {}
        }
        pos = body + size + (size & 1); // чанки выравниваются по чётной длине
    }

    let (format, channels, rate, bits) = fmt
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "в WAV нет fmt-чанка"))?;
    let (start, len) = data
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "в WAV нет data-чанка"))?;
    let data = &bytes[start..start + len];
    let ch = channels.max(1) as usize;

    let mono = match (format, bits) {
        (1, 16) => {
            let frames = data.len() / (2 * ch);
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let off = (f * ch + c) * 2;
                    acc += i16::from_le_bytes([data[off], data[off + 1]]) as f32 / 32768.0;
                }
                out.push(acc / ch as f32);
            }
            out
        }
        (3, 32) => {
            let frames = data.len() / (4 * ch);
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let off = (f * ch + c) * 4;
                    acc += f32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                }
                out.push(acc / ch as f32);
            }
            out
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("неподдерживаемый WAV: формат {format}, {bits} бит"),
            ))
        }
    };
    Ok((mono, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip() {
        let path = std::env::temp_dir().join(format!("appreklee_wav_test_{}.wav", std::process::id()));
        let samples: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.07).sin() * 0.5).collect();
        write_wav(&path, &samples, 44100).unwrap();
        let (back, rate) = read_wav(&path).unwrap();
        assert_eq!(rate, 44100);
        assert_eq!(back.len(), samples.len());
        for (a, b) in samples.iter().zip(back.iter()) {
            assert!((a - b).abs() < 0.001, "расхождение: {a} vs {b}");
        }
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_garbage() {
        let path = std::env::temp_dir().join(format!("appreklee_wav_bad_{}.wav", std::process::id()));
        fs::write(&path, b"definitely not a wav file").unwrap();
        assert!(read_wav(&path).is_err());
        let _ = fs::remove_file(&path);
    }
}
