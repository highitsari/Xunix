from commands.builtins import build_registry
from core.environment import Environment
from shell.executor import Executor
from shell.history import History
from shell.terminal import Terminal


def make_terminal(tmp_path, responses):
    env = Environment(cwd=str(tmp_path), variables={"PATH": ""})
    history = History(None)
    executor = Executor(env, build_registry(), history)

    def fake_input(prompt):
        item = responses.pop(0)
        if isinstance(item, BaseException):
            raise item
        return item

    return Terminal(executor, history, input_func=fake_input), history


def test_runs_commands_until_exit(tmp_path, capsys):
    terminal, history = make_terminal(tmp_path, ["echo hi", "exit 3"])
    assert terminal.run() == 3
    assert capsys.readouterr().out == "hi\n"
    assert list(history) == ["echo hi", "exit 3"]


def test_ctrl_c_at_prompt_is_not_fatal(tmp_path, capsys):
    terminal, _ = make_terminal(tmp_path, [KeyboardInterrupt(), "exit 0"])
    assert terminal.run() == 0
    assert "^C" in capsys.readouterr().out


def test_end_of_input_returns_last_status(tmp_path, capsys):
    terminal, _ = make_terminal(tmp_path, ["cat missing-file", EOFError()])
    assert terminal.run() == 1
