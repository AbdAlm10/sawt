use crate::text::{DictEntry, TextMode};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Raised when an old default has to change for existing users.
    pub version: u32,
    pub onboarded: bool,
    pub ui_lang: String,
    /// dark | light
    pub theme: String,
    /// A preset from `theme::PRESETS`, or "custom" with the colour in `accent`.
    pub palette: String,
    pub accent: String,
    /// One of `wave::STYLES`.
    pub wave: String,
    pub hotkey: String,
    pub open_hotkey: String,
    pub mode_hotkey: String,
    /// Single keys that act only while recording; empty turns them off.
    pub cancel_key: String,
    pub submit_key: String,
    /// While the widget is open, no key reaches the application behind it.
    pub capture_keys: bool,
    /// enter (the shortcut only starts; the submit key finishes) | smart (tap toggles, hold talks) | toggle | hold
    pub hotkey_mode: String,
    pub microphone: String,
    pub mic_gain: f32,
    /// auto | ar | en. Auto decides per segment, see `listen`.
    pub language: String,
    pub text_mode: TextMode,
    pub dictionary: Vec<DictEntry>,
    pub trailing_space: bool,
    /// auto | type | paste
    pub insert_method: String,
    pub live_insert: bool,
    pub live_preview: bool,
    /// Model id, or "auto".
    pub model: String,
    pub battery_model: String,
    /// auto | cpu | device id
    pub device: String,
    /// 0 = automatic
    pub threads: usize,
    /// Minutes until the engine is unloaded; 0 = automatic, -1 = keep loaded.
    pub unload_minutes: i32,
    pub battery_saver: bool,
    pub history: bool,
    pub history_days: u32,
    pub widget_style: String,
    pub widget_pos: Option<(i32, i32)>,
    pub sounds: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 0,
            onboarded: false,
            ui_lang: "ar".into(),
            theme: "dark".into(),
            palette: "qashani".into(),
            accent: "#3ccfc0".into(),
            wave: "silk".into(),
            hotkey: "Ctrl+Shift+Space".into(),
            open_hotkey: String::new(),
            mode_hotkey: String::new(),
            cancel_key: "Esc".into(),
            submit_key: "Enter".into(),
            capture_keys: true,
            hotkey_mode: "enter".into(),
            microphone: String::new(),
            mic_gain: 1.0,
            language: "auto".into(),
            text_mode: TextMode::Clean,
            dictionary: Vec::new(),
            trailing_space: true,
            insert_method: "auto".into(),
            live_insert: false,
            live_preview: true,
            model: "auto".into(),
            battery_model: String::new(),
            device: "auto".into(),
            threads: 0,
            unload_minutes: 0,
            battery_saver: true,
            history: true,
            history_days: 30,
            widget_style: "full".into(),
            widget_pos: None,
            sounds: true,
        }
    }
}

impl Settings {
    /// A damaged file is kept aside, never silently destroyed.
    pub fn load(path: &Path) -> Self {
        let Ok(s) = std::fs::read_to_string(path) else { return Self { version: 1, ..Self::default() } };
        let mut s: Self = serde_json::from_str(&s).unwrap_or_else(|_| {
            let _ = std::fs::rename(path, path.with_extension("broken.json"));
            Self::default()
        });
        // 1: ending a recording by accident with the shortcut lost text; Enter became the way to finish.
        if s.version < 1 {
            s.version = 1;
            if s.hotkey_mode == "smart" {
                s.hotkey_mode = "enter".into();
            }
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::write_atomic(path, serde_json::to_string_pretty(self)?.as_bytes())
    }

    pub fn colors(&self) -> crate::theme::Colors {
        crate::theme::resolve(self.theme == "light", &self.palette, &self.accent)
    }

    pub fn asr_language(&self) -> Option<&'static str> {
        match self.language.as_str() {
            "ar" => Some("Arabic"),
            "en" => Some("English"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_and_broken_files_are_survivable() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"F9","somethingRemoved":1}"#).unwrap();
        assert_eq!((s.hotkey.as_str(), s.history_days), ("F9", 30));
        let p = std::env::temp_dir().join(format!("sawt-set-{}.json", std::process::id()));
        std::fs::write(&p, "{oops").unwrap();
        assert_eq!(Settings::load(&p), Settings { version: 1, ..Settings::default() });
        assert!(p.with_extension("broken.json").exists());
        std::fs::write(&p, r#"{"hotkeyMode":"smart"}"#).unwrap();
        assert_eq!(Settings::load(&p).hotkey_mode, "enter");
        std::fs::write(&p, r#"{"hotkeyMode":"smart","version":1}"#).unwrap();
        assert_eq!(Settings::load(&p).hotkey_mode, "smart");
        let s = Settings { version: 1, ..s };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
    }
}
