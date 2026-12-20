"""Runtime configuration loaded from environment variables with sensible defaults."""
from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path
from typing import Mapping, Optional

DEFAULT_HISTORY_FILE = "~/.xunix_history"
DEFAULT_HISTORY_SIZE = 1000


@dataclass(frozen=True)
class Config:
    history_file: Path
    history_size: int


def _parse_size(raw: Optional[str]) -> int:
    try:
        value = int(raw) if raw is not None else DEFAULT_HISTORY_SIZE
    except ValueError:
        return DEFAULT_HISTORY_SIZE
    return value if value > 0 else DEFAULT_HISTORY_SIZE


def load_config(environ: Optional[Mapping[str, str]] = None) -> Config:
    """Read XUNIX_HISTFILE and XUNIX_HISTSIZE; fall back to ~/.xunix_history and 1000 entries."""
    env = os.environ if environ is None else environ
    history_file = Path(os.path.expanduser(env.get("XUNIX_HISTFILE", DEFAULT_HISTORY_FILE)))
    return Config(history_file=history_file, history_size=_parse_size(env.get("XUNIX_HISTSIZE")))
