//! Text console drawn onto the Limine GOP framebuffer with the embedded 8x8 font.
//!
//! Tracks a character cell cursor, wraps at the right edge, and scrolls the picture
//! up when the cursor passes the bottom row. Output from print!/println! is mirrored
//! here once the console is initialized.

use core::fmt::{self, Write};
use spin::Mutex;

use crate::font::{self, GLYPH_H, GLYPH_W};
use crate::framebuffer::Framebuffer;

/// Each font pixel is drawn as SCALE x SCALE framebuffer pixels.
pub const SCALE: usize = 2;
pub const CELL_W: usize = GLYPH_W * SCALE;
pub const CELL_H: usize = GLYPH_H * SCALE;

/// Cherry Dark theme.
pub const THEME_BG: u32 = 0x0012_060A;
pub const THEME_FG: u32 = 0x00F2_E6E9;
pub const THEME_ACCENT: u32 = 0x0080_0020;
pub const THEME_ACCENT_FG: u32 = 0x00FF_FFFF;

pub struct Console {
    fb: Framebuffer,
    cols: usize,
    rows: usize,
    col: usize,
    row: usize,
    fg: u32,
    bg: u32,
}

static CONSOLE: Mutex<Option<Console>> = Mutex::new(None);

impl Console {
    fn new(fb: Framebuffer) -> Self {
        let cols = fb.width() / CELL_W;
        let rows = fb.height() / CELL_H;
        let mut console = Console {
            fb,
            cols,
            rows,
            col: 0,
            row: 0,
            fg: THEME_FG,
            bg: THEME_BG,
        };
        console.fb.clear(THEME_BG);
        console
    }

    fn draw_glyph(&mut self, ch: u8, col: usize, row: usize) {
        let glyph = font::glyph(ch);
        let x0 = col * CELL_W;
        let y0 = row * CELL_H;
        for (gy, bits) in glyph.iter().enumerate() {
            let bits = *bits;
            for gx in 0..GLYPH_W {
                let color = if (bits >> gx) & 1 == 1 { self.fg } else { self.bg };
                self.fb
                    .fill_rect(x0 + gx * SCALE, y0 + gy * SCALE, SCALE, SCALE, color);
            }
        }
    }

    fn fill_cell_row(&mut self, row: usize, color: u32) {
        let w = self.fb.width();
        self.fb.fill_rect(0, row * CELL_H, w, CELL_H, color);
    }

    fn newline(&mut self) {
        self.col = 0;
        if self.row + 1 >= self.rows {
            self.fb.scroll_up(CELL_H, self.bg);
            self.row = self.rows - 1;
        } else {
            self.row += 1;
        }
    }

    fn put_char(&mut self, ch: char) {
        match ch {
            '\n' => self.newline(),
            '\r' => self.col = 0,
            _ => {
                if self.col >= self.cols {
                    self.newline();
                }
                let byte = if ch.is_ascii() { ch as u8 } else { b'?' };
                let (col, row) = (self.col, self.row);
                self.draw_glyph(byte, col, row);
                self.col += 1;
            }
        }
    }
}

impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for ch in s.chars() {
            self.put_char(ch);
        }
        Ok(())
    }
}

/// Runs `f` against the console if it has been initialized.
fn with<R>(f: impl FnOnce(&mut Console) -> R) -> Option<R> {
    let mut guard = CONSOLE.lock();
    match guard.as_mut() {
        Some(console) => Some(f(console)),
        None => None,
    }
}

/// Takes ownership of the framebuffer, clears it to the theme background, and starts the console.
pub fn init(fb: Framebuffer) {
    *CONSOLE.lock() = Some(Console::new(fb));
}

/// Returns (width px, height px, columns, rows) if the console is active.
pub fn info() -> Option<(usize, usize, usize, usize)> {
    with(|c| (c.fb.width(), c.fb.height(), c.cols, c.rows))
}

/// Writes a full-width highlighted line at the cursor row, then moves to the next line.
pub fn bar(text: &str, fg: u32, bg: u32) {
    with(|c| {
        c.fill_cell_row(c.row, bg);
        c.fg = fg;
        c.bg = bg;
        c.col = 2;
        let _ = c.write_str(text);
        c.fg = THEME_FG;
        c.bg = THEME_BG;
        c.newline();
    });
}

/// Writes formatted output to the screen. Used by the print! macros.
#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    with(|c| {
        let _ = c.write_fmt(args);
    });
}
