//! XUNIX kernel entry point. Boots via the Limine boot protocol, prints to COM1,
//! and renders the tiling desktop on the Limine GOP framebuffer.
#![no_std]
#![no_main]

#[macro_use]
mod serial;
mod console;
mod font;
mod framebuffer;
mod wm;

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
            // The tiling desktop owns the screen. The text console is not started here,
            // because its init clears the framebuffer. Serial output is unaffected.
            wm::render_desktop(&mut fb, 0);
            println!("desktop: master-stack layout rendered (3 windows).");
        }
        None => println!("warning: no usable Limine framebuffer; continuing on serial only"),
    }

    println!("Serial console online (COM1, 115200 8N1).");
    println!("Halting. Nothing more to do yet.");

    halt_loop()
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
