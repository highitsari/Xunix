//! PS/2 mouse driver. The mouse is the 8042 auxiliary device and raises IRQ12, which sits on
//! the slave PIC as slave line 4 (vector 0x2C after remapping).
//!
//! Packets are three bytes: a flags byte, dx, and dy. Flags: bit0 left button, bit1 right,
//! bit2 middle, bit3 always set (used for sync), bit4 dx sign, bit5 dy sign, bit6 x overflow,
//! bit7 y overflow. The IRQ handler decodes packets, clamps the cursor to the screen, and
//! queues events. The main loop drains the queue and forwards them to `wm::Desktop`.
//!
//! Port 0x60 is shared with the keyboard. Every read of it is gated on status bit 5 (0x20),
//! which marks the byte as coming from the auxiliary (mouse) port.
//!
//! Fallback: if firmware blocks IRQ12, `poll()` drains aux bytes from port 0x60. It is called
//! from `pop()`, which the main loop runs with interrupts masked, so it never races the ISR.
#![allow(dead_code)]

use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use crate::framebuffer::Framebuffer;
use crate::interrupts;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const ST_OUT_FULL: u8 = 0x01;
const ST_IN_FULL: u8 = 0x02;
const ST_AUX: u8 = 0x20;
const CMD_READ_CFG: u8 = 0x20;
const CMD_WRITE_CFG: u8 = 0x60;
const CMD_ENABLE_AUX: u8 = 0xA8;
const CMD_WRITE_AUX: u8 = 0xD4;
const ACK: u8 = 0xFA;
const RESEND: u8 = 0xFE;
const BAT_OK: u8 = 0xAA;
const MOUSE_RESET: u8 = 0xFF;
const MOUSE_DEFAULTS: u8 = 0xF6;
const MOUSE_ENABLE: u8 = 0xF4;
const MOUSE_SET_RATE: u8 = 0xF3;
const MOUSE_RATE_HZ: u8 = 100;
const MOUSE_SET_RES: u8 = 0xE8;
const MOUSE_RES_8_PER_MM: u8 = 0x03;
const POLL_LIMIT: u32 = 100_000;
const SEND_RETRIES: u32 = 3;
const QUEUE_LEN: usize = 64;

const CURSOR_OUTLINE: u32 = 0x0008_0204;
const CURSOR_FILL: u32 = 0x00F2_E6E9;

/// Arrow cursor. '#' is outline, 'o' is fill, anything else is transparent.
const CURSOR: [&str; 12] = [
    "#",
    "##",
    "#o#",
    "#oo#",
    "#ooo#",
    "#oooo#",
    "#ooooo#",
    "#oooooo#",
    "#ooooooo#",
    "#ooo##",
    "#oo#o#",
    "#o#  #",
];

/// Kind of pointer event delivered to the window manager.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Move,
    Down,
    Up,
}

/// One pointer event with the cursor position at the time it occurred.
#[derive(Clone, Copy)]
pub struct Event {
    pub kind: Kind,
    pub x: usize,
    pub y: usize,
}

const EMPTY: Event = Event { kind: Kind::Move, x: 0, y: 0 };

// Single producer (IRQ12 handler or poll) and single consumer (main loop), so atomic indices
// are enough. Both producers run with interrupts masked relative to each other.
static mut QUEUE: [Event; QUEUE_LEN] = [EMPTY; QUEUE_LEN];
static Q_HEAD: AtomicUsize = AtomicUsize::new(0);
static Q_TAIL: AtomicUsize = AtomicUsize::new(0);

static PKT: [AtomicU8; 3] = [AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0)];
static PKT_IDX: AtomicUsize = AtomicUsize::new(0);
static LEFT_DOWN: AtomicBool = AtomicBool::new(false);

static CUR_X: AtomicUsize = AtomicUsize::new(0);
static CUR_Y: AtomicUsize = AtomicUsize::new(0);
static SCREEN_W: AtomicUsize = AtomicUsize::new(1);
static SCREEN_H: AtomicUsize = AtomicUsize::new(1);

fn wait_input_clear() -> bool {
    for _ in 0..POLL_LIMIT {
        if unsafe { interrupts::inb(STATUS_PORT) } & ST_IN_FULL == 0 {
            return true;
        }
    }
    false
}

fn send_cmd(cmd: u8) {
    wait_input_clear();
    unsafe { interrupts::outb(STATUS_PORT, cmd) };
}

fn send_data(value: u8) {
    wait_input_clear();
    unsafe { interrupts::outb(DATA_PORT, value) };
}

/// Reads the next byte that came from the auxiliary port. Keyboard bytes (status bit 5 clear)
/// are discarded here so they cannot be mistaken for mouse replies.
fn read_aux() -> Option<u8> {
    for _ in 0..POLL_LIMIT {
        let status = unsafe { interrupts::inb(STATUS_PORT) };
        if status & ST_OUT_FULL != 0 {
            let byte = unsafe { interrupts::inb(DATA_PORT) };
            if status & ST_AUX != 0 {
                return Some(byte);
            }
        }
    }
    None
}

/// Reads and discards pending controller output (keyboard or aux) before configuration.
fn drain_output() {
    for _ in 0..16 {
        if unsafe { interrupts::inb(STATUS_PORT) } & ST_OUT_FULL == 0 {
            break;
        }
        unsafe { interrupts::inb(DATA_PORT) };
    }
}

/// Sends one byte to the mouse through the controller (0xD4 prefix) and waits for ACK.
/// A RESEND (0xFE) reply retries the byte, up to SEND_RETRIES attempts.
fn send_mouse(value: u8) -> bool {
    for _ in 0..SEND_RETRIES {
        send_cmd(CMD_WRITE_AUX);
        send_data(value);
        match read_aux() {
            Some(ACK) => return true,
            Some(RESEND) => continue,
            _ => {}
        }
    }
    false
}

/// Full device reset: 0xFF -> ACK, then BAT 0xAA, then device ID 0x00 (standard mouse or
/// touchpad in PS/2 mode). Reading the BAT and ID bytes keeps them out of the packet stream.
fn reset_mouse() -> bool {
    if !send_mouse(MOUSE_RESET) {
        return false;
    }
    if read_aux() != Some(BAT_OK) {
        return false;
    }
    match read_aux() {
        Some(0x00) => true,
        // Some devices report a different ID but still stream standard packets; accept them.
        Some(_) => true,
        None => false,
    }
}

/// Enables the auxiliary device, turns on IRQ12 in the controller command byte, resets the
/// pointing device, and starts data reporting. Call after `interrupts::init` and before `sti`.
pub fn init(width: usize, height: usize) {
    let w = width.max(1);
    let h = height.max(1);
    SCREEN_W.store(w, Ordering::Relaxed);
    SCREEN_H.store(h, Ordering::Relaxed);
    CUR_X.store(w / 2, Ordering::Relaxed);
    CUR_Y.store(h / 2, Ordering::Relaxed);

    drain_output();
    send_cmd(CMD_ENABLE_AUX);
    send_cmd(CMD_READ_CFG);
    let mut cfg = read_aux_or_any();
    // Bit 0 keyboard IRQ, bit 1 aux IRQ (IRQ12), bit 2 system flag, bit 6 translation.
    // Clear bit 4 (keyboard clock enabled) and bit 5 (aux clock enabled).
    cfg = (cfg | 0x47) & !0x30;
    send_cmd(CMD_WRITE_CFG);
    send_data(cfg);

    drain_output();
    let reset = reset_mouse();
    // Standard 3-byte packets only. The IntelliMouse sample-rate unlock sequence (200, 100, 80)
    // is deliberately not sent, since it would switch the device to 4-byte packets.
    let defaults = reset && send_mouse(MOUSE_DEFAULTS);
    let _rate = defaults && send_mouse(MOUSE_SET_RATE) && send_mouse(MOUSE_RATE_HZ);
    let _res = defaults && send_mouse(MOUSE_SET_RES) && send_mouse(MOUSE_RES_8_PER_MM);
    let enable = defaults && send_mouse(MOUSE_ENABLE);
    drain_output();
    LEFT_DOWN.store(false, Ordering::Relaxed);
    PKT_IDX.store(0, Ordering::Relaxed);
    if enable {
        println!("mouse: PS/2 auxiliary device reset and streaming (3-byte packets)");
    } else {
        println!("mouse: PS/2 init incomplete (reset={}, defaults={}); pointer may not work", reset, defaults);
    }
}

/// Reads the controller command byte. Returns 0 if no reply arrives.
fn read_aux_or_any() -> u8 {
    for _ in 0..POLL_LIMIT {
        if unsafe { interrupts::inb(STATUS_PORT) } & ST_OUT_FULL != 0 {
            return unsafe { interrupts::inb(DATA_PORT) };
        }
    }
    0
}

/// Takes the next pointer event from the queue, if any. Runs the polling fallback first so
/// that packets arrive even when IRQ12 is not delivered. The caller must hold interrupts
/// masked, which the main loop does.
pub fn pop() -> Option<Event> {
    poll();
    let tail = Q_TAIL.load(Ordering::Relaxed);
    let head = Q_HEAD.load(Ordering::Acquire);
    if tail == head {
        return None;
    }
    let ev = unsafe { (*addr_of!(QUEUE))[tail % QUEUE_LEN] };
    Q_TAIL.store(tail.wrapping_add(1), Ordering::Release);
    Some(ev)
}

/// Fallback polling. Drains port 0x60 while the status register reports output-buffer-full
/// (bit 0) with the byte from the aux port (bit 5). Each read consumes one byte, so this
/// cannot double-count a packet that the IRQ12 handler would also see; the handler and this
/// function never run concurrently. Keyboard bytes are left alone.
pub fn poll() {
    for _ in 0..64 {
        if !aux_data_ready() {
            break;
        }
        let byte = unsafe { interrupts::inb(DATA_PORT) };
        handle_byte(byte);
    }
}

fn push(ev: Event) {
    let head = Q_HEAD.load(Ordering::Relaxed);
    let tail = Q_TAIL.load(Ordering::Acquire);
    if head.wrapping_sub(tail) >= QUEUE_LEN {
        return;
    }
    unsafe { (*addr_of_mut!(QUEUE))[head % QUEUE_LEN] = ev };
    Q_HEAD.store(head.wrapping_add(1), Ordering::Release);
}

/// Current cursor position in framebuffer pixels.
pub fn position() -> (usize, usize) {
    (CUR_X.load(Ordering::Relaxed), CUR_Y.load(Ordering::Relaxed))
}

/// True when the output buffer holds a byte from the auxiliary (mouse) port (status bits 0 and 5).
fn aux_data_ready() -> bool {
    let status = unsafe { interrupts::inb(STATUS_PORT) };
    status & ST_OUT_FULL != 0 && status & ST_AUX != 0
}

/// IRQ12 handler, called from the assembly stub in interrupts.rs.
#[no_mangle]
extern "C" fn xunix_mouse_irq() {
    if aux_data_ready() {
        let byte = unsafe { interrupts::inb(DATA_PORT) };
        handle_byte(byte);
    }
    // IRQ12 comes through the slave PIC, so both controllers need an EOI.
    interrupts::send_eoi_slave();
}

fn handle_byte(byte: u8) {
    let idx = PKT_IDX.load(Ordering::Relaxed);
    // Resync: the first byte of a packet always has bit 3 set.
    if idx == 0 && byte & 0x08 == 0 {
        return;
    }
    PKT[idx].store(byte, Ordering::Relaxed);
    if idx + 1 == PKT.len() {
        PKT_IDX.store(0, Ordering::Relaxed);
        process_packet();
    } else {
        PKT_IDX.store(idx + 1, Ordering::Relaxed);
    }
}

fn process_packet() {
    let flags = PKT[0].load(Ordering::Relaxed);
    if flags & 0xC0 != 0 {
        // Overflow in either axis: the deltas are unreliable, so drop the packet.
        return;
    }
    let mut dx = PKT[1].load(Ordering::Relaxed) as i32;
    let mut dy = PKT[2].load(Ordering::Relaxed) as i32;
    if flags & 0x10 != 0 {
        dx -= 256;
    }
    if flags & 0x20 != 0 {
        dy -= 256;
    }
    // PS/2 reports Y increasing upward; screen Y increases downward.
    let dy = -dy;

    let w = SCREEN_W.load(Ordering::Relaxed) as i32;
    let h = SCREEN_H.load(Ordering::Relaxed) as i32;
    let nx = (CUR_X.load(Ordering::Relaxed) as i32 + dx).clamp(0, w - 1) as usize;
    let ny = (CUR_Y.load(Ordering::Relaxed) as i32 + dy).clamp(0, h - 1) as usize;
    CUR_X.store(nx, Ordering::Relaxed);
    CUR_Y.store(ny, Ordering::Relaxed);

    if dx != 0 || dy != 0 {
        push(Event { kind: Kind::Move, x: nx, y: ny });
    }
    let left = flags & 0x01 != 0;
    let was_left = LEFT_DOWN.swap(left, Ordering::Relaxed);
    if left && !was_left {
        push(Event { kind: Kind::Down, x: nx, y: ny });
    } else if !left && was_left {
        push(Event { kind: Kind::Up, x: nx, y: ny });
    }
}

/// Draws the arrow cursor at the current position. Clipped to the framebuffer.
/// The main loop repaints the whole screen before calling this, which erases the old cursor
/// so no trail is left behind.
pub fn draw_cursor(fb: &mut Framebuffer) {
    let (cx, cy) = position();
    for (row, line) in CURSOR.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            let color = match c {
                b'#' => CURSOR_OUTLINE,
                b'o' => CURSOR_FILL,
                _ => continue,
            };
            fb.put_pixel(cx + col, cy + row, color);
        }
    }
}
