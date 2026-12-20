# Lumen OS (powered by Xunix Kernel)

![Lumen OS logo](assets/logo.jpg)

## Philosophy

Xunix is a deliberately uncompromising, complex, hard-to-learn bare-metal microkernel written in Rust (`no_std`). It is designed for low-level systems purists who want complete control over manual memory mappings, capability-based security, and raw hardware architecture. It does not hide the machine from you, and it does not try to be friendly on your behalf.

## Dual-kernel architecture

Lumen OS runs two kernels, selected from the Limine boot menu:

* Xunix, the primary sovereign kernel. This is the research and systems core of the project, and the default boot entry.
* A minimal, unbloated headless Ubuntu LTS / Linux kernel fallback. It exists for daily driver stability, so the machine stays usable while Xunix matures.

Both entries are defined in [kernel/limine.cfg](kernel/limine.cfg).

## Documentation

* Kernel source and build: [kernel/](kernel/) (see [kernel/README.md](kernel/README.md))
* Architecture: [docs/architecture.md](docs/architecture.md)
* Vision: [docs/vision.md](docs/vision.md)
* Roadmap: [docs/roadmap.md](docs/roadmap.md)
* Userland shell command reference: [docs/commands.md](docs/commands.md)

---

## XUNIX 0.1 "Genesis" (userland shell)

An open source, UNIX-inspired command shell written in Python 3.10+. XUNIX is a real shell. It runs your actual host programs, manages real files, and works on Linux, macOS, and Windows. It is not a simulator.

### Features

* Interactive prompt with graceful Ctrl+C and end-of-input handling
* Quoted arguments, escaped spaces, and Windows-friendly backslash paths
* Pipelines (|), input redirection (<), output redirection (>, >>)
* Variable expansion ($VAR, ${VAR}, $?) and exit status tracking
* Built-ins: help, clear, exit, pwd, cd, ls, echo, cat, touch, mkdir, cp, mv, rm, which, whoami, uname, history
* Any other command runs as a host program found on PATH
* Persistent history in ~/.xunix_history (with arrow-key recall where readline is available)
* Automated test suite for parsing, built-ins, filesystem operations, executor, and terminal

### Requirements

* Python 3.10 or newer
* pytest, only if you want to run the test suite

### Installation and setup

Clone the repository, then move into it.

```
git clone https://github.com/highitsari/Xunix.git
cd Xunix
```

Optional: create a virtual environment and install the development requirements.

#### Linux and macOS

```
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements-dev.txt
```

#### Windows (PowerShell)

```
py -3 -m venv .venv
.venv\Scripts\Activate.ps1
pip install -r requirements-dev.txt
```

If PowerShell blocks the activation script, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once, then activate again. On Windows Command Prompt, use `.venv\Scripts\activate.bat`.

### Running XUNIX

#### Linux and macOS

```
python3 xunix.py
```

#### Windows

```
py -3 xunix.py
```

Run a single command and exit with its status:

```
python3 xunix.py -c "echo hello | cat"
```

### Example session

```
xunix ~/Xunix$ mkdir -p demo/notes
xunix ~/Xunix$ cd demo
xunix ~/Xunix/demo$ echo "first line" > notes/todo.txt
xunix ~/Xunix/demo$ echo "second line" >> notes/todo.txt
xunix ~/Xunix/demo$ cat notes/todo.txt | grep line
xunix ~/Xunix/demo$ ls -l notes
xunix ~/Xunix/demo$ cp -r notes backup
xunix ~/Xunix/demo$ echo "Home is $HOME"
xunix ~/Xunix/demo$ cat missing.txt
xunix: cat: missing.txt: No such file or directory
xunix ~/Xunix/demo$ echo $?
1
xunix ~/Xunix/demo$ history 3
xunix ~/Xunix/demo$ exit 0
```

On Windows, host programs such as `findstr` or `python` are used in place of `grep` or other Unix tools if those are not installed.

### Command reference

See [docs/commands.md](docs/commands.md) for the full table of built-ins, options, and shell syntax.

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| XUNIX_HISTFILE | ~/.xunix_history | Where command history is stored |
| XUNIX_HISTSIZE | 1000 | Maximum number of history entries kept |

Example on Linux and macOS: `XUNIX_HISTSIZE=5000 python3 xunix.py`

Example on Windows PowerShell: `$env:XUNIX_HISTSIZE = "5000"; py -3 xunix.py`

### Running the tests

```
python3 -m pytest -q
```

On Windows use `py -3 -m pytest -q`. The suite covers the parser, environment expansion, every built-in, redirection and pipelines, host program execution, history persistence, and the terminal loop.

### Project layout

```
Xunix/
├── xunix.py              entry point
├── shell/                parser, executor, terminal, history
├── core/                 environment, processes, configuration
├── commands/             filesystem, system, and shell built-ins
├── kernel/               Xunix bare-metal kernel (Rust, no_std) and Limine config
├── assets/               logo and branding
├── tests/                pytest suite (test_*.py)
├── docs/                 architecture and command reference
├── README.md
├── LICENSE               MIT
└── .gitignore
```

See [docs/architecture.md](docs/architecture.md) for how the layers fit together.

### Platform notes

#### Linux

Full support. Arrow-key history uses the standard readline library.

#### macOS

Full support. Python's readline module is built on libedit, which supports history recall.

#### Windows

* Built-in commands work the same way. Backslashes in unquoted paths are preserved, so `cd C:\Users\me` works.
* Host programs are resolved with PATH and PATHEXT, so `python`, `git`, and `findstr` work when installed.
* Arrow-key history recall is not available because readline is not shipped with Windows Python. History is still saved and loaded from `%USERPROFILE%\.xunix_history`.
* Interactive full-screen programs such as editors do not work in the middle of a pipeline.

### Troubleshooting

* **"command not found"**: the program is not on PATH. Check it with `which NAME` and confirm it runs in your normal terminal.
* **Python is too old**: XUNIX needs Python 3.10 or newer. Check with `python3 --version` or `py -3 --version`.
* **ModuleNotFoundError when starting**: run XUNIX from the repository root, or start it with `python3 /full/path/to/xunix.py`. The packages shell, core, and commands are imported relative to that root.
* **Ctrl+C does not exit**: that is intentional. Ctrl+C cancels the current line or a running host program. Type `exit` or press Ctrl+D to leave.
* **Windows paths with spaces**: wrap them in double quotes, for example `cd "C:\Program Files"`.
* **Pipeline output looks wrong**: intermediate pipeline stages are buffered in memory. Use redirection to a file for large or interactive output.
* **History not saved**: check that the directory in XUNIX_HISTFILE exists or can be created and that you have write permission.

### Contributing

Pull requests are welcome. Keep changes modular, add tests for new behaviour, and run the test suite before submitting.

### License

MIT. See [LICENSE](LICENSE).
