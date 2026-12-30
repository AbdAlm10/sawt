//! Voice activity detection and utterance segmentation.
//!
//! Speech is cut only at real pauses, so no word is ever split between two model calls and nothing
//! has to be de-duplicated afterwards. Finished segments are transcribed while the user keeps
//! talking, which is why stopping feels instant no matter how long the recording was.
use crate::RATE;
use earshot::Detector;

pub const FRAME: usize = 256;
const MS: usize = RATE as usize / 1000;
const PRE_ROLL: usize = 320 * MS;
const TAIL: usize = 240 * MS;
const CUT_PAUSE: usize = 700 * MS;
const CUT_PAUSE_LONG: usize = 280 * MS;
const MIN_SEGMENT: usize = 3_000 * MS;
const LONG_SEGMENT: usize = 16_000 * MS;
/// The models see 30 s windows; stay safely inside.
const MAX_SEGMENT: usize = 27_000 * MS;
const MIN_SPEECH: usize = 130 * MS;

pub struct Segmenter {
    det: Detector,
    rem: Vec<f32>,
    buf: Vec<f32>,
    /// End of the last speech frame inside `buf`; 0 while no speech was heard.
    speech_end: usize,
    speech_total: usize,
    active: bool,
    /// Slowly rising noise-floor/peak trackers make detection independent of microphone gain.
    peak: f32,
    energy: Vec<f32>,
    pub heard_speech: bool,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            det: Detector::default(),
            rem: Vec::new(),
            buf: Vec::new(),
            speech_end: 0,
            speech_total: 0,
            active: false,
            peak: 0.02,
            energy: Vec::new(),
            heard_speech: false,
        }
    }
}

impl Segmenter {
    /// Feeds 16 kHz audio; returns segments that were completed by a pause.
    pub fn push(&mut self, pcm: &[f32]) -> Vec<Vec<f32>> {
        let mut done = Vec::new();
        self.rem.extend_from_slice(pcm);
        let mut at = 0;
        while at + FRAME <= self.rem.len() {
            let mut frame = [0f32; FRAME];
            frame.copy_from_slice(&self.rem[at..at + FRAME]);
            at += FRAME;
            if let Some(seg) = self.frame(&frame) {
                done.push(seg);
            }
        }
        self.rem.drain(..at);
        done
    }

    fn frame(&mut self, frame: &[f32; FRAME]) -> Option<Vec<f32>> {
        let top = frame.iter().fold(0f32, |m, v| m.max(v.abs()));
        self.peak = if top > self.peak { top } else { (self.peak * 0.9995).max(0.02) };
        let gain = (0.5 / self.peak).min(12.0);
        let mut scaled = [0f32; FRAME];
        for (s, v) in scaled.iter_mut().zip(frame) {
            *s = (v * gain).clamp(-1.0, 1.0);
        }
        let score = self.det.predict_f32(&scaled);
        let speech = score >= if self.active { 0.35 } else { 0.5 };
        self.active = speech;

        self.buf.extend_from_slice(frame);
        self.energy.push(crate::audio::rms(frame));
        if speech {
            self.speech_end = self.buf.len();
            self.speech_total += FRAME;
            self.heard_speech |= self.speech_total >= MIN_SPEECH;
        }
        if self.speech_end == 0 {
            // Nothing but silence so far: keep only the pre-roll so soft onsets survive.
            if self.buf.len() > PRE_ROLL {
                let drop = (self.buf.len() - PRE_ROLL) / FRAME * FRAME;
                self.buf.drain(..drop);
                self.energy.drain(..drop / FRAME);
            }
            return None;
        }
        let silence = self.buf.len() - self.speech_end;
        let cut = (silence >= CUT_PAUSE && (self.speech_end >= MIN_SEGMENT || silence >= 3 * CUT_PAUSE))
            || (silence >= CUT_PAUSE_LONG && self.speech_end >= LONG_SEGMENT);
        if cut {
            return self.take(self.buf.len());
        }
        if self.buf.len() >= MAX_SEGMENT {
            // Someone who never pauses: cut at the quietest moment of the last six seconds.
            let frames = self.energy.len();
            let from = frames.saturating_sub(6 * RATE as usize / FRAME);
            let quiet = |i: usize| self.energy[i - 1] + self.energy[i] + self.energy[(i + 1).min(frames - 1)];
            let best = (from.max(1)..frames).min_by(|&a, &b| quiet(a).total_cmp(&quiet(b))).unwrap_or(frames);
            return self.take(best * FRAME);
        }
        None
    }

    /// Removes the first `at` samples as a finished segment and keeps the rest open.
    fn take(&mut self, at: usize) -> Option<Vec<f32>> {
        let end = (self.speech_end + TAIL).min(at);
        let enough = self.speech_total >= MIN_SPEECH;
        let rest = self.buf.split_off(at);
        let mut seg = std::mem::replace(&mut self.buf, rest);
        self.energy.drain(..(at / FRAME).min(self.energy.len()));
        seg.truncate(end);
        let left = self.speech_end.saturating_sub(at);
        self.speech_end = left;
        self.speech_total = left;
        if self.speech_end == 0 && self.buf.is_empty() {
            // Carry the pause over as pre-roll for the next segment.
            let keep = seg.len().saturating_sub(TAIL / 2);
            self.buf.extend_from_slice(&seg[keep / FRAME * FRAME..]);
            let whole = self.buf.len() / FRAME * FRAME;
            self.buf.truncate(whole);
            self.energy = self.buf.chunks(FRAME).map(crate::audio::rms).collect();
        }
        enough.then_some(seg)
    }

    /// Closes the recording and returns whatever speech is still open.
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        let rem = std::mem::take(&mut self.rem);
        self.buf.extend_from_slice(&rem);
        if self.speech_end == 0 {
            return None;
        }
        // Whoever releases the key mid-word still gets that word.
        if self.active {
            self.speech_end = self.buf.len();
        }
        let len = self.buf.len();
        self.take(len)
    }

    /// The open segment so far (for provisional text) and a marker of how much speech it holds.
    pub fn open(&self) -> (&[f32], usize) {
        if self.speech_total < MIN_SPEECH {
            return (&[], 0);
        }
        (&self.buf[..(self.speech_end + TAIL).min(self.buf.len())], self.speech_end)
    }

    pub fn trailing_silence_ms(&self) -> usize {
        if self.speech_end == 0 { 0 } else { (self.buf.len() - self.speech_end) / MS }
    }
}
