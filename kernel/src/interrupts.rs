//! Interrupt Descriptor Table and legacy 8259 PIC setup for the x86_64 kernel.
//!
//! The PIC is remapped so hardware IRQs 0-15 land on vectors 32-47 instead of colliding
//! with CPU exceptions 0-31. Unmasked lines: IRQ0 (PIT timer, vector 32), IRQ1 (PS/2 keyboard,
//! vector 33), and IRQ2 (the slave cascade) on the master, and IRQ4 of the slave (IRQ12, PS/2
//! mouse, vector 44). CPU exceptions halt the machine for now. Unused hardware vectors are
//! acknowledged by returning immediately.
//!
//! The PIT (8253/8254) channel 0 is programmed as a rate generator at about 100 Hz. Each tick
//! increments `TICKS`, which the rest of the kernel reads for uptime.

use core::arch::{asm, global_asm};
use core::mem::size_of;
use core::ptr::addr_of_mut;
use core::sync::atomic::{AtomicU64, Ordering};

pub const PIC1_CMD: u16 = 0x20;
pub const PIC1_DATA: u16 = 0x21;
pub const PIC2_CMD: u16 = 0xA0;
pub const PIC2_DATA: u16 = 0xA1;
pub const PIC1_OFFSET: u8 = 0x20;
pub const PIC2_OFFSET: u8 = 0x28;
/// IRQ0 (PIT timer) is master line 0, so its vector is PIC1_OFFSET + 0 = 0x20.
pub const VEC_TIMER: u8 = PIC1_OFFSET;
pub const VEC_KEYBOARD: u8 = PIC1_OFFSET + 1;
/// IRQ12 is slave line 4, so its vector is PIC2_OFFSET + 4 = 0x2C.
pub const VEC_MOUSE: u8 = PIC2_OFFSET + 4;
const EOI: u8 = 0x20;

const PIT_CH0: u16 = 0x40;
const PIT_CMD: u16 = 0x43;
const PIT_BASE_HZ: u32 = 1_193_182;
/// Requested timer rate. The divisor rounds to 11931, which gives about 100.02 Hz.
pub const TICK_HZ: u64 = 100;

/// Timer ticks since `init`. Incremented only by the IRQ0 handler.
static TICKS: AtomicU64 = AtomicU64::new(0);

// Interrupt stubs. Each saves the caller-saved registers, aligns the stack, and calls its
// Rust handler. The fault stub halts. The spurious stub returns immediately.
global_asm!(
    ".text",
    ".global xunix_isr_timer",
    "xunix_isr_timer:",
    "push rbp",
    "push rax",
    "push rcx",
    "push rdx",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "mov rbp, rsp",
    "and rsp, -16",
    "call xunix_timer_irq",
    "mov rsp, rbp",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "pop rbp",
    "iretq",
    ".global xunix_isr_keyboard",
    "xunix_isr_keyboard:",
    "push rbp",
    "push rax",
    "push rcx",
    "push rdx",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "mov rbp, rsp",
    "and rsp, -16",
    "call xunix_keyboard_irq",
    "mov rsp, rbp",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "pop rbp",
    "iretq",
    ".global xunix_isr_mouse",
    "xunix_isr_mouse:",
    "push rbp",
    "push rax",
    "push rcx",
    "push rdx",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "mov rbp, rsp",
    "and rsp, -16",
    "call xunix_mouse_irq",
    "mov rsp, rbp",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "pop rbp",
    "iretq",
    ".global xunix_isr_spurious",
    "xunix_isr_spurious:",
    "iretq",
    ".global xunix_isr_fault",
    "xunix_isr_fault:",
    "cli",
    "hlt",
    "jmp xunix_isr_fault",
);

extern "C" {
    fn xunix_isr_timer();
    fn xunix_isr_keyboard();
    fn xunix_isr_mouse();
    fn xunix_isr_spurious();
    fn xunix_isr_fault();
}

#[derive(Clone, Copy)]
#[repr(C)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const MISSING: IdtEntry = IdtEntry {
        offset_low: 0,
        selector: 0,
        ist: 0,
        type_attr: 0,
        offset_mid: 0,
        offset_high: 0,
        reserved: 0,
    };

    /// Interrupt gate (present, DPL 0). The CPU clears IF on entry.
    fn new(handler: u64, selector: u16) -> Self {
        IdtEntry {
            offset_low: handler as u16,
            selector,
            ist: 0,
            type_attr: 0x8E,
            offset_mid: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }
}

#[repr(C, packed)]
struct IdtPointer {
    limit: u16,
    base: u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::MISSING; 256];

/// Writes one byte to an I/O port.
///
/// # Safety
/// The port must be a valid device register for this hardware.
pub unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}

/// Reads one byte from an I/O port.
///
/// # Safety
/// The port must be a valid device register for this hardware.
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack, preserves_flags));
    value
}

fn io_wait() {
    // Writes to the unused POST port 0x80 take a little time, which gives the PIC room to settle.
    unsafe { outb(0x80, 0) };
}

/// Acknowledges the current master-PIC interrupt (IRQ0-7).
pub fn send_eoi() {
    unsafe { outb(PIC1_CMD, EOI) };
}

/// Acknowledges a slave-PIC interrupt (IRQ8-15). The slave needs its own EOI, and the
/// master needs one too because the cascade line (IRQ2) carried it.
pub fn send_eoi_slave() {
    unsafe {
        outb(PIC2_CMD, EOI);
        outb(PIC1_CMD, EOI);
    }
}

/// Timer handler, called from the assembly stub. IRQ0 is on the master PIC only.
#[no_mangle]
extern "C" fn xunix_timer_irq() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    send_eoi();
}

/// Number of timer ticks since `init`.
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

/// Whole seconds since `init`, from the PIT tick counter.
pub fn uptime_secs() -> u64 {
    ticks() / TICK_HZ
}

/// Programs PIT channel 0 as a square-wave rate generator (mode 3) at about `TICK_HZ`.
///
/// # Safety
/// Must run with interrupts disabled, before the PIC unmasks IRQ0 is relied on.
unsafe fn pit_init() {
    let divisor = (PIT_BASE_HZ / TICK_HZ as u32) as u16;
    // Command: channel 0, low then high byte, mode 3, binary.
    outb(PIT_CMD, 0x36);
    outb(PIT_CH0, divisor as u8);
    outb(PIT_CH0, (divisor >> 8) as u8);
}

/// Remaps both PICs to vectors 32-47 and masks everything except IRQ0, IRQ1, IRQ2 (cascade),
/// and IRQ12 (slave line 4).
unsafe fn remap_pic() {
    outb(PIC1_CMD, 0x11);
    io_wait();
    outb(PIC2_CMD, 0x11);
    io_wait();
    outb(PIC1_DATA, PIC1_OFFSET);
    io_wait();
    outb(PIC2_DATA, PIC2_OFFSET);
    io_wait();
    outb(PIC1_DATA, 4);
    io_wait();
    outb(PIC2_DATA, 2);
    io_wait();
    outb(PIC1_DATA, 0x01);
    io_wait();
    outb(PIC2_DATA, 0x01);
    io_wait();
    // Master: unmask IRQ0 (PIT), IRQ1 (keyboard), and IRQ2 (cascade). Mask the rest.
    outb(PIC1_DATA, !((1u8 << 0) | (1u8 << 1) | (1u8 << 2)));
    // Slave: unmask IRQ4 (PS/2 mouse, IRQ12). Mask the rest.
    outb(PIC2_DATA, !(1u8 << 4));
}

/// Builds the IDT, remaps the PIC, starts the PIT, and loads the IDT with `lidt`.
/// Interrupts stay disabled until the caller executes `sti`.
pub fn init() {
    let cs: u16;
    unsafe {
        asm!("mov {0:x}, cs", out(reg) cs, options(nomem, nostack, preserves_flags));
    }
    unsafe {
        let idt = &mut *addr_of_mut!(IDT);
        for entry in idt.iter_mut().take(32) {
            *entry = IdtEntry::new(xunix_isr_fault as usize as u64, cs);
        }
        for entry in idt.iter_mut().skip(32) {
            *entry = IdtEntry::new(xunix_isr_spurious as usize as u64, cs);
        }
        idt[VEC_TIMER as usize] = IdtEntry::new(xunix_isr_timer as usize as u64, cs);
        idt[VEC_KEYBOARD as usize] = IdtEntry::new(xunix_isr_keyboard as usize as u64, cs);
        idt[VEC_MOUSE as usize] = IdtEntry::new(xunix_isr_mouse as usize as u64, cs);

        remap_pic();
        pit_init();

        let ptr = IdtPointer {
            limit: (size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: idt.as_ptr() as u64,
        };
        asm!("lidt [{}]", in(reg) &ptr, options(readonly, nostack, preserves_flags));
    }
}
