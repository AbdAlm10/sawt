//! While the widget is open the keyboard belongs to SAWT: no key reaches the application behind it.
//!
//! This needs a low-level keyboard hook, which exists only from the start of a recording until its
//! text has been written. Keys are compared with the cancel and submit keys and then forgotten:
//! nothing is recorded, and outside a recording there is no hook at all.
use super::hotkey::{down, Action, Combo};
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Marks keystrokes SAWT itself sends, so its own typing is never swallowed.
pub const OURS: usize = 0x5341_5754;

#[derive(Clone)]
pub struct Rules {
    pub cancel: Option<Combo>,
    pub submit: Option<Combo>,
    /// SAWT's other shortcuts; Windows delivers those to us separately.
    pub pass: Vec<Combo>,
}

pub struct Keyboard {
    thread: u32,
    tx: Mutex<Sender<Option<Rules>>>,
}

struct State {
    rules: Option<Rules>,
    /// Just after a recording: a double-tapped Enter or Escape is still meant for us.
    grace: Option<(Rules, Instant)>,
    hook: Option<HHOOK>,
    /// Keys whose press we swallowed: their repeats and release must be swallowed too.
    held: [bool; 256],
    on: Box<dyn Fn(Action)>,
}

const CHANGED: u32 = WM_APP + 3;
/// Even a key that somehow never comes up may not keep the hook alive.
const LINGER_MS: u32 = 10_000;
const GRACE: Duration = Duration::from_millis(350);

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

impl Keyboard {
    pub fn start(on: impl Fn(Action) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let (ready, id) = channel();
        std::thread::Builder::new()
            .name("keyboard".into())
            .spawn(move || unsafe {
                STATE.with(|s| *s.borrow_mut() = Some(State { rules: None, grace: None, hook: None, held: [false; 256], on: Box::new(on) }));
                let mut msg = MSG::default();
                // Creates the message queue before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let _ = ready.send(GetCurrentThreadId());
                serve(&rx);
            })
            .expect("keyboard thread");
        Self { thread: id.recv().unwrap_or(0), tx: Mutex::new(tx) }
    }

    fn send(&self, r: Option<Rules>) {
        let _ = self.tx.lock().unwrap().send(r);
        unsafe {
            let _ = PostThreadMessageW(self.thread, CHANGED, WPARAM(0), LPARAM(0));
        }
    }

    pub fn capture(&self, rules: Rules) {
        self.send(Some(rules));
    }

    pub fn release(&self) {
        self.send(None);
    }
}

unsafe fn serve(rx: &Receiver<Option<Rules>>) {
    let mut msg = MSG::default();
    let mut timer = 0;
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let expired = msg.message == WM_TIMER;
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(s) = s.as_mut() else { return };
            while let Ok(r) = rx.try_recv() {
                let old = std::mem::replace(&mut s.rules, r);
                s.grace = old.map(|o| (o, Instant::now() + GRACE));
            }
            let was_grace = s.grace.is_some();
            if s.rules.is_some() || expired {
                s.grace = None;
            }
            let wanted = s.rules.is_some() || s.grace.is_some() || (s.held.contains(&true) && (!expired || was_grace));
            if s.rules.is_some() && s.hook.is_none() {
                s.held = [false; 256];
                let module = GetModuleHandleW(None).map(Into::into).ok();
                s.hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(filter), module, 0).ok();
            } else if !wanted {
                if let Some(h) = s.hook.take() {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
            if timer != 0 {
                let _ = KillTimer(None, timer);
                timer = 0;
            }
            if s.rules.is_none() && s.hook.is_some() {
                timer = SetTimer(None, 0, if s.grace.is_some() { GRACE.as_millis() as u32 } else { LINGER_MS }, None);
            }
        });
    }
}

unsafe extern "system" fn filter(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let pressed = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let swallow = k.dwExtraInfo != OURS
            && STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(|s| s.decide(k.vkCode, pressed))).unwrap_or(false));
        if swallow {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

impl State {
    fn decide(&mut self, vk: u32, pressed: bool) -> bool {
        let i = vk as usize & 255;
        if !pressed {
            let ours = std::mem::take(&mut self.held[i]);
            if ours && self.rules.is_none() && self.grace.is_none() && !self.held.contains(&true) {
                // That was the last key we were waiting for: remove the hook.
                unsafe {
                    let _ = PostThreadMessageW(GetCurrentThreadId(), CHANGED, WPARAM(0), LPARAM(0));
                }
            }
            return ours;
        }
        if self.held[i] {
            return true;
        }
        let Some(r) = &self.rules else {
            let late = |(r, until): &(Rules, Instant)| Instant::now() < *until && matches!(verdict(r, vk, modifiers()), Verdict::Act(_));
            self.held[i] = self.grace.as_ref().is_some_and(late);
            return self.held[i];
        };
        match verdict(r, vk, modifiers()) {
            Verdict::Pass => return false,
            Verdict::Act(a) => (self.on)(a),
            Verdict::Swallow => {}
        }
        if modifiers().0 & (MOD_ALT | MOD_WIN).0 != 0 {
            super::insert::mask_menu();
        }
        self.held[i] = true;
        true
    }
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Pass,
    Swallow,
    Act(Action),
}

fn modifiers() -> HOT_KEY_MODIFIERS {
    let on = |keys: &[VIRTUAL_KEY], m: HOT_KEY_MODIFIERS| if keys.iter().any(|k| down(k.0 as u32)) { m } else { HOT_KEY_MODIFIERS(0) };
    on(&[VK_CONTROL], MOD_CONTROL) | on(&[VK_SHIFT], MOD_SHIFT) | on(&[VK_MENU], MOD_ALT) | on(&[VK_LWIN, VK_RWIN], MOD_WIN)
}

fn verdict(r: &Rules, vk: u32, mods: HOT_KEY_MODIFIERS) -> Verdict {
    let has = |m: HOT_KEY_MODIFIERS| mods.0 & m.0 == m.0;
    if r.pass.iter().any(|c| c.vk == vk && c.mods == mods) {
        return Verdict::Pass;
    }
    // Extra modifiers are fine: during hold-to-talk the shortcut's own are still down.
    let hit = |c: &Option<Combo>| c.is_some_and(|c| c.vk == vk && has(c.mods));
    if hit(&r.cancel) {
        return Verdict::Act(Action::Cancel);
    }
    if hit(&r.submit) {
        return Verdict::Act(Action::Submit);
    }
    // What belongs to the computer rather than to an application stays available: modifiers and locks,
    // volume and media, screenshots, Windows-key shortcuts and switching windows.
    let system = matches!(vk, 0x10..=0x12 | 0x14 | 0x2C | 0x5B | 0x5C | 0x90 | 0x91 | 0xA0..=0xB7 | 0xE7);
    if system || has(MOD_WIN) || (has(MOD_ALT) && vk == VK_TAB.0 as u32) {
        return Verdict::Pass;
    }
    Verdict::Swallow
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::hotkey::{parse, parse_any};

    #[test]
    fn only_sawt_and_the_system_get_keys() {
        let r = Rules { cancel: parse_any("Esc"), submit: parse_any("Enter"), pass: vec![parse("Ctrl+Shift+Space").unwrap()] };
        let none = HOT_KEY_MODIFIERS(0);
        let talk = MOD_CONTROL | MOD_SHIFT;
        assert_eq!(verdict(&r, 0x0D, none), Verdict::Act(Action::Submit));
        assert_eq!(verdict(&r, 0x1B, none), Verdict::Act(Action::Cancel));
        // Holding the talk shortcut, Escape must cancel instead of opening Task Manager.
        assert_eq!(verdict(&r, 0x1B, talk), Verdict::Act(Action::Cancel));
        assert_eq!(verdict(&r, 0x20, talk), Verdict::Pass);
        for (vk, mods) in [(0x41, none), (0x20, none), (0x09, none), (0x56, MOD_CONTROL), (0x73, MOD_ALT), (0x74, none)] {
            assert_eq!(verdict(&r, vk, mods), Verdict::Swallow, "{vk:x}");
        }
        for (vk, mods) in [(0x09, MOD_ALT), (0xAF, none), (0x2C, none), (0xA2, none), (0x44, MOD_WIN)] {
            assert_eq!(verdict(&r, vk, mods), Verdict::Pass, "{vk:x}");
        }
    }
}
