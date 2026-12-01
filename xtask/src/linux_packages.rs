use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::deb::Package;

pub(crate) const LICENCE: &str = "MIT OR Apache-2.0";

pub(crate) const HOMEPAGE: &str = "https://ide.ifzenelse.space";

pub(crate) const DESCRIPTION: &str = "Part of Zen IDE, the open-source family of IDEs in pure Rust (preview).";

pub(crate) const PACKAGER: &str = "ifzenelse";

pub(crate) const RELEASE: &str = "1";

pub(crate) const SHARED_FOLDERS: &[&str] = &[
    "opt",
    "usr",
    "usr/bin",
    "usr/share",
    "usr/share/applications",
    "usr/share/doc",
    "usr/share/icons",
    "usr/share/icons/hicolor",
    "usr/share/icons/hicolor/256x256",
    "usr/share/icons/hicolor/256x256/apps",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Dir,
    File(Vec<u8>),
    Link(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) path: String,
    pub(crate) mode: u32,
    pub(crate) kind: Kind,
}

impl Entry {
    fn dir(path: &str) -> Self {
        Self { path: path.to_owned(), mode: 0o755, kind: Kind::Dir }
    }

    fn file(path: &str, mode: u32, bytes: Vec<u8>) -> Self {
        Self { path: path.to_owned(), mode, kind: Kind::File(bytes) }
    }

    pub(crate) fn size(&self) -> u64 {
        match &self.kind {
            Kind::Dir => 0,
            Kind::File(bytes) => bytes.len() as u64,
            Kind::Link(target) => target.len() as u64,
        }
    }

    pub(crate) fn is_shared(&self) -> bool {
        SHARED_FOLDERS.contains(&self.path.as_str())
    }
}

pub(crate) fn describe(id: &str, name: &str) -> (String, &'static str) {
    if id == "toolbox" {
        ("Installs, updates and launches the Zen IDEs".to_owned(), "Development;")
    } else {
        (format!("{name}, a Zen IDE"), "Development;IDE;")
    }
}

pub(crate) fn tree(package: &Package<'_>, files: &Path) -> Result<Vec<Entry>, String> {
    let name = package.name;
    let mut entries: Vec<Entry> = SHARED_FOLDERS.iter().map(|folder| Entry::dir(folder)).collect();
    let opt = format!("opt/{name}");
    entries.push(Entry::dir(&opt));
    walk(files, &opt, package.binary, &mut entries)?;
    entries.push(Entry {
        path: format!("usr/bin/{name}"),
        mode: 0o777,
        kind: Kind::Link(format!("/opt/{name}/bin/{}", package.binary)),
    });
    entries.push(Entry::file(
        &format!("usr/share/applications/{name}.desktop"),
        0o644,
        crate::deb::desktop_entry(package).into_bytes(),
    ));
    entries.push(Entry::file(
        &format!("usr/share/icons/hicolor/256x256/apps/{name}.png"),
        0o644,
        package.icon.to_vec(),
    ));
    entries.push(Entry::dir(&format!("usr/share/doc/{name}")));
    entries.push(Entry::file(
        &format!("usr/share/doc/{name}/copyright"),
        0o644,
        crate::deb::copyright(files)?.into_bytes(),
    ));
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

fn walk(from: &Path, to: &str, binary: &str, entries: &mut Vec<Entry>) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(from)
        .map_err(|error| format!("{}: {error}", from.display()))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let inside = format!("{to}/{name}");
        if path.is_dir() {
            entries.push(Entry::dir(&inside));
            walk(&path, &inside, binary, entries)?;
        } else {
            let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            let executable = inside.ends_with(&format!("/bin/{binary}")) || crate::deb::is_executable(&path);
            entries.push(Entry::file(&inside, if executable { 0o755 } else { 0o644 }, bytes));
        }
    }
    Ok(())
}

pub(crate) fn installed_size(entries: &[Entry]) -> u64 {
    entries.iter().map(Entry::size).sum()
}

pub(crate) fn epoch() -> Result<u32, String> {
    let text = match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(text) if !text.trim().is_empty() => text,
        _ => {
            let output = std::process::Command::new("git")
                .args(["log", "-1", "--format=%ct"])
                .output()
                .map_err(|error| format!("cannot run git: {error}"))?;
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
    };
    text.trim().parse().map_err(|_| format!("not a time for the packages: `{}`", text.trim()))
}

pub(crate) fn rpm_name(package: &str, version: &str) -> String {
    format!("{package}-{version}-{RELEASE}.x86_64.rpm")
}

pub(crate) fn pacman_name(package: &str, version: &str) -> String {
    format!("{package}-{version}-{RELEASE}-x86_64.pkg.tar.zst")
}

pub(crate) fn sums_name(id: &str, version: &str) -> String {
    format!("{id}-{version}-linux-x86_64.sha256")
}

pub(crate) fn sums(files: &[(String, Vec<u8>)]) -> String {
    files.iter().map(|(name, bytes)| format!("{}  {name}\n", hex::encode(Sha256::digest(bytes)))).collect()
}

pub(crate) fn build(
    package: &Package<'_>,
    id: &str,
    files: &Path,
    out: &Path,
    archive: &Path,
    deb: &Path,
) -> Result<Vec<(PathBuf, &'static str)>, String> {
    let entries = tree(package, files)?;
    let time = epoch()?;
    let rpm = crate::rpm::build(package, &entries, time)?;
    let pacman = crate::pacman::build(package, &entries, time)?;
    let rpm_path = out.join(rpm_name(package.name, package.version));
    let pacman_path = out.join(pacman_name(package.name, package.version));
    let write =
        |path: &Path, bytes: &[u8]| std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()));
    write(&rpm_path, &rpm)?;
    write(&pacman_path, &pacman)?;
    let mut listed = Vec::new();
    for path in [deb, &rpm_path, &pacman_path, archive] {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or("bad file name")?.to_owned();
        listed.push((name, std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?));
    }
    let sums_path = out.join(sums_name(id, package.version));
    write(&sums_path, sums(&listed).as_bytes())?;
    Ok(vec![(rpm_path, "package"), (pacman_path, "package"), (sums_path, "installer-checksum")])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn fake_files(dir: &Path) -> PathBuf {
        let files = dir.join("files");
        std::fs::create_dir_all(files.join("bin")).unwrap();
        std::fs::create_dir_all(files.join("Resources/plugins/json")).unwrap();
        std::fs::write(files.join("bin/rustronin"), b"\x7fELF program").unwrap();
        std::fs::write(files.join("Resources/plugins/json/plugin.wasm"), b"\0asm module").unwrap();
        std::fs::create_dir_all(files.join("Licenses")).unwrap();
        for file in ["NOTICE", "LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES"] {
            std::fs::write(files.join("Licenses").join(file), format!("text of {file}\n")).unwrap();
        }
        files
    }

    pub(crate) fn fake_package() -> Package<'static> {
        Package {
            name: "rustronin",
            version: "26.11.9",
            display: "RustRonin",
            binary: "rustronin",
            summary: "RustRonin, a Zen IDE",
            depends: "libc6 (>= 2.35), libx11-6, libxkbcommon0",
            categories: "Development;IDE;",
            icon: b"\x89PNG icon",
        }
    }

    #[test]
    fn the_tree_is_the_payload_of_the_debian_package() {
        let dir = tempfile::tempdir().unwrap();
        let files = fake_files(dir.path());
        let package = fake_package();
        let entries = tree(&package, &files).unwrap();
        let deb = crate::deb::build(&package, &files).unwrap();
        let members = crate::deb::tests::members(&deb);
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(&members[2].1[..]));
        let mut from_deb = Vec::new();
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().display().to_string();
            let path = path.trim_start_matches("./").trim_end_matches('/').to_owned();
            if path.is_empty() {
                continue;
            }
            let mode = entry.header().mode().unwrap();
            let kind = match entry.header().entry_type() {
                tar::EntryType::Directory => Kind::Dir,
                tar::EntryType::Symlink => Kind::Link(entry.link_name().unwrap().unwrap().display().to_string()),
                _ => {
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
                    Kind::File(bytes)
                }
            };
            from_deb.push(Entry { path, mode, kind });
        }
        from_deb.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(entries, from_deb, "one payload for every package");
        assert!(entries.windows(2).all(|pair| pair[0].path < pair[1].path), "sorted, each path once");
        let owned: Vec<&str> =
            entries.iter().filter(|entry| !entry.is_shared()).map(|entry| entry.path.as_str()).collect();
        assert!(owned.contains(&"opt/rustronin") && owned.contains(&"usr/share/doc/rustronin"));
        assert!(!owned.contains(&"usr/bin") && !owned.contains(&"opt"), "the system's folders are not ours");
        assert_eq!(installed_size(&entries), entries.iter().map(Entry::size).sum::<u64>());
    }

    #[test]
    fn the_sums_list_every_download_in_the_format_sha256sum_checks() {
        let text = sums(&[("a.deb".to_owned(), b"abc".to_vec()), ("a.tar.gz".to_owned(), Vec::new())]);
        assert_eq!(
            text,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.deb\n\
             e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  a.tar.gz\n"
        );
        assert_eq!(rpm_name("zen-toolbox", "0.3.18"), "zen-toolbox-0.3.18-1.x86_64.rpm");
        assert_eq!(pacman_name("gogarden", "26.11.9"), "gogarden-26.11.9-1-x86_64.pkg.tar.zst");
        assert_eq!(sums_name("toolbox", "0.3.18"), "toolbox-0.3.18-linux-x86_64.sha256");
        assert_eq!(describe("toolbox", "Zen Toolbox").1, "Development;");
        assert_eq!(describe("gogarden", "GoGarden"), ("GoGarden, a Zen IDE".to_owned(), "Development;IDE;"));
    }
}
