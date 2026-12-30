//! Decides which model runs where, keeps the engine warm while it is useful, and lets go of it after.
use crate::win::system::{self, WinHost};
use parking_lot::{Condvar, Mutex};
use sawt_core::engine::{devices, Device, Engine, EngineConfig};
use sawt_core::models::{spec, Installed, Store};
use sawt_core::settings::Settings;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EngineState {
    Unloaded,
    Loading { model: String, device: String },
    Ready { model: String, device: String, load_ms: u64 },
    Failed { error: String },
}

/// What to run, fixed at the start of a recording so nothing switches in the middle of it.
#[derive(Clone)]
pub struct Plan {
    pub model: Installed,
    /// Devices to try in order; `None` is the CPU.
    pub devices: Vec<Option<String>>,
    pub threads: usize,
    /// On battery with the saver enabled.
    pub saving: bool,
}

pub struct Engines {
    pub store: Store,
    exe: PathBuf,
    host: WinHost,
    known: Mutex<Option<Vec<Device>>>,
    current: Mutex<Option<Arc<Engine>>>,
    state: Mutex<EngineState>,
    /// Devices that failed since the app started, so we do not run into the same wall every time.
    broken: Mutex<Vec<String>>,
    deadline: Mutex<Option<Instant>>,
    timer: Condvar,
    abort: AtomicBool,
    notify: Box<dyn Fn(&EngineState) + Send + Sync>,
}

impl Engines {
    pub fn new(exe: PathBuf, store: Store, notify: impl Fn(&EngineState) + Send + Sync + 'static) -> Arc<Self> {
        let me = Arc::new(Self {
            store,
            exe,
            host: WinHost(system::Job::new()),
            known: Mutex::new(None),
            current: Mutex::new(None),
            state: Mutex::new(EngineState::Unloaded),
            broken: Mutex::default(),
            deadline: Mutex::new(None),
            timer: Condvar::new(),
            abort: AtomicBool::new(false),
            notify: Box::new(notify),
        });
        let timer = me.clone();
        std::thread::Builder::new().name("engine-timer".into()).spawn(move || timer.watch()).expect("timer thread");
        me
    }

    /// Parked without a single wake-up until an engine is waiting to be unloaded.
    fn watch(&self) {
        let mut d = self.deadline.lock();
        loop {
            match *d {
                None => self.timer.wait(&mut d),
                Some(at) if Instant::now() >= at => {
                    *d = None;
                    drop(d);
                    self.unload();
                    d = self.deadline.lock();
                }
                Some(at) => {
                    self.timer.wait_until(&mut d, at);
                }
            }
        }
    }

    pub fn state(&self) -> EngineState {
        self.state.lock().clone()
    }

    fn set(&self, s: EngineState) {
        *self.state.lock() = s.clone();
        (self.notify)(&s);
    }

    /// Listing devices initialises the graphics driver, so it happens once and only when needed.
    pub fn devices(&self) -> Vec<Device> {
        self.known.lock().get_or_insert_with(|| devices(&self.exe, &self.host)).clone()
    }

    pub fn plan(&self, s: &Settings) -> Option<Plan> {
        let saving = system::power().on_battery && s.battery_saver;
        let broken = self.broken.lock().clone();
        let mut gpus = self.devices();
        gpus.retain(|d| !broken.contains(&d.id));
        gpus.sort_by_key(|d| d.integrated);

        let installed = self.store.installed();
        let find = |id: &str| installed.iter().find(|i| i.id == id).cloned();
        let wanted = if saving && !s.battery_model.is_empty() { &s.battery_model } else { &s.model };
        let model = find(wanted).or_else(|| {
            // Automatic: the most accurate model this machine can run without making the user wait.
            let strong = s.device != "cpu" && gpus.iter().any(|d| !d.integrated && d.total_mb >= 3500);
            let order: &[&str] = if strong {
                &["audar-turbo-q8", "audar-turbo-q4", "audar-flash-q8", "audar-flash-q4", "qwen3-asr-1.7b", "qwen3-asr-0.6b"]
            } else {
                &["audar-flash-q4", "audar-flash-q8", "qwen3-asr-0.6b", "audar-turbo-q4", "qwen3-asr-1.7b", "audar-turbo-q8"]
            };
            order.iter().find_map(|id| find(id)).or_else(|| installed.first().cloned())
        })?;

        let need = spec(&model.id).map_or(model.bytes / 1_000_000 + 400, |s| s.memory_mb as u64);
        let mut devices: Vec<Option<String>> = match s.device.as_str() {
            "cpu" => vec![],
            "auto" => gpus.iter().filter(|d| d.total_mb > need).map(|d| Some(d.id.clone())).collect(),
            id => gpus.iter().filter(|d| d.id == id).chain(gpus.iter().filter(|d| d.id != id)).map(|d| Some(d.id.clone())).collect(),
        };
        // The CPU always works, so it is always the last resort.
        devices.push(None);
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let threads = match s.threads {
            0 if saving => (cores / 4).clamp(2, 4),
            0 => (cores / 2).clamp(2, 8),
            n => n.min(cores),
        };
        Some(Plan { model, devices, threads, saving })
    }

    /// Returns a running engine for the plan, starting one if needed. Safe to call from many threads.
    pub fn ensure(&self, plan: &Plan) -> Result<Arc<Engine>, String> {
        let mut cur = self.current.lock();
        if let Some(e) = cur.as_ref() {
            if e.config.model == plan.model.model && plan.devices.contains(&e.config.device) && e.alive() {
                return Ok(e.clone());
            }
            *cur = None;
        }
        self.abort.store(false, Ordering::Relaxed);
        let mut error = String::new();
        for device in &plan.devices {
            let name = |id: &String| self.devices().into_iter().find(|d| d.id == *id).map(|d| d.name);
            let label = device.as_ref().and_then(name).unwrap_or_else(|| "CPU".into());
            self.set(EngineState::Loading { model: plan.model.name.clone(), device: label.clone() });
            let config = EngineConfig {
                exe: self.exe.clone(),
                model: plan.model.model.clone(),
                mmproj: plan.model.mmproj.clone(),
                device: device.clone(),
                threads: plan.threads,
            };
            match Engine::start(config, &self.host, &|| self.abort.load(Ordering::Relaxed)) {
                Ok(e) => {
                    crate::trace(&format!("engine ready on {label} in {} ms", e.load_ms));
                    self.set(EngineState::Ready { model: plan.model.name.clone(), device: label, load_ms: e.load_ms });
                    let e = Arc::new(e);
                    *cur = Some(e.clone());
                    return Ok(e);
                }
                Err(e) if e == "cancelled" => {
                    self.set(EngineState::Unloaded);
                    return Err(e);
                }
                Err(e) => {
                    crate::trace(&format!("engine failed on {label}: {e}"));
                    error = e;
                    self.broken.lock().extend(device.clone());
                }
            }
        }
        self.set(EngineState::Failed { error: error.clone() });
        Err(error)
    }

    /// (Re)starts the countdown to unloading.
    pub fn touch(&self, s: &Settings, saving: bool) {
        let minutes = match s.unload_minutes {
            m if m < 0 => None,
            0 => Some(if saving { 1 } else { 5 }),
            m => Some(m as u64),
        };
        *self.deadline.lock() = minutes.map(|m| Instant::now() + Duration::from_secs(m * 60));
        self.timer.notify_all();
    }

    /// Called when a recording starts: the engine must not disappear underneath it.
    pub fn hold(&self) {
        *self.deadline.lock() = None;
        self.timer.notify_all();
    }

    pub fn unload(&self) {
        self.abort.store(true, Ordering::Relaxed);
        if self.current.lock().take().is_some() {
            self.set(EngineState::Unloaded);
        }
    }

    /// The engine stopped answering: drop it so the next `ensure` starts a fresh one.
    pub fn discard(&self, bad: &Arc<Engine>) {
        let mut cur = self.current.lock();
        if cur.as_ref().is_some_and(|c| Arc::ptr_eq(c, bad)) {
            *cur = None;
            self.set(EngineState::Unloaded);
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.current.try_lock()?.as_ref().map(|e| e.pid())
    }

    /// Give previously failing devices another chance (after a settings or driver change).
    pub fn reset(&self) {
        self.broken.lock().clear();
        *self.known.lock() = None;
    }
}
