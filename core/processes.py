"""Host program discovery and execution using subprocess."""
from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Optional


@dataclass(frozen=True)
class ExternalResult:
    returncode: int
    output: Optional[str]


def find_executable(name: str, variables: Dict[str, str], cwd: Path) -> Optional[str]:
    """Locate a program by name on PATH, or by path if the name contains a separator."""
    if os.path.dirname(name) or (os.altsep and os.altsep in name):
        candidate = Path(os.path.expanduser(name))
        if not candidate.is_absolute():
            candidate = cwd / candidate
        return str(candidate) if candidate.is_file() and os.access(candidate, os.X_OK) else None
    return shutil.which(name, path=variables.get("PATH", os.defpath))


def run_external(
    path: str,
    args: List[str],
    cwd: Path,
    env: Dict[str, str],
    input_text: Optional[str] = None,
    capture: bool = False,
) -> ExternalResult:
    """Run a host program. Output is captured only when requested; otherwise it goes to the terminal."""
    proc = subprocess.run(
        [path, *args],
        cwd=str(cwd),
        env=env,
        input=input_text,
        stdout=subprocess.PIPE if capture else None,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return ExternalResult(returncode=proc.returncode, output=proc.stdout if capture else None)
