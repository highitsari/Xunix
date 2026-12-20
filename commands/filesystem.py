"""Filesystem built-ins: pwd, cd, ls, cat, touch, mkdir, cp, mv, rm."""
from __future__ import annotations

import shutil
import time
from pathlib import Path
from typing import List

from core.environment import CommandContext, CommandError, make_parser


def _reason(exc: OSError) -> str:
    return exc.strerror or str(exc)


def _report(ctx: CommandContext, command: str, name: str, exc: OSError) -> None:
    ctx.stderr.write(f"{command}: {name}: {_reason(exc)}\n")


def cmd_pwd(args: List[str], ctx: CommandContext) -> int:
    """pwd: print the current working directory."""
    if args:
        raise CommandError("pwd: too many arguments")
    ctx.stdout.write(f"{ctx.env.cwd}\n")
    return 0


def cmd_cd(args: List[str], ctx: CommandContext) -> int:
    """cd [DIR]: change directory (defaults to home; 'cd -' goes back to the previous directory)."""
    if len(args) > 1:
        raise CommandError("cd: too many arguments")
    target = args[0] if args else "~"
    show_target = False
    if target == "-":
        previous = ctx.env.get("OLDPWD")
        if not previous:
            raise CommandError("cd: OLDPWD not set")
        target = previous
        show_target = True
    path = ctx.env.resolve_path(target)
    ctx.env.change_dir(path)
    if show_target:
        ctx.stdout.write(f"{path}\n")
    return 0


def _render(entries: List[Path], long_format: bool, out) -> None:
    if long_format:
        for entry in entries:
            info = entry.lstat()
            kind = "d" if entry.is_dir() else "-"
            stamp = time.strftime("%Y-%m-%d %H:%M", time.localtime(info.st_mtime))
            out.write(f"{kind} {info.st_size:>10} {stamp} {entry.name}\n")
        return
    names = [entry.name + ("/" if entry.is_dir() else "") for entry in entries]
    if names:
        out.write("  ".join(names) + "\n")


def cmd_ls(args: List[str], ctx: CommandContext) -> int:
    """ls [-a] [-l] [PATH...]: list directory contents or file details."""
    parser = make_parser("ls")
    parser.add_argument("-a", "--all", action="store_true")
    parser.add_argument("-l", dest="long_format", action="store_true")
    parser.add_argument("paths", nargs="*")
    opts = parser.parse_args(args)
    targets = opts.paths or ["."]
    status = 0
    for index, target in enumerate(targets):
        path = ctx.env.resolve_path(target)
        try:
            if path.is_dir():
                entries = sorted(path.iterdir(), key=lambda p: p.name.lower())
                if not opts.all:
                    entries = [entry for entry in entries if not entry.name.startswith(".")]
                if len(targets) > 1:
                    if index:
                        ctx.stdout.write("\n")
                    ctx.stdout.write(f"{target}:\n")
                _render(entries, opts.long_format, ctx.stdout)
            elif path.exists():
                _render([path], opts.long_format, ctx.stdout)
            else:
                raise FileNotFoundError(2, "No such file or directory")
        except OSError as exc:
            _report(ctx, "ls", target, exc)
            status = 1
    return status


def cmd_cat(args: List[str], ctx: CommandContext) -> int:
    """cat [FILE...]: print files, or standard input when no file (or '-') is given."""
    status = 0
    for name in args or ["-"]:
        if name == "-":
            ctx.stdout.write(ctx.stdin.read())
            continue
        try:
            text = ctx.env.resolve_path(name).read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            _report(ctx, "cat", name, exc)
            status = 1
            continue
        ctx.stdout.write(text)
    return status


def cmd_touch(args: List[str], ctx: CommandContext) -> int:
    """touch FILE...: create empty files or update modification times."""
    if not args:
        raise CommandError("touch: missing file operand")
    status = 0
    for name in args:
        try:
            ctx.env.resolve_path(name).touch(exist_ok=True)
        except OSError as exc:
            _report(ctx, "touch", name, exc)
            status = 1
    return status


def cmd_mkdir(args: List[str], ctx: CommandContext) -> int:
    """mkdir [-p] DIR...: create directories (-p also creates parents and accepts existing ones)."""
    parser = make_parser("mkdir")
    parser.add_argument("-p", dest="parents", action="store_true")
    parser.add_argument("dirs", nargs="+")
    opts = parser.parse_args(args)
    status = 0
    for name in opts.dirs:
        try:
            ctx.env.resolve_path(name).mkdir(parents=opts.parents, exist_ok=opts.parents)
        except OSError as exc:
            _report(ctx, "mkdir", name, exc)
            status = 1
    return status


def _sources_and_destination(command: str, paths: List[str]):
    if not paths:
        raise CommandError(f"{command}: missing file operand")
    if len(paths) < 2:
        raise CommandError(f"{command}: missing destination file operand after '{paths[0]}'")
    return paths[:-1], paths[-1]


def cmd_cp(args: List[str], ctx: CommandContext) -> int:
    """cp [-r] SOURCE... DEST: copy files or directories (directories need -r)."""
    parser = make_parser("cp")
    parser.add_argument("-r", "-R", "--recursive", dest="recursive", action="store_true")
    parser.add_argument("paths", nargs="*")
    opts = parser.parse_args(args)
    sources, dest_text = _sources_and_destination("cp", opts.paths)
    dest = ctx.env.resolve_path(dest_text)
    if len(sources) > 1 and not dest.is_dir():
        raise CommandError(f"cp: target '{dest_text}' is not a directory")
    status = 0
    for source_text in sources:
        source = ctx.env.resolve_path(source_text)
        target = dest / source.name if dest.is_dir() else dest
        try:
            if source.is_dir() and not source.is_symlink():
                if not opts.recursive:
                    ctx.stderr.write(f"cp: -r not specified; omitting directory '{source_text}'\n")
                    status = 1
                    continue
                shutil.copytree(source, target, symlinks=True, dirs_exist_ok=True)
            else:
                shutil.copy2(source, target)
        except OSError as exc:
            _report(ctx, "cp", source_text, exc)
            status = 1
    return status


def cmd_mv(args: List[str], ctx: CommandContext) -> int:
    """mv SOURCE... DEST: move or rename files and directories."""
    parser = make_parser("mv")
    parser.add_argument("paths", nargs="*")
    opts = parser.parse_args(args)
    sources, dest_text = _sources_and_destination("mv", opts.paths)
    dest = ctx.env.resolve_path(dest_text)
    if len(sources) > 1 and not dest.is_dir():
        raise CommandError(f"mv: target '{dest_text}' is not a directory")
    status = 0
    for source_text in sources:
        source = ctx.env.resolve_path(source_text)
        target = dest / source.name if dest.is_dir() else dest
        try:
            shutil.move(str(source), str(target))
        except OSError as exc:
            _report(ctx, "mv", source_text, exc)
            status = 1
    return status


def cmd_rm(args: List[str], ctx: CommandContext) -> int:
    """rm [-r] [-f] PATH...: remove files; -r removes directories, -f ignores missing paths."""
    parser = make_parser("rm")
    parser.add_argument("-r", "-R", "--recursive", dest="recursive", action="store_true")
    parser.add_argument("-f", "--force", dest="force", action="store_true")
    parser.add_argument("paths", nargs="*")
    opts = parser.parse_args(args)
    if not opts.paths:
        if opts.force:
            return 0
        raise CommandError("rm: missing operand")
    status = 0
    for name in opts.paths:
        path = ctx.env.resolve_path(name)
        if not (path.exists() or path.is_symlink()):
            if not opts.force:
                ctx.stderr.write(f"rm: {name}: No such file or directory\n")
                status = 1
            continue
        resolved = path.resolve()
        if resolved.parent == resolved or resolved == Path.home().resolve():
            ctx.stderr.write(f"rm: refusing to remove protected path '{name}'\n")
            status = 1
            continue
        try:
            if path.is_dir() and not path.is_symlink():
                if not opts.recursive:
                    ctx.stderr.write(f"rm: cannot remove '{name}': Is a directory\n")
                    status = 1
                    continue
                shutil.rmtree(path)
            else:
                path.unlink()
        except OSError as exc:
            _report(ctx, "rm", name, exc)
            status = 1
    return status


COMMANDS = {
    "pwd": cmd_pwd,
    "cd": cmd_cd,
    "ls": cmd_ls,
    "cat": cmd_cat,
    "touch": cmd_touch,
    "mkdir": cmd_mkdir,
    "cp": cmd_cp,
    "mv": cmd_mv,
    "rm": cmd_rm,
}
