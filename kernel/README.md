# XUNIX Kernel (Rust, x86_64)

A bare-metal `no_std` kernel for XUNIX, targeting `x86_64-unknown-none` and booting through the Limine boot protocol. Version 0.1.0-alpha prints a banner to the COM1 serial port and halts.

## Layout

```
kernel/
├── .cargo/config.toml   target and linker flags
├── Cargo.toml           crate xunix-kernel (limine, spin)
├── linker.ld            higher-half linker script (base 0xffffffff80000000)
├── limine.cfg           Limine boot menu entry
├── Makefile             build, ISO, and QEMU targets
└── src/
    ├── main.rs          _start entry point, panic handler, banner
    └── serial.rs        COM1 UART writer, print! and println! macros
```

## Prerequisites

* Rust toolchain installed with rustup
* The `rust-src` component: `rustup component add rust-src`
* `xorriso`, `make`, `git`
* `qemu-system-x86_64` for running

## Workflow

Run all commands from the `kernel/` directory.

```
cd kernel
make check     # type-check without linking
make build     # build the ELF at target/x86_64-unknown-none/debug/xunix-kernel
make iso       # fetch Limine binaries on first run, then build xunix.iso
make run       # boot xunix.iso in QEMU with serial output on the terminal
make PROFILE=release iso   # release build
make clean     # remove build output
make distclean # also remove the limine/ checkout
```

Expected serial output includes the line `XUNIX Kernel 0.1.0-alpha [x86_64] booting...`. Quit QEMU with Ctrl+A then X.

## Notes

* The kernel is built with `panic = "abort"`. The panic handler prints to serial and halts.
* Output goes to COM1 only. There is no VGA or framebuffer console yet.
* The Limine base revision tag lives in `src/main.rs`. Update the `limine` crate version in `Cargo.toml` together with the Limine binary branch in the Makefile (`LIMINE_REF`) when upgrading.
* Build artifacts (`target/`, `iso_root/`, `xunix.iso`, `limine/`) are ignored by the `kernel/.gitignore` file.
