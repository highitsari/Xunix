# XUNIX Architecture

XUNIX is organised in four layers. Each layer only depends on the layers below it.

```
xunix.py                 entry point: argument handling, signals, wiring
shell/                   user-facing layer
  parser.py              tokenizer and parser: quotes, pipes, redirects
  executor.py            runs pipelines, redirection, exit statuses
  terminal.py            interactive prompt loop, Ctrl+C and EOF handling
  history.py             command history, file persistence, readline
core/                    runtime services
  environment.py         cwd, variables, $VAR expansion, shared types
  processes.py           PATH lookup and host program execution
  configuration.py       settings from environment variables
commands/                built-in implementations
  filesystem.py          pwd, cd, ls, cat, touch, mkdir, cp, mv, rm
  system.py              whoami, uname, which
  builtins.py            help, clear, exit, echo, history, and the registry
```

Request flow: Terminal reads a line, adds it to History, and calls Executor.run_line. The parser turns the line into a Pipeline of SimpleCommand objects. For each stage the executor expands variables, then either calls a built-in (found in the registry) or runs a host program through core.processes. Output of each stage feeds the next stage's input; the last stage writes to the terminal unless redirected.

Design notes:

* Built-ins receive a CommandContext with explicit stdin, stdout, and stderr streams. This is what makes pipelines and redirection work for built-ins as well as host programs.
* Intermediate pipeline stages are captured in memory. Only the final stage streams directly to the terminal, so interactive full-screen host programs are not supported in the middle of a pipeline.
* CommandError is the standard way for a built-in to report a failure. The executor prints it and uses status 1.
* ExitShell is how the exit built-in leaves the loop with a status code.
