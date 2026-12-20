"""Shell built-ins (help, clear, exit, echo, history) and the command registry."""
from __future__ import annotations

import os
import sys
from typing import Callable, Dict, List

from commands import filesystem, system
from core.environment import CommandContext, CommandError, ExitShell

Command = Callable[[List[str], CommandContext], int]


def _summary(fn: Command) -> str:
    doc = (fn.__doc__ or "").strip()
    return doc.splitlines()[0] if doc else ""


def cmd_help(args: List[str], ctx: CommandContext) -> int:
    """help [NAME...]: list built-in commands, or show the full description of the named ones."""
    if args:
        status = 0
        for name in args:
            fn = ctx.registry.get(name)
            if fn is None:
                ctx.stderr.write(f"help: no built-in named '{name}'\n")
                status = 1
            else:
                ctx.stdout.write((fn.__doc__ or "").strip() + "\n")
        return status
    lines = ["XUNIX built-in commands:"]
    for name in sorted(ctx.registry):
        lines.append(f"  {name:<10} {_summary(ctx.registry[name])}")
    lines.append("")
    lines.append("Any other command runs as a host program found on PATH. Use 'help NAME' for details.")
    ctx.stdout.write("\n".join(lines) + "\n")
    return 0


def cmd_clear(args: List[str], ctx: CommandContext) -> int:
    """clear: clear the terminal screen."""
    if args:
        raise CommandError("clear: too many arguments")
    if os.name == "nt":
        os.system("cls")
    else:
        ctx.stdout.write("\033[2J\033[H")
    return 0


def cmd_exit(args: List[str], ctx: CommandContext) -> int:
    """exit [CODE]: leave the shell with an optional numeric exit status."""
    if len(args) > 1:
        raise CommandError("exit: too many arguments")
    code = 0
    if args:
        try:
            code = int(args[0])
        except ValueError:
            raise CommandError(f"exit: {args[0]}: numeric argument required")
    raise ExitShell(code)


def cmd_echo(args: List[str], ctx: CommandContext) -> int:
    """echo [-n] [TEXT...]: print arguments separated by spaces (-n omits the newline)."""
    newline = True
    if args and args[0] == "-n":
        newline = False
        args = args[1:]
    ctx.stdout.write(" ".join(args) + ("\n" if newline else ""))
    return 0


def cmd_history(args: List[str], ctx: CommandContext) -> int:
    """history [-c | N]: show all history, the last N entries, or clear it with -c."""
    if ctx.history is None:
        raise CommandError("history: no history is available in this session")
    if args == ["-c"]:
        ctx.history.clear()
        return 0
    entries = list(ctx.history)
    start = 0
    if args:
        try:
            count = int(args[0])
        except ValueError:
            raise CommandError(f"history: {args[0]}: numeric argument required")
        if count < 0:
            raise CommandError("history: count must not be negative")
        start = max(0, len(entries) - count)
        entries = entries[start:]
    for number, line in enumerate(entries, start=start + 1):
        ctx.stdout.write(f"{number:>5}  {line}\n")
    return 0


BUILTINS: Dict[str, Command] = {
    "help": cmd_help,
    "clear": cmd_clear,
    "exit": cmd_exit,
    "echo": cmd_echo,
    "history": cmd_history,
}


def build_registry() -> Dict[str, Command]:
    """Every built-in command, keyed by name."""
    registry: Dict[str, Command] = {}
    registry.update(filesystem.COMMANDS)
    registry.update(system.COMMANDS)
    registry.update(BUILTINS)
    return registry
