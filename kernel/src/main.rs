//! XUNIX kernel entry point. Boots via the Limine boot protocol, prints to COM1,
//! renders the desktop on the Limine GOP framebuffer, then runs an interactive
//! terminal driven by the PS/2 keyboard (IRQ1) with pointer input from the PS/2 mouse (IRQ12).
//! The PIT (IRQ0) drives the uptime clock.
#![no_std]
#![no_main]

#[macro_use]
mod serial;
mod console;
mod font;
mod framebuffer;
mod interrupts;
mod keyboard;
mod mouse;
mod pci;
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

    // Enumerate PCI devices (NICs, GPUs, storage, etc.) and log them. Config access uses only
    // port I/O, so this runs before interrupts are set up.
    pci::init();

    match framebuffer::init() {
        Some(mut fb) => {
            println!("framebuffer: {}x{} online", fb.width(), fb.height());
            if fb.is_double_buffered() {
                println!("framebuffer: double buffering enabled");
            }
            // The desktop owns the screen. The text console is not started here,
            // because its init clears the framebuffer. Serial output is unaffected.
            // Render the desktop before the terminal: the terminal reads the window rectangle
            // that `Desktop::render` publishes.
            let mut desktop = wm::Desktop::new(fb.width(), fb.height());
            desktop.render(&mut fb);
            println!("desktop: menu bar, widgets, dock and windows rendered.");

            interrupts::init();
            keyboard::init();
            mouse::init(fb.width(), fb.height());
            println!("interrupts: IDT loaded, PIC remapped (IRQ0, IRQ1, IRQ2, IRQ12 unmasked), PIT at ~100 Hz.");

            let mut term = terminal::Terminal::new();
            term.banner();
            repaint(&mut fb, &term, &desktop);
            println!("terminal: interactive shell running in the terminal window.");

            event_loop(&mut fb, &mut term, &mut desktop)
        }
        None => {
            println!("warning: no usable Limine framebuffer; continuing on serial only");
            println!("Serial console online (COM1, 115200 8N1).");
            println!("Halting. Nothing more to do yet.");
            halt_loop()
        }
    }
}

/// Forwards one pointer event to the desktop.
fn apply_pointer(desktop: &mut wm::Desktop, w: usize, h: usize, ev: mouse::Event) {
    match ev.kind {
        mouse::Kind::Move => desktop.pointer_move(w, h, ev.x, ev.y),
        mouse::Kind::Down => desktop.pointer_down(w, h, ev.x, ev.y),
        mouse::Kind::Up => desktop.pointer_up(),
    }
}

/// Builds the whole frame in the backbuffer in a fixed order: desktop (clears the old cursor
/// and any terminal pixels), then terminal contents, then the cursor on top. The finished
/// frame is then presented to the screen in one copy, so the display never shows a
/// half-drawn frame.
fn repaint(fb: &mut Framebuffer, term: &terminal::Terminal, desktop: &wm::Desktop) {
    desktop.render(fb);
    term.redraw(fb);
    mouse::draw_cursor(fb);
    fb.present();
}

/// Services keyboard and pointer input. Sleeps with `hlt` when both queues are empty; the PIT
/// wakes it about 100 times a second, and the frame is repainted once per uptime second so
/// the clock and uptime widgets stay current.
///
/// Events are coalesced: every queued key and pointer event is applied first, then the frame
/// is repainted once. A burst of mouse packets costs one repaint, not one per packet.
/// Interrupts are masked while checking the queues, so an event cannot slip in between the
/// check and the halt. `sti` followed by `hlt` is atomic on x86.
fn event_loop(
    fb: &mut Framebuffer,
    term: &mut terminal::Terminal,
    desktop: &mut wm::Desktop,
) -> ! {
    let mut last_sec = interrupts::uptime_secs();
    loop {
        unsafe { asm!("cli", options(nomem, nostack)) };
        let mut key = keyboard::pop();
        let mut ptr_ev = if key.is_none() { mouse::pop() } else { None };
        if key.is_none() && ptr_ev.is_none() {
            unsafe { asm!("sti", "hlt", options(nomem, nostack)) };
            let now = interrupts::uptime_secs();
            if now != last_sec {
                last_sec = now;
                repaint(fb, term, desktop);
            }
            continue;
        }
        unsafe { asm!("sti", options(nomem, nostack)) };

        // Apply everything queued so far, without repainting in between.
        let (w, h) = (fb.width(), fb.height());
        loop {
            if let Some(byte) = key {
                term.handle_byte(fb, byte);
            }
            if let Some(ev) = ptr_ev {
                apply_pointer(desktop, w, h, ev);
            }
            unsafe { asm!("cli", options(nomem, nostack)) };
            key = keyboard::pop();
            ptr_ev = mouse::pop();
            unsafe { asm!("sti", options(nomem, nostack)) };
            if key.is_none() && ptr_ev.is_none() {
                break;
            }
        }

        repaint(fb, term, desktop);
        last_sec = interrupts::uptime_secs();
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
