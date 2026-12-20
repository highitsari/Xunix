"""Tokenizer and parser for XUNIX command lines.

Supports single quotes (literal), double quotes (variables expand), backslash escapes,
pipelines (|), input redirection (<), output redirection (> and >>).
Backslash is only an escape before a space, quote, pipe, redirect, backslash or dollar sign,
so Windows paths such as C:\Users\me survive unquoted.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, List, Optional, Tuple


class ParseError(ValueError):
    """Raised for malformed command lines (unbalanced quotes, dangling pipes or redirects)."""


Part = Tuple[str, bool]  # (text, expand_variables)
_ESCAPABLE = frozenset(" \t|<>'\"\\$")


@dataclass
class Word:
    parts: List[Part] = field(default_factory=list)

    def raw(self) -> str:
        return "".join(text for text, _ in self.parts)


@dataclass
class SimpleCommand:
    argv: List[Word] = field(default_factory=list)
    stdin: Optional[Word] = None
    stdout: Optional[Word] = None
    append: bool = False


@dataclass
class Pipeline:
    commands: List[SimpleCommand]


def tokenize(line: str) -> List[Tuple[str, Any]]:
    """Split a command line into ("WORD", Word) and ("OP", operator) tokens."""
    tokens: List[Tuple[str, Any]] = []
    parts: List[Part] = []
    in_word = False

    def add(text: str, expand: bool) -> None:
        nonlocal in_word
        in_word = True
        if parts and parts[-1][1] == expand:
            parts[-1] = (parts[-1][0] + text, expand)
        else:
            parts.append((text, expand))

    def flush() -> None:
        nonlocal in_word
        if in_word:
            tokens.append(("WORD", Word(list(parts))))
            parts.clear()
            in_word = False

    i, n = 0, len(line)
    while i < n:
        ch = line[i]
        if ch in " \t":
            flush()
            i += 1
        elif ch in "|<":
            flush()
            tokens.append(("OP", ch))
            i += 1
        elif ch == ">":
            flush()
            if line.startswith(">>", i):
                tokens.append(("OP", ">>"))
                i += 2
            else:
                tokens.append(("OP", ">"))
                i += 1
        elif ch == "'":
            end = line.find("'", i + 1)
            if end == -1:
                raise ParseError("unterminated single quote")
            add(line[i + 1:end], False)
            i = end + 1
        elif ch == '"':
            add("", True)
            i += 1
            closed = False
            while i < n:
                inner = line[i]
                if inner == '"':
                    closed = True
                    i += 1
                    break
                if inner == "\\" and i + 1 < n and line[i + 1] in '"\\$':
                    add(line[i + 1], False)
                    i += 2
                else:
                    add(inner, True)
                    i += 1
            if not closed:
                raise ParseError("unterminated double quote")
        elif ch == "\\" and i + 1 < n and line[i + 1] in _ESCAPABLE:
            add(line[i + 1], False)
            i += 2
        else:
            add(ch, True)
            i += 1
    flush()
    return tokens


def parse(line: str) -> Optional[Pipeline]:
    """Parse a command line into a Pipeline, or None if the line is blank."""
    tokens = tokenize(line)
    if not tokens:
        return None
    commands: List[SimpleCommand] = []
    current = SimpleCommand()
    pos = 0
    while pos < len(tokens):
        kind, value = tokens[pos]
        if kind == "WORD":
            current.argv.append(value)
            pos += 1
            continue
        if value == "|":
            if not current.argv:
                raise ParseError("syntax error near unexpected token '|'")
            commands.append(current)
            current = SimpleCommand()
            pos += 1
            if pos >= len(tokens):
                raise ParseError("syntax error: unexpected end of input after '|'")
            continue
        if pos + 1 >= len(tokens) or tokens[pos + 1][0] != "WORD":
            raise ParseError(f"syntax error: expected a file name after '{value}'")
        target = tokens[pos + 1][1]
        if value == "<":
            current.stdin = target
        else:
            current.stdout = target
            current.append = value == ">>"
        pos += 2
    commands.append(current)
    return Pipeline(commands)
