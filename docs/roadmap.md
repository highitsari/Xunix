# XUNIX Roadmap: From Shell to Laptop OS

XUNIX started as a UNIX-inspired shell written in Python (0.1 "Genesis"). This roadmap describes how the project can grow into a Unix-based operating system for laptops, with a macOS-inspired desktop experience (Golden Gate / Tahoe style), while keeping the shell and the current repository layout working.

## Guiding principles

* The shell stays a first-class component. Every OS feature builds on top of it, and the existing test suite must keep passing.
* Lightweight first. Target older hardware such as Intel Celeron laptops with 4 GB of RAM. Prefer small, optional components.
* Modular. Each desktop feature is a separate package that can be disabled.
* Honest scope. Phone mirroring, dock, and Spotlight-style search are goals, not promises. Each one ships only when it is tested.

## Target experience

* A macOS-style top bar and bottom dock.
* Spotlight-style search (app launcher and file search) built on the XUNIX shell and host tools.
* Phone integration: screen mirroring and control through scrcpy (Android), and notifications, clipboard, and file sharing through KDE Connect or a similar protocol.
* A setup and installer flow that works from a live USB and on an existing Linux install.
* Lightweight profiles that tune services, animations, and compositor effects for low-end hardware.

## Phases

### Phase 0: Shell foundation (current)

* Shell core in shell/, core/, commands/, with built-ins and host program execution.
* Pytest suite, docs/architecture.md, docs/commands.md.

### Phase 1: Project structure and documentation

* Add docs/vision.md, this roadmap, and a hardware compatibility guide targeting Celeron-class laptops.
* Add a config/ directory for profile files (for example config/profiles/lite.toml and config/profiles/standard.toml).
* Add an installer/ directory for setup scripts. Start with a dependency check script that reports Python version, scrcpy, and KDE Connect availability.
* Extend core/configuration.py to read profile settings, keeping the current XUNIX_HISTFILE and XUNIX_HISTSIZE variables working.

### Phase 2: Desktop shell components

* desktop/topbar: status bar with clock, battery, and network indicators.
* desktop/dock: bottom application dock with launch and running indicators.
* desktop/launcher: Spotlight-style launcher that runs XUNIX built-ins and host programs.
* Each component starts as a standalone terminal or GUI prototype and is tested separately.

### Phase 3: Phone integration

* integrations/scrcpy: wrapper that starts and stops scrcpy with lightweight defaults (lower resolution, bitrate, and frame rate on Celeron hardware).
* integrations/kdeconnect: wrapper for pairing status, notifications, and file transfer.
* Document the required Android and iPhone limitations. iPhone screen mirroring is not available through scrcpy, so iPhone support depends on KDE Connect features and AirPlay-compatible tools where they exist.

### Phase 4: Installer and live image

* installer/build: scripts to produce a bootable image or an installable package.
* Choose a base distribution (for example Debian or Arch) in a dedicated decision record in docs/decisions/.
* Automated checks that run the shell test suite inside the image.

## Open questions

* Which base distribution and init system to target.
* Which GUI toolkit to use for the top bar, dock, and launcher, with the RAM budget of Celeron laptops in mind.
* Whether the shell should be the login shell or a session app launched by the desktop.

## Compatibility rules for contributors

* Do not change the public behaviour of the shell without updating docs/commands.md and tests.
* New OS features go in new top-level directories, not inside shell/, core/, or commands/, except for small hooks.
* Keep Python 3.10+ compatibility for the shell.
