# ADR-0305: The login shell is read in a session of its own

- **Status:** Accepted (the owner, 2026-11-29)
- **Date:** 2026-11-29
- **Extends:** [ADR-0294](0294-the-login-shells-environment.md) (the login shell's environment),
  [ADR-0043](0043-toolbox-settings-and-shell-launchers.md) (whether a launcher's folder is on the
  `PATH` of a new terminal window)
- **Keeps:** the shell, its arguments, its script, the markers, what is taken, the timeouts

## Context

Two places run the person's shell as an interactive login shell without a window:
`zen_env::read` (`$SHELL -l -i -c`, the environment of ADR-0294) and
`zen_update::scripts::login_shell_path` (`$SHELL -i -l -c`, the `PATH` of a new terminal window).
Both started the shell in the IDE's own session. An IDE started from a terminal, for example as an
MCP server over standard input and output, is in that terminal's session, so the shell had the
terminal as its controlling terminal even with its input on `/dev/null` and its output on a pipe.

An interactive shell with job control makes a process group of its own the terminal's foreground
group, and on exit hands the terminal to the group it started in. Read in the foreground, the
foreground group no longer exists afterwards; read from a process in a process group of its own (a
headless IDE that a terminal program starts), the terminal goes to that group. Either way the
program that owned the terminal is now in the background, and the system stops it at its next read
of the terminal (issue #38).

Only a process in a session of its own has no controlling terminal, and only the process itself
can make one (`setsid`). The standard library has no stable way to ask for it when starting a
program, and running code in the child before it starts the shell needs `unsafe`, which the
platform forbids outside `zen-macos` (rule 3).

## Decision

1. **The shell starts in a session of its own, on every Unix system.** `zen_env::spawn_shell`
   starts it for both reads. It starts the running program's own executable with the
   variable `ZEN_SESSION_HELPER` and the shell and its arguments as its arguments; that process
   calls `setsid` on itself and replaces itself with the shell (`exec`), without the variable. The
   shell keeps the process id, the working folder, the environment, the input and the outputs the
   reader gave, so the timeout still kills the shell itself.
2. **Every program that reads the login shell serves as the helper.** Its `main` first calls
   `zen_env::session_helper_main` with its arguments, before anything else: every IDE (through
   `zen_ui::ide::read_command_line`), Zen Toolbox and `zen`. A program that never called it (a test
   binary, a tool) starts the shell itself, as before, since its executable may not know the
   variable.
3. **When the helper cannot start, the shell starts directly.** An update can replace the running
   executable or the whole application bundle on disk while an IDE keeps running; the executable's
   path then names nothing, or another file. When `current_exe` fails or starting the helper
   fails (not found, permission denied...), the shell is started as before this record, in the
   program's own session, and a warning is logged once (`log`, the crate's diagnostics). The read
   gives the environment as before; the cost is that the terminal fault can return in that one
   case. `zen_env::read_through` takes the helper's path as an argument, so tests choose it
   without global state.
4. **On other systems** (Windows, WebAssembly) the command is the shell itself, unchanged.
5. **Tests hold it.** `crates/platform/env/tests/terminal.rs` reads the environment from a
   program that owns a pseudo-terminal, in the foreground and from a process group of its own, with
   a stand-in shell that takes the terminal as an interactive shell does and with the system's
   `zsh` and `bash`, and checks the terminal's foreground group is the same afterwards; and that the
   timeout still ends a shell that hangs. `a_read_whose_session_helper_cannot_start_still_gives_the_environment`
   reads through a helper path that does not exist and one that is not a program.

## Consequences

- An IDE or a tool started from a terminal never takes the terminal away from the program that
  started it, whatever the person's shell does.
- The shell is read without a terminal at all, as it already was for an IDE started from the
  Finder, the Dock or Zen Toolbox, so the environment it prints is the same.
- Each read starts one more short-lived process, the executable, which replaces itself at once.
- An IDE whose executable was replaced or removed on disk while it runs reads the shell in its own
  session again, with the old fault, rather than losing the environment.
- A new program that reads the login shell must call `zen_env::session_helper_main` first in its
  `main`, or its reads keep the old fault.

## Alternatives considered

- **A process group of its own** (`process_group(0)`, safe): the shell stays in the session and
  still takes the terminal, or is stopped by the system when it tries. Rejected.
- **`setsid` in the child before `exec`** (`CommandExt::pre_exec`): `unsafe`. The standard
  library's `setsid` for commands is not stable. Rejected.
- **A private pseudo-terminal for the shell** through the terminal's emulator crate: it sets
  variables of its own in the shell's environment, sends the output through the terminal's line
  discipline, and would make the L0 crate depend on the emulator. Rejected.
- **A system program that calls `setsid`:** there is none on macOS. Rejected.
- **A new dependency** that starts a program in a new session: it would do the same in `unsafe`
  code of its own, for one call the helper makes safely. Rejected.
