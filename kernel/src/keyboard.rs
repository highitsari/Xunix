//! PS/2 keyboard driver. The IRQ1 handler reads Scancode Set 1 bytes from port 0x60, decodes
//! make codes for a US QWERTY layout, and queues the resulting bytes for the terminal:
//! printable ASCII, '\n' for Enter, and 0x08 for Backspace. Shift and Caps Lock are tracked.
//! Extended (0xE0-prefixed) keys such as the arrows are read and ignored.
//!
//! Port 0x60 is shared with the PS/2 mouse. Status register bit 5 (0x20) tells which device
//! produced the byte in the output buffer: 0 means keyboard, 1 means mouse. This handler reads
//! port 0x60 only when bit 5 is clear, so mouse bytes are left for the IRQ12 handler.
//!
//! The queue is single-producer (the IRQ handler) and single-consumer (the main loop), so
//! it uses atomic indices and needs no lock.

use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::interrupts;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const ST_OUT_FULL: u8 = 0x01;
const ST_AUX: u8 = 0x20;
const QUEUE_LEN: usize = 64;

const KEY_BACKSPACE: u8 = 0x0E;
const KEY_ENTER: u8 = 0x1C;
const KEY_LSHIFT: u8 = 0x2A;
const KEY_RSHIFT: u8 = 0x36;
const KEY_CAPS: u8 = 0x3A;

static mut QUEUE: [u8; QUEUE_LEN] = [0; QUEUE_LEN];
static HEAD: AtomicUsize = AtomicUsize::new(0);
static TAIL: AtomicUsize = AtomicUsize::new(0);
static SHIFT: AtomicBool = AtomicBool::new(false);
static CAPS: AtomicBool = AtomicBool::new(false);
static EXTENDED: AtomicBool = AtomicBool::new(false);

/// Discards any bytes the controller buffered before the handler was installed.
pub fn init() {
    for _ in 0..16 {
        if unsafe { interrupts::inb(STATUS_PORT) } & ST_OUT_FULL == 0 {
            break;
        }
        unsafe { interrupts::inb(DATA_PORT) };
    }
}

/// Takes the next decoded byte from the queue, if any. Called from the main loop.
pub fn pop() -> Option<u8> {
    let tail = TAIL.load(Ordering::Relaxed);
    let head = HEAD.load(Ordering::Acquire);
    if tail == head {
        return None;
    }
    let byte = unsafe { (*addr_of!(QUEUE))[tail % QUEUE_LEN] };
    TAIL.store(tail.wrapping_add(1), Ordering::Release);
    Some(byte)
}

/// Adds a decoded byte to the queue. Drops it if the queue is full.
fn push(byte: u8) {
    let head = HEAD.load(Ordering::Relaxed);
    let tail = TAIL.load(Ordering::Acquire);
    if head.wrapping_sub(tail) >= QUEUE_LEN {
        return;
    }
    unsafe { (*addr_of_mut!(QUEUE))[head % QUEUE_LEN] = byte };
    HEAD.store(head.wrapping_add(1), Ordering::Release);
}

/// IRQ1 handler, called from the assembly stub in interrupts.rs.
#[no_mangle]
extern "C" fn xunix_keyboard_irq() {
    interrupts::send_eoi();
    let status = unsafe { interrupts::inb(STATUS_PORT) };
    // Bit 5 set means the byte belongs to the mouse. Leave it in the controller; IRQ12 reads it.
    if status & ST_OUT_FULL != 0 && status & ST_AUX == 0 {
        let scancode = unsafe { interrupts::inb(DATA_PORT) };
        handle_scancode(scancode);
    }
}

fn handle_scancode(sc: u8) {
    if sc == 0xE0 || sc == 0xE1 {
        EXTENDED.store(true, Ordering::Relaxed);
        return;
    }
    if EXTENDED.swap(false, Ordering::Relaxed) {
        return;
    }

    let released = sc & 0x80 != 0;
    let code = sc & 0x7F;

    match code {
        KEY_LSHIFT | KEY_RSHIFT => {
            SHIFT.store(!released, Ordering::Relaxed);
            return;
        }
        KEY_CAPS => {
            if !released {
                CAPS.fetch_xor(true, Ordering::Relaxed);
            }
            return;
        }
        _ => {}
    }

    if released {
        return;
    }

    match code {
        KEY_ENTER => push(b'\n'),
        KEY_BACKSPACE => push(0x08),
        _ => {
            if let Some(ch) = translate(code) {
                push(ch);
            }
        }
    }
}

/// Maps a make code to a printable ASCII byte using the current Shift and Caps Lock state.
fn translate(code: u8) -> Option<u8> {
    let (lower, upper) = key_pair(code)?;
    let shift = SHIFT.load(Ordering::Relaxed);
    let caps = CAPS.load(Ordering::Relaxed);
    let use_upper = if lower.is_ascii_lowercase() {
        shift ^ caps
    } else {
        shift
    };
    Some(if use_upper { upper } else { lower })
}

/// Unshifted and shifted characters for the Scancode Set 1 make codes we support.
fn key_pair(code: u8) -> Option<(u8, u8)> {
    fn from(code: u8, start: u8, lower: &[u8], upper: &[u8]) -> Option<(u8, u8)> {
        let i = code.checked_sub(start)? as usize;
        Some((*lower.get(i)?, *upper.get(i)?))
    }
    from(code, 0x02, b"1234567890-=", b"!@#$%^&*()_+")
        .or_else(|| from(code, 0x10, b"qwertyuiop[]", b"QWERTYUIOP{}"))
        .or_else(|| from(code, 0x1E, b"asdfghjkl;'`", b"ASDFGHJKL:\"~"))
        .or_else(|| from(code, 0x2B, b"\\", b"|"))
        .or_else(|| from(code, 0x2C, b"zxcvbnm,./", b"ZXCVBNM<>?"))
        .or_else(|| from(code, 0x39, b" ", b" "))
}
