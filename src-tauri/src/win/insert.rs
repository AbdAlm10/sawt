//! Puts text at the cursor of whatever application is in front.
//!
//! Short text is typed as Unicode keystrokes: works nearly everywhere and never touches the clipboard.
//! Long text is pasted, with the previous clipboard restored and our text kept out of Win+V history.
use std::time::{Duration, Instant};
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL, TOKEN_QUERY};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, GA_ROOTOWNER};

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub hwnd: isize,
    pub pid: u32,
    /// Executable name without extension, e.g. "Code".
    pub app: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InsertError {
    /// The user moved to another window; typing there could do damage.
    WindowChanged,
    /// The target runs as administrator and Windows blocks input from normal programs.
    Elevated,
    NoWindow,
    Blocked,
}

const CF_UNICODETEXT: u32 = 13;
/// Typing cannot lose text; pasting depends on when the application reads the clipboard.
const TYPE_LIMIT: usize = 1500;

pub fn target() -> Option<Target> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        Some(Target { hwnd: hwnd.0 as isize, pid, app: process_name(pid) })
    }
}

unsafe fn process_name(pid: u32) -> String {
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(p);
    let path = if ok { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() };
    path.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe").to_string()
}

unsafe fn integrity(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut buf = [0u64; 16];
    let mut len = 0;
    let ok = GetTokenInformation(token, TokenIntegrityLevel, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len);
    let _ = CloseHandle(token);
    ok.ok()?;
    let sid = (*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
    Some(*GetSidSubAuthority(sid, (*GetSidSubAuthorityCount(sid) - 1) as u32))
}

fn elevated(pid: u32) -> bool {
    unsafe {
        let ours = integrity(GetCurrentProcess()).unwrap_or(0x2000);
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(p) => {
                let theirs = integrity(p);
                let _ = CloseHandle(p);
                // An unreadable token also means a more privileged process.
                theirs.is_none_or(|t| t > ours)
            }
            Err(_) => false,
        }
    }
}

fn root(hwnd: isize) -> isize {
    unsafe { GetAncestor(HWND(hwnd as *mut _), GA_ROOTOWNER).0 as isize }
}

pub fn insert(text: &str, to: &Target, method: &str) -> Result<(), InsertError> {
    let now = target().ok_or(InsertError::NoWindow)?;
    // Dialogs that belong to the target window are fine; another window of the same program is not
    // (two browser windows share one process).
    if now.hwnd != to.hwnd && root(now.hwnd) != root(to.hwnd) {
        return Err(InsertError::WindowChanged);
    }
    if elevated(now.pid) {
        return Err(InsertError::Elevated);
    }
    release_modifiers();
    let paste = match method {
        "type" => false,
        "paste" => true,
        _ => text.encode_utf16().count() > TYPE_LIMIT,
    };
    if paste && !is_terminal(&now.app) {
        paste_text(text).or_else(|_| type_text(text))
    } else {
        type_text(text)
    }
}

fn is_terminal(app: &str) -> bool {
    matches!(app.to_lowercase().as_str(), "windowsterminal" | "cmd" | "powershell" | "pwsh" | "conhost" | "openconsole" | "wezterm-gui" | "alacritty" | "mintty" | "putty")
}

const MODIFIERS: [VIRTUAL_KEY; 8] = [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

/// The shortcut's own keys may still be down; combined with our input they would trigger commands.
fn release_modifiers() {
    let held = || MODIFIERS.iter().copied().filter(|k| super::hotkey::down(k.0 as u32)).collect::<Vec<_>>();
    let t = Instant::now();
    while !held().is_empty() && t.elapsed() < Duration::from_millis(700) {
        std::thread::sleep(Duration::from_millis(8));
    }
    let ups: Vec<INPUT> = held().into_iter().map(|k| keyboard(k, 0, KEYEVENTF_KEYUP)).collect();
    if !ups.is_empty() {
        unsafe { SendInput(&ups, size_of::<INPUT>() as i32) };
    }
}

fn keyboard(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: super::keyboard::OURS } } }
}

/// Presses an unassigned key, so that Windows does not take the Alt or Win around it for a menu request.
pub fn mask_menu() {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    let _ = send(&[keyboard(NOTHING, 0, KEYBD_EVENT_FLAGS(0)), keyboard(NOTHING, 0, KEYEVENTF_KEYUP)]);
}

fn send(events: &[INPUT]) -> Result<(), InsertError> {
    let n = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    if n as usize == events.len() { Ok(()) } else { Err(InsertError::Blocked) }
}

fn type_text(text: &str) -> Result<(), InsertError> {
    let units: Vec<u16> = text.encode_utf16().collect();
    // Slow message loops drop input when flooded, so feed it in small bursts.
    for chunk in units.chunks(48) {
        let mut ev = Vec::with_capacity(chunk.len() * 2);
        for &u in chunk {
            if u == b'\n' as u16 {
                // Shift+Enter: a line break everywhere, never "send".
                ev.push(keyboard(VK_SHIFT, 0, KEYBD_EVENT_FLAGS(0)));
                ev.push(keyboard(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
                ev.push(keyboard(VK_RETURN, 0, KEYEVENTF_KEYUP));
                ev.push(keyboard(VK_SHIFT, 0, KEYEVENTF_KEYUP));
            } else {
                ev.push(keyboard(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE));
                ev.push(keyboard(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        send(&ev)?;
        if units.len() > 48 {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    Ok(())
}

fn paste_text(text: &str) -> Result<(), InsertError> {
    let saved = snapshot();
    if !set_text(text, true) {
        return Err(InsertError::Blocked);
    }
    let ours = unsafe { GetClipboardSequenceNumber() };
    let r = send(&[
        keyboard(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(VK_V, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(VK_V, 0, KEYEVENTF_KEYUP),
        keyboard(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ]);
    // Applications read the clipboard some time after the keystroke; restoring too early would paste
    // the old content. Nothing waits on this thread, so be generous.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        if unsafe { GetClipboardSequenceNumber() } == ours {
            restore(saved);
        }
    });
    r
}

struct Clipboard;
impl Clipboard {
    fn open() -> Option<Self> {
        for _ in 0..12 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        None
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { let _ = CloseClipboard(); }
    }
}

unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return false };
    let p = GlobalLock(h);
    if p.is_null() {
        let _ = GlobalFree(Some(h));
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
    let _ = GlobalUnlock(h);
    if SetClipboardData(format, Some(HANDLE(h.0))).is_err() {
        let _ = GlobalFree(Some(h));
        return false;
    }
    true
}

/// `transient` hides the text from Win+V history, cloud clipboard and clipboard managers.
pub fn set_text(text: &str, transient: bool) -> bool {
    let Some(_c) = Clipboard::open() else { return false };
    let bytes: Vec<u8> = text.replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    unsafe {
        if EmptyClipboard().is_err() || !put(CF_UNICODETEXT, &bytes) {
            return false;
        }
        if transient {
            put(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0; 4]);
            put(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")), &[0; 4]);
            put(RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")), &[0; 4]);
        }
    }
    true
}

/// Copies every memory-backed format (text, HTML, RTF, files, images as DIB, app-private data).
fn snapshot() -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    let Some(_c) = Clipboard::open() else { return out };
    unsafe {
        let mut f = 0;
        loop {
            f = EnumClipboardFormats(f);
            if f == 0 {
                break;
            }
            // Handles to GDI objects cannot be copied as bytes; Windows re-creates them from the DIB.
            if matches!(f, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x300..=0x3FF) {
                continue;
            }
            let Ok(h) = GetClipboardData(f) else { continue };
            let g = HGLOBAL(h.0);
            let n = GlobalSize(g);
            if n == 0 || n > 128 << 20 {
                continue;
            }
            let p = GlobalLock(g);
            if !p.is_null() {
                out.push((f, std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec()));
                let _ = GlobalUnlock(g);
            }
        }
    }
    out
}

fn restore(saved: Vec<(u32, Vec<u8>)>) {
    let Some(_c) = Clipboard::open() else { return };
    unsafe {
        let _ = EmptyClipboard();
        for (f, b) in &saved {
            put(*f, b);
        }
        // Putting the old content back is not a new copy: do not duplicate it in Win+V.
        put(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")), &[0; 4]);
    }
}
