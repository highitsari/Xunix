#!/usr/bin/env python3
"""XUNIX 0.1 "Genesis" - a UNIX-inspired shell written in Python.

Usage:
    python xunix.py              start the interactive shell
    python xunix.py -c "CMD"     run one command line and exit with its status
"""
from __future__ import annotations

import argparse
import signal
import sys

from commands.builtins import build_registry
from core.configuration import load_config
from core.environment import Environment, ExitShell
from shell.executor import Executor
from shell.history import History
from shell.terminal import Terminal

VERSION = "0.1.0"


def _install_signal_handlers() -> None:
    """Make SIGTERM shut the shell down cleanly (history is saved in Terminal.run)."""
    if not hasattr(signal, "SIGTERM"):
        return

    def _on_term(signum, _frame):
        raise SystemExit(128 + signum)

    try:
        signal.signal(signal.SIGTERM, _on_term)
    except (ValueError, OSError):
        pass


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(prog="xunix", description="XUNIX 0.1 Genesis shell.")
    parser.add_argument("-c", dest="command", metavar="COMMAND", help="run COMMAND and exit")
    parser.add_argument("--version", action="version", version=f"XUNIX {VERSION}")
    args = parser.parse_args(argv)

    config = load_config()
    one_shot = args.command is not None
    history = History(None if one_shot else config.history_file, config.history_size)
    env = Environment()
    executor = Executor(env, build_registry(), history)

    if one_shot:
        try:
            return executor.run_line(args.command)
        except ExitShell as exc:
            return exc.code
        except KeyboardInterrupt:
            return 130

    _install_signal_handlers()
    history.load()
    print(f"XUNIX {VERSION} Genesis. Type 'help' for commands, 'exit' to quit.")
    return Terminal(executor, history).run()


if __name__ == "__main__":
    sys.exit(main())
