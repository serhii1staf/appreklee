//! Логика проигрывания: очередь дублей, интервал повтора, зацикливание.
//! Модуль не зависит от аудиоустройств — вся логика проверяется тестами.

/// Один записанный дубль.
pub struct Take {
    pub id: u32,
    /// Моно-сэмплы.
    pub samples: Vec<f32>,
    /// Частота записи, Гц.
    pub rate: u32,
}

/// Проигрыватель: дубли идут по очереди, после последнего — снова первый.
///
/// Каждый дубль стартует через `interval_frames` кадров после начала
/// предыдущего. Если дубль длиннее интервала — паузы нет, если короче —
/// играет тишина до конца интервала.
pub struct Player {
    takes: Vec<Vec<f32>>,
    idx: usize,
    pos: usize,
    since_start: u64,
    interval_frames: u64,
    pub playing: bool,
}

impl Player {
    pub fn new(takes: Vec<Vec<f32>>, interval_frames: u64) -> Self {
        let takes: Vec<Vec<f32>> = takes.into_iter().filter(|t| !t.is_empty()).collect();
        Self {
            playing: !takes.is_empty(),
            takes,
            idx: 0,
            pos: 0,
            since_start: 0,
            interval_frames,
        }
    }

    /// Заполняет буфер моно-сэмплами.
    pub fn fill(&mut self, out: &mut [f32]) {
        if !self.playing || self.takes.is_empty() {
            out.fill(0.0);
            self.playing = false;
            return;
        }
        for s in out.iter_mut() {
            if self.pos >= self.takes[self.idx].len() {
                if self.since_start >= self.interval_frames {
                    // Интервал вышел — берём следующий дубль (после последнего снова первый).
                    self.idx = (self.idx + 1) % self.takes.len();
                    self.pos = 0;
                    self.since_start = 0;
                } else {
                    // Дубль кончился, но интервал ещё не прошёл — пауза.
                    *s = 0.0;
                    self.since_start += 1;
                    continue;
                }
            }
            *s = self.takes[self.idx][self.pos];
            self.pos += 1;
            self.since_start += 1;
        }
    }

    /// Номер текущего дубля, начиная с 1.
    pub fn current(&self) -> usize {
        self.idx + 1
    }

    pub fn count(&self) -> usize {
        self.takes.len()
    }
}

/// Линейная пересэмпловка моно-сигнала из частоты `from` в частоту `to`.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 || from == to {
        return input.to_vec();
    }
    let out_len = (input.len() as u64 * to as u64 + from as u64 / 2) / from as u64;
    let mut out = Vec::with_capacity(out_len as usize);
    let ratio = from as f64 / to as f64;
    for i in 0..out_len as usize {
        let pos = i as f64 * ratio;
        let i0 = pos as usize;
        let frac = (pos - i0 as f64) as f32;
        let s0 = input[i0.min(input.len() - 1)];
        let s1 = input[(i0 + 1).min(input.len() - 1)];
        out.push(s0 + (s1 - s0) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_takes_in_order_and_loops() {
        // Без пауз: дубли идут подряд, после второго — снова первый.
        let mut p = Player::new(vec![vec![1.0, 1.0, 1.0], vec![2.0, 2.0, 2.0]], 0);
        let mut out = vec![0.0; 8];
        p.fill(&mut out);
        assert_eq!(out, vec![1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0]);
        assert_eq!(p.current(), 1);
        assert_eq!(p.count(), 2);
    }

    #[test]
    fn interval_adds_pause_between_takes() {
        // Дубли по 3 кадра, интервал 5 кадров: после каждого дубля пауза 2 кадра.
        let mut p = Player::new(vec![vec![1.0; 3], vec![2.0; 3]], 5);
        let mut out = vec![0.0; 11];
        p.fill(&mut out);
        assert_eq!(
            out,
            vec![1.0, 1.0, 1.0, 0.0, 0.0, 2.0, 2.0, 2.0, 0.0, 0.0, 1.0]
        );
    }

    #[test]
    fn long_take_plays_back_to_back() {
        // Дубль длиннее интервала — паузы нет, всё играет подряд.
        let mut p = Player::new(vec![vec![1.0; 4], vec![2.0; 4]], 2);
        let mut out = vec![0.0; 10];
        p.fill(&mut out);
        assert_eq!(
            out,
            vec![1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 1.0, 1.0]
        );
    }

    #[test]
    fn single_take_repeats_every_interval() {
        // Один дубль на 2 кадра, интервал 5: 1,1, пауза, пауза, пауза, 1,1...
        let mut p = Player::new(vec![vec![7.0; 2]], 5);
        let mut out = vec![0.0; 7];
        p.fill(&mut out);
        assert_eq!(out, vec![7.0, 7.0, 0.0, 0.0, 0.0, 7.0, 7.0]);
    }

    #[test]
    fn empty_player_is_silent() {
        let mut p = Player::new(vec![], 100);
        let mut out = vec![1.0; 16];
        p.fill(&mut out);
        assert!(out.iter().all(|&v| v == 0.0));
        assert!(!p.playing);
    }

    #[test]
    fn resample_identity_when_same_rate() {
        let v = vec![0.0, 0.5, -0.5, 1.0];
        assert_eq!(resample(&v, 48000, 48000), v);
    }

    #[test]
    fn resample_halves_length_and_keeps_level() {
        let v = vec![0.25f32; 1000];
        let out = resample(&v, 48000, 24000);
        assert!((out.len() as i64 - 500).abs() <= 1);
        assert!(out.iter().all(|&x| (x - 0.25).abs() < 1e-6));
    }
}
