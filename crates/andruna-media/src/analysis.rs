//! Checks on real output: loopback capture of the default endpoint and
//! simple signal measures (level, frequency, onset), for tests and for
//! latency measurements (`andruna-audio`).

use std::time::{Duration, Instant};

use crate::format::Encoding;
use crate::stream::{Config, Direction, Stream};

/// A running loopback capture of the default output, mono float.
///
/// Windows delivers loopback packets only while something renders, so the
/// capture keeps a silent output stream of its own running: quiet stretches
/// between sounds are then captured as silence instead of being left out.
pub struct Loopback {
    stream: Stream,
    _keep: Option<Stream>,
    pub rate: u32,
    samples: Vec<f32>,
    /// (sample index, `CLOCK_MONOTONIC` ns of that sample).
    anchors: Vec<(u64, i64)>,
}

impl Loopback {
    pub fn start() -> Result<Loopback, i32> {
        let stream = Stream::open(Config {
            direction: Direction::Loopback,
            rate: 0,
            channels: 1,
            encoding: Encoding::Float,
            // Ten seconds at 48 kHz: a test may poll rarely.
            capacity_frames: 480_000,
            low_latency: false,
            disconnect_on_change: false,
        })?;
        let rate = stream.info().rate;
        // Started with nothing queued: the endpoint renders silence for it.
        let keep = Stream::open(Config {
            direction: Direction::Output,
            rate: 0,
            channels: 1,
            encoding: Encoding::Float,
            capacity_frames: 0,
            low_latency: false,
            disconnect_on_change: false,
        })
        .ok();
        if let Some(k) = &keep {
            k.start();
        }
        stream.start();
        Ok(Loopback {
            stream,
            _keep: keep,
            rate,
            samples: Vec::new(),
            anchors: Vec::new(),
        })
    }

    /// Moves what was captured so far into the buffer.
    pub fn poll(&mut self) {
        let mut b = vec![0u8; 4 * 4096];
        loop {
            let n = self.stream.read(&mut b, Some(Duration::ZERO)).unwrap_or(0);
            if n == 0 {
                break;
            }
            for c in b[..4 * n].chunks_exact(4) {
                self.samples
                    .push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
            // An anchor: `position_ns` is the time of the frame after the
            // ring's newest, which is `queued` frames after the samples
            // read so far. Loopback delivers nothing while nothing plays,
            // so each stretch is timed by its own anchors.
            let st = self.stream.status();
            if st.position_ns != 0 {
                let idx = self.samples.len() as u64 + u64::from(st.queued_frames);
                self.anchors.push((idx, st.position_ns));
            }
        }
    }

    /// Captures for `d` more.
    pub fn record(&mut self, d: Duration) {
        let end = Instant::now() + d;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            self.poll();
        }
        self.poll();
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// The `CLOCK_MONOTONIC` time of sample `i`, from the first anchor at
    /// or after it.
    pub fn time_of(&self, i: usize) -> Option<i64> {
        let &(k, t) = self
            .anchors
            .iter()
            .find(|(k, _)| *k >= i as u64)
            .or(self.anchors.last())?;
        Some(t - (k as i64 - i as i64) * 1_000_000_000 / i64::from(self.rate))
    }

    /// The first sample index at or after `CLOCK_MONOTONIC` time `t`.
    pub fn index_at(&self, t: i64) -> Option<usize> {
        let &(k, at) = self.anchors.iter().find(|(_, at)| *at >= t)?;
        let back = ((at - t) as i128 * i128::from(self.rate) / 1_000_000_000) as u64;
        Some(k.saturating_sub(back) as usize)
    }
}

/// Root mean square level.
pub fn rms(s: &[f32]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    (s.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / s.len() as f64).sqrt() as f32
}

/// The power of frequency `f` in `s` relative to its total power (1 for a
/// pure tone at `f`), by the Goertzel algorithm.
pub fn tone_ratio(s: &[f32], rate: u32, f: f64) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let w = 2.0 * std::f64::consts::PI * f / f64::from(rate);
    let k = 2.0 * w.cos();
    let (mut s1, mut s2) = (0f64, 0f64);
    for &x in s {
        let s0 = f64::from(x) + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let p = s1 * s1 + s2 * s2 - k * s1 * s2;
    let total: f64 = s.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
    if total <= 0.0 {
        return 0.0;
    }
    // A sinusoid of amplitude A over N samples: Goertzel power N^2 A^2 / 4,
    // total power N A^2 / 2.
    (2.0 * p / (s.len() as f64 * total)).min(1.0)
}

/// The RMS level of frequency `f` in `s` (Goertzel): the level a pure
/// tone of `f` would have, without the other sounds mixed with it.
pub fn tone_rms(s: &[f32], rate: u32, f: f64) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    let w = 2.0 * std::f64::consts::PI * f / f64::from(rate);
    let k = 2.0 * w.cos();
    let (mut s1, mut s2) = (0f64, 0f64);
    for &x in s {
        let s0 = f64::from(x) + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let p = (s1 * s1 + s2 * s2 - k * s1 * s2).max(0.0);
    // Amplitude 2 sqrt(p) / N; RMS amplitude / sqrt(2).
    (2.0 * p.sqrt() / s.len() as f64 * std::f64::consts::FRAC_1_SQRT_2) as f32
}

/// The dominant frequency of a tone, from interpolated zero crossings of
/// the part of `s` above a tenth of its peak.
pub fn frequency(s: &[f32], rate: u32) -> Option<f64> {
    let peak = s.iter().fold(0f32, |m, v| m.max(v.abs()));
    if peak <= 1e-5 {
        return None;
    }
    let loud: Vec<usize> = (0..s.len()).filter(|&i| s[i].abs() > 0.1 * peak).collect();
    let (a, b) = (*loud.first()?, *loud.last()?);
    let seg = &s[a..=b];
    let mut crossings = Vec::new();
    for i in 1..seg.len() {
        if seg[i - 1] < 0.0 && seg[i] >= 0.0 {
            let t = f64::from(seg[i - 1]) / f64::from(seg[i - 1] - seg[i]);
            crossings.push(i as f64 - 1.0 + t);
        }
    }
    if crossings.len() < 3 {
        return None;
    }
    let span = crossings.last()? - crossings.first()?;
    Some((crossings.len() - 1) as f64 * f64::from(rate) / span)
}

/// The first sample at which `s` rises above `threshold`.
pub fn onset(s: &[f32], threshold: f32) -> Option<usize> {
    s.iter().position(|v| v.abs() > threshold)
}

/// The sounding stretches of `s`: (first, last + 1) sample ranges whose
/// 5 ms windows are above `threshold` RMS, separated by at least `gap_ms`
/// of quiet; stretches shorter than 20 ms are left out.
pub fn segments(s: &[f32], rate: u32, threshold: f32, gap_ms: u32) -> Vec<(usize, usize)> {
    let w = (rate as usize / 200).max(1);
    let gap = (gap_ms as usize * rate as usize / 1000 / w).max(1);
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    let mut quiet = 0usize;
    for (k, win) in s.chunks(w).enumerate() {
        let loud = rms(win) > threshold;
        match (&mut cur, loud) {
            (None, true) => {
                cur = Some((k * w, k * w + win.len()));
                quiet = 0;
            }
            (Some(c), true) => {
                c.1 = k * w + win.len();
                quiet = 0;
            }
            (Some(_), false) => {
                quiet += 1;
                if quiet >= gap {
                    out.extend(cur.take());
                }
            }
            (None, false) => {}
        }
    }
    out.extend(cur);
    out.retain(|(a, b)| b - a >= rate as usize / 50);
    out
}

/// A sine tone, `frames` frames of `channels` interleaved 16-bit samples.
pub fn sine_i16(freq: f64, rate: u32, amplitude: f32, frames: usize, channels: usize) -> Vec<i16> {
    let mut v = Vec::with_capacity(frames * channels);
    for n in 0..frames {
        let x = (2.0 * std::f64::consts::PI * freq * n as f64 / f64::from(rate)).sin() as f32;
        let s = (x * amplitude * 32767.0).round() as i16;
        for _ in 0..channels {
            v.push(s);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_synthetic_tone() {
        let rate = 48_000;
        let s: Vec<f32> = sine_i16(440.0, rate, 0.5, 24_000, 1)
            .iter()
            .map(|v| f32::from(*v) / 32768.0)
            .collect();
        let f = frequency(&s, rate).unwrap();
        assert!((f - 440.0).abs() < 0.5, "{f}");
        assert!(tone_ratio(&s, rate, 440.0) > 0.95);
        assert!(tone_ratio(&s, rate, 1000.0) < 0.01);
        assert!((tone_rms(&s[..4800], rate, 440.0) - 0.5 / 2f32.sqrt()).abs() < 0.01);
        assert!((rms(&s) - 0.5 / 2f32.sqrt()).abs() < 0.01);
        let mut z = vec![0f32; 100];
        z.extend_from_slice(&s);
        assert_eq!(onset(&z, 0.01), Some(101));
        z.extend(std::iter::repeat_n(0.0, 24_000));
        z.extend_from_slice(&s[..4800]);
        let seg = segments(&z, rate, 0.01, 100);
        assert_eq!(seg.len(), 2, "{seg:?}");
        assert!(seg[0].0 <= 240 && seg[0].1 >= 24_000);
    }
}
