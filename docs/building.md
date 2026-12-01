# Building from source

> **Last updated:** 2026-11-29

How to build, run and package every Zen IDE, Zen Toolbox and the command-line tool from a clone of
this repository. Everyday commands and the quality gate for contributors are in
[development.md](development.md); how a release is made is in [releasing.md](releasing.md).

## Prerequisites

Every system:

1. Git, and Rust through [rustup](https://rustup.rs). A Rust from a system package manager is not
   supported: it may lag behind stable and cannot add the WebAssembly target
   ([ADR-0013](adr/0013-msrv-latest-stable.md)).
2. Nothing else for Rust: in this repository, `rust-toolchain.toml` makes rustup install the stable
   toolchain with `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target on the first `cargo`
   command. The plug-ins bundled with an IDE are built for that target.
3. A C linker, which Rust itself needs to link a program:
   - **macOS:** the command-line developer tools, which macOS offers to install the first time a
     compiler is needed. Packaging also uses `codesign`,
     `hdiutil` and `tar`, which macOS has.
   - **Linux:** `gcc` (on Ubuntu, `sudo apt install build-essential`). The workspace needs no
     development packages to build: CI builds and checks all of it on a stock `ubuntu-latest`
     runner without installing any. To run an IDE you need a desktop session (X11 or Wayland).
   - **Windows:** see [Windows](#windows) below.

The gate (`cargo xtask ci`) also needs `cargo install --locked cargo-deny`.

## The products

The table is checked against the release list in `xtask/src/release.rs` by a test, so it lists
every IDE that is released.

| Product | Cargo package | Program | Run from source | Package like a release, never published |
|---|---|---|---|---|
| GoGarden | `go-garden` | `gogarden` | `cargo run -p go-garden` | `cargo xtask release-build gogarden 0.0.0 --trial` |
| RustRonin | `rust-ronin` | `rustronin` | `cargo run -p rust-ronin` | `cargo xtask release-build rustronin 0.0.0 --trial` |
| WebWave | `web-wave` | `webwave` | `cargo run -p web-wave` | `cargo xtask release-build webwave 0.0.0 --trial` |
| JvmJizo | `jvm-jizo` | `jvmjizo` | `cargo run -p jvm-jizo` | `cargo xtask release-build jvmjizo 0.0.0 --trial` |
| SqlScroll | `sql-scroll` | `sqlscroll` | `cargo run -p sql-scroll` | `cargo xtask release-build sqlscroll 0.0.0 --trial` |
| DevopsDaruma | `devops-daruma` | `devopsdaruma` | `cargo run -p devops-daruma` | `cargo xtask release-build devopsdaruma 0.0.0 --trial` |
| Zen Toolbox | `zen-toolbox-app` | `zen-toolbox` | `cargo run -p zen-toolbox-app` | `cargo xtask release-build toolbox 0.0.0 --trial` |
| Zen CLI | `zen-cli` | `zen-cli` | `cargo run -p zen-cli -- --help` | none: every IDE's package carries it, as `zen` |

## Run from source

`cargo run -p <package>` builds a debug program in `target/debug/` and starts it; arguments after
`--` go to the program, for example a project folder. `cargo build --release -p <package>` builds an
optimised one in `target/release/<program>`, and `cargo run --release -p <package>` starts it.

Start it with a throwaway data folder, so that it does not use, or hand your project to, an IDE you
already run ([ADR-0111](adr/0111-hand-files-to-the-running-ide.md)):

```sh
ZEN_DATA_DIR=$(mktemp -d) cargo run --release -p go-garden -- path/to/project
```

A program started this way:

- reports the version `0.0.0`; set `ZEN_BUILD_VERSION` while building to give it another
  ([Where the version comes from](#where-the-version-comes-from));
- has no bundled plug-ins: no `Resources/plugins` sits next to `target/`, so every plug-in comes
  from the catalog. `cargo xtask bundle-plugins <product> <folder>` builds a product's bundle for
  the WebAssembly target and lays it out as a release does, and `ZEN_BUNDLED_PLUGINS=<folder>` points
  the IDE at it ([plugins.md](plugins.md));
- does not update itself: an IDE offers an update only for the copy Zen Toolbox installed;
- still reads the release list and the plug-in catalog from `ide.ifzenelse.space` at start, as a
  released IDE does ([Privacy](https://ide.ifzenelse.space/privacy/)); `ZEN_RELEASES=none` and
  `ZEN_PLUGINS_CATALOG=none` turn that off;
- is not signed: on macOS the linker signs it ad hoc, which is enough to run it on the Mac that
  built it.

`ZEN_UI_SCREENSHOT=<file.png>` makes the program draw its window once, write it to the file and quit;
`ZEN_UI_SCREENSHOT_DELAY=<seconds>` waits longer first. It is how to check a build without leaving a
window open.

## Where the version comes from

A product's version is not written in the repository: a release decides it when it is built
(`cargo xtask release-build <product> <version>`, a calendar version `YY.M.N` for the IDEs,
[ADR-0146](adr/0146-one-calendar-version-for-every-ide-and-release-channels.md)) and hands it to the
compiler as the environment variable `ZEN_BUILD_VERSION`. Every crate of the workspace without a
version of its own takes `[workspace.package] version = "0.0.0"`, which is why a build prints
`Compiling zen-… v0.0.0`; that number is never the product's.

- **One place reads it:** each application's `main.rs` (`VERSION`: `ZEN_BUILD_VERSION`, or the
  crate's `0.0.0` when it is not set). The `zen` command-line tool does the same in `apps/zen-cli`.
- **One path into the platform:** the application puts `VERSION` into its product description
  (`IdeProduct`, with the name), and the IDE hands it on when it starts: to the splash and the
  welcome screen, the MCP server's `serverInfo`, the internal error report, Collect Logs, the
  settings export, What's New, the updates and the user agent of the project generators of
  plug-ins (`zen-ide/<version>`), and through `zen_net::set_product` to the code
  below the UI that names the IDE to a server or a program: the HTTP Client's user agent
  (`ZenIDE-HttpClient/<version> (<product>)`), the ClickHouse connection's user agent
  (`ZenIDE/<version> (<product>)`) and the `client` an external database driver is told at
  `initialize`. They send the product's name and version only, nothing about the person or the
  computer.
- **Not from the crate:** a platform crate or a language module never takes `CARGO_PKG_VERSION` or
  `ZEN_BUILD_VERSION` itself; `cargo xtask layers` fails if one does. Plug-ins and database drivers
  have versions of their own in their `Cargo.toml` and use them; so does the reference driver
  (`crates/platform/db/reference-driver`, in no product), the one exception the check lists
  (`OWN_VERSIONS` in `xtask/src/layers.rs`).

To give a program built from source a version, set the variable for the build:

```sh
ZEN_BUILD_VERSION=26.11.99 cargo build --release -p go-garden
```

## Package a product

```sh
cargo xtask release-build <product> <version> --trial [--platform macos|linux|windows|all] [--out <dir>]
```

builds one IDE or Zen Toolbox with the same build, bundled plug-ins, licence notices and packing as
a release, without the release's checks (the source check, the gate, the version against the
published releases, the release notes) and without signing or publishing anything: `build.json`
records the gate as `skipped`, so `release-publish` refuses the folder
([releasing.md](releasing.md#two-steps-build-then-publish-on-a-maintainers-machine)). The version is any version such as `0.0.0`;
without `--out` the folder is `target/release-build/trial-<version>/`. What it holds:

- **macOS** (the default platform, on a Mac): the application as `<product>-<version>-macos-aarch64.tar.gz`
  (`GoGarden.app` inside, signed ad hoc) and `build.json`; for Zen Toolbox also the disk image.
- **Linux:** `<product>-<version>-linux-x86_64.tar.gz`, the Debian package
  `<package>_<version>_amd64.deb`, the RPM package `<package>-<version>-1.x86_64.rpm`, the Arch Linux
  package `<package>-<version>-1-x86_64.pkg.tar.zst` and `<product>-<version>-linux-x86_64.sha256`,
  the SHA-256 of those four ([ADR-0307](adr/0307-rpm-and-arch-linux-packages.md)). The packages are
  written by xtask in Rust, so a Mac makes them as well as Linux. `cargo xtask linux-packages check
  <folder>` installs, starts and removes each one in Docker containers of their distributions, as the
  release jobs do (it needs Docker and an x86_64 machine).
- **Windows:** `<product>-<version>-windows-x86_64.tar.gz` and
  `<Name>-<version>-windows-x86_64.zip`, with `bin\<program>.exe`.

The Linux packages are cross-built, on a Mac or on Linux, as the release does
([ADR-0150](adr/0150-linux-and-windows-builds-on-the-mac-runner.md)). The Windows packages are built
natively when the command runs on Windows, as the release does
([ADR-0306](adr/0306-the-releases-windows-programs-are-built-natively-on-windows.md), below), and
cross-built with MinGW-w64 on a Mac or on Linux, the fallback:

- **Linux:** `cargo install --locked cargo-zigbuild` and Zig (`brew install zig` on a Mac; CI
  installs the `ziglang` Python package), and `rustup target add x86_64-unknown-linux-gnu`. Zig links
  against an older glibc, so the programs run on Ubuntu 22.04 and later.
- **Windows:** MinGW-w64 (`brew install mingw-w64`, or `sudo apt install gcc-mingw-w64-x86-64
  mingw-w64-x86-64-dev`) and `rustup target add x86_64-pc-windows-gnu`.

Every Windows program (Zen Toolbox and each IDE) also needs `windres` for its icon and version
(the build script of the application, through `zen-windows-resource`); MinGW-w64 has it
(`x86_64-w64-mingw32-windres`).

### Windows

The released Windows programs, every IDE and Zen Toolbox, are built natively on Windows, with the
`x86_64-pc-windows-msvc` toolchain and the C runtime linked statically
([ADR-0306](adr/0306-the-releases-windows-programs-are-built-natively-on-windows.md)): the release
workflow runs `cargo xtask release-ci part <product> windows` on `windows-latest`, and
`cargo xtask release-build <product> <version> --trial --platform windows` does the same on any
Windows machine. Before it records the build, xtask reads the program's import table (no
`vcruntime`, `msvcp`, `ucrtbase` or `api-ms-win-crt-*` library), checks its icon and version
resource, and starts it from the laid-out folder with a throwaway `ZEN_DATA_DIR` (an IDE also with
`ZEN_RELEASES=none` and `ZEN_PLUGINS_CATALOG=none`) until it draws its window into
`target\windows-start\<product>-<version>.png` and exits; a program that does not is refused. The
plug-ins' driver programs are still cross-built with MinGW-w64.

Zen Toolbox is also packed as a per-user installer (an MSI,
[ADR-0304](adr/0304-a-native-windows-build-and-installer-of-zen-toolbox.md)): the workflow
**Windows (native)** builds it on `windows-latest`, starts it, runs the tests of its crates
(`zen-toolbox-app`, `zen-toolbox`, `zen-update`) and checks the installer. The tests of the IDEs and
of the rest of the workspace do not run on Windows yet.

What you need on Windows 10 or 11 (x64):

- Rust through rustup with the MSVC toolchain (the default on Windows);
- the Microsoft C++ Build Tools with the workload "Desktop development with C++": the linker, and
  `rc.exe` from the Windows SDK for the program's icon and version (set `RC` to its path if the
  build does not find it);
- for the installer, the .NET SDK (8 or later) and `curl` (Windows has it).

```powershell
cargo build --release -p zen-toolbox-app                       # target\release\zen-toolbox.exe
cargo xtask windows-installer build                             # the installer of the published version
cargo xtask windows-installer build --version 0.0.1 --out out   # the same, any version
cargo xtask windows-installer check out\Zen-Toolbox-0.0.1-windows-x86_64.msi --screenshot shot.png
```

`windows-installer build` builds `zen-toolbox.exe` for `x86_64-pc-windows-msvc` with the version
(the newest Zen Toolbox the release list has for Windows, unless `--version` says otherwise),
renders its icon, lays it out with its licence notices, downloads WiX Toolset 5.0.2 from nuget.org
once (checked by its SHA-256, into `target\windows-installer\`) and packs
`Zen-Toolbox-<version>-windows-x86_64.msi` with its `.sha256` into `target\windows-installer\out\`
or `--out`. `--package-only` packs the program an earlier build laid out, under another version,
for testing an upgrade. `windows-installer check` installs the installer for the current user
(`msiexec /qn`, no administrator rights), checks the program, the licence notices, the Start menu
shortcut and the entry in Installed apps, starts the installed program with `--screenshot`,
optionally installs `--older <msi>` first and checks that the newer one upgrades it and that the
older one is then refused, uninstalls it and checks that it is gone and that
`%LOCALAPPDATA%\Zen Toolbox` (the IDEs and settings) is kept. It changes the machine's real install,
so run it where Zen Toolbox is not installed.

`ZEN_UI_SCREENSHOT` works on Windows as elsewhere, also on a hosted runner without a graphics card:
there the renderer draws with Direct3D 12 (the default, and `WGPU_BACKEND=dx12`), while
`WGPU_BACKEND=vulkan` and `gl` find no usable device.

## How long, and how much space

On a Mac with Apple M5 (10 cores) and `CARGO_BUILD_JOBS=6`, from an empty `target/`:

| Command | Time | `target/` afterwards |
|---|---|---|
| `cargo build --release -p go-garden` | 12 min 27 s | 2.6 GB; the program is 119 MB |
| then `cargo xtask release-build gogarden 0.0.0 --trial` | 4 min 28 s: the bundled plug-ins, the licence notices and the packing; the program was built already | 3.1 GB; the archive is 73 MB, with its bundled plug-ins |

On GitHub's `windows-latest` runner (4 cores), from an empty `target\`: `cargo xtask windows-installer
build` takes about 22 minutes, nearly all of it the release build of `zen-toolbox.exe` (24 MB; the
installer is 8 MB); building the tests of the Zen Toolbox crates in debug takes 7 to 9 minutes and
running them a few seconds. `cargo xtask release-ci part <ide> windows` builds an IDE there in 31 to
41 minutes (2026-12-01): 28 to 37 of them the release build of the program (about 158 MB; the
update archive is 57 MB), then the bundled plug-ins, the notices, the start (7 seconds to draw the
window) and the packing; Zen Toolbox's part takes about 28 minutes, 27 of them its program.

Each IDE shares most of the build with the others, so a second one takes a fraction of the first.
A debug build (`cargo run`) compiles faster and takes more space; the whole workspace with its tests
takes several times more.

## Checks

```sh
cargo xtask ci --skip test   # format, Clippy, layers, comments, legal, translations, changelogs, deny, WebAssembly
cargo test -p <package>      # the tests of one crate
cargo xtask ci               # everything, as CI runs it
```

The steps and what each checks are in [development.md](development.md#the-quality-gate).
