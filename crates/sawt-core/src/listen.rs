//! Chooses between Arabic and English for every segment, by asking the model how sure it is.
//!
//! These models take a language tag, and with the wrong one they *translate* instead of transcribing.
//! Their own automatic mode cannot be trusted either: measured on the evaluation clips, Audar Turbo
//! turned 6 of 8 English sentences into Arabic, and Qwen turned short Arabic phrases into English.
//! What does work is reading the first seconds both ways and keeping the reading the model finds more
//! likely (`eval/language_probe.py`: with 4 s of speech, every clip was judged correctly by both models).
use crate::engine::Engine;
use crate::pipeline::{Heard, Recognizer};
use crate::RATE;
use std::sync::{Arc, Mutex};

/// Also the most accurate tag for purely Arabic speech.
pub const MIXED: &str = "Arabic,English";
pub const ENGLISH: &str = "English";

/// Enough speech for a decision that no longer needs checking.
const SURE: usize = RATE as usize * 4;
/// Below this the scores are mostly noise.
const SOME: usize = RATE as usize * 5 / 2;
/// Real speech scored -0.81 at worst; hum and noise mostly far lower.
const NOT_SPEECH: f32 = -1.3;

fn latin(s: &str) -> bool {
    let arabic = s.chars().filter(|c| crate::text::is_arabic(*c)).count();
    s.chars().filter(char::is_ascii_alphabetic).count() > arabic
}

/// `mixed` and `english` are the two readings with their average log-probabilities.
fn is_english(mixed: (&str, f32), english: (&str, f32), samples: usize) -> bool {
    // Arabic is the main language, so it wins close calls, and nearly all calls on a word or two.
    let margin = match samples {
        SURE.. => 0.04,
        SOME.. => 0.1,
        _ => 0.45,
    };
    latin(english.0) && (latin(mixed.0) || english.1 - mixed.1 > margin)
}

/// Provides a running engine and hears about the ones that stopped answering.
pub trait Source {
    fn engine(&self) -> Result<Arc<Engine>, String>;
    fn broken(&self, engine: &Arc<Engine>);
}

pub struct Listener<'a> {
    source: &'a dyn Source,
    /// Set when the user fixed the language.
    fixed: Option<&'static str>,
    context: String,
    /// Decision for the segment being spoken, once there was enough of it to be sure.
    decided: Mutex<Option<&'static str>>,
}

impl<'a> Listener<'a> {
    pub fn new(source: &'a dyn Source, fixed: Option<&'static str>, context: String) -> Self {
        Self { source, fixed, context, decided: Mutex::new(None) }
    }

    /// `None` when this does not sound like speech at all (hum, knocking, music).
    fn language(&self, engine: &Engine, pcm: &[f32]) -> Result<Option<&'static str>, String> {
        if let Some(l) = self.fixed.or(*self.decided.lock().unwrap()) {
            return Ok(Some(l));
        }
        let start = &pcm[..pcm.len().min(SURE)];
        let mixed = engine.probe(start, MIXED)?;
        let english = engine.probe(start, ENGLISH)?;
        let l = if is_english((&mixed.0, mixed.1), (&english.0, english.1), start.len()) { ENGLISH } else { MIXED };
        // Nothing left once the markers for noise are removed, or a wild guess.
        if mixed.0.is_empty() || mixed.1.max(english.1) < NOT_SPEECH {
            return Ok(None);
        }
        if start.len() >= SURE {
            *self.decided.lock().unwrap() = Some(l);
        }
        Ok(Some(l))
    }
}

impl Recognizer for Listener<'_> {
    fn transcribe(&self, pcm: &[f32], known: Option<&Heard>) -> Result<Option<Heard>, String> {
        let engine = self.source.engine()?;
        let run = || {
            let Some(language) = self.language(&engine, pcm)? else { return Ok(None) };
            // Words settled under another language are of no use here.
            engine.transcribe(pcm, language, &self.context, known.filter(|k| k.language == language))
        };
        run().inspect_err(|_| self.source.broken(&engine))
    }

    fn next_segment(&self) {
        *self.decided.lock().unwrap() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_calls_go_to_arabic() {
        let long = SURE;
        assert!(is_english(("عندما تتصل بشخص", -0.9), ("When you call someone", -0.2), long));
        assert!(is_english(("When you call", -0.2), ("When you call", -0.2), 100));
        // Real close calls from the evaluation clips.
        assert!(!is_english(("كيف يعبروا الشوة؟", -0.5), ("I don't know how to say it.", -0.43), 19_200));
        assert!(!is_english(("و وال وال ملفت", -0.5), ("And the the the", -0.49), SURE));
        // Mixed speech stays Arabic with its English words.
        assert!(!is_english(("افتح ال VS Code", -0.2), ("افتح ال VS Code", -0.1), long));
    }
}
