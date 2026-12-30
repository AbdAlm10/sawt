#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod commands;
mod engines;
mod say;
mod win;

use app::App;
use engines::Engines;
use sawt_core::models::Store;
use sawt_core::settings::Settings;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use win::hotkey::{Hotkeys, Trigger};
use win::keyboard::Keyboard;
use win::widget::Widget;

/// Timestamps for end-to-end tests; compiles to nothing in the shipped build.
pub fn trace(what: &str) {
    if cfg!(feature = "test-hooks") && std::env::var_os("SAWT_TRACE").is_some() {
        eprintln!("[{}] {what}", sawt_core::now_ms() % 10_000_000);
    }
}

/// Opens the settings window, creating it if needed. Closing it destroys the web view, so its memory
/// is only used while the window is actually on screen.
pub fn show_main(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        // Window creation has to leave the event handler first (WebView2 deadlocks otherwise).
        std::thread::spawn(move || {
            let ground = app.try_state::<Arc<App>>().and_then(|a| u32::from_str_radix(&a.settings.read().colors().ground[1..], 16).ok()).unwrap_or(0x0b1113);
            let ground = tauri::window::Color((ground >> 16) as u8, (ground >> 8) as u8, ground as u8, 255);
            let r = WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into()))
                .title("SAWT صوت")
                .inner_size(1040.0, 700.0)
                .min_inner_size(820.0, 560.0)
                .decorations(false)
                .shadow(true)
                .center()
                .background_color(ground)
                .build();
            if let Err(e) = r {
                eprintln!("cannot open window: {e}");
            }
        });
    });
}

/// The engine ships next to the app; SAWT_ENGINE overrides it during development.
fn engine_path(app: &AppHandle) -> PathBuf {
    std::env::var_os("SAWT_ENGINE").map(PathBuf::from).unwrap_or_else(|| {
        app.path().resource_dir().unwrap_or_default().join("engine").join("llama-server.exe")
    })
}

/// A folder named "data" beside the executable makes the installation portable.
fn data_dir(app: &AppHandle) -> PathBuf {
    let portable = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("data"))).filter(|p| p.is_dir());
    portable.or_else(|| app.path().app_local_data_dir().ok()).unwrap_or_else(|| PathBuf::from("data"))
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let dir = data_dir(&handle);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::load(&dir.join("settings.json"));
    let ar = settings.ui_lang == "ar";

    let emitter = handle.clone();
    let engines = Engines::new(engine_path(&handle), Store::new(dir.join("models")), move |s| drop(emitter.emit("engine", s)));

    // Widget and shortcuts call back into the controller, which is created right after them.
    let slot: Arc<OnceLock<Arc<App>>> = Arc::default();
    let widget = {
        let slot = slot.clone();
        Widget::start(move |e| {
            if let Some(a) = slot.get().cloned() {
                std::thread::spawn(move || a.on_widget(e));
            }
        })
    };
    let state = App::new(handle.clone(), settings, dir, engines, widget);
    let _ = slot.set(state.clone());
    let me = state.clone();
    let _ = state.hotkeys.set(Hotkeys::start(move |t| {
        let me = me.clone();
        // Never block the shortcut thread: a release may already be on its way.
        std::thread::spawn(move || me.on_trigger(t));
    }));
    let me = state.clone();
    let _ = state.keyboard.set(Keyboard::start(move |a| {
        // Windows drops hooks that answer slowly: hand over and return at once.
        let me = me.clone();
        std::thread::spawn(move || me.on_trigger(Trigger::Down(a)));
    }));
    state.bind_hotkeys();
    state.mic.prepare(&state.settings.read().microphone);
    let days = state.settings.read().history_days;
    let _ = state.history.lock().prune(days);
    app.manage(state.clone());
    app.manage(commands::Downloads::default());
    app.manage(commands::Panel::default());

    let item = |id: &str, key: &str| MenuItem::with_id(app, id, say::say(ar, key), true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "tray-open")?, &item("talk", "tray-talk")?, &item("quit", "tray-quit")?])?;
    let talk = state.clone();
    TrayIconBuilder::with_id("tray")
        .icon(app.default_window_icon().cloned().ok_or("missing icon")?)
        .tooltip("SAWT صوت")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "talk" if talk.recording() => talk.stop(),
            "talk" => talk.start(),
            _ => app.exit(0),
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    let quiet = std::env::args().any(|a| a == "--hidden");
    if !quiet || !state.settings.read().onboarded {
        show_main(&handle);
    }
    Ok(())
}

fn main() {
    let mut builder = tauri::Builder::default();
    // Test builds run next to an installed SAWT.
    if !cfg!(feature = "test-hooks") {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)));
    }
    builder
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::boot,
            commands::save_settings,
            commands::colors,
            commands::widget_demo,
            commands::capture_shortcut,
            commands::microphones,
            commands::mic_test,
            commands::models,
            commands::download_model,
            commands::pause_download,
            commands::cancel_download,
            commands::delete_model,
            commands::history,
            commands::saved,
            commands::delete_history,
            commands::copy_text,
            commands::usage,
            commands::benchmark,
            commands::unload_engine,
            commands::toggle_recording,
            commands::privacy,
            commands::open_path,
            commands::set_autostart,
        ])
        .build(tauri::generate_context!())
        .expect("SAWT could not start")
        .run(|app, e| match e {
            // Closing the window is not quitting: the shortcut keeps working from the tray.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            RunEvent::Exit => {
                if let Some(a) = app.try_state::<Arc<App>>() {
                    a.cancel();
                    a.engines.unload();
                }
            }
            _ => {}
        });
}
