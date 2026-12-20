# XUNIX Built-in Commands

| Command | Synopsis | Notes |
|---|---|---|
| help | help [NAME...] | Lists built-ins or shows details for the named ones. |
| clear | clear | Clears the screen (ANSI on Linux and macOS, cls on Windows). |
| exit | exit [CODE] | Leaves the shell with the given status (default 0). |
| pwd | pwd | Prints the working directory. |
| cd | cd [DIR] or cd - | Defaults to the home directory. cd - returns to the previous directory. |
| ls | ls [-a] [-l] [PATH...] | Hides dotfiles unless -a. -l shows type, size, and modification time. |
| echo | echo [-n] [TEXT...] | -n suppresses the trailing newline. |
| cat | cat [FILE...] | With no files, or with -, reads standard input. |
| touch | touch FILE... | Creates empty files or updates timestamps. |
| mkdir | mkdir [-p] DIR... | -p creates parent directories. |
| cp | cp [-r] SRC... DEST | Directories require -r. |
| mv | mv SRC... DEST | Moves or renames. |
| rm | rm [-r] [-f] PATH... | Directories require -r. -f ignores missing paths. Refuses to remove the filesystem root or the home directory. |
| which | which NAME... | Reports built-ins or the host program path. |
| whoami | whoami | Prints the current user name. |
| uname | uname [-a] [-s] [-n] [-r] [-v] [-m] | Prints system information from the platform module. |
| history | history [-c \| N] | Shows history, the last N entries, or clears it with -c. |

Any other command name is searched for on PATH and run as a host program with its arguments.

Shell syntax: single quotes are literal. Double quotes allow $VAR, ${VAR}, and $? expansion. A backslash escapes spaces, quotes, pipes, redirects, backslashes, and dollar signs. Pipelines use |. Redirects use <, >, and >>. The status of a pipeline is the status of its last command.
