//! Interactive terminal drawn inside the tiling WM's terminal window.
//!
//! Keystrokes arrive from the keyboard driver as bytes: printable ASCII, '\n' for Enter, and
//! 0x08 for Backspace. The terminal keeps a ring of output lines and an input line after the
//! prompt (`xunix> ` for users, `root# ` for root), draws a block cursor, and runs built-in
//! commands. A small read-only virtual filesystem backs `ls` and `cat`. Uptime comes from the
//! PIT tick counter in interrupts.rs. Date and time come from the CMOS real-time clock,
//! shifted to Eastern Standard Time (UTC-5).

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
const CMD_HISTORY: usize = 16;
const MAX_ARGS: usize = 16;
const PROMPT_USER: &str = "xunix> ";
const PROMPT_ROOT: &str = "root# ";
const PROMPT_MAX: usize = 7;
const MAX_INPUT: usize = COLS - PROMPT_MAX - 1;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
/// Display offset from UTC for Eastern Standard Time. The RTC is shifted by this many seconds.
const EST_OFFSET_SECS: i64 = -5 * 3600;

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

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dir,
    File,
}

/// One entry in the read-only virtual filesystem. Paths are absolute.
#[derive(Clone, Copy)]
struct Node {
    path: &'static str,
    kind: Kind,
    root_only: bool,
    content: &'static str,
}

const FS: &[Node] = &[
    Node { path: "/", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/bin", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/etc", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/etc/motd", kind: Kind::File, root_only: false, content: "Welcome to XUNIX. Type 'help' for commands." },
    Node { path: "/etc/hostname", kind: Kind::File, root_only: false, content: "lumen" },
    Node { path: "/etc/os-release", kind: Kind::File, root_only: false, content: "NAME=XUNIX\nVERSION=0.1.0-alpha\nID=xunix\nPRETTY_NAME=\"XUNIX 0.1.0-alpha (LUMEN OS)\"" },
    Node { path: "/home", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/home/user", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/home/user/readme.txt", kind: Kind::File, root_only: false, content: "Try: echo, ls, cat, uname, uptime, date, free, history, version." },
    Node { path: "/proc", kind: Kind::Dir, root_only: false, content: "" },
    Node { path: "/proc/version", kind: Kind::File, root_only: false, content: "XUNIX version 0.1.0-alpha (Rust, no_std) x86_64" },
    Node { path: "/proc/uptime", kind: Kind::File, root_only: false, content: "" },
    Node { path: "/root", kind: Kind::Dir, root_only: true, content: "" },
    Node { path: "/root/.profile", kind: Kind::File, root_only: true, content: "export PS1='root# '" },
    Node { path: "/tmp", kind: Kind::Dir, root_only: false, content: "" },
];

/// Finds a node by absolute path, or by a relative path resolved from `/`.
fn find(arg: &str) -> Option<&'static Node> {
    let a = if arg.len() > 1 { arg.trim_end_matches('/') } else { arg };
    if a.is_empty() {
        return None;
    }
    let rel = !a.starts_with('/');
    for node in FS.iter() {
        if node.path == a {
            return Some(node);
        }
        if rel && node.path.len() == a.len() + 1 && &node.path[1..] == a {
            return Some(node);
        }
    }
    None
}

fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

fn basename(path: &str) -> &str {
    if path == "/" {
        "/"
    } else {
        path.rsplit('/').next().unwrap_or(path)
    }
}

/// Splits a command line into arguments. Spaces separate tokens; double quotes group words.
/// Returns the number of tokens written to `out`.
fn tokenize<'a>(s: &'a str, out: &mut [&'a str; MAX_ARGS]) -> usize {
    let b = s.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while i < b.len() && n < MAX_ARGS {
        while i < b.len() && b[i] == b' ' {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] == b'"' {
            i += 1;
            let start = i;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            out[n] = &s[start..i];
            if i < b.len() {
                i += 1;
            }
        } else {
            let start = i;
            while i < b.len() && b[i] != b' ' {
                i += 1;
            }
            out[n] = &s[start..i];
        }
        n += 1;
    }
    n
}

/// Appends a word to a line, separated from the previous word by one space.
fn push_word(t: &mut Text, s: &str) {
    if t.line.len > 0 {
        let _ = t.write_str(" ");
    }
    let _ = t.write_str(s);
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

/// Inverse of `days_from_civil`: (year, month, day) for a count of days since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn epoch_secs(dt: DateTime) -> i64 {
    days_from_civil(dt.year, dt.month, dt.day) * 86400 + dt.hour * 3600 + dt.min * 60 + dt.sec
}

/// Splits epoch seconds into calendar fields.
fn from_epoch_secs(secs: i64) -> DateTime {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    DateTime {
        year,
        month,
        day,
        hour: rem / 3600,
        min: (rem % 3600) / 60,
        sec: rem % 60,
    }
}

fn cmos(reg: u8) -> u8 {
    unsafe {
        interrupts::outb(0x70, reg);
        interrupts::inb(0x71)
    }
}

fn rtc_snapshot() -> [u8; 7] {
    [
        cmos(0x00),
        cmos(0x02),
        cmos(0x04),
        cmos(0x07),
        cmos(0x08),
        cmos(0x09),
        cmos(0x32),
    ]
}

/// Reads the CMOS real-time clock. Retries until two consecutive reads agree, so a read
/// taken during an update cycle is never used. The result is shifted to EST (UTC-5).
fn rtc_now() -> DateTime {
    let snap = loop {
        while cmos(0x0A) & 0x80 != 0 {}
        let a = rtc_snapshot();
        while cmos(0x0A) & 0x80 != 0 {}
        let b = rtc_snapshot();
        if a == b {
            break a;
        }
    };
    let status = cmos(0x0B);
    let bcd = (status & 0x04) == 0;
    let twelve_hour = (status & 0x02) == 0;
    let conv = |v: u8| -> i64 {
        if bcd {
            ((v >> 4) * 10 + (v & 0x0F)) as i64
        } else {
            v as i64
        }
    };
    let pm = twelve_hour && (snap[2] & 0x80) != 0;
    let mut hour = conv(snap[2] & 0x7F);
    if twelve_hour {
        if pm && hour < 12 {
            hour += 12;
        } else if !pm && hour == 12 {
            hour = 0;
        }
    }
    let mut century = conv(snap[6]);
    if century == 0 {
        century = 20;
    }
    let raw = DateTime {
        year: century * 100 + conv(snap[5]),
        month: conv(snap[4]),
        day: conv(snap[3]),
        hour,
        min: conv(snap[1]),
        sec: conv(snap[0]),
    };
    from_epoch_secs(epoch_secs(raw) + EST_OFFSET_SECS)
}

pub struct Terminal {
    lines: [Line; HISTORY],
    top: usize,
    count: usize,
    input: [u8; COLS],
    input_len: usize,
    cmds: [Line; CMD_HISTORY],
    cmd_top: usize,
    cmd_count: usize,
    root: bool,
    pending_wipe: bool,
}

impl Terminal {
    pub fn new() -> Self {
        Terminal {
            lines: [Line::empty(); HISTORY],
            top: 0,
            count: 0,
            input: [0; COLS],
            input_len: 0,
            cmds: [Line::empty(); CMD_HISTORY],
            cmd_top: 0,
            cmd_count: 0,
            root: false,
            pending_wipe: false,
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

        let prompt_str = self.prompt();
        let mut prompt = Line::empty();
        prompt.push_bytes(prompt_str.as_bytes());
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
        let cx = px + (prompt_str.len() + self.input_len) * GLYPH_W;
        let right = rect.x + rect.width - wm::BORDER;
        if cx + GLYPH_W <= right {
            fb.fill_rect(cx, py, GLYPH_W, GLYPH_H, TEXT_FG);
        }
    }

    fn prompt(&self) -> &'static str {
        if self.root {
            PROMPT_ROOT
        } else {
            PROMPT_USER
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

    /// Formats arguments into one output line.
    fn say(&mut self, args: fmt::Arguments) {
        let mut t = Text { line: Line::empty() };
        let _ = t.write_fmt(args);
        self.emit(t.line.as_str());
    }

    fn clear(&mut self) {
        self.top = 0;
        self.count = 0;
    }

    fn record_history(&mut self, text: &str) {
        let mut l = Line::empty();
        l.push_bytes(text.as_bytes());
        self.cmds[self.cmd_top] = l;
        self.cmd_top = (self.cmd_top + 1) % CMD_HISTORY;
        if self.cmd_count < CMD_HISTORY {
            self.cmd_count += 1;
        }
    }

    /// Echoes the input line, clears it, and runs the command it contained.
    fn submit(&mut self, fb: &mut Framebuffer) {
        let mut cmd = [0u8; COLS];
        let n = self.input_len;
        cmd[..n].copy_from_slice(&self.input[..n]);
        self.input_len = 0;

        let mut echo = Line::empty();
        echo.push_bytes(self.prompt().as_bytes());
        echo.push_bytes(&cmd[..n]);
        self.push_line(echo);

        let text = str::from_utf8(&cmd[..n]).unwrap_or("").trim();
        println!("terminal: run '{}'", text);

        // A pending wipe consumes the next line as its confirmation.
        if self.pending_wipe {
            self.pending_wipe = false;
            if text == "yes" {
                self.wipe();
            } else {
                self.emit("wipe cancelled.");
            }
            return;
        }

        if text.is_empty() {
            return;
        }
        self.record_history(text);

        let mut toks = [""; MAX_ARGS];
        let argc = tokenize(text, &mut toks);
        if argc == 0 {
            return;
        }
        self.dispatch(fb, &toks[..argc]);
    }

    /// Runs one parsed command. `args` is never empty.
    fn dispatch(&mut self, fb: &mut Framebuffer, args: &[&str]) {
        let rest = &args[1..];
        match args[0] {
            "help" => self.help(),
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
            "echo" => self.echo(rest),
            "uptime" => self.uptime_cmd(),
            "date" => self.date_cmd(),
            "uname" => self.uname(rest),
            "cat" => self.cat(rest),
            "ls" => self.ls(rest),
            "wipe" => self.request_wipe(),
            "free" => self.free(),
            "history" => self.show_history(),
            "version" => self.version(),
            "whoami" => self.whoami(),
            "su" => self.su(),
            "exit" => self.exit_root(),
            "sudo" => self.sudo(fb, rest),
            other => {
                self.say(format_args!("unknown command: {}", other));
                self.emit("type 'help' for a list of commands.");
            }
        }
    }

    fn help(&mut self) {
        self.emit("commands:");
        self.emit("  help             show this list");
        self.emit("  clear            clear the terminal");
        self.emit("  echo [text...]   print arguments (group with \"quotes\")");
        self.emit("  cat <file...>    print file contents");
        self.emit("  ls [path]        list a directory");
        self.emit("  uname [-asnrma]  system name and version");
        self.emit("  uptime           time since boot");
        self.emit("  date             current date and time (EST, from RTC)");
        self.emit("  free             memory and buffer usage");
        self.emit("  history          list recent commands");
        self.emit("  version          kernel version");
        self.emit("  whoami           current user");
        self.emit("  su               switch to root");
        self.emit("  sudo <cmd>       run one command as root");
        self.emit("  exit             leave the root shell");
        self.emit("  wipe             clear scrollback and history (root)");
        self.emit("  neofetch         system summary");
        self.emit("  about            about XUNIX");
        self.emit("  reboot           restart the machine");
    }

    fn echo(&mut self, args: &[&str]) {
        let mut t = Text { line: Line::empty() };
        for (i, a) in args.iter().enumerate() {
            if i > 0 {
                let _ = t.write_str(" ");
            }
            let _ = t.write_str(a);
        }
        self.emit(t.line.as_str());
    }

    fn uname(&mut self, args: &[&str]) {
        if args.is_empty() {
            self.emit("XUNIX");
            return;
        }
        let (mut all, mut s, mut n, mut r, mut m) = (false, false, false, false, false);
        for &a in args {
            if !a.starts_with('-') || a.len() < 2 {
                self.say(format_args!("uname: extra operand '{}'", a));
                return;
            }
            for c in a[1..].bytes() {
                match c {
                    b'a' => all = true,
                    b's' => s = true,
                    b'n' => n = true,
                    b'r' => r = true,
                    b'm' => m = true,
                    _ => {
                        self.say(format_args!("uname: invalid option -- '{}'", c as char));
                        return;
                    }
                }
            }
        }
        if all {
            s = true;
            n = true;
            r = true;
            m = true;
        }
        let mut t = Text { line: Line::empty() };
        if s {
            push_word(&mut t, "XUNIX");
        }
        if n {
            push_word(&mut t, "lumen");
        }
        if r {
            push_word(&mut t, "0.1.0-alpha");
        }
        if m {
            push_word(&mut t, "x86_64");
        }
        self.emit(t.line.as_str());
    }

    /// Seconds since boot, counted by the PIT timer (IRQ0).
    fn uptime_secs(&self) -> u64 {
        interrupts::uptime_secs()
    }

    fn uptime_cmd(&mut self) {
        let up = self.uptime_secs();
        let d = up / 86400;
        let h = (up % 86400) / 3600;
        let m = (up % 3600) / 60;
        let s = up % 60;
        self.say(format_args!("up {} days, {:02}:{:02}:{:02}", d, h, m, s));
    }

    fn date_cmd(&mut self) {
        let dt = rtc_now();
        let days = days_from_civil(dt.year, dt.month, dt.day);
        let wd = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
        self.say(format_args!(
            "{} {:04}-{:02}-{:02} {:02}:{:02}:{:02} EST",
            wd, dt.year, dt.month, dt.day, dt.hour, dt.min, dt.sec
        ));
    }

    fn cat(&mut self, args: &[&str]) {
        if args.is_empty() {
            self.emit("cat: missing operand");
            return;
        }
        for &arg in args {
            let node = match find(arg) {
                Some(node) => node,
                None => {
                    self.say(format_args!("cat: {}: No such file or directory", arg));
                    continue;
                }
            };
            if node.kind == Kind::Dir {
                self.say(format_args!("cat: {}: Is a directory", arg));
                continue;
            }
            if node.root_only && !self.root {
                self.say(format_args!("cat: {}: Permission denied", arg));
                continue;
            }
            if node.path == "/proc/uptime" {
                let up = self.uptime_secs();
                self.say(format_args!("{}.00 0.00", up));
                continue;
            }
            for line in node.content.split('\n') {
                self.emit(line);
            }
        }
    }

    fn ls(&mut self, args: &[&str]) {
        let mut target = "/";
        for &a in args {
            if !a.starts_with('-') {
                target = a;
            }
        }
        let node = match find(target) {
            Some(node) => node,
            None => {
                self.say(format_args!("ls: cannot access '{}': No such file or directory", target));
                return;
            }
        };
        if node.root_only && !self.root {
            self.say(format_args!("ls: cannot open directory '{}': Permission denied", target));
            return;
        }
        if node.kind == Kind::File {
            self.say(format_args!("{}", basename(node.path)));
            return;
        }
        let dir = node.path;
        for child in FS.iter() {
            if child.path == dir || parent(child.path) != dir {
                continue;
            }
            if child.root_only && !self.root {
                continue;
            }
            let name = basename(child.path);
            if child.kind == Kind::Dir {
                self.say(format_args!("{}/", name));
            } else {
                self.say(format_args!("{}", name));
            }
        }
    }

    fn request_wipe(&mut self) {
        if !self.root {
            self.emit("wipe: permission denied. run 'su' or 'sudo wipe' first.");
            return;
        }
        self.pending_wipe = true;
        self.emit("wipe clears terminal scrollback and command history.");
        self.emit("it does not touch the kernel or the framebuffer.");
        self.emit("type 'yes' to continue, anything else cancels:");
    }

    fn wipe(&mut self) {
        for l in self.lines.iter_mut() {
            *l = Line::empty();
        }
        self.top = 0;
        self.count = 0;
        for l in self.cmds.iter_mut() {
            *l = Line::empty();
        }
        self.cmd_top = 0;
        self.cmd_count = 0;
        self.emit("Wiping system memory / cache... done");
    }

    fn free(&mut self) {
        self.emit("memory: total unknown (Limine memory map not read by the kernel yet)");
        let (used, cmds) = (self.count, self.cmd_count);
        self.say(format_args!("terminal scrollback: {} of {} lines used", used, HISTORY));
        self.say(format_args!("command history: {} of {} entries used", cmds, CMD_HISTORY));
    }

    fn show_history(&mut self) {
        if self.cmd_count == 0 {
            self.emit("history: empty");
            return;
        }
        let start = (self.cmd_top + CMD_HISTORY - self.cmd_count) % CMD_HISTORY;
        for i in 0..self.cmd_count {
            let line = self.cmds[(start + i) % CMD_HISTORY];
            self.say(format_args!("{:>4}  {}", i + 1, line.as_str()));
        }
    }

    fn version(&mut self) {
        self.emit("XUNIX 0.1.0-alpha x86_64 Lumen OS");
        self.emit("kernel: Xunix (Rust, no_std), boot: Limine");
    }

    fn whoami(&mut self) {
        if self.root {
            self.emit("root");
        } else {
            self.emit("user");
        }
    }

    fn su(&mut self) {
        if self.root {
            self.emit("already root.");
        } else {
            self.root = true;
            self.emit("switched to root (no password check). type 'exit' to leave.");
        }
    }

    fn exit_root(&mut self) {
        if self.root {
            self.root = false;
            self.emit("logged out of root shell.");
        } else {
            self.emit("exit: not in a root shell.");
        }
    }

    /// Runs one command with root rights, then restores the previous mode.
    fn sudo(&mut self, fb: &mut Framebuffer, rest: &[&str]) {
        if rest.is_empty() {
            self.emit("usage: sudo <command> [args...]");
            return;
        }
        if rest[0] == "sudo" {
            self.emit("sudo: nested sudo is not allowed.");
            return;
        }
        let prior = self.root;
        self.root = true;
        self.dispatch(fb, rest);
        self.root = prior;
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
        self.say(format_args!("Display:     {}x{} framebuffer", width, height));
    }
}

/// Restarts the machine by pulsing the reset line through the keyboard controller.
fn reboot() -> ! {
    unsafe { interrupts::outb(0x64, 0xFE) };
    loop {
        unsafe { asm!("hlt", options(nomem, nostack)) };
    }
}
