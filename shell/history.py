"""Command history with persistence to a file and optional readline integration."""
from __future__ import annotations

from pathlib import Path
from typing import Iterator, List, Optional


class History:
    def __init__(self, path: Optional[Path], max_entries: int = 1000, use_readline: bool = False):
        self.path = path
        self.max_entries = max(1, max_entries)
        self._entries: List[str] = []
        self._readline = _load_readline() if use_readline else None

    def __len__(self) -> int:
        return len(self._entries)

    def __iter__(self) -> Iterator[str]:
        return iter(list(self._entries))

    def load(self) -> None:
        if self.path is None or not self.path.is_file():
            return
        try:
            lines = self.path.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            return
        self._entries = [line for line in lines if line.strip()]
        self._trim()
        if self._readline is not None:
            for entry in self._entries:
                self._readline.add_history(entry)

    def add(self, line: str) -> None:
        line = line.rstrip("\r\n")
        if not line.strip():
            return
        if self._entries and self._entries[-1] == line:
            return
        self._entries.append(line)
        self._trim()
        if self._readline is not None:
            self._readline.add_history(line)

    def clear(self) -> None:
        self._entries.clear()
        if self._readline is not None:
            self._readline.clear_history()

    def save(self) -> bool:
        if self.path is None:
            return False
        body = "\n".join(self._entries)
        try:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(body + ("\n" if self._entries else ""), encoding="utf-8")
        except OSError:
            return False
        return True

    def _trim(self) -> None:
        overflow = len(self._entries) - self.max_entries
        if overflow > 0:
            del self._entries[:overflow]


def _load_readline():
    try:
        import readline  # noqa: F401  (available on Linux and macOS; optional elsewhere)
    except ImportError:
        return None
    return readline
