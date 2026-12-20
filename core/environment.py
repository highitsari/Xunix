"""Shell state: working directory, variables, expansion, and command plumbing types."""
from __future__ import annotations

import argparse
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Dict, Optional, TextIO


class CommandError(Exception):
    """A user-facing failure. The shell prints it to stderr and the command returns status 1."""


class ExitShell(Exception):
    """Raised by the exit built-in to leave the shell with a status code."""

    def __init__(self, code: int = 0):
        super().__init__(code)
        self.code = code


_VARIABLE = re.compile(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}|\$([A-Za-z_][A-Za-z0-9_]*)|\$\?")


class Environment:
    """Holds the working directory, exported variables, and the last exit status."""

    def __init__(self, cwd: Optional[str] = None, variables: Optional[Dict[str, str]] = None):
        self.cwd: Path = Path(cwd or os.getcwd()).resolve()
        self.variables: Dict[str, str] = dict(os.environ if variables is None else variables)
        self.variables.setdefault("PWD", str(self.cwd))
        self.last_status: int = 0

    def get(self, name: str, default: Optional[str] = None) -> Optional[str]:
        return self.variables.get(name, default)

    def expand(self, text: str) -> str:
        """Expand $NAME, ${NAME} and $? . Unknown variables expand to an empty string."""

        def replace(match: "re.Match[str]") -> str:
            if match.group(0) == "$?":
                return str(self.last_status)
            return self.variables.get(match.group(1) or match.group(2), "")

        return _VARIABLE.sub(replace, text)

    def resolve_path(self, text: str) -> Path:
        """Turn user text into an absolute path, honouring ~ and the current directory."""
        candidate = Path(os.path.expanduser(text))
        if not candidate.is_absolute():
            candidate = self.cwd / candidate
        return Path(os.path.normpath(candidate))

    def change_dir(self, path: Path) -> None:
        if not path.exists():
            raise CommandError(f"cd: {path}: No such file or directory")
        if not path.is_dir():
            raise CommandError(f"cd: {path}: Not a directory")
        self.variables["OLDPWD"] = str(self.cwd)
        self.cwd = path
        self.variables["PWD"] = str(path)

    def host_env(self) -> Dict[str, str]:
        return {key: str(value) for key, value in self.variables.items()}


@dataclass
class CommandContext:
    """Everything a built-in needs: environment, streams, command registry, and history."""

    env: Environment
    stdin: TextIO
    stdout: TextIO
    stderr: TextIO
    registry: Dict[str, Any] = field(default_factory=dict)
    history: Any = None


class _Parser(argparse.ArgumentParser):
    def error(self, message: str):  # type: ignore[override]
        raise CommandError(f"{self.prog}: {message}")


def make_parser(prog: str) -> argparse.ArgumentParser:
    """Argument parser for built-ins that reports errors as CommandError."""
    return _Parser(prog=prog, add_help=False)
