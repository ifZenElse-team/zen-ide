## repository

### Added

- The workflow **Windows (native)** (`.github/workflows/windows.yml`) builds Zen Toolbox on a Windows
  runner for `x86_64-pc-windows-msvc` with the C runtime linked statically, starts it, runs the
  tests of `zen-toolbox-app`, `zen-toolbox` and `zen-update` there, and builds and checks a per-user
  installer (ADR-0304). Started by hand on `main` with `publish`, it creates the GitHub pre-release
  `toolbox-windows-preview-<version>` with the installer, at the version already released.
- `cargo xtask windows-installer build | check | preview`: the MSI of Zen Toolbox, built with WiX
  Toolset 5.0.2 (downloaded once and checked by its SHA-256), installed for the current user without
  administrator rights into `%LOCALAPPDATA%\Programs\Zen Toolbox`, with a Start menu shortcut and an
  entry in Installed apps; `check` installs, upgrades, starts and uninstalls it, and `preview` writes
  the website's entry for it.
- The website's install panes have a `preview` block, filled only from
  `deploy/releases/site/previews.json`; the Windows pane offers the installer there once it is
  published.
- `zen-toolbox.exe` carries the product icon and a version resource (`apps/zen-toolbox/build.rs`,
  with `rc.exe` or MinGW-w64's `windres`).

## toolbox

### Fixed

- Zen Toolbox on Windows can update itself: it looked for `bin\zen-toolbox.exe` in the update
  archive, which holds `bin\toolbox.exe`, and stopped with "the archive has no bin/zen-toolbox".
- The Windows update archive of Zen Toolbox holds the program also as `bin\zen-toolbox.exe`, the name
  Zen Toolbox 0.3.18 and earlier look for, so that they can update themselves to the next release.
