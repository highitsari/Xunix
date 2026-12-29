//! XUNIX kernel entry point. Boots via the Limine boot protocol and prints to COM1.
#![no_std]
#![no_main]

#[macro_use]
mod serial;
mod framebuffer;

use core::panic::PanicInfo;
use limine::BaseRevision;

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
            draw_test_pattern(&mut fb);
        }
        None => println!("warning: no usable Limine framebuffer; continuing on serial only"),
    }

    println!("Serial console online (COM1, 115200 8N1).");
    println!("Halting. Nothing more to do yet.");

    halt_loop()
}

/// Draws a dark background with red, green, and blue bars and a white border.
fn draw_test_pattern(fb: &mut framebuffer::Framebuffer) {
    let (w, h) = (fb.width(), fb.height());
    fb.clear(0x001A2233);

    let bar_h = h / 4;
    fb.fill_rect(w / 8, h / 4, w * 3 / 4, bar_h, 0x00E04040);
    fb.fill_rect(w / 8, h / 4 + bar_h, w * 3 / 4, bar_h, 0x0040E070);
    fb.fill_rect(w / 8, h / 4 + 2 * bar_h, w * 3 / 4, bar_h, 0x004080F0);

    fb.fill_rect(0, 0, w, 4, 0x00FFFFFF);
    fb.fill_rect(0, h.saturating_sub(4), w, 4, 0x00FFFFFF);
    fb.fill_rect(0, 0, 4, h, 0x00FFFFFF);
    fb.fill_rect(w.saturating_sub(4), 0, 4, h, 0x00FFFFFF);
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
