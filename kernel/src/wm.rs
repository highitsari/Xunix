//! Desktop window manager for the Limine GOP framebuffer.
//!
//! Layout: a desktop icon column on the left, a bottom taskbar (Start button, one tab per
//! open app, and a tray with battery, memory, and RTC clock), and a work area holding app
//! windows. Windows have styled titlebars with minimize and close buttons and a soft drop
//! shadow. Windows are either master-stack tiled or freely floating and draggable.
//! Colors follow the Cherry Dark theme; the Start button uses #800020.
//!
//! Pointer handling (`Desktop::pointer_down`, `pointer_move`, `pointer_up`) is implemented
//! but no pointer driver is wired yet, so the keyboard terminal remains the only input.
#![allow(dead_code)]

use core::arch::asm;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::font::{self, GLYPH_H, GLYPH_W};
use crate::framebuffer::Framebuffer;

pub const TASKBAR_H: usize = 30;
pub const BORDER: usize = 1;
pub const TITLE_H: usize = 22;
const BTN: usize = 14;
const PAD_X: usize = 8;
const LINE_GAP: usize = 4;
const GAP: usize = 6;
const SHADOW_OFF: usize = 3;
const ICON_COL_W: usize = 96;
const ICON_SIZE: usize = 48;
const ICON_X: usize = 24;
const ICON_Y0: usize = 16;
const ICON_STEP: usize = 76;
const START_W: usize = 84;
const TAB_W: usize = 128;
const MENU_W: usize = 180;
const MENU_ITEM_H: usize = 24;
const MENU_ITEMS: usize = 5;

pub const CHERRY: u32 = 0x0080_0020;
const CHERRY_HOT: u32 = 0x00A0_2840;
pub const DESKTOP_BG: u32 = 0x0012_060A;
pub const TASKBAR_BG: u32 = 0x0010_0508;
const TAB_BG: u32 = 0x0026_0C16;
const TAB_ACTIVE: u32 = 0x0060_1830;
const TRAY_BG: u32 = 0x0018_0A10;
const MENU_BG: u32 = 0x0018_0A12;
const ICON_BG: u32 = 0x002A_0E18;
const BAR_FG: u32 = 0x00FF_FFFF;
pub const TEXT_FG: u32 = 0x00F2_E6E9;
pub const TEXT_DIM: u32 = 0x00A8_8C94;
pub const WHITE: u32 = 0x00FF_FFFF;
const BORDER_IDLE: u32 = 0x0036_1A22;
const BORDER_FOCUS: u32 = 0x00B0_2A4A;
const TITLE_IDLE: u32 = 0x0024_0E16;
pub const CONTENT_BG: u32 = 0x000E_0508;
const SHADOW: u32 = 0x0004_0102;
const BTN_BG: u32 = 0x0033_1A24;
const BTN_CLOSE: u32 = 0x00A8_1E3C;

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

fn close_button(r: Rect) -> Rect {
    let inner_right = (r.x + r.width).saturating_sub(BORDER);
    let x = inner_right.saturating_sub(BTN + 4);
    Rect::new(x, r.y + BORDER + (TITLE_H - BTN) / 2, BTN, BTN)
}

fn min_button(r: Rect) -> Rect {
    let c = close_button(r);
    Rect::new(c.x.saturating_sub(BTN + 4), c.y, BTN, BTN)
}

fn titlebar(r: Rect) -> Rect {
    Rect::new(r.x + BORDER, r.y + BORDER, r.width.saturating_sub(2 * BORDER), TITLE_H)
}

/// A window: a titled, bordered frame with shadow, titlebar buttons, and text lines.
pub struct Window<'a> {
    pub title: &'a str,
    pub rect: Rect,
    pub focused: bool,
    pub lines: &'a [&'a str],
}

impl Window<'_> {
    /// Draws the shadow, border, styled titlebar, buttons, and content.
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

        let close = close_button(r);
        let min = min_button(r);
        let title_max = min.x.saturating_sub(inner.x + PAD_X + 4);
        draw_text(fb, inner.x + PAD_X, inner.y + (TITLE_H - GLYPH_H) / 2, title_max, self.title, title_fg);
        draw_button(fb, min, "-", BTN_BG, TEXT_FG);
        draw_button(fb, close, "x", BTN_CLOSE, WHITE);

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

fn draw_button(fb: &mut Framebuffer, r: Rect, label: &str, bg: u32, fg: u32) {
    fb.fill_rect(r.x, r.y, r.width, r.height, bg);
    let x = r.x + r.width.saturating_sub(GLYPH_W) / 2;
    let y = r.y + r.height.saturating_sub(GLYPH_H) / 2;
    draw_text(fb, x, y, r.width, label, fg);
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

/// Reads the RTC clock as (hours, minutes, seconds). Handles BCD and 12-hour modes.
fn rtc_time() -> (u8, u8, u8) {
    while cmos_read(0x0A) & 0x80 != 0 {}
    let b = cmos_read(0x0B);
    let bin = b & 0x04 != 0;
    let twelve = b & 0x02 == 0;
    let conv = |v: u8| if bin { v } else { (v >> 4) * 10 + (v & 0x0F) };
    let s = conv(cmos_read(0x00));
    let m = conv(cmos_read(0x02));
    let hr = cmos_read(0x04);
    let pm = hr & 0x80 != 0;
    let mut h = conv(hr & 0x7F);
    if twelve {
        if pm && h < 12 {
            h += 12;
        } else if !pm && h == 12 {
            h = 0;
        }
    }
    (h, m, s)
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

const MENU_LABELS: [&str; MENU_ITEMS] = ["Terminal", "Files", "Settings", "System Info", "Tiling / Floating"];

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

/// Full desktop state: window open/minimize/focus, layout mode, start menu, and drag.
pub struct Desktop {
    wins: [WinState; 4],
    focus: usize,
    floating: bool,
    menu_open: bool,
    drag: Option<(usize, usize, usize)>,
}

/// Work area: everything right of the icon column and above the taskbar.
fn work_area(w: usize, h: usize) -> Rect {
    Rect::new(ICON_COL_W, 0, w.saturating_sub(ICON_COL_W), h.saturating_sub(TASKBAR_H))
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

fn start_rect(h: usize) -> Rect {
    Rect::new(0, h.saturating_sub(TASKBAR_H), START_W, TASKBAR_H)
}

fn tab_rect(h: usize, i: usize) -> Rect {
    Rect::new(
        START_W + 6 + i * (TAB_W + 4),
        h.saturating_sub(TASKBAR_H) + 4,
        TAB_W,
        TASKBAR_H - 8,
    )
}

fn menu_rect(h: usize) -> Rect {
    let height = MENU_ITEMS * MENU_ITEM_H + 8;
    Rect::new(0, h.saturating_sub(TASKBAR_H + height), MENU_W, height)
}

fn menu_item_rect(h: usize, k: usize) -> Rect {
    let m = menu_rect(h);
    Rect::new(m.x + 4, m.y + 4 + k * MENU_ITEM_H, m.width - 8, MENU_ITEM_H)
}

fn icon_rect(i: usize) -> Rect {
    Rect::new(ICON_X, ICON_Y0 + i * ICON_STEP, ICON_SIZE, ICON_SIZE)
}

impl Desktop {
    pub fn new(w: usize, h: usize) -> Self {
        let area = work_area(w, h);
        let mut wins = [WinState { open: false, minimized: false, float: Rect::ZERO }; 4];
        for i in 0..4 {
            wins[i].float = cascade(area, i);
        }
        wins[0].open = true;
        wins[3].open = true;
        Desktop { wins, focus: 0, floating: false, menu_open: false, drag: None }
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

    /// Renders the whole desktop: background, icons, windows, taskbar, and start menu.
    /// Publishes the terminal window rectangle so `terminal_rect` stays in sync.
    pub fn render(&self, fb: &mut Framebuffer) {
        let (w, h) = (fb.width(), fb.height());
        fb.clear(DESKTOP_BG);
        self.draw_icons(fb);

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
        let (hh, mm, ss) = rtc_time();
        let mut clk = LineBuf::new();
        let _ = write!(clk, "rtc         {:02}:{:02}:{:02}", hh, mm, ss);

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
            "Taskbar       bottom, 30 px",
            "Icons         4 shortcuts",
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

        self.draw_taskbar(fb);
        if self.menu_open {
            self.draw_menu(fb);
        }
    }

    fn draw_icons(&self, fb: &mut Framebuffer) {
        for (i, app) in APPS.iter().enumerate() {
            let r = icon_rect(i);
            fb.fill_rect(r.x, r.y, r.width, r.height, ICON_BG);
            fb.fill_rect(r.x, r.y, r.width, 2, CHERRY);
            let g = app.glyph();
            let gx = r.x + r.width.saturating_sub(g.len() * GLYPH_W) / 2;
            let gy = r.y + (r.height - GLYPH_H) / 2;
            draw_text(fb, gx, gy, r.width, g, WHITE);
            let label = app.label();
            let lx = (ICON_COL_W.saturating_sub(label.len() * GLYPH_W)) / 2;
            draw_text(fb, lx, r.y + ICON_SIZE + 4, ICON_COL_W, label, TEXT_FG);
        }
    }

    fn draw_taskbar(&self, fb: &mut Framebuffer) {
        let (w, h) = (fb.width(), fb.height());
        let y0 = h.saturating_sub(TASKBAR_H);
        fb.fill_rect(0, y0, w, TASKBAR_H, TASKBAR_BG);
        fb.fill_rect(0, y0, w, 1, CHERRY);

        let s = start_rect(h);
        let start_bg = if self.menu_open { CHERRY_HOT } else { CHERRY };
        fb.fill_rect(s.x, s.y + 1, s.width, s.height - 1, start_bg);
        draw_text(fb, s.x + PAD_X, y0 + (TASKBAR_H - GLYPH_H) / 2, s.width - PAD_X, "XUNIX", BAR_FG);

        for i in 0..4 {
            if !self.wins[i].open {
                continue;
            }
            let t = tab_rect(h, i);
            let minimized = self.wins[i].minimized;
            let active = i == self.focus && !minimized;
            let bg = if active { TAB_ACTIVE } else { TAB_BG };
            fb.fill_rect(t.x, t.y, t.width, t.height, bg);
            if active {
                fb.fill_rect(t.x, t.y + t.height - 2, t.width, 2, CHERRY_HOT);
            }
            let fg = if minimized { TEXT_DIM } else { WHITE };
            draw_text(fb, t.x + PAD_X, t.y + (t.height - GLYPH_H) / 2, t.width - 2 * PAD_X, APPS[i].title(), fg);
        }

        let (hh, mm, ss) = rtc_time();
        let mut tray = LineBuf::new();
        let _ = write!(tray, "BAT N/A  MEM N/A  {:02}:{:02}:{:02}", hh, mm, ss);
        let text = tray.as_str();
        let tw = text.len() * GLYPH_W + 2 * PAD_X;
        let tx = w.saturating_sub(tw);
        fb.fill_rect(tx, y0 + 1, w - tx, TASKBAR_H - 1, TRAY_BG);
        draw_text(fb, tx + PAD_X, y0 + (TASKBAR_H - GLYPH_H) / 2, w - tx, text, TEXT_FG);
    }

    fn draw_menu(&self, fb: &mut Framebuffer) {
        let (w, h) = (fb.width(), fb.height());
        let _ = w;
        let m = menu_rect(h);
        fb.fill_rect(m.x, m.y, m.width, m.height, CHERRY);
        fb.fill_rect(m.x + 1, m.y + 1, m.width - 2, m.height - 2, MENU_BG);
        for (k, label) in MENU_LABELS.iter().enumerate() {
            let r = menu_item_rect(h, k);
            draw_text(fb, r.x + PAD_X, r.y + (r.height - GLYPH_H) / 2, r.width - 2 * PAD_X, label, TEXT_FG);
        }
    }

    fn activate_menu(&mut self, k: usize) {
        if k < 4 {
            self.open_app(k);
        } else {
            self.toggle_floating();
        }
    }

    /// Handles a pointer press at (x, y) on a w x h framebuffer.
    pub fn pointer_down(&mut self, w: usize, h: usize, x: usize, y: usize) {
        if y >= h.saturating_sub(TASKBAR_H) {
            self.menu_open = false;
            if contains(start_rect(h), x, y) {
                self.menu_open = !self.menu_open;
                return;
            }
            for i in 0..4 {
                if self.wins[i].open && contains(tab_rect(h, i), x, y) {
                    if self.focus == i && !self.wins[i].minimized {
                        self.minimize_app(i);
                    } else {
                        self.wins[i].minimized = false;
                        self.focus = i;
                    }
                    return;
                }
            }
            return;
        }

        if self.menu_open {
            self.menu_open = false;
            let m = menu_rect(h);
            if contains(m, x, y) {
                for k in 0..MENU_ITEMS {
                    if contains(menu_item_rect(h, k), x, y) {
                        self.activate_menu(k);
                        return;
                    }
                }
                return;
            }
        }

        if x < ICON_COL_W {
            for i in 0..4 {
                if contains(icon_rect(i), x, y) {
                    self.open_app(i);
                    return;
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
            self.focus = i;
            if self.floating && contains(titlebar(r), x, y) {
                self.drag = Some((i, x - r.x, y - r.y));
            }
            return;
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
        let nx = x.saturating_sub(dx).max(area.x).min((area.x + area.width).saturating_sub(r.width));
        let ny = y.saturating_sub(dy).max(area.y).min((area.y + area.height).saturating_sub(r.height));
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
