"""Executes parsed pipelines: built-ins, host programs, redirection, and exit status."""
from __future__ import annotations

import io
import sys
from typing import Callable, Dict, List, Optional, Tuple

from core.environment import CommandContext, CommandError, Environment
from core.processes import find_executable, run_external
from shell.history import History
from shell.parser import ParseError, Pipeline, Word, parse

Command = Callable[[List[str], CommandContext], int]


def expand_word(word: Word, env: Environment) -> str:
    """Join a word's parts, expanding variables only in parts that allow it."""
    return "".join(env.expand(text) if expand else text for text, expand in word.parts)


def _reason(exc: OSError) -> str:
    return exc.strerror or str(exc)


class Executor:
    def __init__(self, env: Environment, registry: Dict[str, Command], history: Optional[History] = None):
        self.env = env
        self.registry = registry
        self.history = history

    def run_line(self, line: str) -> int:
        """Parse and run one command line, returning its exit status."""
        try:
            pipeline = parse(line)
        except ParseError as exc:
            self._error(f"xunix: {exc}")
            self.env.last_status = 2
            return 2
        if pipeline is None:
            return self.env.last_status
        status = self.run_pipeline(pipeline)
        self.env.last_status = status
        return status

    def run_pipeline(self, pipeline: Pipeline) -> int:
        data: Optional[str] = None
        status = 0
        last = len(pipeline.commands) - 1
        for index, command in enumerate(pipeline.commands):
            argv = [expand_word(word, self.env) for word in command.argv]
            stdin_text = data
            if command.stdin is not None:
                source = expand_word(command.stdin, self.env)
                try:
                    stdin_text = self.env.resolve_path(source).read_text(encoding="utf-8", errors="replace")
                except OSError as exc:
                    self._error(f"xunix: {source}: {_reason(exc)}")
                    return 1
            capture = command.stdout is not None or index < last
            status, output = self.run_stage(argv, stdin_text, capture)
            if command.stdout is not None:
                target = expand_word(command.stdout, self.env)
                try:
                    with open(self.env.resolve_path(target), "a" if command.append else "w", encoding="utf-8") as handle:
                        handle.write(output or "")
                except OSError as exc:
                    self._error(f"xunix: {target}: {_reason(exc)}")
                    status = 1
                output = None
            data = output if index < last else None
        return status

    def run_stage(self, argv: List[str], stdin_text: Optional[str], capture: bool) -> Tuple[int, Optional[str]]:
        """Run one pipeline stage. Returns (status, captured output or None)."""
        if not argv:
            return 0, ("" if capture else None)
        name, args = argv[0], argv[1:]
        builtin = self.registry.get(name)
        if builtin is not None:
            return self._run_builtin(builtin, args, stdin_text, capture)
        path = find_executable(name, self.env.variables, self.env.cwd)
        if path is None:
            self._error(f"xunix: {name}: command not found")
            return 127, ("" if capture else None)
        try:
            result = run_external(
                path,
                args,
                cwd=self.env.cwd,
                env=self.env.host_env(),
                input_text=stdin_text,
                capture=capture,
            )
        except OSError as exc:
            self._error(f"xunix: {name}: {_reason(exc)}")
            return 126, ("" if capture else None)
        return result.returncode, result.output

    def _run_builtin(self, builtin: Command, args: List[str], stdin_text: Optional[str], capture: bool):
        stdin = io.StringIO(stdin_text) if stdin_text is not None else sys.stdin
        stdout = io.StringIO() if capture else sys.stdout
        ctx = CommandContext(
            env=self.env,
            stdin=stdin,
            stdout=stdout,
            stderr=sys.stderr,
            registry=self.registry,
            history=self.history,
        )
        try:
            code = builtin(args, ctx)
        except CommandError as exc:
            self._error(f"xunix: {exc}")
            code = 1
        output = stdout.getvalue() if capture and isinstance(stdout, io.StringIO) else None
        return int(code or 0), output

    @staticmethod
    def _error(message: str) -> None:
        sys.stderr.write(message + "\n")
        sys.stderr.flush()
