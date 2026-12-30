//! Lifetime "time saved" totals. Kept apart from history so deleting transcripts does not erase the count.
use crate::history::History;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Average adult typing speed used for the estimate, in words per minute.
pub const WPM: u64 = 40;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub words: u64,
    pub chars: u64,
    pub audio_ms: u64,
    pub typing_ms: u64,
    pub saved_ms: u64,
    pub sessions: u64,
}

pub struct Store {
    path: PathBuf,
    pub totals: Saved,
}

impl Store {
    /// First run (or a damaged file) is rebuilt from whatever history is still on disk.
    pub fn load(path: PathBuf, history: &History) -> Self {
        let totals = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| {
                let mut s = Saved::default();
                for e in history.all() {
                    s.add(&e.text, e.audio_ms);
                }
                let _ = crate::write_atomic(&path, serde_json::to_vec_pretty(&s).unwrap_or_default().as_slice());
                s
            });
        Self { path, totals }
    }

    pub fn add(&mut self, text: &str, audio_ms: u64) -> Saved {
        self.totals.add(text, audio_ms);
        let _ = self.save();
        self.totals.clone()
    }

    fn save(&self) -> std::io::Result<()> {
        crate::write_atomic(&self.path, serde_json::to_vec_pretty(&self.totals)?.as_slice())
    }
}

impl Saved {
    pub fn add(&mut self, text: &str, audio_ms: u64) {
        let words = count_words(text);
        if words == 0 {
            return;
        }
        let typing_ms = words * 60_000 / WPM;
        self.words += words;
        self.chars += text.chars().filter(|c| !c.is_whitespace()).count() as u64;
        self.audio_ms += audio_ms;
        self.typing_ms += typing_ms;
        self.saved_ms += typing_ms.saturating_sub(audio_ms);
        self.sessions += 1;
    }
}

/// Words are runs of letters or digits, so Arabic and English both count, and punctuation does not.
pub fn count_words(text: &str) -> u64 {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count() as u64
}

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join("saved.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Entry;

    #[test]
    fn words_and_time() {
        assert_eq!(count_words("افتح المشروع بالـ VS Code"), 5);
        assert_eq!(count_words("  ...  "), 0);
        let mut s = Saved::default();
        s.add("واحد اثنان ثلاثة أربعة خمسة ستة سبعة ثمانية تسعة عشرة", 0);
        // 10 words at 40 wpm = 15 seconds of typing.
        assert_eq!((s.words, s.typing_ms, s.saved_ms, s.sessions), (10, 15_000, 15_000, 1));
        s.add("hello world from sawt now plus five more words here", 20_000);
        assert_eq!(s.words, 20);
        assert_eq!(s.saved_ms, 15_000); // second clip took longer than typing, so it adds nothing
        s.add("...", 1000);
        assert_eq!(s.sessions, 2);
    }

    #[test]
    fn seeds_from_history_once() {
        let dir = std::env::temp_dir().join(format!("sawt-saved-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let history = History::new(dir.join("history.jsonl"));
        history.clear().unwrap();
        history.add(&Entry { id: 1, text: "كلمة ثانية ثالثة".into(), app: "x".into(), audio_ms: 1_000, latency_ms: 1, model: "m".into() }).unwrap();
        let path = path_in(&dir);
        let _ = std::fs::remove_file(&path);
        let mut store = Store::load(path.clone(), &history);
        assert_eq!(store.totals.words, 3);
        store.add("رابعة", 0);
        history.clear().unwrap();
        let again = Store::load(path, &history);
        assert_eq!(again.totals.words, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
