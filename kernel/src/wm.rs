//! Lightweight tiling window manager for the Limine GOP framebuffer.
//!
//! Draws a status bar along the top of the screen and tiles windows in a master-stack
//! layout below it: the first window fills the left half, and the remaining windows
//! split the right half vertically. The focused window gets a wine-red border and title.
//! Text is drawn with the embedded 8x8 font. Colors follow the Cherry Dark theme.

use core::fmt::{self, Write};

use crate::font::{self, GLYPH_H, GLYPH_W};
use crate::framebuffer::Framebuffer;

pub const BAR_H: usize = 24;
pub const BORDER: usize = 2;
pub const TITLE_H: usize = 16;
const PAD_X: usize = 8;
const LINE_GAP: usize = 4;

pub const DESKTOP_BG: u32 = 0x0012_060A;
pub const BAR_BG: u32 = 0x0080_0020;
pub const BAR_FG: u32 = 0x00FF_FFFF;
pub const TEXT_FG: u32 = 0x00F2_E6E9;
pub const TEXT_DIM: u32 = 0x00A8_8C94;
pub const WHITE: u32 = 0x00FF_FFFF;
pub const BORDER_IDLE: u32 = 0x0036_1A22;
pub const BORDER_FOCUS: u32 = 0x00B0_2A4A;
pub const TITLE_IDLE: u32 = 0x0024_0E16;
pub const CONTENT_BG: u32 = 0x000E_0508;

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

/// A window: a titled, bordered frame around a block of text lines.
pub struct Window<'a> {
    pub title: &'a str,
    pub rect: Rect,
    pub focused: bool,
    pub lines: &'a [&'a str],
}

impl Window<'_> {
    /// Draws the border, title bar, and content. Windows too small to hold a title are skipped.
    pub fn draw(&self, fb: &mut Framebuffer) {
        let r = self.rect;
        if r.width <= 2 * BORDER || r.height <= 2 * BORDER + TITLE_H {
            return;
        }
        let border = if self.focused { BORDER_FOCUS } else { BORDER_IDLE };
        fb.fill_rect(r.x, r.y, r.width, r.height, border);

        let inner = Rect::new(
            r.x + BORDER,
            r.y + BORDER,
            r.width - 2 * BORDER,
            r.height - 2 * BORDER,
        );
        let (title_bg, title_fg) = if self.focused {
            (BORDER_FOCUS, WHITE)
        } else {
            (TITLE_IDLE, TEXT_DIM)
        };
        fb.fill_rect(inner.x, inner.y, inner.width, TITLE_H, title_bg);
        draw_text(
            fb,
            inner.x + PAD_X,
            inner.y + (TITLE_H - GLYPH_H) / 2,
            inner.width.saturating_sub(2 * PAD_X),
            self.title,
            title_fg,
        );

        let content_y = inner.y + TITLE_H;
        let content_h = inner.height - TITLE_H;
        fb.fill_rect(inner.x, content_y, inner.width, content_h, CONTENT_BG);
        for (i, line) in self.lines.iter().enumerate() {
            let ly = content_y + PAD_X + i * (GLYPH_H + LINE_GAP);
            if ly + GLYPH_H > content_y + content_h {
                break;
            }
            draw_text(
                fb,
                inner.x + PAD_X,
                ly,
                inner.width.saturating_sub(2 * PAD_X),
                line,
                TEXT_FG,
            );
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

/// Master-stack layout. Fills `out` with up to `n` rectangles inside `area` and returns the
/// number placed. Window 0 takes the left half; the rest split the right half vertically.
pub fn tile(area: Rect, out: &mut [Rect], n: usize) -> usize {
    let n = n.min(out.len());
    if n == 0 {
        return 0;
    }
    if n == 1 {
        out[0] = area;
        return 1;
    }
    let master_w = area.width / 2;
    out[0] = Rect::new(area.x, area.y, master_w, area.height);

    let stack = n - 1;
    let stack_x = area.x + master_w;
    let stack_w = area.width - master_w;
    let base_h = area.height / stack;
    for i in 0..stack {
        let y = area.y + i * base_h;
        let h = if i == stack - 1 {
            (area.y + area.height).saturating_sub(y)
        } else {
            base_h
        };
        out[i + 1] = Rect::new(stack_x, y, stack_w, h);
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

fn draw_bar(fb: &mut Framebuffer, windows: usize) {
    let w = fb.width();
    fb.fill_rect(0, 0, w, BAR_H, BAR_BG);
    let text_y = (BAR_H - GLYPH_H) / 2;
    draw_text(fb, PAD_X, text_y, w, "LUMEN OS  //  XUNIX v0.1.0-alpha", BAR_FG);

    let mut right = LineBuf::new();
    let _ = write!(right, "MASTER-STACK  {} WINDOWS", windows);
    let right_text = right.as_str();
    let right_w = right_text.len() * GLYPH_W;
    let right_x = w.saturating_sub(right_w + PAD_X);
    draw_text(fb, right_x, text_y, w - right_x, right_text, BAR_FG);
}

/// Renders the desktop: status bar, then three tiled windows (mock terminal, info, stats).
/// `focused` is the index of the window to highlight (0 = terminal).
pub fn render_desktop(fb: &mut Framebuffer, focused: usize) {
    let (w, h) = (fb.width(), fb.height());
    fb.clear(DESKTOP_BG);

    let win_count = 3;
    draw_bar(fb, win_count);

    let area = Rect::new(0, BAR_H, w, h.saturating_sub(BAR_H));
    let mut rects = [Rect::ZERO; 8];
    let n = tile(area, &mut rects, win_count);

    let mut res = LineBuf::new();
    let _ = write!(res, "resolution  {}x{} px", w, h);
    let stats_lines = [
        res.as_str(),
        "kernel      Xunix 0.1.0-alpha",
        "arch        x86_64 (no_std)",
        "theme       Cherry Dark",
        "layout      master-stack",
    ];

    let terminal_lines = [
        "xunix:~$ uname -a",
        "XUNIX 0.1.0-alpha x86_64 Lumen OS",
        "xunix:~$ lswin",
        "terminal   master   focus",
        "info       stack",
        "stats      stack",
        "xunix:~$ _",
    ];

    let info_lines = [
        "LUMEN OS",
        "Xunix v0.1.0",
        "",
        "bare-metal x86_64 kernel",
        "written in Rust (no_std)",
        "boot: Limine protocol",
        "serial: COM1 115200 8N1",
    ];

    let windows = [
        Window { title: "terminal", rect: rects[0], focused: focused == 0, lines: &terminal_lines },
        Window { title: "info", rect: rects[1], focused: focused == 1, lines: &info_lines },
        Window { title: "stats", rect: rects[2], focused: focused == 2, lines: &stats_lines },
    ];

    for win in windows.iter().take(n) {
        win.draw(fb);
    }
}

/// Rectangle of the terminal window (window 0 in the master-stack layout) for a
/// framebuffer of the given size. Must match the layout used by `render_desktop`.
pub fn terminal_rect(fb_w: usize, fb_h: usize) -> Rect {
    let area = Rect::new(0, BAR_H, fb_w, fb_h.saturating_sub(BAR_H));
    let mut rects = [Rect::ZERO; 8];
    if tile(area, &mut rects, 3) == 0 {
        Rect::ZERO
    } else {
        rects[0]
    }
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
