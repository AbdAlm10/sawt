//! Local transcription history: one JSON object per line, so adding an entry never rewrites the file.
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: u64,
    pub text: String,
    pub app: String,
    pub audio_ms: u64,
    /// From releasing the key to finished text.
    pub latency_ms: u64,
    pub model: String,
}

pub struct History {
    path: PathBuf,
}

impl History {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn all(&self) -> Vec<Entry> {
        let s = std::fs::read_to_string(&self.path).unwrap_or_default();
        let mut v: Vec<Entry> = s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        v.reverse();
        v
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let q = fold(query);
        self.all().into_iter().filter(|e| q.is_empty() || fold(&e.text).contains(&q)).take(limit).collect()
    }

    pub fn add(&self, e: &Entry) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?;
        writeln!(f, "{}", serde_json::to_string(e)?)
    }

    fn keep(&self, f: impl Fn(&Entry) -> bool) -> std::io::Result<()> {
        let all = self.all();
        let kept: Vec<_> = all.iter().rev().filter(|e| f(e)).collect();
        if kept.len() == all.len() {
            return Ok(());
        }
        let body: String = kept.iter().map(|e| serde_json::to_string(e).unwrap_or_default() + "\n").collect();
        crate::write_atomic(&self.path, body.as_bytes())
    }

    pub fn delete(&self, id: u64) -> std::io::Result<()> {
        self.keep(|e| e.id != id)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// `days` = 0 keeps everything.
    pub fn prune(&self, days: u32) -> std::io::Result<()> {
        if days == 0 {
            return Ok(());
        }
        let oldest = crate::now_ms().saturating_sub(days as u64 * 86_400_000);
        self.keep(|e| e.id >= oldest)
    }
}

/// Search the way Arabic is typed: hamza forms, ta marbuta and diacritics do not matter.
fn fold(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0640}')).map(|c| match c {
        'أ' | 'إ' | 'آ' => 'ا',
        'ى' => 'ي',
        'ة' => 'ه',
        c => c,
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_search_delete_prune() {
        let h = History::new(std::env::temp_dir().join(format!("sawt-h-{}.jsonl", std::process::id())));
        h.clear().unwrap();
        let e = |id, t: &str| Entry { id, text: t.into(), app: "x".into(), audio_ms: 1, latency_ms: 1, model: "m".into() };
        h.add(&e(1, "قديم")).unwrap();
        h.add(&e(crate::now_ms(), "إفتح المكتبة\nسطر")).unwrap();
        assert_eq!(h.search("افتح المكتبه", 9).len(), 1);
        h.prune(30).unwrap();
        assert_eq!(h.all().len(), 1);
        h.delete(h.all()[0].id).unwrap();
        assert!(h.all().is_empty());
        h.clear().unwrap();
    }
}
