# ADR-0306: The release's Windows programs are built natively on Windows

- **Status:** Accepted (the owner, 2026-12-01)
- **Date:** 2026-11-30
- **Supersedes:** decision 2 of [ADR-0150](0150-linux-and-windows-builds-on-the-mac-runner.md)
  (Windows x86_64 is built with `x86_64-pc-windows-gnu` and MinGW-w64) for the release and its
  dry run; the MinGW-w64 build stays as the fallback (decision 7)
- **Extends:** [ADR-0304](0304-a-native-windows-build-and-installer-of-zen-toolbox.md) (the native
  build of Zen Toolbox), [ADR-0300](0300-releases-from-github.md) and
  [ADR-0301](0301-releases-start-from-a-release-branch.md) (releases from GitHub, from the branch
  `release`)
- **Keeps:** the manifest's platform `windows-x86_64`, the names, roles and layout of the published
  files, `build.json`, the join and every check of a release

## Context

The Windows programs of a release, every IDE and Zen Toolbox, were cross-compiled on a Linux
runner for `x86_64-pc-windows-gnu` with MinGW-w64's linker (ADR-0150) and published without ever
being started on Windows. ADR-0304 showed that Zen Toolbox builds natively on GitHub's
`windows-latest` runner for `x86_64-pc-windows-msvc` with the C runtime linked statically, that its
tests pass there, and that it starts and draws its window there with Direct3D 12 although the runner
has no graphics card (`ZEN_UI_SCREENSHOT`). Issue #43 asks for the release to build its Windows
programs that way and to start each before it is published.

ADR-0150 did not choose the MSVC target because, from Linux or macOS, it needs Microsoft's Windows
SDK and C runtime files downloaded onto a machine that is not Windows, under Microsoft's licence
terms, while the GNU build already ran. That reason is about cross-compiling. A native build on a
hosted Windows runner downloads nothing of Microsoft's: it uses the Microsoft C++ Build Tools and
the Windows SDK that the runner's image already has installed (the linker, `rc.exe`, the static C
runtime libraries), and no SDK file leaves the runner. What leaves it is the program, which contains
the statically linked C runtime, as the installer preview of ADR-0304 already does.

## Decision

1. **The release builds its Windows programs on Windows.** The job `windows` of
   `.github/workflows/release-parts.yml` (the release and the nightly dry run alike) runs on
   `windows-latest`, one job for each IDE and one for Zen Toolbox when it is released, and calls
   `cargo xtask release-ci part <product> windows <tag>`. The job `cross` builds only the Linux parts
   now, still on Linux with zig. The plan writes both lists (`release-matrix.json`: `cross` and
   `windows`), and `release-ci part ... windows` refuses to build on a machine that is not Windows,
   so a workflow that puts a Windows part on another runner fails instead of publishing a
   cross-built one.
2. **xtask chooses the target from the machine it runs on.** On Windows the Windows build is for
   `x86_64-pc-windows-msvc` with `-C target-feature=+crt-static` (through
   `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS`, so build scripts and procedural macros are not
   affected), so that no redistributable is needed; elsewhere it is the MinGW-w64 build of
   ADR-0150. The YAML only picks the runner.
3. **A native part is accepted only after its program ran.** Before it writes `build.json`, xtask
   reads the program's import table and refuses a program that loads the C runtime from a library
   (`vcruntime*`, `msvcp*`, `ucrtbase`, `api-ms-win-crt-*`); it refuses a program without an icon,
   a version resource or the version it was built as; then it starts the program from the laid-out
   folder, as Zen Toolbox installs it, with a throwaway `ZEN_DATA_DIR` (an IDE also with
   `ZEN_RELEASES=none` and `ZEN_PLUGINS_CATALOG=none`) and `ZEN_UI_SCREENSHOT`, and takes the part
   only if the program draws its window into a PNG and exits with 0 within 300 seconds. The
   screenshot and what the program printed are kept as the workflow artefact
   `started-<product>-windows` for 7 days. The PE file is read in xtask, without the Build Tools'
   `dumpbin`.
4. **What is published keeps its shape.** The platform is `windows-x86_64`; the update archive is
   `<id>-<version>-windows-x86_64.tar.gz` with `./bin/<id>.exe`, the bundled plug-ins in
   `./Resources/plugins` and the notices in `./Licenses` (Zen Toolbox's also with
   `./bin/zen-toolbox.exe`), and the download is `<Name>-<version>-windows-x86_64.zip` with the
   folder `<Name>/`; their roles, `build.json` and the join are unchanged. Both archives are now
   written by xtask (`xtask/src/archive.rs`) for the native and the cross-built program alike, so a
   Windows runner needs neither `tar` nor `zip`; the `.zip` is read by xtask too. A copy installed
   from a cross-built release updates to the native build as to any newer version: it reads the same
   manifest entry and the same `bin\<id>.exe`.
5. **Every Windows program carries an icon and a version.** The crate `zen-windows-resource` (L0)
   writes and compiles the resource that `apps/zen-toolbox/build.rs` wrote alone (ADR-0304,
   decision 2), for Zen Toolbox and now for every IDE, under MSVC and MinGW-w64 alike; a release
   build fails without it. The IDEs' programs had no resource before, in either build.
6. **The plug-ins' driver programs stay cross-built** with MinGW-w64 in the job `extras` on macOS.
   A plug-in is one build with the driver programs of every platform and their hashes in its
   manifest, made in one job; building its Windows programs elsewhere needs the join to merge parts
   of one plug-in, which is a change of its own.
7. **The MinGW-w64 build stays the fallback** for a machine that is not Windows:
   `cargo xtask release-build ... --platform windows` and `release-publish` on a maintainer's Mac or
   Linux machine, the Docker build `release-windows`, and the workflow **Windows (native)**, which
   keeps cross-building Zen Toolbox and starting it on Windows.

## Consequences

- Every Windows program of a release has run on Windows before it is published, and the import and
  resource checks hold the static C runtime and the version resource.
- A release needs GitHub's Windows runners; without them it is built on a maintainer's machine with
  the fallback.
- A native IDE build takes longer than a cross-build (the Windows job is about as long as the macOS
  jobs, which still set the release's length; docs/releasing.md has the measured times).
- The `THIRD-PARTY-NOTICES` of a native program no longer lists the mingw-w64 runtime and
  winpthreads, which it does not contain; the notices check covers the MSVC target too.
- The programs contain Microsoft's static C runtime, linked by the Microsoft C++ Build Tools the
  runner provides; that they may be built there and distributed so is the owner's to confirm, as for
  the installer preview of ADR-0304.
- Not decided here: building the driver programs natively, signing, running the IDEs' tests on
  Windows, and Windows on ARM.

## Alternatives considered

- **Keep the cross-build and only start the cross-built programs on Windows**, as the workflow
  Windows (native) does for Zen Toolbox: it checks that they start, but the code is still never
  compiled for the target people get from the native toolchain, and ADR-0304 made the native build
  the one that is tested.
- **Cross-compile for `x86_64-pc-windows-msvc` on Linux**: it needs Microsoft's SDK and C runtime
  files downloaded onto a machine that is not Windows, the reason ADR-0150 gave.
- **Build the driver programs natively now**: deferred, decision 6.
