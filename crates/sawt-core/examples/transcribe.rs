//! Runs recordings through the complete pipeline, exactly as the app does, at real-time speed or faster.
//! usage: transcribe <llama-server> <model> <mmproj> <device|cpu> <speed> <file.wav>...
//! Prints one JSON line per file.
use sawt_core::{audio, engine::*, listen::*, pipeline::*, text::TextMode};
use std::sync::{mpsc::channel, Arc};
use std::time::{Duration, Instant};

struct Plain;
impl Host for Plain {}
struct One(Arc<Engine>);
impl Source for One {
    fn engine(&self) -> Result<Arc<Engine>, String> { Ok(self.0.clone()) }
    fn broken(&self, _: &Arc<Engine>) {}
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let config = EngineConfig { exe: a[0].clone().into(), model: a[1].clone().into(), mmproj: a[2].clone().into(), device: (a[3] != "cpu").then(|| a[3].clone()), threads: 8 };
    let source = One(Arc::new(Engine::start(config, &Plain, &|| false).expect("engine")));
    let speed: f64 = a[4].parse().unwrap();
    for file in &a[5..] {
        let pcm = audio::read_wav(&std::fs::read(file).unwrap()).unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let t = Instant::now();
            for (i, c) in pcm.chunks(160).enumerate() {
                let _ = tx.send(Msg::Audio(c.to_vec()));
                std::thread::sleep(Duration::from_secs_f64((i + 1) as f64 * 0.01 / speed).saturating_sub(t.elapsed()));
            }
            let _ = tx.send(Msg::Finish(Instant::now()));
        });
        let asr = Listener::new(&source, None, String::new());
        let out = run(&rx, &asr, &Options { mode: TextMode::Raw, dictionary: vec![], live: true }, &Arc::default(), |_| {});
        println!("{}", serde_json::json!({"file": file, "text": out.text, "latency": out.latency_ms, "error": out.error}));
    }
}
