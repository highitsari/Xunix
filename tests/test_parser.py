import pytest

from shell.parser import ParseError, parse, tokenize


def argv_of(line):
    return [word.raw() for word in parse(line).commands[0].argv]


def test_blank_line_returns_none():
    assert parse("   ") is None


def test_simple_words():
    assert argv_of("ls -l /tmp") == ["ls", "-l", "/tmp"]


def test_double_quotes_keep_spaces():
    assert argv_of('echo "hello   world"') == ["echo", "hello   world"]


def test_single_quotes_are_literal_for_variables():
    word = parse("echo '$HOME'").commands[0].argv[1]
    assert word.parts == [("$HOME", False)]


def test_double_quotes_mark_variables_expandable():
    word = parse('echo "$HOME x"').commands[0].argv[1]
    assert word.parts == [("$HOME x", True)]


def test_escaped_space_joins_word():
    assert argv_of(r"cat my\ file.txt") == ["cat", "my file.txt"]


def test_windows_path_backslashes_survive_unquoted():
    assert argv_of(r"cd C:\Users\me") == ["cd", r"C:\Users\me"]


def test_pipeline_splits_commands():
    pipeline = parse("ls | grep x | wc -l")
    assert len(pipeline.commands) == 3
    assert [w.raw() for w in pipeline.commands[2].argv] == ["wc", "-l"]


def test_input_and_output_redirection():
    command = parse("sort < in.txt > out.txt").commands[0]
    assert command.stdin.raw() == "in.txt"
    assert command.stdout.raw() == "out.txt"
    assert command.append is False


def test_append_redirection():
    command = parse("echo hi >> log.txt").commands[0]
    assert command.append is True
    assert command.stdout.raw() == "log.txt"


def test_tokenize_operators():
    kinds = [value for kind, value in tokenize("a|b<c>>d") if kind == "OP"]
    assert kinds == ["|", "<", ">>"]


def test_missing_redirect_target_is_error():
    with pytest.raises(ParseError):
        parse("echo hi >")


def test_pipe_without_left_side_is_error():
    with pytest.raises(ParseError):
        parse("| wc")


def test_trailing_pipe_is_error():
    with pytest.raises(ParseError):
        parse("ls |")


def test_unterminated_quotes_are_errors():
    with pytest.raises(ParseError):
        parse('echo "oops')
    with pytest.raises(ParseError):
        parse("echo 'oops")
