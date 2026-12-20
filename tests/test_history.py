from shell.history import History


def test_consecutive_duplicates_and_blanks_are_skipped():
    history = History(None)
    for line in ["ls", "ls", "   ", "pwd"]:
        history.add(line)
    assert list(history) == ["ls", "pwd"]


def test_max_entries_is_enforced():
    history = History(None, max_entries=2)
    for line in ["a", "b", "c"]:
        history.add(line)
    assert list(history) == ["b", "c"]


def test_save_and_load_round_trip(tmp_path):
    path = tmp_path / "history"
    first = History(path)
    first.add("echo one")
    first.add("echo two")
    assert first.save() is True
    second = History(path)
    second.load()
    assert list(second) == ["echo one", "echo two"]
