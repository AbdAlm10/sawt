//! The controller: turns shortcut presses into recordings and recordings into inserted text.
use crate::capture::{Capture, MicError, Microphone, Sink};
use crate::engines::{EngineState, Engines, Plan};
use crate::say::say;
use crate::win::hotkey::{self, Action, Hotkeys, Trigger};
use crate::win::insert::{self, InsertError, Target};
use crate::win::keyboard::{Keyboard, Rules};
use crate::win::widget::{Phase, Widget, WidgetEvent};
use parking_lot::{Condvar, Mutex, RwLock};
use sawt_core::history::{Entry, History};
use sawt_core::engine::Engine;
use sawt_core::listen::{Listener, Source};
use sawt_core::pipeline::{self, Event, Msg, Options, Outcome};
use sawt_core::saved::{self, Saved, Store as SavedStore};
use sawt_core::settings::Settings;
use sawt_core::text::{self, TextMode};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Anything held longer than this is hold-to-talk; shorter is a tap that toggles.
const TAP: Duration = Duration::from_millis(400);
/// People stop the recording on their last syllable, so keep listening this long after the last sound.
const TAIL_MS: u64 = 110;
/// Finishing normally takes a blink. Only when it does not is the widget brought back.
const PATIENCE: Duration = Duration::from_millis(450);

pub struct App {
    pub handle: AppHandle,
    pub settings: RwLock<Settings>,
    pub settings_path: PathBuf,
    pub data_dir: PathBuf,
    pub history: Mutex<History>,
    pub saved: Mutex<SavedStore>,
    pub engines: Arc<Engines>,
    pub widget: Widget,
    pub mic: Arc<Microphone>,
    pub hotkeys: OnceLock<Hotkeys>,
    pub keyboard: OnceLock<Keyboard>,
    /// The recording in progress. It leaves this slot the moment it is stopped or cancelled, so the
    /// next press always starts a new one, even while earlier speech is still being transcribed.
    session: Mutex<Option<Session>>,
    /// Newest recording: the only one allowed to drive the widget.
    front: AtomicU64,
    latest: Mutex<Option<Arc<AtomicBool>>>,
    /// Number of finished recordings; texts are inserted strictly in the order they were spoken.
    finished: Mutex<u64>,
    turn: Condvar,
    /// Shortcuts that are invalid or already owned by another program.
    pub conflicts: Mutex<Vec<String>>,
    pub last: Mutex<Option<Stats>>,
}

struct Session {
    id: u64,
    capture: Capture,
    tx: Sender<Msg>,
    target: Destination,
    /// When the voice was last heard (ms since the epoch).
    last_sound: Arc<AtomicU64>,
}

/// Where the text goes: the window recording started in, unless Enter picks another one.
type Destination = Arc<Mutex<Option<Target>>>;

/// What a session thread needs to know; fixed when recording starts.
struct Job {
    id: u64,
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    settings: Settings,
    target: Destination,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub audio_ms: u64,
    pub latency_ms: u64,
    pub busy_ms: u64,
    pub model: String,
    pub device: String,
}

/// The engine a recording was planned for, restarted when it dies.
struct Planned<'a> {
    engines: &'a Engines,
    plan: &'a Plan,
}

impl Source for Planned<'_> {
    fn engine(&self) -> Result<Arc<Engine>, String> {
        self.engines.ensure(self.plan)
    }
    fn broken(&self, e: &Arc<Engine>) {
        self.engines.discard(e);
    }
}

impl App {
    pub fn new(handle: AppHandle, settings: Settings, data_dir: PathBuf, engines: Arc<Engines>, widget: Widget) -> Arc<Self> {
        let history = History::new(data_dir.join("history.jsonl"));
        let saved = SavedStore::load(saved::path_in(&data_dir), &history);
        Arc::new(Self {
            handle,
            settings: RwLock::new(settings),
            settings_path: data_dir.join("settings.json"),
            history: Mutex::new(history),
            saved: Mutex::new(saved),
            data_dir,
            engines,
            widget,
            mic: Microphone::new(),
            hotkeys: OnceLock::new(),
            keyboard: OnceLock::new(),
            session: Mutex::new(None),
            front: AtomicU64::new(0),
            latest: Mutex::new(None),
            finished: Mutex::new(0),
            turn: Condvar::new(),
            conflicts: Mutex::default(),
            last: Mutex::new(None),
        })
    }

    pub fn on_trigger(self: &Arc<Self>, t: Trigger) {
        crate::trace(&format!("trigger {t:?}"));
        let mode = self.settings.read().hotkey_mode.clone();
        match t {
            Trigger::Down(Action::Talk) => {
                if !self.recording() {
                    self.start();
                } else if mode == "toggle" || mode == "smart" || self.settings.read().submit_key.is_empty() {
                    self.stop();
                }
            }
            Trigger::Up(held) if mode == "hold" || (mode == "smart" && held > TAP) => self.stop(),
            Trigger::Up(_) => {}
            Trigger::Down(Action::Cancel) => self.cancel(),
            Trigger::Down(Action::Submit) => {
                // An explicit "put it here": the window in front now wins over where recording began.
                if let (Some(s), Some(t)) = (self.session.lock().as_ref(), insert::target()) {
                    *s.target.lock() = Some(t);
                }
                self.stop();
            }
            Trigger::Down(Action::Open) => crate::show_main(&self.handle),
            Trigger::Down(Action::Mode) => self.cycle_mode(),
        }
    }

    pub fn on_widget(self: &Arc<Self>, e: WidgetEvent) {
        crate::trace(&format!("widget {e:?}"));
        match e {
            WidgetEvent::Stop => self.stop(),
            WidgetEvent::Cancel => self.cancel(),
            WidgetEvent::Moved(x, y) => {
                self.settings.write().widget_pos = Some((x, y));
                self.save();
            }
        }
    }

    pub fn save(&self) {
        let s = self.settings.read().clone();
        let _ = s.save(&self.settings_path);
        let _ = self.handle.emit("settings", &s);
    }

    fn cycle_mode(&self) {
        let (mode, ar) = {
            let mut s = self.settings.write();
            s.text_mode = match s.text_mode {
                TextMode::Raw => TextMode::Clean,
                TextMode::Clean => TextMode::Smart,
                TextMode::Smart => TextMode::Raw,
            };
            (s.text_mode, s.ui_lang == "ar")
        };
        self.save();
        if !self.recording() {
            let key = match mode {
                TextMode::Raw => "mode-raw",
                TextMode::Clean => "mode-clean",
                TextMode::Smart => "mode-smart",
            };
            self.note(Phase::Notice, say(ar, key));
        }
    }

    /// Shows the widget with an imaginary voice, so its look can be judged in place.
    pub fn demo(self: &Arc<Self>) {
        if self.recording() {
            return;
        }
        let s = self.settings.read().clone();
        let ar = s.ui_lang == "ar";
        self.widget.update(|v| {
            v.style(&s, insert::target().map_or(0, |t| t.hwnd));
            (v.loading, v.hearing) = (false, true);
            (v.committed, v.live) = (say(ar, "demo").into(), String::new());
            v.phase = Phase::Listening;
        });
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(5) && !self.recording() {
            self.widget.level(sawt_core::wave::sample_level(t.elapsed().as_secs_f32()));
            std::thread::sleep(Duration::from_millis(16));
        }
        if !self.recording() {
            self.widget.update(|v| v.phase = Phase::Hidden);
        }
    }

    fn note(&self, phase: Phase, text: &str) {
        let s = self.settings.read().clone();
        let anchor = insert::target().map_or(0, |t| t.hwnd);
        self.widget.update(|v| {
            v.style(&s, anchor);
            // Passing through Hidden restarts the timer when two notes follow each other.
            v.phase = Phase::Hidden;
            v.note = text.into();
        });
        self.widget.update(|v| v.phase = phase);
    }

    /// Shows progress of recording `id`, unless a newer one has taken over the widget.
    fn show(&self, id: u64, phase: Phase) {
        if self.front.load(Ordering::Relaxed) != id {
            return;
        }
        self.widget.update(|v| v.phase = phase);
        let name = match phase {
            Phase::Listening => "listening",
            Phase::Processing => "processing",
            _ => "idle",
        };
        let _ = self.handle.emit("phase", name);
    }

    fn tell(&self, id: u64, phase: Phase, text: &str) {
        if self.front.load(Ordering::Relaxed) == id {
            self.note(phase, text);
            let _ = self.handle.emit("phase", "idle");
        }
    }

    pub fn recording(&self) -> bool {
        self.session.lock().is_some()
    }

    pub fn start(self: &Arc<Self>) {
        let mut slot = self.session.lock();
        if slot.is_some() {
            return;
        }
        let settings = self.settings.read().clone();
        let ar = settings.ui_lang == "ar";
        let target = insert::target();
        let (tx, rx) = channel();
        let (cancel, lost) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));

        // The widget answers the key press at once; its dot fills in when the microphone is truly live.
        self.widget.update(|v| {
            v.style(&settings, target.as_ref().map_or(0, |t| t.hwnd));
            v.committed.clear();
            v.live.clear();
            (v.loading, v.hearing) = (true, false);
            v.phase = Phase::Listening;
        });
        let (audio, widget, me, gone) = (tx.clone(), self.widget.clone(), Arc::downgrade(self), lost.clone());
        let mut first = true;
        let last_sound = Arc::new(AtomicU64::new(0));
        let (sound, mut loudest) = (last_sound.clone(), 0.0f32);
        let sink = Sink {
            audio: Box::new(move |a| drop(audio.send(Msg::Audio(a)))),
            level: Box::new(move |l| {
                if std::mem::take(&mut first) {
                    crate::trace("first audio");
                    widget.update(|v| v.hearing = true);
                }
                // Within ~15 dB of the loudest moment counts as voice; the rest is the room.
                loudest = loudest.max(l);
                if l > 0.12 && l > loudest - 0.3 {
                    sound.store(sawt_core::now_ms(), Ordering::Relaxed);
                }
                widget.level(l)
            }),
            lost: Box::new(move || {
                gone.store(true, Ordering::Relaxed);
                if let Some(me) = me.upgrade() {
                    // Stopping joins the audio thread, which is the one calling us.
                    std::thread::spawn(move || me.stop());
                }
            }),
        };
        let capture = match self.mic.start(&settings.microphone, settings.mic_gain, sink) {
            Ok(c) => c,
            Err(e) => {
                let key = match e {
                    MicError::NotFound => "mic-missing",
                    MicError::Denied => "mic-denied",
                    MicError::Busy => "mic-busy",
                    MicError::Failed => "mic-failed",
                };
                return self.note(Phase::Error, say(ar, key));
            }
        };
        let id = self.front.load(Ordering::Relaxed) + 1;
        self.front.store(id, Ordering::Relaxed);
        *self.latest.lock() = Some(cancel.clone());
        let target: Destination = Arc::new(Mutex::new(target));
        *slot = Some(Session { id, capture, tx, target: target.clone(), last_sound });
        self.capture_keys(&settings);
        drop(slot);
        self.show(id, Phase::Listening);
        self.engines.hold();
        let me = self.clone();
        let job = Job { id, rx, cancel, lost, settings, target };
        std::thread::Builder::new().name("session".into()).spawn(move || me.session(job)).expect("session thread");
    }

    /// The cancel and submit keys belong to SAWT only while there is something to cancel or submit.
    fn claim(&self, a: Action, on: bool) {
        let Some(h) = self.hotkeys.get() else { return };
        let s = self.settings.read();
        let name = if a == Action::Cancel { &s.cancel_key } else { &s.submit_key };
        h.temporary(a, if on { hotkey::parse_any(name) } else { None });
    }

    /// From now until the text is written (or cancelled) no key reaches the application behind.
    fn capture_keys(&self, s: &Settings) {
        self.claim(Action::Cancel, true);
        self.claim(Action::Submit, true);
        if let Some(k) = self.keyboard.get().filter(|_| s.capture_keys) {
            k.capture(Rules {
                cancel: hotkey::parse_any(&s.cancel_key),
                submit: hotkey::parse_any(&s.submit_key),
                pass: [&s.hotkey, &s.open_hotkey, &s.mode_hotkey].into_iter().filter_map(|k| hotkey::parse(k)).collect(),
            });
        }
    }

    fn release_keys(&self) {
        if let Some(k) = self.keyboard.get() {
            k.release();
        }
        self.claim(Action::Submit, false);
        self.claim(Action::Cancel, false);
    }

    pub fn stop(self: &Arc<Self>) {
        let Some(s) = self.session.lock().take() else { return };
        let asked = Instant::now();
        // Gone at once: the user is done talking. The keys stay ours until the text has landed, so an
        // impatient second Enter cannot press something in the application.
        self.show(s.id, Phase::Hidden);
        let me = self.clone();
        std::thread::spawn(move || {
            let quiet = sawt_core::now_ms().saturating_sub(s.last_sound.load(Ordering::Relaxed));
            std::thread::sleep(Duration::from_millis(TAIL_MS.saturating_sub(quiet)));
            drop(s.capture);
            let _ = s.tx.send(Msg::Finish(asked));
            let mut done = me.finished.lock();
            let slow = me.turn.wait_while_for(&mut done, |d| *d < s.id, PATIENCE).timed_out();
            drop(done);
            if slow {
                me.show(s.id, Phase::Processing);
            }
        });
    }

    /// Discards the current recording, or the newest one that is still being transcribed.
    pub fn cancel(self: &Arc<Self>) {
        let session = self.session.lock().take();
        if let Some(flag) = self.latest.lock().take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.release_keys();
        self.show(self.front.load(Ordering::Relaxed), Phase::Hidden);
        if let Some(s) = session {
            std::thread::spawn(move || {
                drop(s.capture);
                let _ = s.tx.send(Msg::Finish(Instant::now()));
            });
        }
    }

    fn session(self: Arc<Self>, job: Job) {
        self.transcribe(&job);
        // Whatever happened above, the next recording's turn must come.
        *self.finished.lock() = job.id;
        self.turn.notify_all();
        if self.front.load(Ordering::Relaxed) == job.id {
            self.latest.lock().take();
            self.release_keys();
        }
    }

    fn transcribe(self: &Arc<Self>, job: &Job) {
        let s = &job.settings;
        let Some(plan) = self.engines.plan(s) else {
            self.cancel();
            self.wait_turn(job.id);
            self.tell(job.id, Phase::Error, say(s.ui_lang == "ar", "no-model"));
            return crate::show_main(&self.handle);
        };
        // Load the engine while the first words are being spoken.
        let warm = {
            let (me, plan) = (self.clone(), plan.clone());
            std::thread::spawn(move || {
                let _ = me.engines.ensure(&plan);
                me.widget.update(|v| v.loading = false);
            })
        };
        let source = Planned { engines: &self.engines, plan: &plan };
        let asr = Listener::new(&source, s.asr_language(), text::context(&s.dictionary));
        // On battery, provisional passes are the first thing to go.
        let opt = Options { mode: s.text_mode, dictionary: s.dictionary.clone(), live: s.live_preview && !plan.saving };
        // While a hold-to-talk key is down, typed text would combine with it.
        let live_insert = s.live_insert && matches!(s.hotkey_mode.as_str(), "toggle" | "enter");
        let mut inserted = String::new();
        let mut blocked = None;
        let out = pipeline::run(&job.rx, &asr, &opt, &job.cancel, |e| match e {
            Event::Text { committed, live } => {
                if self.front.load(Ordering::Relaxed) == job.id {
                    self.widget.update(|v| (v.committed, v.live) = (committed, live));
                }
            }
            Event::Segment(t) if live_insert && blocked.is_none() => {
                self.wait_turn(job.id);
                let gap = if inserted.is_empty() || inserted.ends_with('\n') { "" } else { " " };
                let t = format!("{gap}{t}");
                match put(&t, &job.target.lock().clone(), s) {
                    Ok(()) => inserted.push_str(&t),
                    Err(e) => blocked = Some(e),
                }
            }
            Event::Segment(_) => {}
        });
        let _ = warm.join();
        if !self.recording() {
            self.engines.touch(s, plan.saving);
        }
        self.wait_turn(job.id);
        if !job.cancel.load(Ordering::Relaxed) {
            self.finish(out, job, &plan, &inserted, blocked);
        }
    }

    fn wait_turn(&self, id: u64) {
        let mut done = self.finished.lock();
        while *done + 1 < id {
            self.turn.wait(&mut done);
        }
    }

    fn finish(&self, out: Outcome, job: &Job, plan: &Plan, inserted: &str, blocked: Option<InsertError>) {
        crate::trace(&format!("result latency={} audio={} busy={} error={:?} text={}", out.latency_ms, out.audio_ms, out.busy_ms, out.error, out.text));
        let (s, target, id) = (&job.settings, &job.target.lock().clone(), job.id);
        let ar = s.ui_lang == "ar";
        if let Some(e) = &out.error {
            let _ = self.handle.emit("failure", e);
        }
        if out.text.is_empty() {
            return match out.error {
                Some(_) => self.tell(id, Phase::Error, say(ar, "engine")),
                None => self.tell(id, Phase::Notice, say(ar, "nothing")),
            };
        }
        // Save before inserting: whatever the target application does, the words are not lost.
        let entry = Entry {
            id: sawt_core::now_ms(),
            text: out.text.clone(),
            app: target.as_ref().map(|t| t.app.clone()).unwrap_or_default(),
            audio_ms: out.audio_ms,
            latency_ms: out.latency_ms,
            model: plan.model.name.clone(),
        };
        if s.history {
            let _ = self.history.lock().add(&entry);
            let _ = self.handle.emit("history", &entry);
        }
        // Count even when history is off: the words were still spoken instead of typed.
        let saved: Saved = self.saved.lock().add(&out.text, out.audio_ms);
        let _ = self.handle.emit("saved", &saved);
        let device = match self.engines.state() {
            EngineState::Ready { device, .. } => device,
            _ => String::new(),
        };
        let stats = Stats { audio_ms: out.audio_ms, latency_ms: out.latency_ms, busy_ms: out.busy_ms, model: entry.model, device };
        let _ = self.handle.emit("stats", &stats);
        *self.last.lock() = Some(stats);

        let error = if inserted.is_empty() && blocked.is_none() {
            let gap = if s.trailing_space && !out.text.ends_with('\n') { " " } else { "" };
            put(&format!("{}{gap}", out.text), target, s).err()
        } else {
            blocked
        };
        crate::trace(&format!("inserted error={error:?} meant for {target:?}, now in front {:?}", insert::target()));
        match error {
            Some(e) => {
                // With live insertion, only the part that did not arrive is worth pasting.
                insert::set_text(out.text.strip_prefix(inserted).unwrap_or(&out.text).trim_start(), false);
                let key = match e {
                    InsertError::Elevated => "elevated",
                    InsertError::Blocked => "blocked",
                    InsertError::WindowChanged | InsertError::NoWindow => "changed",
                };
                self.tell(id, Phase::Notice, say(ar, key));
            }
            None if job.lost.load(Ordering::Relaxed) => self.tell(id, Phase::Notice, say(ar, "mic-lost")),
            None if out.error.is_some() => self.tell(id, Phase::Error, say(ar, "engine")),
            // The text appearing at the cursor is the confirmation.
            None => self.show(id, Phase::Hidden),
        }
    }

    /// Registers every configured shortcut and remembers which ones are unusable.
    pub fn bind_hotkeys(&self) {
        let s = self.settings.read().clone();
        let names = [(Action::Talk, "hotkey", &s.hotkey), (Action::Open, "openHotkey", &s.open_hotkey), (Action::Mode, "modeHotkey", &s.mode_hotkey)];
        let mut bad: Vec<String> = Vec::new();
        let mut list = Vec::new();
        for (a, id, text) in names {
            match hotkey::parse(text) {
                Some(c) => list.push((a, c)),
                None if !text.is_empty() => bad.push(id.into()),
                None => {}
            }
        }
        for (id, key, others) in [("cancelKey", &s.cancel_key, [&s.hotkey, &s.submit_key]), ("submitKey", &s.submit_key, [&s.hotkey, &s.cancel_key])] {
            if !key.is_empty() && (hotkey::parse_any(key).is_none() || others.contains(&key)) {
                bad.push(id.into());
            }
        }
        if let Some(h) = self.hotkeys.get() {
            for a in h.set(list) {
                bad.extend(names.iter().find(|n| n.0 == a).map(|n| n.1.to_string()));
            }
        }
        *self.conflicts.lock() = bad.clone();
        let _ = self.handle.emit("conflicts", bad);
    }

    /// Shortcuts must reach the settings window while the user is recording a new one.
    pub fn unbind_hotkeys(&self) {
        if let Some(h) = self.hotkeys.get() {
            h.set(vec![]);
        }
    }
}

fn put(t: &str, target: &Option<Target>, s: &Settings) -> Result<(), InsertError> {
    insert::insert(t, target.as_ref().ok_or(InsertError::NoWindow)?, &s.insert_method)
}
