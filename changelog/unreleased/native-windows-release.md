## ides

### Changed

- On Windows, the IDE is built on Windows itself and is started there before it is released. Its
  program carries the product icon and its version (in the file's Properties, Details). An
  installed copy updates to it as usual.

## toolbox

### Changed

- On Windows, Zen Toolbox is built on Windows itself and is started there before it is released. An
  installed copy updates to it as usual.

## repository

### Changed

- The release builds every Windows program, each IDE and Zen Toolbox, natively on `windows-latest`
  for `x86_64-pc-windows-msvc` with the C runtime linked statically (ADR-0306, superseding decision 2
  of ADR-0150): the job `windows` of `release-parts.yml`, one product a job, calls
  `cargo xtask release-ci part <product> windows`, which refuses to build on any other system. The
  job `cross` builds only the Linux parts. The trial workflow **Release build (trial)** builds
  Windows natively too.
- Before a native Windows part is recorded, xtask reads the program's import table (no `vcruntime`,
  `msvcp`, `ucrtbase` or `api-ms-win-crt-*` library), checks its icon and version resource, and starts
  it with a throwaway data folder until it draws its window and exits cleanly; the screenshot is kept
  as the artefact `started-<product>-windows`.
- xtask writes the Windows update archive (`.tar.gz`) and the `.zip` itself, reads `.zip` listings
  itself and computes SHA-256 with `sha2`, so no `tar`, `zip`, `unzip` or `shasum` is needed; the
  names and layout of the files are unchanged.
- Outside Windows, the Windows build is still cross-built with MinGW-w64 (`release-build
  --platform windows`), the fallback; the plug-ins' driver programs for Windows stay cross-built.

### Added

- `zen-windows-resource` (L0): the icon and version resource of every Windows program, compiled by
  the build script of Zen Toolbox and of each IDE with `rc.exe` or `windres`; the IDEs' programs had
  none before.
