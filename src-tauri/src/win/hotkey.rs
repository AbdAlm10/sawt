//! Global shortcuts through RegisterHotKey.
//!
//! Windows only wakes us when one of *our* shortcuts is pressed: SAWT never sees
//! other keystrokes and costs nothing while idle (see `keyboard` for what happens during a recording). Key release (for hold-to-talk) is
//! watched only during the seconds the shortcut is actually held.
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Talk,
    Cancel,
    /// Enter while recording: finish and put the text into the window in front.
    Submit,
    Open,
    Mode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trigger {
    Down(Action),
    /// Talk released after being held for this long.
    Up(Duration),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Combo {
    pub mods: HOT_KEY_MODIFIERS,
    pub vk: u32,
}

/// Parses "Ctrl+Shift+Space". Letters are rejected without a modifier: they would block typing.
pub fn parse(s: &str) -> Option<Combo> {
    let c = parse_any(s)?;
    let standalone = (0x70..=0x87).contains(&c.vk) || matches!(c.vk, 0x13 | 0x91 | 0x2D);
    let strong = c.mods.0 & (MOD_CONTROL | MOD_ALT | MOD_WIN).0 != 0;
    (standalone || strong).then_some(c)
}

/// Any key at all: for shortcuts that exist only during a recording.
pub fn parse_any(s: &str) -> Option<Combo> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk = None;
    for part in s.split('+').map(str::trim) {
        match part.to_lowercase().as_str() {
            "ctrl" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "alt" => mods |= MOD_ALT,
            "win" => mods |= MOD_WIN,
            k => {
                let code = key(k)?;
                if vk.replace(code).is_some() {
                    return None;
                }
            }
        }
    }
    Some(Combo { mods, vk: vk? })
}

fn key(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    Some(match k {
        "space" => 0x20,
        "enter" => 0x0D,
        "tab" => 0x09,
        "esc" => 0x1B,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "pause" => 0x13,
        "scrolllock" => 0x91,
        "`" => 0xC0,
        "-" => 0xBD,
        "=" => 0xBB,
        "[" => 0xDB,
        "]" => 0xDD,
        "\\" => 0xDC,
        ";" => 0xBA,
        "'" => 0xDE,
        "," => 0xBC,
        "." => 0xBE,
        "/" => 0xBF,
        _ if b.len() == 1 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) => b[0].to_ascii_uppercase() as u32,
        _ if k.starts_with("num") => 0x60 + k[3..].parse::<u32>().ok().filter(|n| *n <= 9)?,
        _ if b.first() == Some(&b'f') => 0x6F + k[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n))?,
        _ => return None,
    })
}

enum Cmd {
    Set(Vec<(Action, Combo)>, Sender<Vec<Action>>),
    /// Claim (or release) the key that acts only during a recording.
    Temporary(Action, Option<Combo>),
}

pub struct Hotkeys {
    thread: u32,
    tx: Mutex<Sender<Cmd>>,
}

const WAKE: u32 = WM_APP + 1;

pub fn down(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

impl Hotkeys {
    pub fn start(on: impl Fn(Trigger) + Send + Sync + 'static) -> Self {
        let (tx, rx) = channel::<Cmd>();
        let (id_tx, id_rx) = channel();
        std::thread::Builder::new().name("hotkeys".into()).spawn(move || unsafe {
            let on = std::sync::Arc::new(on);
            let mut active: Vec<(Action, Combo)> = Vec::new();
            let mut held: Vec<(Action, u32)> = Vec::new();
            let mut msg = MSG::default();
            // Creates the message queue before anyone posts to it.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let _ = id_tx.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WAKE {
                    while let Ok(c) = rx.try_recv() {
                        match c {
                            Cmd::Set(list, reply) => {
                                for (a, _) in active.drain(..) {
                                    let _ = UnregisterHotKey(None, a as i32);
                                }
                                let mut taken = Vec::new();
                                for (a, c) in list {
                                    match RegisterHotKey(None, a as i32, c.mods | MOD_NOREPEAT, c.vk) {
                                        Ok(()) => active.push((a, c)),
                                        Err(_) => taken.push(a),
                                    }
                                }
                                let _ = reply.send(taken);
                            }
                            // Ours only while recording; otherwise the key belongs to the app in front.
                            Cmd::Temporary(a, Some(c)) => {
                                let _ = UnregisterHotKey(None, a as i32);
                                held.retain(|(b, _)| *b != a);
                                if RegisterHotKey(None, a as i32, c.mods | MOD_NOREPEAT, c.vk).is_ok() {
                                    held.push((a, c.vk));
                                }
                            }
                            Cmd::Temporary(a, None) => {
                                let Some(i) = held.iter().position(|(b, _)| *b == a) else { continue };
                                let (_, vk) = held.remove(i);
                                // Let go only once the key is up. Its auto-repeat would otherwise reach the
                                // application: a held Enter would send a half-written message.
                                let t = Instant::now();
                                while down(vk) && t.elapsed() < Duration::from_secs(2) {
                                    std::thread::sleep(Duration::from_millis(5));
                                }
                                let _ = UnregisterHotKey(None, a as i32);
                            }
                        }
                    }
                } else if msg.message == WM_HOTKEY {
                    let id = msg.wParam.0 as i32;
                    if id == Action::Cancel as i32 {
                        on(Trigger::Down(Action::Cancel));
                    } else if id == Action::Submit as i32 {
                        on(Trigger::Down(Action::Submit));
                    } else if let Some(&(a, c)) = active.iter().find(|(a, _)| *a as i32 == id) {
                        // An Alt that comes up without another key opens the application's menu, and the text
                        // would be typed into that menu. A key that means nothing prevents it.
                        if c.mods.0 & (MOD_ALT | MOD_WIN).0 != 0 {
                            super::insert::mask_menu();
                        }
                        on(Trigger::Down(a));
                        if a == Action::Talk {
                            let on = on.clone();
                            std::thread::spawn(move || {
                                let t = Instant::now();
                                while down(c.vk) {
                                    std::thread::sleep(Duration::from_millis(12));
                                }
                                on(Trigger::Up(t.elapsed()));
                            });
                        }
                    }
                }
            }
        }).expect("hotkey thread");
        Self { thread: id_rx.recv().unwrap_or(0), tx: Mutex::new(tx) }
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.lock().unwrap().send(c);
        unsafe { let _ = PostThreadMessageW(self.thread, WAKE, WPARAM(0), LPARAM(0)); }
    }

    /// Replaces all shortcuts; returns the ones another program already owns.
    pub fn set(&self, list: Vec<(Action, Combo)>) -> Vec<Action> {
        let (tx, rx) = channel();
        self.send(Cmd::Set(list, tx));
        rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default()
    }

    /// Claims a key for the duration of a recording; `None` gives it back.
    pub fn temporary(&self, a: Action, key: Option<Combo>) {
        self.send(Cmd::Temporary(a, key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse("Ctrl+Shift+Space"), Some(Combo { mods: MOD_CONTROL | MOD_SHIFT, vk: 0x20 }));
        assert_eq!(parse("F9").unwrap().vk, 0x78);
        assert!(parse("A").is_none() && parse("Shift+A").is_none() && parse("Ctrl").is_none() && parse("Ctrl+A+B").is_none());
        assert_eq!(parse_any("Esc").unwrap().vk, 0x1B);
        assert_eq!(parse_any("Num7").unwrap().vk, 0x67);
        assert!(parse("Esc").is_none() && parse("Enter").is_none() && parse_any("Numx").is_none());
        assert!(parse("").is_none() && parse("Ctrl+F99").is_none() && parse("Ctrl+ش").is_none());
    }
}
