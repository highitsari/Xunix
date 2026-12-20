"""System built-ins: whoami, uname, which."""
from __future__ import annotations

import getpass
import os
import platform
from typing import List

from core.environment import CommandContext, CommandError, make_parser
from core.processes import find_executable

_UNAME_FIELDS = ("system", "node", "release", "version", "machine")


def cmd_whoami(args: List[str], ctx: CommandContext) -> int:
    """whoami: print the name of the current user."""
    if args:
        raise CommandError("whoami: too many arguments")
    try:
        name = getpass.getuser()
    except Exception:
        name = os.environ.get("USER") or os.environ.get("USERNAME") or "unknown"
    ctx.stdout.write(name + "\n")
    return 0


def cmd_uname(args: List[str], ctx: CommandContext) -> int:
    """uname [-a] [-s] [-n] [-r] [-v] [-m]: print system information."""
    parser = make_parser("uname")
    parser.add_argument("-a", dest="all", action="store_true")
    parser.add_argument("-s", dest="system", action="store_true")
    parser.add_argument("-n", dest="node", action="store_true")
    parser.add_argument("-r", dest="release", action="store_true")
    parser.add_argument("-v", dest="version", action="store_true")
    parser.add_argument("-m", dest="machine", action="store_true")
    opts = vars(parser.parse_args(args))
    values = {
        "system": platform.system(),
        "node": platform.node(),
        "release": platform.release(),
        "version": platform.version(),
        "machine": platform.machine(),
    }
    if opts["all"]:
        chosen = list(_UNAME_FIELDS)
    else:
        chosen = [key for key in _UNAME_FIELDS if opts[key]] or ["system"]
    ctx.stdout.write(" ".join(values[key] for key in chosen) + "\n")
    return 0


def cmd_which(args: List[str], ctx: CommandContext) -> int:
    """which NAME...: show whether a name is a built-in or where a host program lives."""
    if not args:
        raise CommandError("which: missing argument")
    status = 0
    for name in args:
        if name in ctx.registry:
            ctx.stdout.write(f"{name}: xunix built-in\n")
            continue
        found = find_executable(name, ctx.env.variables, ctx.env.cwd)
        if found:
            ctx.stdout.write(found + "\n")
        else:
            ctx.stderr.write(f"which: no {name} in PATH\n")
            status = 1
    return status


COMMANDS = {"whoami": cmd_whoami, "uname": cmd_uname, "which": cmd_which}
