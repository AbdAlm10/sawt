//! Everything the settings window can ask for.
use crate::app::{App, Stats};
use crate::capture::{self, Mic, MicError, Sink};
use crate::engines::EngineState;
use crate::win::insert;
use crate::win::system::{memory, power, Meter, Power, Usage};
use parking_lot::Mutex;
use sawt_core::download::{self, DownloadError};
use sawt_core::engine::Device;
use sawt_core::history::Entry;
use sawt_core::models::{spec, CATALOG};
use sawt_core::saved::Saved;
use sawt_core::settings::Settings;
use sawt_core::theme::{self, Colors};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

type Ctx<'a> = State<'a, Arc<App>>;

/// Running downloads by model id.
#[derive(Default)]
pub struct Downloads(Mutex<HashMap<String, Arc<Control>>>);

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Set by "cancel": also delete what was received. Pausing leaves it alone.
    discard: AtomicBool,
}

#[derive(Default)]
pub struct Panel(Mutex<Meter>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    settings: Settings,
    engine: EngineState,
    power: Power,
    conflicts: Vec<String>,
    last: Option<Stats>,
    recording: bool,
    autostart: bool,
    version: &'static str,
    colors: Colors,
    /// (id, accent, second colour)
    palettes: Vec<(&'static str, &'static str, &'static str)>,
    saved: Saved,
}

#[tauri::command]
pub fn boot(app: AppHandle, ctx: Ctx) -> Boot {
    Boot {
        settings: ctx.settings.read().clone(),
        engine: ctx.engines.state(),
        power: power(),
        conflicts: ctx.conflicts.lock().clone(),
        last: ctx.last.lock().clone(),
        recording: ctx.recording(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: env!("CARGO_PKG_VERSION"),
        colors: ctx.settings.read().colors(),
        palettes: theme::PRESETS.iter().map(|p| (p.id, p.accent, p.second)).collect(),
        saved: ctx.saved.lock().totals.clone(),
    }
}

/// Colours for a combination that may not be saved yet, e.g. while a colour is being picked.
#[tauri::command]
pub fn colors(theme: String, palette: String, accent: String) -> Colors {
    theme::resolve(theme == "light", &palette, &accent)
}

#[tauri::command(async)]
pub fn widget_demo(ctx: Ctx) {
    ctx.demo();
}

#[tauri::command]
pub fn save_settings(ctx: Ctx, settings: Settings) -> Vec<String> {
    let old = std::mem::replace(&mut *ctx.settings.write(), settings.clone());
    ctx.save();
    let keys = |s: &Settings| [&s.hotkey, &s.open_hotkey, &s.mode_hotkey, &s.cancel_key, &s.submit_key].map(String::clone);
    if keys(&old) != keys(&settings) {
        ctx.bind_hotkeys();
    }
    if (&old.model, &old.device, old.threads) != (&settings.model, &settings.device, settings.threads) {
        if old.device != settings.device {
            ctx.engines.reset();
        }
        // The next recording loads the new choice; never pull the engine from a running one.
        if !ctx.recording() {
            ctx.engines.unload();
        }
    }
    if old.unload_minutes != settings.unload_minutes && ctx.engines.pid().is_some() && !ctx.recording() {
        ctx.engines.touch(&settings, power().on_battery && settings.battery_saver);
    }
    if old.microphone != settings.microphone {
        ctx.mic.prepare(&settings.microphone);
    }
    if old.history_days != settings.history_days {
        let _ = ctx.history.lock().prune(settings.history_days);
    }
    let conflicts = ctx.conflicts.lock().clone();
    conflicts
}

/// While the user is choosing a shortcut, ours are released so the window can see the keys.
#[tauri::command]
pub fn capture_shortcut(ctx: Ctx, on: bool) {
    if on {
        ctx.unbind_hotkeys();
    } else {
        ctx.bind_hotkeys();
    }
}

#[tauri::command(async)]
pub fn microphones() -> Vec<Mic> {
    capture::list()
}

/// Streams the input level to the window for a few seconds, then plays no further role.
#[tauri::command(async)]
pub fn mic_test(app: AppHandle, ctx: Ctx, name: String, gain: f32) -> Result<String, MicError> {
    if ctx.recording() {
        return Err(MicError::Busy);
    }
    let level = app.clone();
    let sink = Sink { audio: Box::new(|_| {}), level: Box::new(move |l| drop(level.emit("mic-level", l))), lost: Box::new(|| {}) };
    let c = ctx.mic.start(&name, gain, sink)?;
    std::thread::sleep(Duration::from_secs(6));
    let _ = app.emit("mic-level", 0.0);
    Ok(c.device.clone())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRow {
    id: String,
    name: String,
    tier: &'static str,
    quant: &'static str,
    license: &'static str,
    license_url: &'static str,
    repo: &'static str,
    wer: Option<f32>,
    memory_mb: u64,
    bytes: u64,
    /// "sawt", another app's cache, or null when not installed.
    source: Option<String>,
    downloading: bool,
    /// Bytes on disk of a paused or interrupted download.
    partial: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    rows: Vec<ModelRow>,
    active: Option<String>,
    devices: Vec<Device>,
    total_ram_mb: u64,
}

#[tauri::command(async)]
pub fn models(ctx: Ctx, downloads: State<Downloads>) -> ModelList {
    let installed = ctx.engines.store.installed();
    let running = downloads.0.lock();
    let mut rows: Vec<ModelRow> = CATALOG
        .iter()
        .map(|s| {
            let have = installed.iter().find(|i| i.id == s.id);
            ModelRow {
                id: s.id.into(),
                name: s.name.into(),
                tier: s.tier,
                quant: s.quant,
                license: s.license,
                license_url: s.license_url,
                repo: s.repo,
                wer: Some(s.wer),
                memory_mb: s.memory_mb as u64,
                bytes: have.map_or(s.model.size + s.mmproj.size, |i| i.bytes),
                source: have.map(|i| i.source.clone()),
                downloading: running.contains_key(s.id),
                partial: if have.is_some() { 0 } else { ctx.engines.store.partial(s) },
            }
        })
        .collect();
    rows.extend(installed.iter().filter(|i| spec(&i.id).is_none()).map(|i| ModelRow {
        id: i.id.clone(),
        name: i.name.clone(),
        tier: "custom",
        quant: "",
        license: "",
        license_url: "",
        repo: "",
        wer: None,
        memory_mb: i.bytes / 1_000_000 + 400,
        bytes: i.bytes,
        source: Some(i.source.clone()),
        downloading: false,
        partial: 0,
    }));
    let settings = ctx.settings.read().clone();
    ModelList { rows, active: ctx.engines.plan(&settings).map(|p| p.model.id), devices: ctx.engines.devices(), total_ram_mb: memory().0 }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    done: u64,
    total: u64,
    speed: f64,
    /// running | done | paused | cancelled | network | disk | corrupt
    status: &'static str,
}

#[tauri::command]
pub fn download_model(app: AppHandle, ctx: Ctx, downloads: State<Downloads>, id: String) {
    let Some(s) = spec(&id) else { return };
    let control = Arc::new(Control::default());
    {
        let mut running = downloads.0.lock();
        if running.contains_key(&id) {
            return;
        }
        running.insert(id.clone(), control.clone());
    }
    let store = ctx.engines.store.clone();
    std::thread::spawn(move || {
        let total = s.model.size + s.mmproj.size;
        let send = |done, speed, status| drop(app.emit("download", Progress { id: id.clone(), done, total, speed, status }));
        let result = download::model(&store, s, &control.stop, |done, speed| send(done, speed, "running"));
        let discard = control.discard.load(Ordering::Relaxed) && result.is_err();
        if discard {
            store.discard(s);
        }
        app.state::<Downloads>().0.lock().remove(&id);
        let status = match result {
            Ok(()) => "done",
            Err(_) if discard => "cancelled",
            Err(DownloadError::Stopped) => "paused",
            Err(DownloadError::Network(_)) => "network",
            Err(DownloadError::Disk(_)) => "disk",
            Err(DownloadError::Corrupt) => "corrupt",
        };
        send(if status == "done" { total } else { store.partial(s) }, 0.0, status);
    });
}

#[tauri::command]
pub fn pause_download(downloads: State<Downloads>, id: String) {
    if let Some(c) = downloads.0.lock().get(&id) {
        c.stop.store(true, Ordering::Relaxed);
    }
}

/// Stops a download and deletes what it has received; works on paused ones too.
#[tauri::command(async)]
pub fn cancel_download(ctx: Ctx, downloads: State<Downloads>, id: String) {
    let running = downloads.0.lock();
    if let Some(c) = running.get(&id) {
        c.discard.store(true, Ordering::Relaxed);
        c.stop.store(true, Ordering::Relaxed);
    } else if let Some(s) = spec(&id) {
        ctx.engines.store.discard(s);
    }
}

#[tauri::command(async)]
pub fn delete_model(ctx: Ctx, id: String) -> Result<(), String> {
    if !ctx.recording() {
        ctx.engines.unload();
    }
    ctx.engines.store.delete(&id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn history(ctx: Ctx, query: String, limit: usize) -> Vec<Entry> {
    ctx.history.lock().search(&query, limit)
}

#[tauri::command]
pub fn saved(ctx: Ctx) -> Saved {
    ctx.saved.lock().totals.clone()
}

#[tauri::command(async)]
pub fn delete_history(ctx: Ctx, id: Option<u64>) -> Result<(), String> {
    let h = ctx.history.lock();
    match id {
        Some(id) => h.delete(id),
        None => h.clear(),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn copy_text(text: String) -> bool {
    insert::set_text(&text, false)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    app: Usage,
    engine: Usage,
    power: Power,
}

#[tauri::command(async)]
pub fn usage(ctx: Ctx, panel: State<Panel>) -> Live {
    let mut m = panel.0.lock();
    Live { app: m.read(&[std::process::id()]), engine: ctx.engines.pid().map(|p| m.read(&[p])).unwrap_or_default(), power: power() }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bench {
    model: String,
    device: String,
    load_ms: u64,
    first_ms: u64,
    short_ms: u64,
    long_ms: u64,
    audio_short_ms: u64,
    audio_long_ms: u64,
}

/// Real measurement with a bundled recording: cold load, first request, then warm requests.
#[tauri::command(async)]
pub fn benchmark(app: AppHandle, ctx: Ctx) -> Result<Bench, String> {
    if ctx.recording() {
        return Err("recording".into());
    }
    let settings = ctx.settings.read().clone();
    let plan = ctx.engines.plan(&settings).ok_or("no-model")?;
    let clip = app.path().resource_dir().map_err(|e| e.to_string())?.join("sample.wav");
    let long = sawt_core::audio::read_wav(&std::fs::read(clip).map_err(|e| e.to_string())?).ok_or("bad sample")?;
    let short = &long[..long.len().min(3 * sawt_core::RATE as usize)];
    ctx.engines.unload();
    ctx.engines.hold();
    let time = |pcm: &[f32]| -> Result<u64, String> {
        let e = ctx.engines.ensure(&plan)?;
        let t = Instant::now();
        e.transcribe(pcm, settings.asr_language().unwrap_or(sawt_core::listen::MIXED), "", None)?;
        Ok(t.elapsed().as_millis() as u64)
    };
    let load_ms = ctx.engines.ensure(&plan)?.load_ms;
    let first_ms = time(short)?;
    let short_ms = time(short)?.min(time(short)?);
    let long_ms = time(&long)?;
    ctx.engines.touch(&settings, plan.saving);
    let device = match ctx.engines.state() {
        EngineState::Ready { device, .. } => device,
        _ => String::new(),
    };
    let ms = |n: usize| (n / 16) as u64;
    Ok(Bench { model: plan.model.name, device, load_ms, first_ms, short_ms, long_ms, audio_short_ms: ms(short.len()), audio_long_ms: ms(long.len()) })
}

#[tauri::command(async)]
pub fn unload_engine(ctx: Ctx) {
    if !ctx.recording() {
        ctx.engines.unload();
    }
}

#[tauri::command(async)]
pub fn toggle_recording(ctx: Ctx) {
    if ctx.recording() {
        ctx.stop();
    } else {
        ctx.start();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Privacy {
    data_dir: PathBuf,
    models_dir: PathBuf,
    history_file: PathBuf,
    history_count: usize,
    history_bytes: u64,
    downloads_active: usize,
}

#[tauri::command(async)]
pub fn privacy(ctx: Ctx, downloads: State<Downloads>) -> Privacy {
    let file = ctx.data_dir.join("history.jsonl");
    Privacy {
        history_count: ctx.history.lock().all().len(),
        history_bytes: std::fs::metadata(&file).map_or(0, |m| m.len()),
        history_file: file,
        models_dir: ctx.engines.store.dir.clone(),
        data_dir: ctx.data_dir.clone(),
        downloads_active: downloads.0.lock().len(),
    }
}

/// Opens one of a fixed set of places; the window cannot ask for arbitrary paths or programs.
#[tauri::command(async)]
pub fn open_path(ctx: Ctx, what: String) {
    let target: std::ffi::OsString = match what.as_str() {
        "data" => ctx.data_dir.clone().into(),
        "models" => {
            let _ = std::fs::create_dir_all(&ctx.engines.store.dir);
            ctx.engines.store.dir.clone().into()
        }
        "mic-privacy" => "ms-settings:privacy-microphone".into(),
        id => match CATALOG.iter().find(|s| s.id == id) {
            Some(s) => s.license_url.into(),
            None => return,
        },
    };
    let _ = std::process::Command::new("explorer.exe").arg(target).spawn();
}

#[tauri::command(async)]
pub fn set_autostart(app: AppHandle, on: bool) -> bool {
    let a = app.autolaunch();
    let _ = if on { a.enable() } else { a.disable() };
    a.is_enabled().unwrap_or(false)
}
