import os
import sys

import pytest

from commands.builtins import build_registry
from core.environment import Environment, ExitShell
from shell.executor import Executor
from shell.history import History


@pytest.fixture
def executor(tmp_path):
    env = Environment(cwd=str(tmp_path), variables={"GREETING": "hello", "PATH": os.environ.get("PATH", "")})
    return Executor(env, build_registry(), History(None))


def test_output_redirection_overwrites(executor, tmp_path):
    assert executor.run_line("echo $GREETING world > out.txt") == 0
    assert (tmp_path / "out.txt").read_text(encoding="utf-8") == "hello world\n"


def test_append_redirection(executor, tmp_path):
    executor.run_line("echo one > log.txt")
    executor.run_line("echo two >> log.txt")
    assert (tmp_path / "log.txt").read_text(encoding="utf-8") == "one\ntwo\n"


def test_input_redirection(executor, tmp_path):
    (tmp_path / "in.txt").write_text("copy me", encoding="utf-8")
    assert executor.run_line("cat < in.txt > copy.txt") == 0
    assert (tmp_path / "copy.txt").read_text(encoding="utf-8") == "copy me"


def test_builtin_pipeline(executor, capsys):
    assert executor.run_line("echo one two | cat") == 0
    assert capsys.readouterr().out == "one two\n"


def test_pipeline_status_is_last_stage(executor):
    assert executor.run_line("echo hi | cat missing-file") == 1


def test_command_not_found_status(executor, capsys):
    assert executor.run_line("no-such-program-xunix-test") == 127
    assert "command not found" in capsys.readouterr().err


def test_host_program_runs_with_quoted_path(executor, capsys):
    py = sys.executable
    assert executor.run_line(f'"{py}" -c "print(40 + 2)"') == 0
    assert capsys.readouterr().out.strip() == "42"


def test_host_program_consumes_pipeline_input(executor, capsys):
    py = sys.executable
    line = f'echo hello | "{py}" -c "import sys; sys.stdout.write(sys.stdin.read().upper())"'
    assert executor.run_line(line) == 0
    assert capsys.readouterr().out.strip() == "HELLO"


def test_parse_error_returns_two(executor, capsys):
    assert executor.run_line('echo "oops') == 2
    assert "unterminated" in capsys.readouterr().err


def test_last_status_expansion(executor, capsys):
    executor.run_line("cat missing-file")
    capsys.readouterr()
    executor.run_line("echo $?")
    assert capsys.readouterr().out == "1\n"


def test_exit_propagates(executor):
    with pytest.raises(ExitShell) as info:
        executor.run_line("exit 5")
    assert info.value.code == 5
