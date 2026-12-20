import io
import os
import platform

import pytest

from commands.builtins import build_registry
from core.environment import CommandContext, CommandError, Environment, ExitShell
from shell.history import History

REGISTRY = build_registry()


@pytest.fixture
def env(tmp_path):
    return Environment(cwd=str(tmp_path), variables={"HOME": str(tmp_path), "PATH": os.environ.get("PATH", "")})


def run(name, args, env, stdin_text="", history=None):
    out, err = io.StringIO(), io.StringIO()
    ctx = CommandContext(
        env=env,
        stdin=io.StringIO(stdin_text),
        stdout=out,
        stderr=err,
        registry=REGISTRY,
        history=history,
    )
    code = REGISTRY[name](args, ctx)
    return code, out.getvalue(), err.getvalue()


def test_touch_mkdir_and_ls(env, tmp_path):
    run("touch", ["a.txt"], env)
    run("mkdir", ["sub dir"], env)
    code, out, _ = run("ls", [], env)
    assert code == 0
    assert "a.txt" in out
    assert "sub dir/" in out


def test_ls_hides_dotfiles_unless_all(env):
    run("touch", [".hidden"], env)
    assert ".hidden" not in run("ls", [], env)[1]
    assert ".hidden" in run("ls", ["-a"], env)[1]


def test_ls_missing_path_is_status_one(env):
    code, _, err = run("ls", ["missing"], env)
    assert code == 1
    assert "missing" in err


def test_cat_files_and_stdin(env, tmp_path):
    (tmp_path / "f.txt").write_text("file body", encoding="utf-8")
    assert run("cat", ["f.txt"], env)[1] == "file body"
    assert run("cat", [], env, stdin_text="piped")[1] == "piped"


def test_cp_mv_rm_roundtrip(env, tmp_path):
    (tmp_path / "one.txt").write_text("data", encoding="utf-8")
    assert run("cp", ["one.txt", "two.txt"], env)[0] == 0
    assert (tmp_path / "two.txt").read_text(encoding="utf-8") == "data"
    assert run("mv", ["two.txt", "three.txt"], env)[0] == 0
    assert not (tmp_path / "two.txt").exists()
    assert (tmp_path / "three.txt").exists()
    assert run("rm", ["three.txt"], env)[0] == 0
    assert not (tmp_path / "three.txt").exists()


def test_cp_directory_requires_recursive(env, tmp_path):
    (tmp_path / "d").mkdir()
    (tmp_path / "d" / "inner.txt").write_text("x", encoding="utf-8")
    assert run("cp", ["d", "d2"], env)[0] == 1
    assert run("cp", ["-r", "d", "d2"], env)[0] == 0
    assert (tmp_path / "d2" / "inner.txt").exists()


def test_rm_directory_requires_recursive(env, tmp_path):
    (tmp_path / "d").mkdir()
    assert run("rm", ["d"], env)[0] == 1
    assert (tmp_path / "d").exists()
    assert run("rm", ["-r", "d"], env)[0] == 0
    assert not (tmp_path / "d").exists()


def test_rm_force_ignores_missing(env):
    assert run("rm", ["-f", "ghost"], env)[0] == 0
    assert run("rm", ["ghost"], env)[0] == 1


def test_mkdir_parents(env, tmp_path):
    assert run("mkdir", ["-p", "a/b/c"], env)[0] == 0
    assert (tmp_path / "a" / "b" / "c").is_dir()


def test_cd_pwd_and_cd_dash(env, tmp_path):
    (tmp_path / "x").mkdir()
    assert run("cd", ["x"], env)[0] == 0
    assert env.cwd == (tmp_path / "x").resolve()
    assert run("pwd", [], env)[1] == f"{env.cwd}\n"
    assert run("cd", ["-"], env)[0] == 0
    assert env.cwd == tmp_path.resolve()


def test_cd_missing_directory_raises(env):
    with pytest.raises(CommandError):
        run("cd", ["nowhere"], env)


def test_echo_and_no_newline(env):
    assert run("echo", ["a", "b"], env)[1] == "a b\n"
    assert run("echo", ["-n", "x"], env)[1] == "x"


def test_exit_carries_code(env):
    with pytest.raises(ExitShell) as info:
        run("exit", ["4"], env)
    assert info.value.code == 4


def test_exit_rejects_non_numeric(env):
    with pytest.raises(CommandError):
        run("exit", ["soon"], env)


def test_help_lists_commands(env):
    text = run("help", [], env)[1]
    for name in ("ls", "cat", "cd", "history", "which"):
        assert name in text


def test_whoami_and_uname(env):
    code, out, _ = run("whoami", [], env)
    assert code == 0 and out.strip()
    assert run("uname", ["-s"], env)[1] == platform.system() + "\n"


def test_which_reports_builtin(env):
    assert "xunix built-in" in run("which", ["ls"], env)[1]


def test_history_show_and_clear(env):
    history = History(None)
    history.add("ls")
    history.add("pwd")
    assert "ls" in run("history", [], env, history=history)[1]
    assert run("history", ["1"], env, history=history)[1].strip().endswith("pwd")
    run("history", ["-c"], env, history=history)
    assert len(history) == 0
