import sys
from pathlib import Path

from core.configuration import load_config
from core.processes import find_executable, run_external


def test_missing_program_is_not_found(tmp_path):
    assert find_executable("definitely-not-a-real-xunix-program", {"PATH": ""}, tmp_path) is None


def test_run_external_captures_output(tmp_path):
    result = run_external(sys.executable, ["-c", "print('ok')"], cwd=Path(tmp_path), env={}, capture=True)
    assert result.returncode == 0
    assert result.output.strip() == "ok"


def test_configuration_defaults_and_overrides(tmp_path):
    defaults = load_config({})
    assert defaults.history_size == 1000
    assert defaults.history_file.name == ".xunix_history"
    custom = load_config({"XUNIX_HISTFILE": str(tmp_path / "h"), "XUNIX_HISTSIZE": "5"})
    assert custom.history_file == tmp_path / "h"
    assert custom.history_size == 5
    assert load_config({"XUNIX_HISTSIZE": "-3"}).history_size == 1000
