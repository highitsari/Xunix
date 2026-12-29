//! Interactive terminal drawn inside the tiling WM's terminal window.
//!
//! Keystrokes arrive from the keyboard driver as bytes: printable ASCII, '\n' for Enter, and
//! 0x08 for Backspace. The terminal keeps a ring of output lines and an input line after the
//! `xunix> ` prompt, draws a block cursor, and runs a few built-in commands.

use core::arch::asm;
use core::fmt::{self, Write};
use core::str;

use crate::font::{GLYPH_H, GLYPH_W};
use crate::framebuffer::Framebuffer;
use crate::interrupts;
use crate::wm::{self, Window, TEXT_FG};

const COLS: usize = 80;
const HISTORY: usize = 64;
const MAX_ROWS: usize = HISTORY + 1;
const PROMPT: &str = "xunix> ";
const MAX_INPUT: usize = COLS - PROMPT.len() - 1;

#[derive(Clone, Copy)]
struct Line {
    buf: [u8; COLS],
    len: usize,
}

impl Line {
    const fn empty() -> Line {
        Line { buf: [0; COLS], len: 0 }
    }

    fn push_bytes(&mut self, s: &[u8]) {
        for &b in s {
            if self.len < COLS {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
    }

    fn as_str(&self) -> &str {
        str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

/// Formats text into a single line without allocation.
struct Text {
    line: Line,
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.line.push_bytes(s.as_bytes());
        Ok(())
    }
}

pub struct Terminal {
    lines: [Line; HISTORY],
    top: usize,
    count: usize,
    input: [u8; COLS],
    input_len: usize,
}

impl Terminal {
    pub fn new() -> Self {
        Terminal {
            lines: [Line::empty(); HISTORY],
            top: 0,
            count: 0,
            input: [0; COLS],
            input_len: 0,
        }
    }

    /// Adds the welcome lines shown when the terminal starts.
    pub fn banner(&mut self) {
        self.emit("XUNIX 0.1.0-alpha x86_64 Lumen OS");
        self.emit("type 'help' for a list of commands.");
    }

    /// Applies one keystroke, then redraws the terminal window.
    pub fn handle_byte(&mut self, fb: &mut Framebuffer, byte: u8) {
        match byte {
            b'\n' => self.submit(fb),
            0x08 => {
                if self.input_len > 0 {
                    self.input_len -= 1;
                }
            }
            0x20..=0x7E => {
                if self.input_len < MAX_INPUT {
                    self.input[self.input_len] = byte;
                    self.input_len += 1;
                }
            }
            _ => {}
        }
        self.redraw(fb);
    }

    /// Repaints the terminal window: title bar, scrollback, prompt line, and block cursor.
    pub fn redraw(&self, fb: &mut Framebuffer) {
        let rect = wm::terminal_rect(fb.width(), fb.height());
        let rows = wm::content_rows(rect).min(MAX_ROWS);
        if rows == 0 {
            return;
        }

        let mut prompt = Line::empty();
        prompt.push_bytes(PROMPT.as_bytes());
        prompt.push_bytes(&self.input[..self.input_len]);

        let hist = (rows - 1).min(self.count);
        let mut out: [&str; MAX_ROWS] = [""; MAX_ROWS];
        for i in 0..hist {
            let idx = (self.top + HISTORY - hist + i) % HISTORY;
            out[i] = self.lines[idx].as_str();
        }
        out[hist] = prompt.as_str();
        let total = hist + 1;

        let win = Window {
            title: "terminal",
            rect,
            focused: true,
            lines: &out[..total],
        };
        win.draw(fb);

        // Block cursor just after the last typed character on the prompt row.
        let (px, py) = wm::line_pos(rect, total - 1);
        let cx = px + (PROMPT.len() + self.input_len) * GLYPH_W;
        let right = rect.x + rect.width - wm::BORDER;
        if cx + GLYPH_W <= right {
            fb.fill_rect(cx, py, GLYPH_W, GLYPH_H, TEXT_FG);
        }
    }

    /// Stores one output line in the scrollback ring.
    fn push_line(&mut self, line: Line) {
        self.lines[self.top] = line;
        self.top = (self.top + 1) % HISTORY;
        if self.count < HISTORY {
            self.count += 1;
        }
    }

    fn emit(&mut self, s: &str) {
        let mut line = Line::empty();
        line.push_bytes(s.as_bytes());
        self.push_line(line);
    }

    fn clear(&mut self) {
        self.top = 0;
        self.count = 0;
    }

    /// Echoes the input line, clears it, and runs the command it contained.
    fn submit(&mut self, fb: &mut Framebuffer) {
        let mut cmd = [0u8; COLS];
        let n = self.input_len;
        cmd[..n].copy_from_slice(&self.input[..n]);
        self.input_len = 0;

        let mut echo = Line::empty();
        echo.push_bytes(PROMPT.as_bytes());
        echo.push_bytes(&cmd[..n]);
        self.push_line(echo);

        let text = str::from_utf8(&cmd[..n]).unwrap_or("").trim();
        println!("terminal: run '{}'", text);

        match text {
            "" => {}
            "help" => {
                self.emit("commands:");
                self.emit("  help      show this list");
                self.emit("  clear     clear the terminal");
                self.emit("  neofetch  system summary");
                self.emit("  about     about XUNIX");
                self.emit("  reboot    restart the machine");
            }
            "clear" => self.clear(),
            "neofetch" => self.neofetch(fb.width(), fb.height()),
            "about" => {
                self.emit("XUNIX is a bare-metal x86_64 kernel written in Rust (no_std).");
                self.emit("Part of LUMEN OS. Boots with Limine. Theme: Cherry Dark.");
            }
            "reboot" => {
                self.emit("rebooting...");
                self.redraw(fb);
                reboot();
            }
            other => {
                let mut t = Text { line: Line::empty() };
                let _ = write!(t, "unknown command: {}", other);
                self.emit(t.line.as_str());
                self.emit("type 'help' for a list of commands.");
            }
        }
    }

    fn neofetch(&mut self, width: usize, height: usize) {
        self.emit("        xunix@lumen");
        self.emit("        -----------");
        self.emit("OS:          LUMEN OS / XUNIX 0.1.0-alpha");
        self.emit("Kernel:      Xunix (Rust, no_std)");
        self.emit("Arch:        x86_64");
        self.emit("Boot:        Limine");
        self.emit("Input:       PS/2 keyboard, scancode set 1");
        self.emit("WM:          master-stack tiling");
        self.emit("Theme:       Cherry Dark");
        let mut t = Text { line: Line::empty() };
        let _ = write!(t, "Display:     {}x{} framebuffer", width, height);
        self.emit(t.line.as_str());
    }
}

/// Restarts the machine by pulsing the reset line through the keyboard controller.
fn reboot() -> ! {
    unsafe { interrupts::outb(0x64, 0xFE) };
    loop {
        unsafe { asm!("hlt", options(nomem, nostack)) };
    }
}
