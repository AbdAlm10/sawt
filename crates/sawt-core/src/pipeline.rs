//! One recording, from audio chunks to final text.
//!
//! * Finished segments are transcribed immediately, while the user is still speaking.
//! * When the machine is fast enough, the open segment is re-read every so often to show provisional
//!   text. Provisional text is display-only: what gets inserted always comes from a full segment.
//! * As soon as the user stops speaking, the open segment is decoded speculatively. If nothing more is
//!   said, that result *is* the final one and stopping costs no time at all.
//! * Words that two passes in a row agreed on are handed to the next pass, which only has to write the
//!   rest. Measured over the evaluation clips: three times faster, with the same or better accuracy.
use crate::segment::Segmenter;
use crate::text::{self, DictEntry, TextMode};
use crate::RATE;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Msg {
    /// 16 kHz mono.
    Audio(Vec<f32>),
    /// Carries the moment the user asked to stop, so reported latency includes every wait after it.
    Finish(Instant),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Committed text so far and the provisional tail.
    Text { committed: String, live: String },
    /// One more finished, processed segment.
    Segment(String),
}

/// What the model wrote, before any clean-up.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub language: String,
    pub text: String,
}

pub trait Recognizer {
    /// `known` is the settled beginning of this audio's text, if there is one.
    fn transcribe(&self, pcm: &[f32], known: Option<&Heard>) -> Result<Option<Heard>, String>;

    /// The segment is finished; the next call is about new speech.
    fn next_segment(&self) {}
}

#[derive(Clone)]
pub struct Options {
    pub mode: TextMode,
    pub dictionary: Vec<DictEntry>,
    pub live: bool,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Outcome {
    pub text: String,
    pub audio_ms: u64,
    /// Time from the finish request to the final text.
    pub latency_ms: u64,
    /// Total time spent in the model for final results.
    pub busy_ms: u64,
    pub heard_speech: bool,
    /// Text may be incomplete when set; whatever was recognised is still in `text`.
    pub error: Option<String>,
}

/// Provisional passes must never delay final ones, so slow devices skip them.
const MAX_LIVE_COST: Duration = Duration::from_millis(700);
const SPECULATE_AFTER_MS: usize = 200;
/// On fast machines a guess is cheap, so it can come sooner and be ready before the key is pressed.
const SPECULATE_AFTER_MS_FAST: usize = 110;
const FAST: Duration = Duration::from_millis(200);
/// The last words of a pass are the least certain: they may still be half spoken.
const HOLD_BACK: usize = 2;

/// What has been shown is never taken back: when a new reading of the same speech comes out empty, fails
/// or lost a good part of the words, the earlier one stays.
fn keep(new: Option<Heard>, seen: Option<&Heard>) -> Option<Heard> {
    let words = |h: &Heard| h.text.split_whitespace().count();
    match (new, seen) {
        (Some(n), Some(s)) if words(&n) * 10 >= words(s) * 7 || words(s) < 3 && words(&n) > 0 => Some(n),
        (_, Some(s)) => Some(s.clone()),
        (n, None) => n,
    }
}

/// The two latest passes over the open segment, with how much speech each had heard.
#[derive(Default)]
struct Passes {
    before: Option<(Heard, usize)>,
    latest: Option<(Heard, usize)>,
}

impl Passes {
    /// The latest reading, if all of its speech lies within the first `len` samples.
    fn seen(&self, len: usize) -> Option<&Heard> {
        self.latest.as_ref().filter(|(_, spoken)| *spoken <= len).map(|(h, _)| h)
    }

    fn add(&mut self, h: Heard, marker: usize) {
        self.before = self.latest.replace((h, marker));
    }

    /// The words both agree on, as long as they were spoken within the first `len` samples.
    fn agreed(&self, len: usize) -> Option<Heard> {
        let ((a, spoken), (b, _)) = (self.before.as_ref()?, self.latest.as_ref()?);
        if a.language != b.language || *spoken > len {
            return None;
        }
        let same = a.text.split(' ').zip(b.text.split(' ')).take_while(|(x, y)| x == y).count();
        let keep: Vec<_> = b.text.split(' ').take(same.saturating_sub(HOLD_BACK)).collect();
        (!keep.is_empty()).then(|| Heard { language: b.language.clone(), text: keep.join(" ") })
    }
}

struct Guess {
    marker: usize,
    text: Option<Heard>,
    cost: Duration,
}

pub fn run(rx: &Receiver<Msg>, asr: &dyn Recognizer, opt: &Options, cancel: &Arc<AtomicBool>, mut emit: impl FnMut(Event)) -> Outcome {
    let mut seg = Segmenter::default();
    let mut queue: VecDeque<(Vec<f32>, Passes)> = VecDeque::new();
    let mut passes = Passes::default();
    let mut out = Outcome::default();
    let mut samples = 0usize;
    let mut finish: Option<Instant> = None;
    let mut guess: Option<Guess> = None;
    let mut live_cost = Duration::ZERO;
    let mut live_marker = 0usize;
    let mut warmed_up = false;
    let mut waiting: Option<Msg> = None;

    loop {
        // Take in everything that arrived while the model was busy.
        while finish.is_none() {
            let msg = match waiting.take().map_or_else(|| rx.try_recv(), Ok) {
                Ok(m) => m,
                Err(TryRecvError::Disconnected) => Msg::Finish(Instant::now()),
                Err(TryRecvError::Empty) => break,
            };
            let done: Vec<Vec<f32>> = match msg {
                Msg::Audio(a) => {
                    samples += a.len();
                    seg.push(&a)
                }
                Msg::Finish(asked) => {
                    finish = Some(asked);
                    seg.flush().into_iter().collect()
                }
            };
            for s in done {
                live_marker = 0;
                let heard = std::mem::take(&mut passes);
                // When the speculative pass already covered exactly this speech, it is the result.
                match guess.take().filter(|g| queue.is_empty() && covers(g.marker, s.len())) {
                    Some(g) => {
                        commit(&mut out, keep(g.text, heard.seen(s.len())), g.cost, opt, &mut emit);
                        asr.next_segment();
                    }
                    None => queue.push_back((s, heard)),
                }
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Outcome::default();
        }
        if let Some((s, heard)) = queue.pop_front() {
            let t = Instant::now();
            let text = asr.transcribe(&s, heard.agreed(s.len()).as_ref()).or_else(|_| asr.transcribe(&s, None)).unwrap_or_else(|e| {
                out.error = Some(e);
                None
            });
            commit(&mut out, keep(text, heard.seen(s.len())), t.elapsed(), opt, &mut emit);
            asr.next_segment();
            continue;
        }
        if let Some(t) = finish {
            out.latency_ms = t.elapsed().as_millis() as u64;
            out.audio_ms = samples as u64 * 1000 / RATE as u64;
            out.heard_speech = seg.heard_speech;
            return out;
        }

        let (open, marker) = seg.open();
        let patience = if warmed_up && live_cost < FAST { SPECULATE_AFTER_MS_FAST } else { SPECULATE_AFTER_MS };
        let settled = seg.trailing_silence_ms() >= patience;
        let stale = guess.as_ref().is_none_or(|g| g.marker != marker);
        // Wait for enough new speech that provisional work stays a small share of the time.
        let step = (live_cost.as_secs_f32() * 3.0).max(0.7) * RATE as f32;
        // Half a word is a guess, not a preview.
        let due = opt.live && live_cost < MAX_LIVE_COST && marker > RATE as usize && marker as f32 >= live_marker as f32 + step;
        if marker > 0 && out.error.is_none() && stale && (settled || due) {
            let pcm = open.to_vec();
            let t = Instant::now();
            if let Ok(text) = asr.transcribe(&pcm, passes.agreed(pcm.len()).as_ref()) {
                let text = keep(text, passes.seen(pcm.len()));
                // The first pass also waits for the engine to load, which says nothing about its speed.
                live_cost = if warmed_up { t.elapsed() } else { t.elapsed().min(MAX_LIVE_COST / 3) };
                warmed_up = true;
                live_marker = marker;
                if opt.live {
                    let live = text.as_ref().map(|h| text::process(&h.text, opt.mode, &opt.dictionary)).unwrap_or_default();
                    emit(Event::Text { committed: out.text.clone(), live });
                }
                if let Some(h) = &text {
                    passes.add(h.clone(), marker);
                }
                guess = settled.then(|| Guess { marker, text, cost: t.elapsed() });
            }
            continue;
        }
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(m) => waiting = Some(m),
            Err(RecvTimeoutError::Disconnected) => waiting = Some(Msg::Finish(Instant::now())),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// A segment ends at its last speech frame plus a short tail; anything longer contains newer speech.
fn covers(marker: usize, len: usize) -> bool {
    len >= marker && len <= marker + RATE as usize / 4
}

fn commit(out: &mut Outcome, text: Option<Heard>, cost: Duration, opt: &Options, emit: &mut impl FnMut(Event)) {
    out.busy_ms += cost.as_millis() as u64;
    let Some(t) = text.map(|h| text::process(&h.text, opt.mode, &opt.dictionary)).filter(|t| !t.is_empty()) else { return };
    out.text = text::join(&out.text, &t);
    emit(Event::Segment(t));
    emit(Event::Text { committed: out.text.clone(), live: String::new() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::sync::Mutex;

    /// Reports how much audio it was given; optionally fails the first calls.
    struct Fake {
        calls: Mutex<Vec<usize>>,
        fail: Mutex<usize>,
    }

    impl Recognizer for Fake {
        fn transcribe(&self, pcm: &[f32], _: Option<&Heard>) -> Result<Option<Heard>, String> {
            self.calls.lock().unwrap().push(pcm.len());
            let mut f = self.fail.lock().unwrap();
            if *f > 0 {
                *f -= 1;
                return Err("boom".into());
            }
            Ok(Some(heard("كلمة")))
        }
    }

    fn heard(text: &str) -> Heard {
        Heard { language: "Arabic".into(), text: text.into() }
    }

    #[test]
    fn shown_text_is_never_taken_back() {
        let long = heard("افتح المشروع وعدل الملف هلق");
        assert_eq!(keep(None, Some(&long)), Some(long.clone()));
        assert_eq!(keep(Some(heard("افتح")), Some(&long)), Some(long.clone()));
        // Real corrections still come through.
        assert_eq!(keep(Some(heard("افتح المشروع وعدللي الملف")), Some(&long)), Some(heard("افتح المشروع وعدللي الملف")));
        assert_eq!(keep(Some(heard("مرحبا")), Some(&heard("مر حبا"))), Some(heard("مرحبا")));
        assert_eq!(keep(None, None), None);
    }

    #[test]
    fn only_settled_words_are_reused() {
        let mut p = Passes::default();
        p.add(heard("افتح المشروع بالفي"), 100);
        assert_eq!(p.agreed(1000), None);
        p.add(heard("افتح المشروع بالـ VS Code وعدل"), 200);
        assert_eq!(p.agreed(1000), None);
        p.add(heard("افتح المشروع بالـ VS Code وعدللي الـ API"), 300);
        assert_eq!(p.agreed(1000), Some(heard("افتح المشروع بالـ")));
        // A segment cut before those words were spoken must not contain them.
        assert_eq!(p.agreed(150), None);
        p.add(Heard { language: "English".into(), text: "Open".into() }, 400);
        assert_eq!(p.agreed(1000), None);
    }

    fn fake(fail: usize) -> Fake {
        Fake { calls: Mutex::default(), fail: Mutex::new(fail) }
    }

    fn opt() -> Options {
        Options { mode: TextMode::Clean, dictionary: vec![], live: false }
    }

    #[test]
    fn silence_never_reaches_the_model() {
        let (tx, rx) = channel();
        tx.send(Msg::Audio(vec![0.0; RATE as usize * 3])).unwrap();
        tx.send(Msg::Finish(Instant::now())).unwrap();
        let f = fake(0);
        let out = run(&rx, &f, &opt(), &Arc::default(), |_| {});
        assert!(out.text.is_empty() && !out.heard_speech && out.error.is_none());
        assert_eq!(out.audio_ms, 3000);
        assert!(f.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn cancel_returns_nothing() {
        let (tx, rx) = channel();
        tx.send(Msg::Audio(vec![0.0; 1600])).unwrap();
        let out = run(&rx, &fake(0), &opt(), &Arc::new(AtomicBool::new(true)), |_| panic!("no events"));
        assert_eq!(out, Outcome::default());
    }

    #[test]
    fn speculative_result_only_covers_its_own_speech() {
        assert!(covers(16_000, 16_000 + 3_840));
        assert!(!covers(16_000, 40_000));
        assert!(!covers(16_000, 8_000));
    }
}
