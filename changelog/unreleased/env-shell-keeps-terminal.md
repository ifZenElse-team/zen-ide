## ides

### Fixed

- An IDE started from a terminal program, for example `rustronin mcp --headless .` as an MCP
  server, no longer takes the terminal away from that program: the program is no longer stopped
  about a second after the start ("suspended (tty input)"). The login shell whose environment the
  IDE reads now runs apart from any terminal and gives the same variables.

## toolbox

### Fixed

- Checking whether the launchers' folder is on the `PATH` of a new terminal window no longer takes
  the terminal away from the program Zen Toolbox was started from.

## repository

### Added

- [ADR-0305](docs/adr/0305-the-login-shell-is-read-in-a-session-of-its-own.md): the login shell is
  read in a session of its own, through the running executable as the helper that calls `setsid`.
