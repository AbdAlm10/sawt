//! Deterministic clean-up of model output. Nothing here rewrites what was said.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextMode {
    /// Exactly what the model produced.
    Raw,
    /// Spacing, Arabic punctuation, stutter loops.
    #[default]
    Clean,
    /// Clean + spoken commands ("سطر جديد", "فاصلة", "new line") become formatting.
    Smart,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DictEntry {
    /// How it should be written.
    pub term: String,
    /// Optional ways the model tends to hear it, separated by commas.
    pub heard: String,
}

pub fn is_arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
}

/// Strips the protocol prefix (`language Arabic<asr_text>`); `None` when the model heard no speech.
pub fn strip_protocol(s: &str) -> Option<String> {
    let body = match s.rfind("<asr_text>") {
        Some(i) => {
            let (head, tail) = (&s[..i], &s[i + "<asr_text>".len()..]);
            if head.trim_end().ends_with("language None") && tail.trim().is_empty() {
                return None;
            }
            tail
        }
        None if s.trim() == "language None" => return None,
        None => s,
    };
    // Audar marks sounds that are not words, e.g. "@@@فراغ" for a gap.
    let body = body.split(' ').filter(|w| !w.starts_with("@@")).collect::<Vec<_>>().join(" ");
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_string())
}

pub fn process(raw: &str, mode: TextMode, dict: &[DictEntry]) -> String {
    let mut s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if mode != TextMode::Raw {
        s = collapse_loops(&s);
        s = punctuation(&s);
        if mode == TextMode::Smart {
            s = commands(&s);
        }
    }
    replace_terms(&s, dict)
}

/// Joins two finished segments.
pub fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ if a.ends_with('\n') || b.starts_with('\n') => format!("{a}{b}"),
        _ => format!("{a} {b}"),
    }
}

/// Generative models can get stuck repeating a phrase. Four or more copies in a row is never
/// natural speech, so they collapse to one; real emphasis ("لا لا لا") is left alone.
fn collapse_loops(s: &str) -> String {
    let words: Vec<&str> = s.split(' ').collect();
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0;
    'outer: while i < words.len() {
        for n in 1..=12usize.min((words.len() - i) / 4) {
            let unit = &words[i..i + n];
            let copies = words[i..].chunks_exact(n).take_while(|c| *c == unit).count();
            if copies >= 4 {
                out.extend_from_slice(unit);
                i += n * copies;
                continue 'outer;
            }
        }
        out.push(words[i]);
        i += 1;
    }
    out.join(" ")
}

fn punctuation(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        // The letter before a mark decides whether it is an Arabic or a Latin mark.
        let arabic = || chars[..i].iter().rev().find(|c| c.is_alphabetic()).is_some_and(|&c| is_arabic(c));
        let digits = i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit());
        let boundary = chars.get(i + 1).is_none_or(|c| c.is_whitespace());
        let m = match c {
            ',' if !digits && boundary && arabic() => '،',
            ';' if boundary && arabic() => '؛',
            '?' if boundary && arabic() => '؟',
            _ => c,
        };
        if matches!(m, '،' | '؛' | '؟' | '.' | ',' | '!' | '?' | ':') && boundary && out.ends_with(' ') {
            out.pop();
        }
        out.push(m);
        if matches!(m, '،' | '؛' | '؟') && !boundary && chars[i + 1].is_alphanumeric() {
            out.push(' ');
        }
    }
    out
}

const COMMANDS: &[(&str, &str)] = &[
    ("فقرة جديدة", "\n\n"),
    ("سطر جديد", "\n"),
    ("new paragraph", "\n\n"),
    ("new line", "\n"),
    ("علامة استفهام", "؟"),
    ("علامة تعجب", "!"),
    ("نقطتين", ":"),
    ("فاصلة", "،"),
    ("نقطة", "."),
];

fn commands(s: &str) -> String {
    let mut out = s.to_string();
    for (say, put) in COMMANDS {
        out = replace_words(&out, say, put);
    }
    let mut r = String::with_capacity(out.len());
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' ' && chars.peek().is_some_and(|n| "\n،.؟!:؛".contains(*n)) {
            continue;
        }
        if c == ' ' && r.ends_with('\n') {
            continue;
        }
        // "سطر جديد،": drop marks the model attached to the command itself, and doubled marks.
        if matches!(c, '،' | '.') && (r.ends_with('\n') || r.ends_with(['،', '.', '؟', '!', ':'])) {
            continue;
        }
        r.push(c);
    }
    r
}

fn replace_terms(s: &str, dict: &[DictEntry]) -> String {
    let mut out = s.to_string();
    for e in dict.iter().filter(|e| !e.term.trim().is_empty()) {
        for heard in e.heard.split([',', '،']).map(str::trim).filter(|h| !h.is_empty()) {
            out = replace_words(&out, heard, e.term.trim());
        }
        // Fix the casing of Latin terms ("vs code" -> "VS Code").
        if e.term.is_ascii() {
            out = replace_words(&out, e.term.trim(), e.term.trim());
        }
    }
    out
}

/// Case-insensitive whole-word replacement. A single-letter Arabic clitic (و ب ل ك ف) or "ال" glued to
/// a Latin word ("الvs code") still counts as a word boundary.
fn replace_words(s: &str, from: &str, to: &str) -> String {
    let lower = |x: &str| x.chars().map(|c| c.to_ascii_lowercase()).collect::<Vec<_>>();
    let (hay, src, pat) = (lower(s), s.chars().collect::<Vec<_>>(), lower(from));
    if pat.is_empty() {
        return s.to_string();
    }
    let latin = pat[0].is_ascii();
    let glue = |a: char, b: char| a.is_alphanumeric() && b.is_alphanumeric() && !(latin && is_arabic(a) != is_arabic(b));
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < src.len() {
        let end = i + pat.len();
        if end <= hay.len()
            && hay[i..end] == pat[..]
            && (i == 0 || !glue(src[i - 1], src[i]))
            && (end == src.len() || !glue(src[end - 1], src[end]))
        {
            out.push_str(to);
            i = end;
        } else {
            out.push(src[i]);
            i += 1;
        }
    }
    out
}

/// Vocabulary hint for the model. Models of this family read it as context, so listed names are
/// actually recognised better rather than patched up afterwards.
pub fn context(dict: &[DictEntry]) -> String {
    let mut out = String::new();
    for t in dict.iter().map(|e| e.term.trim()).filter(|t| !t.is_empty()) {
        if out.len() + t.len() > 900 {
            break;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(term: &str, heard: &str) -> DictEntry {
        DictEntry { term: term.into(), heard: heard.into() }
    }

    #[test]
    fn protocol() {
        assert_eq!(strip_protocol("language Arabic<asr_text>مرحبا "), Some("مرحبا".into()));
        assert_eq!(strip_protocol("language None<asr_text>"), None);
        assert_eq!(strip_protocol("مرحبا"), Some("مرحبا".into()));
        assert_eq!(strip_protocol("  "), None);
        assert_eq!(strip_protocol("language Arabic,English<asr_text>@@@فراغ"), None);
        assert_eq!(strip_protocol("مرحبا @@@ضوضاء كيفك"), Some("مرحبا كيفك".into()));
    }

    #[test]
    fn clean_is_conservative() {
        let c = |s: &str| process(s, TextMode::Clean, &[]);
        assert_eq!(c("كيفك , شو الأخبار ?"), "كيفك، شو الأخبار؟");
        assert_eq!(c("الإصدار 3,5 جاهز"), "الإصدار 3,5 جاهز");
        assert_eq!(c("open index.html, please"), "open index.html, please");
        assert_eq!(c("لا لا لا ما بدي"), "لا لا لا ما بدي");
        assert_eq!(c("شكرا جزيلا شكرا جزيلا شكرا جزيلا شكرا جزيلا"), "شكرا جزيلا");
        // Dialect stays dialect.
        assert_eq!(c("عم بحكي معك هلق"), "عم بحكي معك هلق");
    }

    #[test]
    fn raw_only_normalises_whitespace() {
        assert_eq!(process(" a ,  b ", TextMode::Raw, &[]), "a , b");
    }

    #[test]
    fn spoken_commands() {
        let c = |s: &str| process(s, TextMode::Smart, &[]);
        assert_eq!(c("مرحبا فاصلة كيفك علامة استفهام سطر جديد أنا منيح"), "مرحبا، كيفك؟\nأنا منيح");
        assert_eq!(c("خلصنا. فقرة جديدة، بعدين"), "خلصنا.\n\nبعدين");
        assert_eq!(c("النقطة المهمة"), "النقطة المهمة");
    }

    #[test]
    fn dictionary() {
        let dict = [d("VS Code", "في اس كود، فيجوال كود"), d("React Query", "")];
        assert_eq!(process("افتح ال vs code مع react query", TextMode::Clean, &dict), "افتح ال VS Code مع React Query");
        assert_eq!(process("افتح في اس كود هلق", TextMode::Clean, &dict), "افتح VS Code هلق");
        assert_eq!(process("الvs code", TextMode::Clean, &dict), "الVS Code");
        assert_eq!(process("reactive queries", TextMode::Clean, &[d("React", "")]), "reactive queries");
        assert_eq!(context(&dict), "VS Code, React Query");
    }

    #[test]
    fn joining() {
        assert_eq!(join("مرحبا", "كيفك"), "مرحبا كيفك");
        assert_eq!(join("مرحبا\n", "كيفك"), "مرحبا\nكيفك");
        assert_eq!(join("", "كيفك"), "كيفك");
    }
}
