//! XUNIX kernel entry point. Boots via the Limine boot protocol, prints to COM1,
//! renders the desktop on the Limine GOP framebuffer, then runs an interactive
//! terminal driven by the PS/2 keyboard (IRQ1).
#![no_std]
#![no_main]

#[macro_use]
mod serial;
mod console;
mod font;
mod framebuffer;
mod interrupts;
mod keyboard;
mod terminal;
mod wm;

use core::arch::asm;
use core::panic::PanicInfo;
use limine::BaseRevision;

use crate::framebuffer::Framebuffer;

/// Limine base revision tag. The bootloader reads this to confirm protocol support.
#[used]
#[link_section = ".requests"]
static BASE_REVISION: BaseRevision = BaseRevision::new();

/// Kernel entry point, jumped to by the Limine bootloader.
#[no_mangle]
extern "C" fn _start() -> ! {
    serial::init();

    println!("XUNIX Kernel 0.1.0-alpha [x86_64] booting...");

    if !BASE_REVISION.is_supported() {
        println!("warning: Limine base revision not supported by bootloader");
    }

    match framebuffer::init() {
        Some(mut fb) => {
            println!("framebuffer: {}x{} online", fb.width(), fb.height());
            // The desktop owns the screen. The text console is not started here,
            // because its init clears the framebuffer. Serial output is unaffected.
            // Render the desktop before the terminal: the terminal reads the window rectangle
            // that `Desktop::render` publishes.
            let desktop = wm::Desktop::new(fb.width(), fb.height());
            desktop.render(&mut fb);
            println!("desktop: taskbar, icons and windows rendered.");

            interrupts::init();
            keyboard::init();
            println!("interrupts: IDT loaded, PIC remapped (IRQ1 unmasked).");

            let mut term = terminal::Terminal::new();
            term.banner();
            term.redraw(&mut fb);
            println!("terminal: interactive shell running in the terminal window.");

            event_loop(&mut fb, &mut term)
        }
        None => {
            println!("warning: no usable Limine framebuffer; continuing on serial only");
            println!("Serial console online (COM1, 115200 8N1).");
            println!("Halting. Nothing more to do yet.");
            halt_loop()
        }
    }
}

/// Enables interrupts and services keystrokes. Sleeps with `hlt` when the queue is empty.
/// Interrupts are masked while checking the queue, so a key cannot slip in between the
/// check and the halt. `sti` followed by `hlt` is atomic on x86.
fn event_loop(fb: &mut Framebuffer, term: &mut terminal::Terminal) -> ! {
    loop {
        unsafe { asm!("cli", options(nomem, nostack)) };
        match keyboard::pop() {
            Some(byte) => {
                unsafe { asm!("sti", options(nomem, nostack)) };
                term.handle_byte(fb, byte);
            }
            None => unsafe { asm!("sti", "hlt", options(nomem, nostack)) },
        }
    }
}

fn halt_loop() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt", options(nomem, nostack));
        }
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    println!("KERNEL PANIC: {}", info);
    halt_loop()
}
