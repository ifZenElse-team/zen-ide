# ADR-0304: A native Windows build of Zen Toolbox, and a per-user installer as a preview

- **Status:** Accepted (the owner, 2026-11-29)
- **Date:** 2026-11-29
- **Extends:** [ADR-0150](0150-linux-and-windows-builds-on-the-mac-runner.md) (the Windows programs
  are cross-built with MinGW-w64), [ADR-0300](0300-releases-from-github.md) (releases from GitHub),
  [ADR-0302](0302-the-website-as-the-front-door.md) (the website's install panes)
- **Keeps:** the release, the manifest and what Zen Toolbox's updater sees; the cross-built Windows
  programs and the `.zip`

## Context

Every Windows program of the project is cross-compiled on Linux or a Mac for
`x86_64-pc-windows-gnu` (ADR-0150) and published as an update archive and a `.zip`. Nothing had
ever compiled, tested or started the code on Windows itself. The owner decided on 2026-11-29: no
signing for now, Windows only, try a native build, build only Zen Toolbox, put it on the website, do
not raise the version; and that Zen Toolbox for Windows should come as an installation package.

How Zen Toolbox lives on Windows, read in the code:

- It keeps its data in `%LOCALAPPDATA%\Zen Toolbox`: the IDEs it installs (`tools\`) and its
  `settings.json` (`zen_update::install::Installation::default_root`).
- A released build updates itself (`toolbox.self.update`): it downloads the update archive the
  manifest lists for `windows-x86_64`, renames the running `zen-toolbox.exe` aside
  (`.zen-old`), writes the new one in its place and removes the old one at the next start
  (`zen_update::install::replace_executable`). Its own folder must therefore be writable by the
  user, without elevation.
- It does not start with Windows: the login item exists for macOS and Linux only
  (`zen_toolbox::login::LoginItem::for_this_user`).

## Decision

1. **A native build for Windows next to the cross-build.** Zen Toolbox is built on a Windows runner
   for `x86_64-pc-windows-msvc`, with the C runtime linked statically
   (`-C target-feature=+crt-static`), so that no redistributable is needed. The workflow
   **Windows (native)** (`.github/workflows/windows.yml`) builds it, starts it, runs the tests of
   its crates and checks the installer, on pull requests that touch them and by hand. The IDEs, the
   update archives and the `.zip` stay cross-built (ADR-0150) until a later decision.
2. **The `.exe` carries an icon and a version.** `apps/zen-toolbox/build.rs` writes a resource
   script for Windows targets only, with the product icon (`ZEN_WINDOWS_ICON`, which xtask renders
   from `assets/icons/products/toolbox.svg`) and the version (`ZEN_BUILD_VERSION`), and compiles it
   with `rc.exe` (MSVC) or `windres` (MinGW-w64), which come with the linker each toolchain already
   needs. A release build fails without it; a development build only warns. The version resource is
   what Windows Installer compares when it repairs or upgrades (decision 4).
3. **The installer is an MSI built with WiX Toolset 5.0.2.** MSI is the format Windows administrators
   and tools expect (silent install, repair, policies, one entry in Installed apps); WiX 5.0.2 is the
   last version under the MS-RL licence without an additional EULA (from 6.0 the package requires
   accepting the Open Source Maintenance Fee EULA). xtask downloads the package from nuget.org,
   checks its SHA-256 and installs it from that file only. `cargo xtask windows-installer build`
   builds the program, lays it out with its licence notices (`bin\zen-toolbox.exe`, `Licenses\`) and
   packs the MSI; `cargo xtask windows-installer check` installs it silently, checks it, starts it,
   upgrades over an older one, refuses a downgrade and uninstalls it.
4. **Per user, without administrator rights.** The package is `Scope="perUser"`: it installs into
   `%LOCALAPPDATA%\Programs\Zen Toolbox`, adds a Start menu shortcut and an entry in Installed apps
   (Zen Toolbox, its version, publisher `ifzenelse`, its icon), which Windows Installer records as
   a product of this user (under `UserData\<the user's SID>`). Every component is keyed
   by a value under `HKCU\Software\ifzenelse\Zen Toolbox\Installer`, not by a file, so a file Zen
   Toolbox replaces when it updates itself does not make Windows Installer repair anything on its
   own. The upgrade code is fixed (`0AD6F945-D0DC-4667-9FD4-4B983E249529`): a newer installer
   replaces an older install, an older one is refused. Uninstalling removes what the installer put
   there, and the files a self-update leaves in `bin\`, never `%LOCALAPPDATA%\Zen Toolbox`. Nothing
   is added to start with Windows, because Zen Toolbox does not offer it there.
5. **A self-update and the installer.** When Zen Toolbox updates itself, the files on disk are the new
   version and the entry in Installed apps keeps the installer's version until the next installer is
   run. A repair (`msiexec /f`, or Repair in Installed apps) keeps a file whose version resource is
   newer than the installer's and restores missing files (Windows Installer's file version rules,
   not tested yet); installing a newer installer upgrades as
   usual. Installing an installer older than the version the copy updated itself to, but newer than
   the installer that put it there, replaces the program with the installer's (older) version, which
   then offers the update again.
6. **The preview is a GitHub pre-release, not a release.** The workflow **Windows (native)**, started
   by hand on `main` with `publish`, builds and checks the installer and creates the pre-release
   `toolbox-windows-preview-<version>` (never a tag `v*`, which means a released version) with the
   MSI and its `.sha256`, at the version of Zen Toolbox the manifest already lists for Windows. It
   needs no secret and no environment, only `contents: write` for that job; it is public, auditable
   and removable. The release server, the manifest and the updater do not see it.
7. **The website shows it from a data file.** Every install pane has an empty, hidden block
   `preview`, filled only from `deploy/releases/site/previews.json` (`cargo xtask windows-installer
   preview <version> <msi.sha256>` writes the entry): "Installer (preview, unsigned)", the file, its
   SHA-256 and what it does. With no entry the block stays hidden, and the panes keep one structure.
   The pane's note on SmartScreen covers the installer too.

## Consequences

- A maintainer on Windows can build and check the installer with Rust, the Microsoft C++ Build Tools
  (the MSVC linker, `rc.exe`) and the .NET SDK (for WiX); `docs/building.md` says how.
- A Windows Installer prompt or SmartScreen warning is expected until the builds are signed.
- The cross-built `.zip` stays the main download; the installer is labelled a preview.
- Not decided here: building the IDEs natively, publishing the installer through the release server
  or listing it in the manifest, signing, and Windows on ARM.
