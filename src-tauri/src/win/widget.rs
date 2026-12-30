//! The floating voice widget, drawn natively with Direct2D into a layered window.
//!
//! It is not a web view on purpose: it appears within a frame, never takes focus, renders on the CPU
//! (so it cannot wake a sleeping GPU) and does not exist at all while nobody is dictating.
//!
//! Shapes and colours come from `sawt_core::{wave, theme}`. The rhombic dot is a nuqta, the dot of
//! Arabic calligraphy.
use parking_lot::Mutex;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;
use windows::core::{w, Result, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Hidden,
    Listening,
    Processing,
    Success,
    Notice,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WidgetEvent {
    Stop,
    Cancel,
    Moved(i32, i32),
}

#[derive(Clone)]
pub struct View {
    pub phase: Phase,
    pub committed: String,
    pub live: String,
    /// Short status line (errors, "copied to clipboard").
    pub note: String,
    /// Shown next to the timer while the engine is still loading.
    pub loading: bool,
    /// The microphone has delivered its first samples.
    pub hearing: bool,
    pub light: bool,
    pub colors: sawt_core::theme::Colors,
    pub wave: String,
    pub compact: bool,
    pub rtl: bool,
    pub pos: Option<(i32, i32)>,
    pub anchor: isize,
    started: Instant,
    ended: Option<Instant>,
    changed: Instant,
}

impl View {
    /// Adopts the user's appearance settings and the window the widget belongs to.
    pub fn style(&mut self, s: &sawt_core::settings::Settings, anchor: isize) {
        self.light = s.theme == "light";
        self.colors = s.colors();
        self.wave = s.wave.clone();
        self.rtl = s.ui_lang == "ar";
        self.compact = s.widget_style == "compact";
        self.pos = s.widget_pos;
        self.anchor = anchor;
    }
}

struct Shared {
    view: Mutex<View>,
    level: AtomicU32,
}

#[derive(Clone)]
pub struct Widget {
    hwnd: isize,
    shared: Arc<Shared>,
}

const WM_REFRESH: u32 = WM_APP + 2;
/// Surface size in DIPs. The pill is anchored to the bottom; empty pixels are click-through.
const W: f32 = 460.0;
const H: f32 = 230.0;
const PAD: f32 = 26.0;
const BAR: f32 = 54.0;
const WAVE: usize = 64;

impl Widget {
    pub fn start(on: impl Fn(WidgetEvent) + Send + 'static) -> Self {
        let now = Instant::now();
        let shared = Arc::new(Shared {
            view: Mutex::new(View {
                phase: Phase::Hidden, committed: String::new(), live: String::new(), note: String::new(), loading: false, hearing: false,
                light: false, colors: sawt_core::theme::resolve(false, "", ""), wave: String::new(), compact: false, rtl: true, pos: None, anchor: 0, started: now, ended: None, changed: now,
            }),
            level: AtomicU32::new(0),
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let s = shared.clone();
        std::thread::Builder::new().name("widget".into()).spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if let Err(e) = ui_thread(s, Box::new(on), &tx) {
                eprintln!("widget unavailable: {e}");
                let _ = tx.send(0);
            }
        }).expect("widget thread");
        Self { hwnd: rx.recv().unwrap_or(0), shared }
    }

    pub fn update(&self, f: impl FnOnce(&mut View)) {
        {
            let mut v = self.shared.view.lock();
            let before = v.phase;
            f(&mut v);
            if v.phase != before {
                v.changed = Instant::now();
                match v.phase {
                    Phase::Listening => (v.started, v.ended) = (Instant::now(), None),
                    _ if before == Phase::Listening => v.ended = Some(Instant::now()),
                    _ => {}
                }
            }
        }
        if self.hwnd != 0 {
            unsafe { let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_REFRESH, WPARAM(0), LPARAM(0)); }
        }
    }

    /// Called from the audio thread; lock-free.
    pub fn level(&self, l: f32) {
        self.shared.level.store(l.to_bits(), Ordering::Relaxed);
    }
}

struct Ui {
    shared: Arc<Shared>,
    on: Box<dyn Fn(WidgetEvent)>,
    rt: ID2D1DCRenderTarget,
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    dc: HDC,
    dib: HBITMAP,
    size: (i32, i32),
    scale: f32,
    origin: (i32, i32),
    shown: bool,
    alpha: f32,
    leaving: bool,
    height: f32,
    wave: [f32; WAVE],
    energy: f32,
    acc: f32,
    last: Instant,
    hover: Option<WidgetEvent>,
    calm: bool,
}

thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });

unsafe fn ui_thread(shared: Arc<Shared>, on: Box<dyn Fn(WidgetEvent)>, ready: &std::sync::mpsc::Sender<isize>) -> Result<()> {
    let inst = GetModuleHandleW(None)?;
    let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("SawtWidget"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
    RegisterClassW(&class);
    let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("SawtWidget"), w!("SAWT"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst.into()), None)?;

    let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        ..Default::default()
    })?;
    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    let format = |size: f32, weight| dw.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ar"));
    let body = format(16.5, DWRITE_FONT_WEIGHT_NORMAL)?;
    body.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 26.0, 19.0)?;
    let small = format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    small.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
    let mut motion = BOOL(1);
    let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut motion).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));

    UI.with(|u| *u.borrow_mut() = Some(Ui {
        shared, on, rt, d2d, dw, body, small, dc: CreateCompatibleDC(None), dib: HBITMAP::default(), size: (0, 0), scale: 1.0, origin: (0, 0),
        shown: false, alpha: 0.0, leaving: false, height: BAR, wave: [0.0; WAVE], energy: 0.0, acc: 0.0, last: Instant::now(), hover: None, calm: !motion.as_bool(),
    }));
    let _ = ready.send(hwnd.0 as isize);
    // Loading fonts takes up to half a second the first time: draw one frame nobody sees, now.
    with_ui(|u| {
        let mut v = u.shared.view.lock().clone();
        v.committed = "صوت Sawt".into();
        u.place(hwnd, &v);
        let _ = u.draw(&v, 0.0, 0.0);
        u.height = BAR;
    });
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        DispatchMessageW(&msg);
    }
    Ok(())
}

/// Never runs `f` re-entrantly: moving or showing a window can call back into the window procedure.
fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f)))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = || ((lp.0 & 0xFFFF) as i16 as f32, (lp.0 >> 16 & 0xFFFF) as i16 as f32);
    match msg {
        WM_REFRESH => {
            with_ui(|u| u.refresh(hwnd));
            LRESULT(0)
        }
        WM_TIMER => {
            with_ui(|u| u.frame(hwnd));
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = point();
            with_ui(|u| u.hover = u.hit(x, y));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point();
            if with_ui(|u| u.hit(x, y)).flatten().is_none() {
                let _ = ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = point();
            with_ui(|u| if let Some(e) = u.hit(x, y) { (u.on)(e) });
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            with_ui(|u| {
                u.origin = (r.left, r.top);
                u.shared.view.lock().pos = Some((r.left, r.top));
                (u.on)(WidgetEvent::Moved(r.left, r.top));
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn rgb(hex: u32, a: f32) -> D2D1_COLOR_F {
    let c = |s: u32| (hex >> s & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a }
}

fn pt(x: f32, y: f32) -> windows_numerics::Vector2 {
    windows_numerics::Vector2 { X: x, Y: y }
}

fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

struct Palette {
    ground: D2D1_COLOR_F,
    edge: D2D1_COLOR_F,
    ink: D2D1_COLOR_F,
    dim: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    second: D2D1_COLOR_F,
    bad: D2D1_COLOR_F,
    chip: D2D1_COLOR_F,
}

fn palette(v: &View) -> Palette {
    let c = |s: &str, a: f32| rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0), a);
    let k = &v.colors;
    Palette {
        ground: c(&k.ground, 1.0),
        edge: c(&k.ink, if v.light { 0.13 } else { 0.15 }),
        ink: c(&k.ink, 1.0),
        dim: c(&k.dim, 1.0),
        accent: c(&k.accent, 1.0),
        second: c(&k.second, 1.0),
        bad: c(&k.bad, 1.0),
        chip: c(&k.ink, 0.09),
    }
}

impl Ui {
    unsafe fn refresh(&mut self, hwnd: HWND) {
        let v = self.shared.view.lock().clone();
        if v.phase == Phase::Hidden {
            return;
        }
        if self.shown {
            // Called back while fading out: turn around from where it is, on the right screen.
            if self.leaving {
                self.place(hwnd, &v);
                let _ = SetWindowPos(hwnd, None, self.origin.0, self.origin.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            return;
        }
        self.place(hwnd, &v);
        self.shown = true;
        // Opened by a key press dozens of times a day: no entrance animation, just be there.
        self.alpha = 1.0;
        self.height = BAR;
        self.wave = [0.0; WAVE];
        self.energy = 0.0;
        self.last = Instant::now();
        self.frame(hwnd);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(Some(hwnd), 1, 16, None);
        crate::trace("widget visible");
    }

    /// Bottom centre of the monitor the user is working on, or wherever they last dragged it.
    unsafe fn place(&mut self, _hwnd: HWND, v: &View) {
        let info = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            i.rcWork
        };
        // A remembered position is only valid while its monitor is still connected.
        let kept = v.pos.and_then(|(x, y)| {
            let m = MonitorFromPoint(POINT { x: x + 200, y: y + 150 }, MONITOR_DEFAULTTONULL);
            (!m.is_invalid()).then_some((m, x, y))
        });
        let monitor = kept.map_or_else(|| MonitorFromWindow(HWND(v.anchor as *mut _), MONITOR_DEFAULTTOPRIMARY), |k| k.0);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        self.scale = dx as f32 / 96.0;
        let size = ((W * self.scale) as i32, (H * self.scale) as i32);
        let area = info(monitor);
        self.origin = kept.map_or(((area.left + area.right - size.0) / 2, area.bottom - size.1 - (6.0 * self.scale) as i32), |k| (k.1, k.2));
        if size != self.size {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(dib) = CreateDIBSection(Some(self.dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                SelectObject(self.dc, dib.into());
                if !self.dib.is_invalid() {
                    let _ = DeleteObject(self.dib.into());
                }
                self.dib = dib;
                self.size = size;
            }
        }
    }

    fn bar_top(&self) -> f32 {
        H - PAD - BAR
    }

    fn hit(&self, px: f32, py: f32) -> Option<WidgetEvent> {
        let v = self.shared.view.lock();
        let (x, y) = (px / self.scale, py / self.scale);
        let left = pill_left(v.compact);
        if !(self.bar_top()..H - PAD).contains(&y) || !matches!(v.phase, Phase::Listening | Phase::Processing) {
            return None;
        }
        match x - left {
            d if (8.0..42.0).contains(&d) => Some(WidgetEvent::Cancel),
            d if (42.0..78.0).contains(&d) && v.phase == Phase::Listening => Some(WidgetEvent::Stop),
            _ => None,
        }
    }

    unsafe fn frame(&mut self, hwnd: HWND) {
        let v = self.shared.view.lock().clone();
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        let since = v.changed.elapsed().as_secs_f32();
        let stay = match v.phase {
            Phase::Success => 0.75,
            Phase::Notice => 3.5,
            Phase::Error => 5.0,
            Phase::Hidden => 0.0,
            _ => f32::MAX,
        };
        let target = if since < stay { 1.0 } else { 0.0 };
        self.leaving = target == 0.0;
        // Dismissed means gone, in the very next frame; only messages that expire by themselves fade.
        self.alpha = match v.phase {
            Phase::Hidden => 0.0,
            _ if self.leaving => self.alpha * (-dt * 34.0).exp(),
            _ => 1.0,
        };
        if target == 0.0 && self.alpha < 0.02 {
            self.shown = false;
            let _ = KillTimer(Some(hwnd), 1);
            let _ = ShowWindow(hwnd, SW_HIDE);
            let mut view = self.shared.view.lock();
            if matches!(view.phase, Phase::Success | Phase::Notice | Phase::Error) && view.changed == v.changed {
                view.phase = Phase::Hidden;
            }
            return;
        }
        self.advance_wave(&v, dt);
        if self.draw(&v, since, dt).is_ok() {
            let mut origin = POINT { x: self.origin.0, y: self.origin.1 };
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_ok() && IsWindowVisible(hwnd).as_bool() {
                // While being dragged, Windows owns the position.
                origin = POINT { x: r.left, y: r.top };
            }
            let size = SIZE { cx: self.size.0, cy: self.size.1 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (self.alpha.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(hwnd, None, Some(&origin), Some(&size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    fn advance_wave(&mut self, v: &View, dt: f32) {
        let level = if v.phase == Phase::Listening { f32::from_bits(self.shared.level.load(Ordering::Relaxed)) } else { 0.0 };
        let k = if level > self.energy { 30.0 } else { 9.0 };
        self.energy += (level - self.energy) * (1.0 - (-dt * k).exp());
        self.acc += dt * 34.0;
        while self.acc >= 1.0 {
            self.acc -= 1.0;
            self.wave.copy_within(0..WAVE - 1, 1);
            self.wave[0] = self.energy;
        }
    }

    unsafe fn brush(&self, c: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
        self.rt.CreateSolidColorBrush(&c, None)
    }

    unsafe fn text(&self, s: &str, f: &IDWriteTextFormat, w: f32, h: f32, rtl: bool, align: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextLayout> {
        let u: Vec<u16> = s.encode_utf16().collect();
        let l = self.dw.CreateTextLayout(&u, f, w, h)?;
        l.SetReadingDirection(if rtl { DWRITE_READING_DIRECTION_RIGHT_TO_LEFT } else { DWRITE_READING_DIRECTION_LEFT_TO_RIGHT })?;
        l.SetTextAlignment(align)?;
        Ok(l)
    }

    unsafe fn draw(&mut self, v: &View, since: f32, dt: f32) -> Result<()> {
        let p = palette(v);
        let (left, right) = (pill_left(v.compact), W - pill_left(v.compact));
        let text_w = right - left - 40.0;

        // The transcript grows upwards out of the bar, three lines at most, newest words visible.
        let failed = matches!(v.phase, Phase::Error | Phase::Notice);
        let mut shown = if failed || v.compact { String::new() } else { v.committed.clone() };
        let committed = shown.encode_utf16().count() as u32;
        if !v.live.is_empty() && !failed && !v.compact {
            shown = sawt_core::text::join(&shown, &v.live);
        }
        let rtl = shown.chars().find(|c| c.is_alphabetic()).map_or(v.rtl, sawt_core::text::is_arabic);
        let layout = if shown.is_empty() { None } else { Some(self.text(&shown, &self.body, text_w, 4000.0, rtl, DWRITE_TEXT_ALIGNMENT_LEADING)?) };
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Some(l) = &layout {
            l.GetMetrics(&mut m)?;
        }
        let visible = m.height.min(78.0);
        let want = if layout.is_some() { BAR + visible + 14.0 } else { BAR };
        self.height += (want - self.height) * if self.calm { 1.0 } else { 1.0 - (-dt * 16.0).exp() };

        self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.size.0, bottom: self.size.1 })?;
        self.rt.SetDpi(96.0 * self.scale, 96.0 * self.scale);
        self.rt.BeginDraw();
        self.rt.Clear(Some(&D2D1_COLOR_F::default()));

        let (bottom, top) = (H - PAD, H - PAD - self.height);
        let radius = 27.0f32.min(self.height / 2.0);
        let rounded = |g: f32, dy: f32| D2D1_ROUNDED_RECT { rect: rect(left - g, top - g + dy, right + g, bottom + g + dy), radiusX: radius + g, radiusY: radius + g };
        let shadow = self.brush(rgb(0x000000, if v.light { 0.014 } else { 0.034 }))?;
        for i in 0..9 {
            self.rt.FillRoundedRectangle(&rounded(1.0 + i as f32 * 2.0, 5.0), &shadow);
        }
        self.rt.FillRoundedRectangle(&rounded(0.0, 0.0), &self.brush(p.ground)?);
        self.rt.DrawRoundedRectangle(&rounded(-0.5, 0.0), &self.brush(p.edge)?, 1.0, None);

        if let Some(l) = &layout {
            let dim = self.brush(p.dim)?;
            l.SetDrawingEffect(&dim, DWRITE_TEXT_RANGE { startPosition: committed, length: u32::MAX - committed })?;
            let area = rect(left + 12.0, top + 10.0, right - 12.0, bottom - BAR + 4.0);
            self.rt.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.rt.DrawTextLayout(pt(left + 20.0, bottom - BAR - m.height + 2.0), l, &self.brush(p.ink)?, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            self.rt.PopAxisAlignedClip();
        }

        let mid = bottom - BAR / 2.0;
        let tone = if v.phase == Phase::Error { p.bad } else { p.accent };
        self.nuqta(right - 27.0, mid, v, since, tone)?;
        if failed {
            let l = self.text(&v.note, &self.small, right - left - 72.0, BAR, v.rtl, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            self.rt.DrawTextLayout(pt(left + 24.0, bottom - BAR), &l, &self.brush(p.ink)?, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        } else {
            self.buttons(left, mid, v, &p)?;
            let end = v.ended.unwrap_or_else(Instant::now);
            let secs = end.duration_since(v.started).as_secs();
            let clock = self.text(&format!("{}:{:02}", secs / 60, secs % 60), &self.small, 44.0, BAR, false, DWRITE_TEXT_ALIGNMENT_CENTER)?;
            self.rt.DrawTextLayout(pt(left + 80.0, bottom - BAR - 0.5), &clock, &self.brush(p.dim)?, D2D1_DRAW_TEXT_OPTIONS_NONE);
            self.voice(left + 130.0, right - 48.0, mid, v, &p)?;
        }
        self.rt.EndDraw(None, None)
    }

    /// Rhombic dot: breathing while listening, a tick when the text has landed.
    unsafe fn nuqta(&self, x: f32, y: f32, v: &View, since: f32, c: D2D1_COLOR_F) -> Result<()> {
        let brush = self.brush(c)?;
        if v.phase == Phase::Success {
            let grow = if self.calm { 1.0 } else { (since * 7.0).min(1.0) };
            let (a, b, e) = (pt(x - 7.0, y), pt(x - 2.0, y + 5.5), pt(x + 7.5, y - 5.5));
            let first = (grow * 2.0).min(1.0);
            self.rt.DrawLine(a, pt(a.X + (b.X - a.X) * first, a.Y + (b.Y - a.Y) * first), &brush, 2.4, None);
            if grow > 0.5 {
                let k = grow * 2.0 - 1.0;
                self.rt.DrawLine(b, pt(b.X + (e.X - b.X) * k, b.Y + (e.Y - b.Y) * k), &brush, 2.4, None);
            }
            return Ok(());
        }
        let r = match v.phase {
            Phase::Listening => 6.0 + self.energy * 3.5,
            _ if self.calm => 6.0,
            _ => 5.5 + (since * 7.0).sin() * 1.2,
        };
        if v.phase == Phase::Listening && self.energy > 0.05 {
            self.rhombus(x, y, r + 5.0, &self.brush(D2D1_COLOR_F { a: 0.18, ..c })?)?;
        }
        self.rhombus(x, y, r, &brush)?;
        if v.phase == Phase::Listening && !v.hearing {
            // Hollow until the microphone is live: speaking before that would be lost.
            self.rhombus(x, y, r - 1.8, &self.brush(palette(v).ground)?)?;
        }
        Ok(())
    }

    unsafe fn rhombus(&self, x: f32, y: f32, r: f32, b: &ID2D1SolidColorBrush) -> Result<()> {
        let g = self.d2d.CreatePathGeometry()?;
        let s = g.Open()?;
        s.BeginFigure(pt(x, y - r), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLines(&[pt(x + r, y), pt(x, y + r), pt(x - r, y)]);
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
        s.Close()?;
        self.rt.FillGeometry(&g, b, None);
        Ok(())
    }

    unsafe fn buttons(&self, left: f32, y: f32, v: &View, p: &Palette) -> Result<()> {
        let (ink, chip) = (self.brush(p.ink)?, self.brush(p.chip)?);
        let halo = |x: f32, e: WidgetEvent| if self.hover == Some(e) {
            self.rt.FillEllipse(&D2D1_ELLIPSE { point: pt(x, y), radiusX: 15.0, radiusY: 15.0 }, &chip);
        };
        let x = left + 26.0;
        halo(x, WidgetEvent::Cancel);
        self.rt.DrawLine(pt(x - 4.5, y - 4.5), pt(x + 4.5, y + 4.5), &ink, 1.6, None);
        self.rt.DrawLine(pt(x + 4.5, y - 4.5), pt(x - 4.5, y + 4.5), &ink, 1.6, None);
        if v.phase == Phase::Listening {
            let x = left + 60.0;
            halo(x, WidgetEvent::Stop);
            self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x - 5.0, y - 5.0, x + 5.0, y + 5.0), radiusX: 2.0, radiusY: 2.0 }, &ink);
        }
        Ok(())
    }

    unsafe fn voice(&self, l: f32, r: f32, y: f32, v: &View, p: &Palette) -> Result<()> {
        use sawt_core::wave::{draw, Form, Voice};
        let working = matches!(v.phase, Phase::Processing) || (v.loading && v.phase == Phase::Listening && self.energy < 0.05);
        let voice = Voice { history: &self.wave, energy: self.energy, time: v.started.elapsed().as_secs_f32(), working, calm: self.calm };
        for s in draw(&v.wave, &voice, r - l, BAR) {
            let k = s.tint.clamp(0.0, 1.0);
            let m = |a: f32, b: f32| a + (b - a) * k;
            let brush = self.brush(D2D1_COLOR_F { r: m(p.accent.r, p.second.r), g: m(p.accent.g, p.second.g), b: m(p.accent.b, p.second.b), a: s.alpha })?;
            match s.form {
                Form::Bar { x, half_width: w, half_height: h } => {
                    self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(l + x - w, y - h, l + x + w, y + h), radiusX: w, radiusY: w }, &brush);
                }
                Form::Dot { x, r } => self.rhombus(l + x, y, r, &brush)?,
                Form::Polygon(points) => {
                    let points: Vec<_> = points.into_iter().map(|(a, b)| pt(l + a, y + b)).collect();
                    let g = self.d2d.CreatePathGeometry()?;
                    let sink = g.Open()?;
                    // Ribbons cross over themselves; the crossings must stay filled.
                    sink.SetFillMode(D2D1_FILL_MODE_WINDING);
                    sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLines(&points[1..]);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    self.rt.FillGeometry(&g, &brush, None);
                }
            }
        }
        Ok(())
    }
}

fn pill_left(compact: bool) -> f32 {
    if compact { 100.0 } else { PAD }
}
