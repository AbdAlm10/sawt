//! Microphone capture. It runs only while recording: no indicator light, no idle cost.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use parking_lot::Mutex;
use sawt_core::audio::{downmix, meter, Resampler};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MicError {
    NotFound,
    Denied,
    Busy,
    Failed,
}

/// The microphone, kept prepared but stopped between recordings.
///
/// Measured on a Realtek array: preparing a stream takes 80-450 ms, starting a prepared one 12 ms.
/// Without this, the first word after the key press would be lost. A stopped stream records nothing.
pub struct Microphone(Mutex<Sender<Cmd>>);

enum Cmd {
    Prepare(String),
    Start { name: String, gain: f32, sink: Sink, id: u64, reply: Sender<Result<String, MicError>> },
    Stop { id: u64, reply: Sender<()> },
}

/// A running recording; dropping it stops the microphone.
pub struct Capture {
    id: u64,
    mic: Arc<Microphone>,
    pub device: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mic {
    pub name: String,
    pub is_default: bool,
}

/// Everything a recording needs to report back.
pub struct Sink {
    /// 16 kHz mono.
    pub audio: Box<dyn FnMut(Vec<f32>) + Send>,
    pub level: Box<dyn FnMut(f32) + Send>,
    /// The device disappeared mid-recording.
    pub lost: Box<dyn Fn() + Send>,
}

pub fn list() -> Vec<Mic> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
    host.input_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| d.name().ok())
        .map(|name| Mic { is_default: name == default, name })
        .collect()
}

fn classify(e: impl std::fmt::Display) -> MicError {
    let e = e.to_string().to_lowercase();
    // 0x80070005 is what Windows returns when microphone access is switched off in Settings.
    if e.contains("0x80070005") || e.contains("denied") {
        MicError::Denied
    } else if e.contains("0x8889000a") || e.contains("in use") {
        MicError::Busy
    } else if e.contains("no longer available") || e.contains("not available") {
        MicError::NotFound
    } else {
        MicError::Failed
    }
}

impl Microphone {
    pub fn new() -> Arc<Self> {
        let (tx, rx) = channel();
        // Audio streams are bound to the thread that created them, so they get their own.
        std::thread::Builder::new().name("microphone".into()).spawn(move || serve(rx)).expect("microphone thread");
        Arc::new(Self(Mutex::new(tx)))
    }

    fn send(&self, c: Cmd) {
        let _ = self.0.lock().send(c);
    }

    /// Gets the device ready in the background so the next recording starts at once.
    pub fn prepare(&self, name: &str) {
        self.send(Cmd::Prepare(name.into()));
    }

    pub fn start(self: &Arc<Self>, name: &str, gain: f32, sink: Sink) -> Result<Capture, MicError> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = channel();
        self.send(Cmd::Start { name: name.into(), gain, sink, id, reply });
        let device = answer.recv_timeout(Duration::from_secs(5)).unwrap_or(Err(MicError::Failed))?;
        Ok(Capture { id, mic: self.clone(), device })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let (reply, done) = channel();
        self.mic.send(Cmd::Stop { id: self.id, reply });
        let _ = done.recv_timeout(Duration::from_secs(2));
    }
}

/// Where the audio callback currently delivers; empty while the stream is stopped.
type Slot = Arc<Mutex<Option<(f32, Sink)>>>;

struct Ready {
    /// The configured name; empty means "whatever Windows uses by default".
    asked: String,
    stream: cpal::Stream,
    device: String,
    slot: Slot,
    /// Set when the device disappeared or its format changed: never reuse this stream.
    stale: Arc<AtomicBool>,
}

impl Ready {
    fn run(&self, gain: f32, sink: Sink) -> Result<(), MicError> {
        *self.slot.lock() = Some((gain, sink));
        self.stream.play().map_err(classify)
    }
}

/// Is this stream still the device the user wants?
fn matches(ready: Option<&Ready>, name: &str) -> bool {
    let Some(r) = ready.filter(|r| !r.stale.load(Ordering::Relaxed)) else { return false };
    let default = || cpal::default_host().default_input_device().and_then(|d| d.name().ok());
    r.device == name || (name.is_empty() && default().is_some_and(|d| d == r.device))
}

fn serve(rx: Receiver<Cmd>) {
    let mut ready: Option<Ready> = None;
    let mut current = 0;
    for c in rx {
        match c {
            Cmd::Prepare(name) => {
                if current == 0 && refresh(&mut ready, &name).is_ok() && ready.as_ref().is_some_and(|r| wireless(&r.device)) {
                    ready = None;
                }
            }
            Cmd::Start { name, gain, sink, id, reply } => {
                #[cfg(feature = "test-hooks")]
                if let Some(file) = std::env::var_os("SAWT_AUDIO_FILE") {
                    let _ = reply.send(play_file(file.into(), sink));
                    continue;
                }
                // Start first, ask questions later: checking for a new default device takes ~70 ms.
                let warm = ready.as_ref().is_some_and(|r| r.asked == name && !r.stale.load(Ordering::Relaxed));
                let started = if warm { Ok(()) } else { refresh(&mut ready, &name) }.and_then(|()| {
                    let r = ready.as_ref().ok_or(MicError::Failed)?;
                    r.run(gain, sink)?;
                    Ok(r.device.clone())
                });
                current = if started.is_ok() { id } else { 0 };
                let failed = started.is_err();
                let _ = reply.send(started);
                if failed {
                    ready = None;
                } else if warm && !matches(ready.as_ref(), &name) {
                    // The default changed since last time: move this recording over to the new device.
                    let moved = ready.as_ref().and_then(|r| r.slot.lock().take());
                    if let (Some((gain, sink)), Ok(())) = (moved, refresh(&mut ready, &name)) {
                        let _ = ready.as_ref().map(|r| r.run(gain, sink));
                    }
                }
            }
            Cmd::Stop { id, reply } => {
                #[cfg(feature = "test-hooks")]
                FILE_RUNNING.store(false, Ordering::Relaxed);
                // A newer recording may have taken the microphone over already.
                if id == current {
                    current = 0;
                    if let Some(r) = &ready {
                        let _ = r.stream.pause();
                        r.slot.lock().take();
                    }
                    if ready.as_ref().is_some_and(|r| r.stale.load(Ordering::Relaxed) || wireless(&r.device)) {
                        ready = None;
                    }
                }
                let _ = reply.send(());
            }
        }
    }
}

/// Holding a Bluetooth headset's microphone would switch its music to telephone quality.
fn wireless(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("hands-free") || n.contains("bluetooth") || n.contains("airpods")
}

/// Makes sure `ready` belongs to the device the user wants right now.
fn refresh(ready: &mut Option<Ready>, name: &str) -> Result<(), MicError> {
    if matches(ready.as_ref(), name) {
        return Ok(());
    }
    let host = cpal::default_host();
    *ready = None;
    let chosen = if name.is_empty() {
        None
    } else {
        host.input_devices().ok().and_then(|mut l| l.find(|d| d.name().is_ok_and(|n| n == name)))
    };
    // An unplugged headset falls back to the default microphone instead of failing.
    let device = chosen.or_else(|| host.default_input_device()).ok_or(MicError::NotFound)?;
    let label = device.name().unwrap_or_default();
    let cfg = device.default_input_config().map_err(classify)?;
    let (slot, stale) = (Slot::default(), Arc::new(AtomicBool::new(false)));
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &cfg, &slot, &stale),
        SampleFormat::I16 => build::<i16>(&device, &cfg, &slot, &stale),
        SampleFormat::I32 => build::<i32>(&device, &cfg, &slot, &stale),
        SampleFormat::U8 => build::<u8>(&device, &cfg, &slot, &stale),
        _ => return Err(MicError::Failed),
    }?;
    *ready = Some(Ready { asked: name.into(), stream, device: label, slot, stale });
    Ok(())
}

fn build<T: SizedSample>(device: &cpal::Device, cfg: &cpal::SupportedStreamConfig, slot: &Slot, stale: &Arc<AtomicBool>) -> Result<cpal::Stream, MicError>
where
    f32: FromSample<T>,
{
    let channels = cfg.channels() as usize;
    let mut resampler = Resampler::new(cfg.sample_rate().0);
    let (mut floats, mut mono) = (Vec::new(), Vec::new());
    let (audio_slot, lost_slot, stale) = (slot.clone(), slot.clone(), stale.clone());
    device
        .build_input_stream(
            &cfg.config(),
            move |data: &[T], _: &_| {
                let mut slot = audio_slot.lock();
                let Some((gain, sink)) = slot.as_mut() else { return };
                floats.clear();
                floats.extend(data.iter().map(|&s| f32::from_sample_(s)));
                mono.clear();
                downmix(&floats, channels, *gain, &mut mono);
                (sink.level)(meter(&mono));
                let mut out = Vec::with_capacity(mono.len() / 2);
                resampler.process(&mono, &mut out);
                if !out.is_empty() {
                    (sink.audio)(out);
                }
            },
            move |_| {
                stale.store(true, Ordering::Relaxed);
                if let Some((_, sink)) = lost_slot.lock().as_ref() {
                    (sink.lost)();
                }
            },
            None,
        )
        .map_err(classify)
}

#[cfg(feature = "test-hooks")]
static FILE_RUNNING: AtomicBool = AtomicBool::new(false);

/// Feeds a recording at real-time speed, then silence, exactly like a microphone would.
#[cfg(feature = "test-hooks")]
fn play_file(file: std::path::PathBuf, mut sink: Sink) -> Result<String, MicError> {
    let pcm = sawt_core::audio::read_wav(&std::fs::read(file).map_err(|_| MicError::NotFound)?).ok_or(MicError::Failed)?;
    FILE_RUNNING.store(false, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(12));
    FILE_RUNNING.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut i = 0;
        while FILE_RUNNING.load(Ordering::Relaxed) {
            let mut chunk = pcm.get(i * 160..).map_or(&[][..], |r| &r[..r.len().min(160)]).to_vec();
            chunk.resize(160, 0.0);
            (sink.level)(meter(&chunk));
            (sink.audio)(chunk);
            i += 1;
            std::thread::sleep((start + Duration::from_millis(10 * i as u64)).saturating_duration_since(std::time::Instant::now()));
        }
    });
    Ok("test".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Opens the real microphone three times; samples are counted and dropped.
    /// Run with: cargo test -p sawt -- --ignored --nocapture
    #[test]
    #[ignore = "needs a microphone"]
    fn real_microphone_starts_fast_and_delivers_16k_audio() {
        let mic = Microphone::new();
        mic.prepare("");
        std::thread::sleep(Duration::from_millis(2500));
        for round in 0..5 {
            let seen = Arc::new(Mutex::new((None, 0usize)));
            let (s, t0) = (seen.clone(), Instant::now());
            let sink = Sink {
                audio: Box::new(move |a| {
                    let mut s = s.lock();
                    s.0.get_or_insert(t0.elapsed());
                    s.1 += a.len();
                }),
                level: Box::new(|_| {}),
                lost: Box::new(|| {}),
            };
            let c = mic.start("", 1.0, sink).expect("microphone");
            std::thread::sleep(Duration::from_millis(1000));
            let device = c.device.clone();
            drop(c);
            let (first, n) = *seen.lock();
            println!("round {round}, {device}: first audio after {first:?}, {n} samples");
            assert!((13_500..18_000).contains(&n), "{n}");
            assert!(first.unwrap() < Duration::from_millis(200));
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(seen.lock().1, n, "audio kept flowing after stop");
        }
    }
}
