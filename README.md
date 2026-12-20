# Lumen OS (powered by Xunix Kernel)

![Lumen OS logo](assets/logo.jpg)

## Overview

Lumen OS is an operating system project built around Xunix, a bare-metal microkernel written in Rust (`no_std`) for x86_64. Xunix is designed for low-level systems work: manual memory mappings, capability-based security, and direct control of the hardware. It does not hide the machine from you.

Lumen OS boots through the Limine boot protocol and offers two kernels, chosen from the boot menu (see Dual-boot below).

## Project structure

```
Xunix/
├── kernel/               Xunix bare-metal kernel (Rust, no_std, x86_64)
│   ├── src/              main.rs (_start, panic handler, banner), serial.rs (COM1 writer)
│   ├── Cargo.toml        crate xunix-kernel (limine, spin)
│   ├── linker.ld         higher-half linker script (base 0xffffffff80000000)
│   ├── limine.cfg        Limine boot menu (Xunix entry and Linux fallback entry)
│   ├── Makefile          check, build, ISO, and QEMU targets
│   └── .cargo/           target and linker flags
├── shell/                userspace shell: parser, executor, terminal, history
├── core/                 userspace runtime: environment, processes, configuration
├── commands/             userspace built-ins: filesystem, system, shell
├── config/               profile files (planned)
├── installer/            setup and dependency scripts (check_deps.sh)
├── docs/                 architecture, vision, roadmap, command reference
├── tests/                test suite for the userspace shell
├── assets/               logo and branding
├── xunix.py              userspace shell entry point
├── README.md
└── LICENSE               MIT
```

## Boot architecture and dual-boot

Lumen OS runs two kernels, selected from the Limine boot menu defined in [kernel/limine.cfg](kernel/limine.cfg):

* Lumen OS (Xunix Kernel): the primary sovereign kernel, the research and systems core of the project, and the default entry. It is loaded from `/boot/xunix-kernel` on the ISO.
* Lumen OS Fallback (Minimal Linux Kernel): a minimal, headless Ubuntu LTS / Linux kernel for daily-driver stability while Xunix matures. It is loaded from `/boot/vmlinuz-linux` with an initramfs at `/boot/initramfs-linux.img`.

## Xunix kernel

The kernel targets `x86_64-unknown-none`, is built with `panic = "abort"`, and currently boots through Limine, prints a banner to the COM1 serial port, and halts. Version 0.1.0-alpha.

Current limitations:

* Output goes to COM1 only. There is no VGA or framebuffer console yet.
* The Limine base revision tag lives in `src/main.rs`. When upgrading, update the `limine` crate version in `Cargo.toml` together with the Limine binary branch (`LIMINE_REF`) in the Makefile.

### Building and running the kernel

Prerequisites: Rust via rustup, the `rust-src` component (`rustup component add rust-src`), `xorriso`, `make`, `git`, and `qemu-system-x86_64` for running.

Run all commands from the `kernel/` directory:

```
cd kernel
make check                 # type-check without linking
make build                 # build the ELF at target/x86_64-unknown-none/debug/xunix-kernel
make iso                   # fetch Limine on first run, then build xunix.iso
make run                   # boot xunix.iso in QEMU with serial output
make PROFILE=release iso   # release build
make clean                 # remove build output
make distclean             # also remove the limine/ checkout
```

Expected serial output includes `XUNIX Kernel 0.1.0-alpha [x86_64] booting...`. Quit QEMU with Ctrl+A then X.

Build artifacts (`target/`, `iso_root/`, `xunix.iso`, `limine/`) are ignored by `kernel/.gitignore`.

## Userspace environment

The userspace shell is the native command environment for Lumen OS and Xunix. It provides an interactive prompt, pipelines, redirection, variable expansion, exit status tracking, built-in commands (help, clear, exit, pwd, cd, ls, echo, cat, touch, mkdir, cp, mv, rm, which, whoami, uname, history), persistent history, and execution of host programs found on PATH.

The shell architecture is layered (see [docs/architecture.md](docs/architecture.md)):

* shell/: parser, executor, terminal loop, and history
* core/: environment, process execution, and configuration
* commands/: filesystem, system, and shell built-ins

Current implementation: the userspace shell is presently implemented in Python 3.10 or newer and is run with `python3 xunix.py` (on Windows, `py -3 xunix.py`). This is an implementation detail of the current userspace layer and not the definition of the project. The shell's behaviour is specified by the docs and tests, not by its implementation language.

### Running the userspace shell

```
git clone https://github.com/highitsari/Xunix.git
cd Xunix
python3 xunix.py
python3 xunix.py -c "echo hello | cat"
```

Optional virtual environment for development:

```
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements-dev.txt
```

Configuration variables: `XUNIX_HISTFILE` (default `~/.xunix_history`) and `XUNIX_HISTSIZE` (default 1000).

Run the userspace test suite with `python3 -m pytest -q`.

See [docs/commands.md](docs/commands.md) for the full command reference.

## Hardware profiles

Lumen OS targets modest hardware, including Intel Celeron laptops with 4 GB of RAM. Planned lightweight profiles (for example config/profiles/lite.toml and config/profiles/standard.toml) will tune services, effects, and background work for low-end machines. These profiles are planned and are not yet implemented.

## Roadmap

The full roadmap is in [docs/roadmap.md](docs/roadmap.md). In summary:

* Phase 0: userspace shell foundation (current)
* Phase 1: project structure, documentation, profile configuration, and an installer dependency check
* Phase 2: desktop components (top bar, dock, launcher)
* Phase 3: phone integration (scrcpy and KDE Connect wrappers)
* Phase 4: installer and live image

Documentation: [kernel/README.md](kernel/README.md), [docs/architecture.md](docs/architecture.md), [docs/vision.md](docs/vision.md), [docs/roadmap.md](docs/roadmap.md), [docs/commands.md](docs/commands.md).

## Contributing

Pull requests are welcome. Keep changes modular, add tests for new behaviour, and run the test suite before submitting. Kernel changes should pass `make check` in `kernel/`.

## License

MIT. See [LICENSE](LICENSE).
