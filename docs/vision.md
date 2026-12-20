# XUNIX OS Vision

XUNIX is growing from a UNIX-inspired Python shell into a Unix-based operating system for laptops. The goal is a calm, polished desktop in the spirit of recent macOS releases, that runs well on modest hardware such as Intel Celeron laptops.

## What stays the same

* The XUNIX shell remains the core. It runs real host programs, manages real files, and is covered by the pytest suite.
* The current layout (xunix.py, shell/, core/, commands/, tests/, docs/) is kept. New OS components live in their own top-level directories.
* The shell keeps working on Linux, macOS, and Windows as a standalone program.

## What is new

* Desktop experience: top bar, dock, and Spotlight-style launcher.
* Phone integration: scrcpy for Android screen mirroring and control, and KDE Connect for notifications, clipboard, and file exchange.
* Lightweight profiles that reduce effects and background services on low-end hardware.
* Installer and setup scripts for live USB and existing Linux installs.

## Non-goals for now

* Replacing the Linux kernel or writing drivers.
* Full iPhone screen mirroring. Apple does not provide a public protocol for it, so iPhone support is limited to what KDE Connect and similar tools expose.
* Shipping a desktop before the shell and its tests are stable.

See docs/roadmap.md for phases and open questions.
