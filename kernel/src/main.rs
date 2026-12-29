//! XUNIX kernel entry point. Boots via the Limine boot protocol, prints to COM1,
//! and draws a boot banner on the Limine GOP framebuffer console.
#![no_std]
#![no_main]

#[macro_use]
mod serial;
mod console;
mod font;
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
        Some(fb) => {
            console::init(fb);
            draw_banner();
        }
        None => println!("warning: no usable Limine framebuffer; continuing on serial only"),
    }

    println!("Serial console online (COM1, 115200 8N1).");
    println!("Halting. Nothing more to do yet.");

    halt_loop()
}

/// Draws the Lumen OS / Xunix banner in the Cherry Dark theme.
fn draw_banner() {
    let (width, height, cols, rows) = console::info().unwrap_or((0, 0, 0, 0));

    console::bar(
        "  LUMEN OS  //  XUNIX v0.1.0-alpha",
        console::THEME_ACCENT_FG,
        console::THEME_ACCENT,
    );
    println!();
    println!("  Lumen OS / Xunix v0.1.0");
    println!("  A bare-metal x86_64 kernel written in Rust (no_std).");
    println!();
    println!("  display    {}x{} px, {} x {} text cells", width, height, cols, rows);
    println!("  boot       Limine protocol, higher-half kernel");
    println!("  console    8x8 bitmap font, scaled 2x");
    println!("  serial     COM1 115200 8N1 (mirrored)");
    println!();
    println!("  Status: framebuffer console online.");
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
