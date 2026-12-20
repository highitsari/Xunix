"""Interactive prompt loop with graceful Ctrl+C and end-of-input handling."""
from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Callable

from core.environment import ExitShell
from shell.executor import Executor
from shell.history import History


def display_path(path: Path) -> str:
    """Show paths under the home directory as ~ relative paths."""
    try:
        relative = path.relative_to(Path.home())
    except ValueError:
        return str(path)
    return "~" if str(relative) == "." else f"~{os.sep}{relative}"


class Terminal:
    def __init__(self, executor: Executor, history: History, input_func: Callable[[str], str] = input):
        self.executor = executor
        self.history = history
        self.input_func = input_func

    def prompt(self) -> str:
        return f"xunix {display_path(self.executor.env.cwd)}$ "

    def run(self) -> int:
        """Read-eval-print until exit or end of input. Returns the shell's exit status."""
        try:
            while True:
                try:
                    line = self.input_func(self.prompt())
                except EOFError:
                    sys.stdout.write("\n")
                    return self.executor.env.last_status
                except KeyboardInterrupt:
                    sys.stdout.write("^C\n")
                    continue
                if not line.strip():
                    continue
                self.history.add(line)
                try:
                    self.executor.run_line(line)
                except ExitShell as exc:
                    return exc.code
                except KeyboardInterrupt:
                    sys.stdout.write("\n")
                    self.executor.env.last_status = 130
        finally:
            self.history.save()
