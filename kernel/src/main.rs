//! XUNIX kernel entry point. Boots via the Limine boot protocol and prints to COM1.
#![no_std]
#![no_main]

#[macro_use]
mod serial;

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
