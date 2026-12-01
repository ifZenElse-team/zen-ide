# ADR-0307: RPM and Arch Linux packages next to the Debian package, made in xtask

- **Status:** Accepted (the owner, 2026-12-01)
- **Date:** 2026-11-30
- **Extends:** [ADR-0150](0150-linux-and-windows-builds-on-the-mac-runner.md) (the Linux build and
  its `.deb`, written by xtask without dpkg), [ADR-0300](0300-releases-from-github.md) (releases
  from GitHub), [ADR-0302](0302-the-website-as-the-front-door.md) (the website's install panes)
- **Keeps:** the update archive, the manifest and what Zen Toolbox's updater sees

## Context

For Linux a release offered a Debian package (`.deb`) of every IDE and of Zen Toolbox, next to the
update archive (`<id>-<version>-linux-x86_64.tar.gz`) Zen Toolbox installs from. People on
distributions without `apt` had no package (issue #44).

The constraints: the build runs on `ubuntu-latest` and on a Mac, so the packages are written by
xtask, without the distributions' tools (rpmbuild, makepkg); no C or C++ is compiled
([ADR-0002](0002-open-source-clean-room-pure-rust.md)); `deny.toml` checks every feature of every
dependency (`[graph] all-features = true`), so a crate whose optional features bring a C library
fails the gate even when the feature is off.

The programs are built against glibc 2.35 (ADR-0150) and need symbols of that version; they load
X11, xkbcommon and OpenGL from the desktop at run time. The `.deb` declares
`libc6 (>= 2.35), libx11-6, libxkbcommon0`.

## Decision

1. **Three packages of one tree.** For every IDE and for Zen Toolbox, on Linux x86_64, the release
   publishes the Debian package as before and, from the same files
   (`xtask/src/linux_packages.rs`, a test compares them with the `.deb`'s):
   - an **RPM package**, `<package>-<version>-1.x86_64.rpm`, for Fedora, RHEL 10 and its rebuilds,
     and openSUSE;
   - an **Arch Linux package**, `<package>-<version>-1-x86_64.pkg.tar.zst`.

   The files are those of the `.deb`: the program in `/opt/<package>`, the link
   `/usr/bin/<package>`, the desktop entry, the 256 px icon, `/usr/share/doc/<package>/copyright`
   and the `Licenses` folder, all owned by root, with the commit's time (`SOURCE_DATE_EPOCH` when
   it is set) and sorted, so the same commit makes the same bytes. The package release is `1`.
2. **The RPM package is written by `xtask/src/rpm.rs`.** A version 4 package: the lead, a signature
   header with the SHA-256 and SHA-1 of the header and the MD5 and size of header and payload, the
   header (with its immutable region) and a gzip-compressed `cpio` (newc) payload whose paths
   start with `./`. The header names the package, version, release, summary, description, licence
   (`MIT OR Apache-2.0`), URL, `x86_64`, a source package name (which marks it a binary package),
   every file with its mode, owner, size, time and SHA-256 (the copyright file flagged as a
   licence), the payload's SHA-256, and its dependencies. It owns only its own files and folders
   (`/opt/<package>`, the link, the entry, the icon, `/usr/share/doc/<package>`), never the
   system's folders. The dependencies are the `.deb`'s, in the soname form every RPM distribution
   provides: `libc.so.6(GLIBC_2.35)(64bit)`, `libX11.so.6()(64bit)`, `libxkbcommon.so.0()(64bit)`.
   Because of glibc 2.35, RHEL 9 and its rebuilds (glibc 2.34) are not supported; RHEL 10 is.
   There is no RPM crate fit for us: `rpm` brings zstd, xz, bzip2 and OpenPGP crates with C behind
   features, which the deny step refuses; the writer is about 300 lines and reads its own output
   back in its tests (digests, header, payload).
3. **The Arch Linux package is written by `xtask/src/pacman.rs`.** A tar with `.PKGINFO` (name,
   `<version>-1`, description, URL, build date, packager, installed size, `x86_64`, licence, and
   `depend = glibc>=2.35`, `libx11`, `libxkbcommon`), `.MTREE` (gzip-compressed, every file with its
   mode, owner, time, size and SHA-256, for `pacman -Qkk`) and the files, compressed with zstd.
4. **zstd from one new dependency, `ruzstd` 0.9 (MIT), xtask only.** It is a pure-Rust zstd encoder
   and decoder; its optional features bring only Rust crates (`twox-hash`, `fastrand`, the standard
   library's workspace shims). Its encoder has one real level, about zstd's level 1, so the Arch
   package is about a third larger than the `.deb` (GoGarden: 72.6 MB against 54.9 MB; Zen Toolbox:
   16.7 MB against 12.5 MB). xtask builds `ruzstd` optimised in its development profile; the three
   packages then take seconds.
   `.pkg.tar.zst` is what pacman expects and every Arch user knows; `.pkg.tar.xz` would need an xz
   encoder, and the pure-Rust one (`lzma-rs`) does not really compress; `.pkg.tar.gz` is accepted by
   pacman but unusual. The `zstd` crate builds C and is banned. The other hashes come from crates
   the workspace has: `sha2`, and `sha1` and `md-5` for the RPM signature header.
5. **The update archive is listed for people as it is.** It is a plain `.tar.gz` of `bin/<program>`,
   `Resources/plugins` and `Licenses`, which the program finds next to its `bin`, so it runs where it
   is unpacked, on any distribution with glibc 2.35 and the desktop's X11, xkbcommon and OpenGL. The
   website's Linux pane and the user guide offer that same file; no second copy, no new name. It has
   no folder of its own and carries the build runner's user as owner, so the guide says to unpack it
   as your own user into a new folder.
6. **A list of SHA-256 per product.** `<id>-<version>-linux-x86_64.sha256` lists, in the format
   `sha256sum -c` reads, the `.deb`, the `.rpm`, the `.pkg.tar.zst` and the archive. It is uploaded
   with them (role `installer-checksum`, as the macOS disk image's). The manifest lists only the
   update archive's hash, and the release server's hash endpoint needs the token, so this file is how
   the website's Linux pane shows every download with its SHA-256; when a release has no such list,
   the pane shows the `.deb` and the archive as before.
7. **Listed and checked like the `.deb`.** The packages have the role `package` in `build.json`,
   with size and SHA-256; `release_flow::finish` refuses one without its copyright file and
   `Licenses` (`notices::artefact_problem` reads all three formats); `release-publish` uploads every
   file of a role for download, not only the first; the join, the stage and the all-or-nothing rule
   per platform take them as they take the `.deb`.
8. **Proved on the distributions in CI.** Every Linux release job (`release-parts.yml`, so the
   release and the nightly dry run) and the trial build (`release-build.yml`) run
   `cargo xtask linux-packages check` on the build: for each package, a container of its
   distributions, images pinned by digest (the official images of Docker Hub are pulled from
   `mirror.gcr.io` first, then ECR Public, then Docker Hub, the same digest everywhere) (Ubuntu
   22.04 and Debian 13 for the `.deb`; Fedora 43, AlmaLinux 10 and openSUSE Leap 16.0 for the
   `.rpm`, with `zypper install --allow-unsigned-rpm` on openSUSE; Arch Linux for the
   `.pkg.tar.zst`; the archive unpacked on Debian 13, Fedora 43 and Arch Linux). In each,
   `deploy/linux/package-check.sh` installs it with the distribution's package manager, checks the
   files, the `/usr/bin` link and the desktop entry, verifies it (`dpkg --verify`, `rpm -V`,
   `pacman -Qkk`), runs the IDE's `--version`, draws the window with `ZEN_UI_SCREENSHOT` under Xvfb
   (on AlmaLinux 10, which has no Xvfb, on Xwayland under a headless weston from EPEL; Zen Toolbox has no `--version`, its window is its proof), removes the package and
   checks that nothing named after it is left outside the user's folders. The Arch Linux container
   image skips `/usr/share/doc` when it installs (`NoExtract`), which an installed system does not;
   the check removes that setting first. A failure fails the job. The screenshots are kept with the
   trial build's artefacts.

## Consequences

- People on Fedora, RHEL 10 and its rebuilds, openSUSE and Arch Linux install the IDEs and Zen
  Toolbox with their own package manager; everyone else has the archive.
- A release publishes, per product, three more files for Linux: the `.rpm` (the size of the
  `.deb`), the `.pkg.tar.zst` (about a third larger) and the `.sha256` list, about 2.3 times the
  bytes of the `.deb` more per product (for the six IDEs and Zen Toolbox about 800 MB more per
  release). Writing them takes seconds; the checks add about five minutes to each Linux job, which
  runs beside the longer macOS jobs.
- The packages are not signed: `dnf` installs a local unsigned package, `zypper` needs
  `--allow-unsigned-rpm`, `pacman -U` of a local file does not check a signature. People check the
  SHA-256 the website shows.
- An installed package does not update itself; Zen Toolbox installed from a package cannot replace
  its own program in `/opt`, as with the `.deb`.
- A change to the files of the `.deb` changes the other packages with it; the test that compares
  their trees keeps them one.

## Left out

- **AppImage:** the owner decided against it for now.
- **Flatpak and Snap:** they need a store's account and a sandbox profile.
- **Repositories** for `apt`, `dnf`, `zypper` or `pacman`: a server, metadata and a signing key of
  their own.
- **Package signing:** it needs a key and its keeping, a decision of its own.
- **aarch64:** no Linux aarch64 build exists yet.
- **RHEL 9 and its rebuilds:** glibc 2.34, older than the build's 2.35.

## Alternatives considered

- **The `rpm` crate** to write the RPM package: its default and optional features bring C
  (zstd-sys, xz, bzip2) and an OpenPGP stack; with `all-features` in the deny step it cannot pass.
- **rpmbuild and makepkg in containers:** the build would depend on the distributions' tools and
  Docker on every build machine, the Mac included.
- **A second, folder-wrapped `.tar.gz` for people:** the same bytes twice under two names, and a
  change to what the updater sees if the existing one were changed instead.
- **Dependencies read from the program's ELF:** more exact, but the `.deb` declares three, and the
  libraries the program loads at run time are not in its ELF; the RPM and Arch packages translate
  the `.deb`'s three.
