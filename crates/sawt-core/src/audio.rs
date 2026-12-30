//! Sample-rate conversion, levels and WAV encoding.
use crate::RATE;
use std::f64::consts::PI;

const ZEROS: usize = 16;
const PHASES: usize = 128;

/// Streaming windowed-sinc resampler from any device rate to 16 kHz mono.
/// Low-pass filtering matters here: plain decimation folds hiss into the speech band.
pub struct Resampler {
    step: f64,
    half: usize,
    table: Vec<f32>,
    buf: Vec<f32>,
    pos: f64,
    passthrough: bool,
}

impl Resampler {
    pub fn new(input_rate: u32) -> Self {
        let step = input_rate as f64 / RATE as f64;
        let cutoff = (1.0 / step).min(1.0) * 0.95;
        let half = (ZEROS as f64 / cutoff).ceil() as usize;
        let taps = half * 2;
        let mut table = vec![0f32; (PHASES + 1) * taps];
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let row = &mut table[p * taps..(p + 1) * taps];
            let mut sum = 0.0;
            for (i, c) in row.iter_mut().enumerate() {
                let x = i as f64 - (half as f64 - 1.0) - frac;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * x * cutoff).sin() / (PI * x * cutoff) };
                let w = (PI * x / (2.0 * half as f64)).cos().powi(2);
                *c = (sinc * w) as f32;
                sum += sinc * w;
            }
            row.iter_mut().for_each(|c| *c /= sum as f32);
        }
        Self { step, half, table, buf: vec![0.0; half - 1], pos: 0.0, passthrough: input_rate == RATE }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let taps = self.half * 2;
        loop {
            let base = self.pos as usize;
            if base + taps > self.buf.len() {
                break;
            }
            let phase = ((self.pos - base as f64) * PHASES as f64).round() as usize;
            let row = &self.table[phase * taps..(phase + 1) * taps];
            out.push(row.iter().zip(&self.buf[base..base + taps]).map(|(a, b)| a * b).sum());
            self.pos += self.step;
        }
        let used = (self.pos as usize).min(self.buf.len());
        self.buf.drain(..used);
        self.pos -= used as f64;
    }
}

pub fn downmix(input: &[f32], channels: usize, gain: f32, out: &mut Vec<f32>) {
    let k = gain / channels.max(1) as f32;
    out.extend(input.chunks_exact(channels.max(1)).map(|f| (f.iter().sum::<f32>() * k).clamp(-1.0, 1.0)));
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() { 0.0 } else { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }
}

/// Loudness on a perceptual 0..1 scale (-60 dBFS .. -12 dBFS), for meters.
pub fn meter(x: &[f32]) -> f32 {
    ((20.0 * rms(x).max(1e-6).log10() + 60.0) / 48.0).clamp(0.0, 1.0)
}

pub fn wav16(pcm: &[f32]) -> Vec<u8> {
    let n = pcm.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + n as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&n.to_le_bytes());
    for s in pcm {
        w.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    w
}

/// Reads 16-bit PCM or 32-bit float WAV and returns 16 kHz mono.
pub fn read_wav(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let u16at = |o: usize| Some(u16::from_le_bytes(bytes.get(o..o + 2)?.try_into().ok()?));
    let u32at = |o: usize| Some(u32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?));
    let (mut at, mut fmt) = (12usize, None);
    loop {
        let id = bytes.get(at..at + 4)?;
        let len = u32at(at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            fmt = Some((u16at(body + 2)? as usize, u32at(body + 4)?, u16at(body + 14)?));
        } else if id == b"data" {
            let (channels, rate, bits) = fmt?;
            let data = &bytes[body..bytes.len().min(body.saturating_add(len))];
            let raw: Vec<f32> = match bits {
                16 => data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect(),
                32 => data.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
                _ => return None,
            };
            let mut mono = Vec::new();
            downmix(&raw, channels, 1.0, &mut mono);
            let mut out = Vec::new();
            Resampler::new(rate).process(&mono, &mut out);
            return Some(out);
        }
        at = body.checked_add(len)? + (len & 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: u32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 0.5).collect()
    }

    #[test]
    fn resampler_keeps_speech_and_removes_aliases() {
        for rate in [48_000, 44_100, 96_000, 8_000] {
            let mut keep = Vec::new();
            let mut r = Resampler::new(rate);
            // Feed in awkward chunk sizes: the result must not depend on them.
            for c in tone(1000.0, rate, 1.0).chunks(441) {
                r.process(c, &mut keep);
            }
            assert!((keep.len() as i32 - 16_000).abs() < 80, "{rate}: {}", keep.len());
            assert!((rms(&keep[400..15_000]) - 0.3535).abs() < 0.01, "{rate}");
        }
        let mut alias = Vec::new();
        Resampler::new(48_000).process(&tone(11_000.0, 48_000, 1.0), &mut alias);
        assert!(rms(&alias[400..15_000]) < 0.003);
    }

    #[test]
    fn wav_round_trip() {
        let x = tone(300.0, RATE, 0.1);
        let y = read_wav(&wav16(&x)).unwrap();
        assert_eq!(x.len(), y.len());
        assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-3));
        assert!(read_wav(b"RIFF").is_none());
    }
}
