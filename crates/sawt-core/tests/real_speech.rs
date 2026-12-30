//! Runs only when the evaluation clips are present (eval/fetch_clips.py).
use sawt_core::{audio, pipeline::*, segment::Segmenter, text::TextMode, RATE};
use std::sync::{mpsc::channel, Arc, Mutex};

fn clips(prefix: &str) -> Vec<(String, Vec<f32>)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../eval/clips");
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix) && n.to_string_lossy().ends_with(".wav")))
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), audio::read_wav(&std::fs::read(&p).ok()?)?)))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn hears_every_clip_at_any_microphone_level() {
    for gain in [1.0f32, 0.1] {
        for (name, pcm) in clips("syr") {
            let mut s = Segmenter::default();
            let quiet: Vec<f32> = pcm.iter().map(|v| v * gain).collect();
            let mut kept: usize = quiet.chunks(480).flat_map(|c| s.push(c)).map(|s| s.len()).sum();
            kept += s.flush().map_or(0, |s| s.len());
            assert!(s.heard_speech, "{name} at {gain}: no speech detected");
            // Podcast clips are nearly all speech; losing a third would mean dropped words.
            assert!(kept * 3 > pcm.len() * 2, "{name} at {gain}: kept {kept} of {}", pcm.len());
        }
    }
}

struct Recorder(Mutex<Vec<usize>>);
impl Recognizer for Recorder {
    fn transcribe(&self, pcm: &[f32], _: Option<&Heard>) -> Result<Option<Heard>, String> {
        self.0.lock().unwrap().push(pcm.len());
        Ok(Some(Heard { language: "Arabic".into(), text: "x".into() }))
    }
}

#[test]
fn long_dictation_is_cut_at_pauses_within_the_model_window() {
    let pause = vec![0.0005f32; RATE as usize];
    let all: Vec<f32> = clips("syr").into_iter().flat_map(|(_, p)| [p, pause.clone()].concat()).collect();
    if all.is_empty() {
        return;
    }
    let (tx, rx) = channel();
    for c in all.chunks(1600) {
        tx.send(Msg::Audio(c.to_vec())).unwrap();
    }
    tx.send(Msg::Finish(std::time::Instant::now())).unwrap();
    let r = Recorder(Mutex::default());
    let out = run(&rx, &r, &Options { mode: TextMode::Raw, dictionary: vec![], live: false }, &Arc::default(), |_| {});
    let calls = r.0.lock().unwrap();
    assert!(calls.len() >= 10 && calls.iter().all(|n| *n <= 27 * RATE as usize), "{calls:?}");
    assert_eq!(out.text.split(' ').count(), calls.len());
}

/// Loads for a while on the first call, then answers quickly, like a real engine after idling.
struct ColdStart(Mutex<bool>);
impl Recognizer for ColdStart {
    fn transcribe(&self, _: &[f32], _: Option<&Heard>) -> Result<Option<Heard>, String> {
        let cold = std::mem::take(&mut *self.0.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(if cold { 1500 } else { 20 }));
        Ok(Some(Heard { language: "Arabic".into(), text: "x".into() }))
    }
}

#[test]
fn live_text_keeps_flowing_after_a_cold_start() {
    let Some((_, pcm)) = clips("syr_000").pop() else { return };
    let (tx, rx) = channel();
    let feeder = std::thread::spawn(move || {
        for c in pcm.chunks(1600) {
            let _ = tx.send(Msg::Audio(c.to_vec()));
            std::thread::sleep(std::time::Duration::from_millis(50)); // twice real time
        }
    });
    let mut live = 0;
    let opt = Options { mode: TextMode::Raw, dictionary: vec![], live: true };
    run(&rx, &ColdStart(Mutex::new(true)), &opt, &Arc::default(), |e| live += matches!(e, Event::Text { live, .. } if !live.is_empty()) as usize);
    feeder.join().unwrap();
    assert!(live >= 5, "only {live} live updates");
}

/// Reads the speech while it is spoken, then finds nothing (or dies) on the last pass.
struct Forgetful(Mutex<usize>, bool);
impl Recognizer for Forgetful {
    fn transcribe(&self, _: &[f32], _: Option<&Heard>) -> Result<Option<Heard>, String> {
        let mut n = self.0.lock().unwrap();
        *n += 1;
        match *n {
            1..=2 => Ok(Some(Heard { language: "Arabic".into(), text: "هاد النص اللي شافه المستخدم".into() })),
            _ if self.1 => Err("engine died".into()),
            _ => Ok(None),
        }
    }
}

#[test]
fn text_the_user_saw_always_arrives() {
    for dies in [false, true] {
        let Some((_, pcm)) = clips("syr_004").pop() else { return };
        let (tx, rx) = channel();
        let feeder = std::thread::spawn(move || {
            for c in pcm.chunks(1600) {
                let _ = tx.send(Msg::Audio(c.to_vec()));
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        });
        let opt = Options { mode: TextMode::Raw, dictionary: vec![], live: true };
        let out = run(&rx, &Forgetful(Mutex::new(0), dies), &opt, &Arc::default(), |_| {});
        feeder.join().unwrap();
        assert!(out.text.contains("هاد النص اللي شافه المستخدم"), "{out:?}");
    }
}
