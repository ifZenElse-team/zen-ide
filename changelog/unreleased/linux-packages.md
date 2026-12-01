## ides

### Added

- Linux: every IDE also comes as an RPM package for Fedora, RHEL 10 and its rebuilds, and openSUSE
  (`<ide>-<version>-1.x86_64.rpm`) and as an Arch Linux package
  (`<ide>-<version>-1-x86_64.pkg.tar.zst`), next to the Debian package, with the same files. The
  website's Linux tab lists them with their SHA-256, and the `.tar.gz` archive for other
  distributions: unpack it into a folder of your own and run the program in its `bin`.

## toolbox

### Added

- Linux: Zen Toolbox also comes as an RPM package (`zen-toolbox-<version>-1.x86_64.rpm`) and an Arch
  Linux package (`zen-toolbox-<version>-1-x86_64.pkg.tar.zst`), next to the Debian package.

## repository

### Added

- Linux releases: xtask writes an RPM package and an Arch Linux package of every IDE and of Zen
  Toolbox from the same files as the `.deb`, in pure Rust (zstd through `ruzstd`), and a
  `<id>-<version>-linux-x86_64.sha256` list of the Linux downloads, which the website reads
  (ADR-0307). Every Linux release job installs each package in containers of its distributions
  (Ubuntu 22.04, Debian 13, Fedora 43, AlmaLinux 10, openSUSE Leap 16.0, Arch Linux; images pinned
  by digest), checks the files, starts the program and draws its window, removes the package and
  checks nothing is left; the update archive is unpacked and run the same way
  (`cargo xtask linux-packages check`, `deploy/linux/package-check.sh`).

### Fixed

- `release-publish` uploads every file of a build that is for download, not only the first of each
  kind.
