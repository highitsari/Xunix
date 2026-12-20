import pytest

from core.environment import CommandError, Environment


@pytest.fixture
def env(tmp_path):
    return Environment(cwd=str(tmp_path), variables={"NAME": "xunix", "PATH": ""})


def test_expands_plain_and_braced_variables(env):
    assert env.expand("hi $NAME ${NAME}!") == "hi xunix xunix!"


def test_unknown_variable_expands_to_empty(env):
    assert env.expand("[$MISSING]") == "[]"


def test_lone_dollar_stays_literal(env):
    assert env.expand("cost $ 5") == "cost $ 5"


def test_last_status_expansion(env):
    env.last_status = 3
    assert env.expand("status=$?") == "status=3"


def test_relative_paths_resolve_against_cwd(env):
    assert env.resolve_path("a/b") == env.cwd / "a" / "b"


def test_change_dir_updates_oldpwd(env, tmp_path):
    sub = tmp_path / "sub"
    sub.mkdir()
    original = env.cwd
    env.change_dir(sub)
    assert env.cwd == sub.resolve()
    assert env.get("OLDPWD") == str(original)


def test_change_dir_rejects_missing_path(env, tmp_path):
    with pytest.raises(CommandError):
        env.change_dir(tmp_path / "nope")
