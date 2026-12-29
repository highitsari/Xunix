//! Desktop window manager for the Limine GOP framebuffer, styled after the macOS desktop
//! with the Cherry Dark palette (#800020 accent, #12060A background, #F2E6E9 text).
//!
//! Layout: a top menu bar (LUMEN name and menus on the left, date, clock, memory, and battery
//! status on the right), desktop widgets on the right side (clock and date, system info with
//! kernel version and uptime), a centered floating dock at the bottom with Terminal, Files,
//! Settings, and Info, and app windows in the area between them. Windows have traffic-light
//! controls and are either master-stack tiled or freely floating and draggable.
//!
//! Pointer handling (`pointer_down`, `pointer_move`, `pointer_up`) is fed by the PS/2 mouse
//! driver in mouse.rs. The framebuffer has no alpha blending, so translucent panels are
//! drawn as solid dark surfaces.
#![allow(dead_code)]

use core::arch::asm;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::font::{self, GLYPH_H, GLYPH_W};
use crate::framebuffer::Framebuffer;

pub const MENU_BAR_H: usize = 24;
pub const BORDER: usize = 1;
pub const TITLE_H: usize = 24;
const DOCK_H: usize = 56;
const DOCK_MARGIN: usize = 10;
const DOCK_RESERVE: usize = DOCK_H + 2 * DOCK_MARGIN;
const DOCK_PAD: usize = 12;
const DOCK_SLOT: usize = 64;
const DOCK_ICON: usize = 44;
const LIGHT: usize = 12;
const LIGHT_GAP: usize = 6;
const PAD_X: usize = 8;
const LINE_GAP: usize = 4;
const GAP: usize = 6;
const SHADOW_OFF: usize = 4;
const WIDGET_W: usize = 208;
const WIDGET_MARGIN: usize = 16;
const WIDGET_COL: usize = WIDGET_W + 2 * WIDGET_MARGIN;
const CLOCK_H: usize = 104;
const INFO_H: usize = 124;
const WIDGET_GAP: usize = 12;
const TIME_SCALE: usize = 4;
const MENU_LOGO_W: usize = 112;
const MENU_PAD: usize = 10;
const MENU_ITEMS: usize = 3;
const MENU_LABELS: [&str; MENU_ITEMS] = ["File", "View", "Terminal"];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub const CHERRY: u32 = 0x0080_0020;
const CHERRY_HOT: u32 = 0x00A0_2840;
pub const DESKTOP_BG: u32 = 0x0012_060A;
const MENUBAR_BG: u32 = 0x000B_0406;
const DOCK_BG: u32 = 0x0018_0A10;
const DOCK_BORDER: u32 = 0x0040_1A28;
const WIDGET_BG: u32 = 0x0018_0A12;
const WIDGET_BORDER: u32 = 0x0036_1A22;
const ICON_BG: u32 = 0x0026_0E18;
pub const TEXT_FG: u32 = 0x00F2_E6E9;
pub const TEXT_DIM: u32 = 0x00A8_8C94;
pub const WHITE: u32 = 0x00FF_FFFF;
const BORDER_IDLE: u32 = 0x0036_1A22;
const BORDER_FOCUS: u32 = 0x00B0_2A4A;
const TITLE_IDLE: u32 = 0x0024_0E16;
pub const CONTENT_BG: u32 = 0x000E_0508;
const SHADOW: u32 = 0x0004_0102;
const LIGHT_CLOSE: u32 = 0x00FF_5F57;
const LIGHT_MIN: u32 = 0x00FE_BC2E;
const LIGHT_ZOOM: u32 = 0x0028_C840;
const LIGHT_DIM: u32 = 0x0054_3A40;

static BOOT_EPOCH: AtomicU64 = AtomicU64::new(0);

/// Axis-aligned rectangle in framebuffer pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0, y: 0, width: 0, height: 0 };

    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Rect { x, y, width, height }
    }
}

fn contains(r: Rect, x: usize, y: usize) -> bool {
    x >= r.x && y >= r.y && x - r.x < r.width && y - r.y < r.height
}

/// Traffic-light button i (0 close, 1 minimize, 2 zoom) inside a window's titlebar.
fn light(r: Rect, i: usize) -> Rect {
    Rect::new(
        r.x + BORDER + PAD_X + i * (LIGHT + LIGHT_GAP),
        r.y + BORDER + (TITLE_H - LIGHT) / 2,
        LIGHT,
        LIGHT,
    )
}

fn close_button(r: Rect) -> Rect {
    light(r, 0)
}

fn min_button(r: Rect) -> Rect {
    light(r, 1)
}

fn zoom_button(r: Rect) -> Rect {
    light(r, 2)
}

fn title_x(r: Rect) -> usize {
    zoom_button(r).x + LIGHT + 12
}

fn titlebar(r: Rect) -> Rect {
    Rect::new(r.x + BORDER, r.y + BORDER, r.width.saturating_sub(2 * BORDER), TITLE_H)
}

/// A window: a titled, bordered frame with shadow, traffic-light controls, and text lines.
pub struct Window<'a> {
    pub title: &'a str,
    pub rect: Rect,
    pub focused: bool,
    pub lines: &'a [&'a str],
}

impl Window<'_> {
    /// Draws the shadow, border, titlebar with controls, and content.
    /// Windows too small to hold a titlebar are skipped.
    pub fn draw(&self, fb: &mut Framebuffer) {
        let r = self.rect;
        if r.width <= 2 * BORDER || r.height <= 2 * BORDER + TITLE_H {
            return;
        }
        fb.fill_rect(r.x + SHADOW_OFF, r.y + SHADOW_OFF, r.width, r.height, SHADOW);
        let border = if self.focused { BORDER_FOCUS } else { BORDER_IDLE };
        fb.fill_rect(r.x, r.y, r.width, r.height, border);

        let inner = Rect::new(
            r.x + BORDER,
            r.y + BORDER,
            r.width - 2 * BORDER,
            r.height - 2 * BORDER,
        );
        let (title_bg, title_fg) = if self.focused { (CHERRY, WHITE) } else { (TITLE_IDLE, TEXT_DIM) };
        fb.fill_rect(inner.x, inner.y, inner.width, TITLE_H, title_bg);

        let lights = [
            (close_button(r), LIGHT_CLOSE),
            (min_button(r), LIGHT_MIN),
            (zoom_button(r), LIGHT_ZOOM),
        ];
        for (btn, color) in lights.iter() {
            let c = if self.focused { *color } else { LIGHT_DIM };
            fill_circle(fb, *btn, c);
        }

        let tx = title_x(r);
        let title_max = (inner.x + inner.width).saturating_sub(tx + PAD_X);
        draw_text(fb, tx, inner.y + (TITLE_H - GLYPH_H) / 2, title_max, self.title, title_fg);

        let content_y = inner.y + TITLE_H;
        let content_h = inner.height - TITLE_H;
        fb.fill_rect(inner.x, content_y, inner.width, content_h, CONTENT_BG);
        for (i, line) in self.lines.iter().enumerate() {
            let ly = content_y + PAD_X + i * (GLYPH_H + LINE_GAP);
            if ly + GLYPH_H > content_y + content_h {
                break;
            }
            draw_text(fb, inner.x + PAD_X, ly, inner.width.saturating_sub(2 * PAD_X), line, TEXT_FG);
        }
    }
}

/// Fills a circle inscribed in rectangle `r`.
fn fill_circle(fb: &mut Framebuffer, r: Rect, color: u32) {
    let rad = (r.width / 2) as i32;
    let cx = (r.x + r.width / 2) as i32;
    let cy = (r.y + r.height / 2) as i32;
    for py in r.y..r.y + r.height {
        for px in r.x..r.x + r.width {
            let dx = px as i32 - cx;
            let dy = py as i32 - cy;
            if dx * dx + dy * dy <= rad * rad {
                fb.put_pixel(px, py, color);
            }
        }
    }
}

/// Draws 8x8 text at 1x scale, clipped to `max_w` pixels. Only foreground pixels are written.
fn draw_text(fb: &mut Framebuffer, x: usize, y: usize, max_w: usize, text: &str, fg: u32) {
    let mut cx = x;
    for &byte in text.as_bytes() {
        if cx + GLYPH_W > x + max_w {
            break;
        }
        let glyph = font::glyph(byte);
        for (gy, &bits) in glyph.iter().enumerate() {
            for gx in 0..GLYPH_W {
                if (bits >> gx) & 1 == 1 {
                    fb.put_pixel(cx + gx, y + gy, fg);
                }
            }
        }
        cx += GLYPH_W;
    }
}

/// Draws text scaled by an integer factor (each glyph pixel becomes a scale x scale block).
fn draw_text_scaled(fb: &mut Framebuffer, x: usize, y: usize, scale: usize, text: &str, fg: u32) {
    let mut cx = x;
    for &byte in text.as_bytes() {
        let glyph = font::glyph(byte);
        for (gy, &bits) in glyph.iter().enumerate() {
            for gx in 0..GLYPH_W {
                if (bits >> gx) & 1 == 1 {
                    fb.fill_rect(cx + gx * scale, y + gy * scale, scale, scale, fg);
                }
            }
        }
        cx += GLYPH_W * scale;
    }
}

/// Master-stack layout. Fills `out` with up to `n` rectangles inside `area`, inset by a gap
/// that leaves room for shadows. Window 0 takes the left half; the rest stack on the right.
pub fn tile(area: Rect, out: &mut [Rect], n: usize) -> usize {
    let n = n.min(out.len());
    if n == 0 {
        return 0;
    }
    let a = Rect::new(
        area.x + GAP,
        area.y + GAP,
        area.width.saturating_sub(2 * GAP + SHADOW_OFF),
        area.height.saturating_sub(2 * GAP + SHADOW_OFF),
    );
    if n == 1 {
        out[0] = a;
        return 1;
    }
    let master_w = a.width.saturating_sub(GAP) / 2;
    out[0] = Rect::new(a.x, a.y, master_w, a.height);

    let stack = n - 1;
    let stack_x = a.x + master_w + GAP;
    let stack_w = a.width.saturating_sub(master_w + GAP);
    let avail = a.height.saturating_sub((stack - 1) * GAP);
    let base_h = avail / stack;
    let mut y = a.y;
    for i in 0..stack {
        let h = if i == stack - 1 { (a.y + a.height).saturating_sub(y) } else { base_h };
        out[i + 1] = Rect::new(stack_x, y, stack_w, h);
        y += h + GAP;
    }
    n
}

/// Fixed-size text buffer for building lines without allocation.
struct LineBuf {
    buf: [u8; 80],
    len: usize,
}

impl LineBuf {
    const fn new() -> Self {
        LineBuf { buf: [0; 80], len: 0 }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl Write for LineBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Reads one CMOS register through ports 0x70 (index) and 0x71 (data).
fn cmos_read(reg: u8) -> u8 {
    let value: u8;
    unsafe {
        asm!("out dx, al", in("dx") 0x70u16, in("al") reg, options(nostack));
        asm!("in al, dx", in("dx") 0x71u16, out("al") value, options(nostack));
    }
    value
}

#[derive(Clone, Copy)]
struct DateTime {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    min: i64,
    sec: i64,
}

/// Reads the CMOS real-time clock. Handles BCD and 12-hour modes.
fn rtc_datetime() -> DateTime {
    while cmos_read(0x0A) & 0x80 != 0 {}
    let status = cmos_read(0x0B);
    let binary = status & 0x04 != 0;
    let twelve = status & 0x02 == 0;
    let conv = |v: u8| -> i64 {
        if binary {
            v as i64
        } else {
            ((v >> 4) * 10 + (v & 0x0F)) as i64
        }
    };
    let sec = conv(cmos_read(0x00));
    let min = conv(cmos_read(0x02));
    let hour_raw = cmos_read(0x04);
    let pm = hour_raw & 0x80 != 0;
    let mut hour = conv(hour_raw & 0x7F);
    if twelve {
        if pm && hour < 12 {
            hour += 12;
        } else if !pm && hour == 12 {
            hour = 0;
        }
    }
    let day = conv(cmos_read(0x07));
    let month = conv(cmos_read(0x08));
    let year = conv(cmos_read(0x09));
    DateTime { year: 2000 + year, month, day, hour, min, sec }
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn epoch_secs(dt: DateTime) -> i64 {
    days_from_civil(dt.year, dt.month, dt.day) * 86400 + dt.hour * 3600 + dt.min * 60 + dt.sec
}

fn weekday(dt: DateTime) -> &'static str {
    let days = days_from_civil(dt.year, dt.month, dt.day);
    WEEKDAYS[(days + 4).rem_euclid(7) as usize]
}

fn month_index(dt: DateTime) -> usize {
    (dt.month - 1).clamp(0, 11) as usize
}

/// Seconds since the desktop was created.
fn uptime_secs() -> u64 {
    let now = epoch_secs(rtc_datetime());
    (now - BOOT_EPOCH.load(Ordering::Relaxed) as i64).max(0) as u64
}

/// Applications that can own a window. Window slot i is APPS[i]; slot 0 is the terminal,
/// which cannot be closed or minimized because the keyboard shell draws into it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum App {
    Terminal,
    Files,
    Settings,
    Info,
}

pub const APPS: [App; 4] = [App::Terminal, App::Files, App::Settings, App::Info];

impl App {
    fn title(self) -> &'static str {
        match self {
            App::Terminal => "terminal",
            App::Files => "files",
            App::Settings => "settings",
            App::Info => "system info",
        }
    }

    fn label(self) -> &'static str {
        match self {
            App::Terminal => "Terminal",
            App::Files => "Files",
            App::Settings => "Settings",
            App::Info => "System Info",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            App::Terminal => ">_",
            App::Files => "FM",
            App::Settings => "[]",
            App::Info => "i",
        }
    }
}

// Terminal window rectangle, published by `Desktop::render` for `terminal_rect`.
static TERM_RECT: [AtomicUsize; 4] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];

#[derive(Clone, Copy)]
struct WinState {
    open: bool,
    minimized: bool,
    float: Rect,
}

/// Full desktop state: window open/minimize/focus, layout mode, and drag.
pub struct Desktop {
    wins: [WinState; 4],
    focus: usize,
    floating: bool,
    drag: Option<(usize, usize, usize)>,
}

/// Work area: the region between the menu bar and the dock, left of the widget column.
fn work_area(w: usize, h: usize) -> Rect {
    Rect::new(
        0,
        MENU_BAR_H,
        w.saturating_sub(WIDGET_COL),
        h.saturating_sub(MENU_BAR_H + DOCK_RESERVE),
    )
}

/// Default floating rectangle for window slot i, cascaded so windows do not stack exactly.
fn cascade(area: Rect, i: usize) -> Rect {
    Rect::new(
        area.x + 24 + i * 36,
        area.y + 20 + i * 28,
        area.width * 5 / 8,
        area.height * 3 / 4,
    )
}

fn menu_item_rect(k: usize) -> Rect {
    let mut x = MENU_LOGO_W;
    for label in MENU_LABELS.iter().take(k) {
        x += label.len() * GLYPH_W + 2 * PAD_X;
    }
    let width = MENU_LABELS[k].len() * GLYPH_W + 2 * PAD_X;
    Rect::new(x, 0, width, MENU_BAR_H)
}

fn dock_rect(w: usize, h: usize) -> Rect {
    let width = APPS.len() * DOCK_SLOT + 2 * DOCK_PAD;
    Rect::new(
        w.saturating_sub(width) / 2,
        h.saturating_sub(DOCK_H + DOCK_MARGIN),
        width,
        DOCK_H,
    )
}

fn dock_slot(w: usize, h: usize, i: usize) -> Rect {
    let d = dock_rect(w, h);
    Rect::new(d.x + DOCK_PAD + i * DOCK_SLOT, d.y, DOCK_SLOT, d.height)
}

fn panel(fb: &mut Framebuffer, r: Rect) {
    fb.fill_rect(r.x, r.y, r.width, r.height, WIDGET_BORDER);
    fb.fill_rect(r.x + 1, r.y + 1, r.width - 2, r.height - 2, WIDGET_BG);
    fb.fill_rect(r.x + 1, r.y + 1, r.width - 2, 2, CHERRY);
}

impl Desktop {
    pub fn new(w: usize, h: usize) -> Self {
        BOOT_EPOCH.store(epoch_secs(rtc_datetime()).max(0) as u64, Ordering::Relaxed);
        let area = work_area(w, h);
        let mut wins = [WinState { open: false, minimized: false, float: Rect::ZERO }; 4];
        for i in 0..4 {
            wins[i].float = cascade(area, i);
        }
        wins[0].open = true;
        wins[3].open = true;
        Desktop { wins, focus: 0, floating: false, drag: None }
    }

    fn visible(&self, i: usize) -> bool {
        self.wins[i].open && !self.wins[i].minimized
    }

    /// Screen rectangle for each window slot, or None if the window is hidden.
    fn layout(&self, w: usize, h: usize) -> [Option<Rect>; 4] {
        let mut out = [None; 4];
        if self.floating {
            for i in 0..4 {
                if self.visible(i) {
                    out[i] = Some(self.wins[i].float);
                }
            }
            return out;
        }
        let mut idx = [0usize; 4];
        let mut n = 0;
        for i in 0..4 {
            if self.visible(i) {
                idx[n] = i;
                n += 1;
            }
        }
        let mut rects = [Rect::ZERO; 4];
        let placed = tile(work_area(w, h), &mut rects, n);
        for k in 0..placed {
            out[idx[k]] = Some(rects[k]);
        }
        out
    }

    fn open_app(&mut self, i: usize) {
        self.wins[i].open = true;
        self.wins[i].minimized = false;
        self.focus = i;
    }

    fn next_focus(&self, skip: usize) -> usize {
        for i in 0..4 {
            if i != skip && self.visible(i) {
                return i;
            }
        }
        0
    }

    fn close_app(&mut self, i: usize) {
        if i == 0 {
            return;
        }
        self.wins[i].open = false;
        self.wins[i].minimized = false;
        if self.focus == i {
            self.focus = self.next_focus(i);
        }
    }

    fn minimize_app(&mut self, i: usize) {
        if i == 0 {
            return;
        }
        self.wins[i].minimized = true;
        if self.focus == i {
            self.focus = self.next_focus(i);
        }
    }

    pub fn toggle_floating(&mut self) {
        self.floating = !self.floating;
        self.drag = None;
    }

    /// Renders the whole desktop: background, widgets, windows, dock, and menu bar.
    /// Publishes the terminal window rectangle so `terminal_rect` stays in sync.
    pub fn render(&self, fb: &mut Framebuffer) {
        let (w, h) = (fb.width(), fb.height());
        fb.clear(DESKTOP_BG);
        self.draw_widgets(fb, w, h);

        let rects = self.layout(w, h);
        let t = rects[0].unwrap_or(Rect::ZERO);
        TERM_RECT[0].store(t.x, Ordering::Relaxed);
        TERM_RECT[1].store(t.y, Ordering::Relaxed);
        TERM_RECT[2].store(t.width, Ordering::Relaxed);
        TERM_RECT[3].store(t.height, Ordering::Relaxed);

        let mut res = LineBuf::new();
        let _ = write!(res, "resolution  {}x{} px", w, h);
        let mut lay = LineBuf::new();
        let _ = write!(lay, "layout      {}", if self.floating { "floating" } else { "master-stack" });
        let dt = rtc_datetime();
        let mut clk = LineBuf::new();
        let _ = write!(clk, "rtc         {:02}:{:02}:{:02}", dt.hour, dt.min, dt.sec);

        let no_lines: [&str; 0] = [];
        let files_lines = [
            "/",
            "  boot/",
            "  docs/",
            "  home/",
            "  kernel.elf",
            "  readme.txt",
        ];
        let settings_lines = [
            "Theme         Cherry Dark",
            "Accent        #800020",
            lay.as_str(),
            "Menu bar      top, 24 px",
            "Dock          4 apps, centered",
        ];
        let info_lines = [
            "LUMEN OS",
            "Xunix v0.1.0",
            "",
            "bare-metal x86_64 kernel",
            "written in Rust (no_std)",
            "boot: Limine protocol",
            "serial: COM1 115200 8N1",
            res.as_str(),
            clk.as_str(),
            "battery       N/A",
            "memory        N/A",
        ];
        let lines_for: [&[&str]; 4] = [
            &no_lines[..],
            &files_lines[..],
            &settings_lines[..],
            &info_lines[..],
        ];

        // Unfocused windows first, focused window last so it sits on top.
        for pass in 0..2 {
            for i in 0..4 {
                let focused = i == self.focus;
                if focused != (pass == 1) {
                    continue;
                }
                if let Some(r) = rects[i] {
                    let win = Window {
                        title: APPS[i].title(),
                        rect: r,
                        focused,
                        lines: lines_for[i],
                    };
                    win.draw(fb);
                }
            }
        }

        self.draw_dock(fb, w, h);
        self.draw_menubar(fb, w, h);
    }

    /// Right-side widget column: clock and date, then system info with uptime.
    fn draw_widgets(&self, fb: &mut Framebuffer, w: usize, h: usize) {
        let _ = h;
        let dt = rtc_datetime();
        let x = w.saturating_sub(WIDGET_W + WIDGET_MARGIN);
        let y = MENU_BAR_H + WIDGET_MARGIN;

        let clock = Rect::new(x, y, WIDGET_W, CLOCK_H);
        panel(fb, clock);
        let mut hm = LineBuf::new();
        let _ = write!(hm, "{:02}:{:02}", dt.hour, dt.min);
        let tw = hm.as_str().len() * GLYPH_W * TIME_SCALE;
        draw_text_scaled(
            fb,
            x + WIDGET_W.saturating_sub(tw) / 2,
            y + 18,
            TIME_SCALE,
            hm.as_str(),
            TEXT_FG,
        );
        let mut day = LineBuf::new();
        let _ = write!(
            day,
            "{}, {} {}, {:04}",
            weekday(dt),
            MONTHS[month_index(dt)],
            dt.day,
            dt.year
        );
        let dw = day.as_str().len() * GLYPH_W;
        draw_text(
            fb,
            x + WIDGET_W.saturating_sub(dw) / 2,
            y + CLOCK_H - 26,
            WIDGET_W,
            day.as_str(),
            TEXT_DIM,
        );

        let info_y = y + CLOCK_H + WIDGET_GAP;
        panel(fb, Rect::new(x, info_y, WIDGET_W, INFO_H));
        let s = uptime_secs();
        let mut up = LineBuf::new();
        let _ = write!(
            up,
            "uptime  {}d {:02}:{:02}:{:02}",
            s / 86400,
            (s % 86400) / 3600,
            (s % 3600) / 60,
            s % 60
        );
        let mut disp = LineBuf::new();
        let _ = write!(disp, "display {}x{}", w, h);
        let rows: [&str; 6] = [
            "SYSTEM",
            "kernel  0.1.0-alpha",
            up.as_str(),
            disp.as_str(),
            "memory  N/A",
            "battery N/A",
        ];
        for (i, row) in rows.iter().enumerate() {
            let color = if i == 0 { TEXT_DIM } else { TEXT_FG };
            draw_text(
                fb,
                x + PAD_X + 4,
                info_y + PAD_X + i * (GLYPH_H + LINE_GAP) + 4,
                WIDGET_W.saturating_sub(2 * PAD_X),
                row,
                color,
            );
        }
    }

    /// Top menu bar: LUMEN name and menus on the left, status on the right.
    fn draw_menubar(&self, fb: &mut Framebuffer, w: usize, h: usize) {
        let _ = h;
        fb.fill_rect(0, 0, w, MENU_BAR_H, MENUBAR_BG);
        fb.fill_rect(0, MENU_BAR_H - 1, w, 1, BORDER_IDLE);

        fb.fill_rect(MENU_PAD, (MENU_BAR_H - 10) / 2, 10, 10, CHERRY);
        draw_text(fb, MENU_PAD + 16, (MENU_BAR_H - GLYPH_H) / 2, MENU_LOGO_W, "LUMEN", WHITE);

        for (k, label) in MENU_LABELS.iter().enumerate() {
            let r = menu_item_rect(k);
            draw_text(fb, r.x + PAD_X, (MENU_BAR_H - GLYPH_H) / 2, r.width - 2 * PAD_X, label, TEXT_FG);
        }

        let dt = rtc_datetime();
        let mut st = LineBuf::new();
        let _ = write!(
            st,
            "MEM N/A   BAT N/A   {} {} {}  {:02}:{:02}:{:02}",
            weekday(dt),
            MONTHS[month_index(dt)],
            dt.day,
            dt.hour,
            dt.min,
            dt.sec
        );
        let tw = st.as_str().len() * GLYPH_W;
        let sx = w.saturating_sub(tw + MENU_PAD);
        draw_text(fb, sx, (MENU_BAR_H - GLYPH_H) / 2, w - sx, st.as_str(), TEXT_FG);
    }

    /// Centered floating dock with rounded-style border and one icon per app.
    fn draw_dock(&self, fb: &mut Framebuffer, w: usize, h: usize) {
        let d = dock_rect(w, h);
        fb.fill_rect(d.x, d.y, d.width, d.height, DOCK_BORDER);
        fb.fill_rect(d.x + 1, d.y + 1, d.width - 2, d.height - 2, DOCK_BG);
        for (i, app) in APPS.iter().enumerate() {
            let s = dock_slot(w, h, i);
            let icon = Rect::new(
                s.x + (DOCK_SLOT - DOCK_ICON) / 2,
                d.y + 4,
                DOCK_ICON,
                DOCK_ICON,
            );
            fb.fill_rect(icon.x, icon.y, icon.width, icon.height, ICON_BG);
            fb.fill_rect(icon.x, icon.y, icon.width, 2, CHERRY);
            let g = app.glyph();
            let gx = icon.x + icon.width.saturating_sub(g.len() * GLYPH_W) / 2;
            let gy = icon.y + icon.height.saturating_sub(GLYPH_H) / 2;
            draw_text(fb, gx, gy, icon.width, g, WHITE);
            if self.wins[i].open {
                fb.fill_rect(s.x + (DOCK_SLOT - 4) / 2, d.y + DOCK_H - 8, 4, 4, TEXT_FG);
            }
        }
    }

    /// Handles a pointer press at (x, y) on a w x h framebuffer.
    pub fn pointer_down(&mut self, w: usize, h: usize, x: usize, y: usize) {
        if y < MENU_BAR_H {
            for k in 0..MENU_ITEMS {
                if contains(menu_item_rect(k), x, y) {
                    self.menu_action(k);
                    return;
                }
            }
            return;
        }

        if y >= h.saturating_sub(DOCK_RESERVE) {
            if contains(dock_rect(w, h), x, y) {
                for i in 0..APPS.len() {
                    if contains(dock_slot(w, h, i), x, y) {
                        self.open_app(i);
                        return;
                    }
                }
            }
            return;
        }

        let rects = self.layout(w, h);
        let order = [self.focus, 3, 2, 1, 0];
        for &i in order.iter() {
            let r = match rects[i] {
                Some(r) => r,
                None => continue,
            };
            if !contains(r, x, y) {
                continue;
            }
            if i != 0 && contains(close_button(r), x, y) {
                self.close_app(i);
                return;
            }
            if i != 0 && contains(min_button(r), x, y) {
                self.minimize_app(i);
                return;
            }
            if contains(zoom_button(r), x, y) {
                self.toggle_floating();
                return;
            }
            self.focus = i;
            if self.floating && contains(titlebar(r), x, y) {
                self.drag = Some((i, x - r.x, y - r.y));
            }
            return;
        }
    }

    fn menu_action(&mut self, k: usize) {
        match k {
            0 => self.open_app(1),
            1 => self.toggle_floating(),
            _ => self.open_app(0),
        }
    }

    /// Moves a dragged floating window so it follows the pointer inside the work area.
    pub fn pointer_move(&mut self, w: usize, h: usize, x: usize, y: usize) {
        let (i, dx, dy) = match self.drag {
            Some(d) => d,
            None => return,
        };
        if !self.floating {
            self.drag = None;
            return;
        }
        let area = work_area(w, h);
        let r = self.wins[i].float;
        let nx = x
            .saturating_sub(dx)
            .max(area.x)
            .min((area.x + area.width).saturating_sub(r.width));
        let ny = y
            .saturating_sub(dy)
            .max(area.y)
            .min((area.y + area.height).saturating_sub(r.height));
        self.wins[i].float.x = nx;
        self.wins[i].float.y = ny;
    }

    pub fn pointer_up(&mut self) {
        self.drag = None;
    }
}

/// Rectangle of the terminal window as last published by `Desktop::render`.
/// Terminal output is drawn into this rectangle, so it must match the rendered layout.
pub fn terminal_rect(_fb_w: usize, _fb_h: usize) -> Rect {
    Rect::new(
        TERM_RECT[0].load(Ordering::Relaxed),
        TERM_RECT[1].load(Ordering::Relaxed),
        TERM_RECT[2].load(Ordering::Relaxed),
        TERM_RECT[3].load(Ordering::Relaxed),
    )
}

/// Top-left pixel of text line `i` inside a window's content area.
pub fn line_pos(r: Rect, i: usize) -> (usize, usize) {
    (
        r.x + BORDER + PAD_X,
        r.y + BORDER + TITLE_H + PAD_X + i * (GLYPH_H + LINE_GAP),
    )
}

/// How many text lines fit in a window's content area. Matches the clipping in `Window::draw`.
pub fn content_rows(r: Rect) -> usize {
    if r.width <= 2 * BORDER || r.height <= 2 * BORDER + TITLE_H {
        return 0;
    }
    let content_h = r.height - 2 * BORDER - TITLE_H;
    let need = PAD_X + GLYPH_H;
    if content_h < need {
        return 0;
    }
    (content_h - need) / (GLYPH_H + LINE_GAP) + 1
}
