use std::io::{Read, Write};

use sha2::{Digest, Sha256};

use crate::deb::Package;
use crate::linux_packages::{Entry, HOMEPAGE, Kind, LICENCE, PACKAGER, RELEASE};

pub(crate) const DEPENDS: &[&str] = &["glibc>=2.35", "libx11", "libxkbcommon"];

fn pkginfo(package: &Package<'_>, size: u64, time: u32) -> String {
    let mut text = format!(
        "pkgname = {name}\npkgbase = {name}\nxdata = pkgtype=pkg\npkgver = {}-{RELEASE}\npkgdesc = {}\nurl = {HOMEPAGE}\n\
         builddate = {time}\npackager = {PACKAGER}\nsize = {size}\narch = x86_64\nlicense = {LICENCE}\n",
        package.version,
        package.summary,
        name = package.name,
    );
    for depend in DEPENDS {
        text.push_str(&format!("depend = {depend}\n"));
    }
    text
}

fn escape(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_graphic() && byte != b'\\' && byte != b'#' {
            out.push(byte as char);
        } else {
            out.push_str(&format!("\\{byte:03o}"));
        }
    }
    out
}

fn mtree(entries: &[(String, u32, Kind)], time: u32) -> String {
    let mut text = String::from("#mtree\n");
    for (path, mode, kind) in entries {
        let common = format!("./{} time={time}.0 mode={mode:o} uid=0 gid=0", escape(path));
        text.push_str(&match kind {
            Kind::Dir => format!("{common} type=dir\n"),
            Kind::File(bytes) => {
                format!("{common} type=file size={} sha256digest={}\n", bytes.len(), hex::encode(Sha256::digest(bytes)))
            }
            Kind::Link(target) => format!("{common} type=link link={}\n", escape(target)),
        });
    }
    text
}

fn header(kind: tar::EntryType, mode: u32, size: u64, time: u32) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(kind);
    header.set_mode(mode);
    header.set_size(size);
    header.set_uid(0);
    header.set_gid(0);
    let _ = header.set_username("root");
    let _ = header.set_groupname("root");
    header.set_mtime(u64::from(time));
    header
}

pub(crate) fn build(package: &Package<'_>, entries: &[Entry], time: u32) -> Result<Vec<u8>, String> {
    let size = crate::linux_packages::installed_size(entries);
    let info = pkginfo(package, size, time);
    let mut listed: Vec<(String, u32, Kind)> =
        vec![(".PKGINFO".to_owned(), 0o644, Kind::File(info.clone().into_bytes()))];
    listed.extend(entries.iter().map(|entry| (entry.path.clone(), entry.mode, entry.kind.clone())));
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(mtree(&listed, time).as_bytes()).map_err(|error| error.to_string())?;
    let mtree = gz.finish().map_err(|error| error.to_string())?;

    let mut tar = tar::Builder::new(Vec::new());
    let mut add = |path: &str, mode: u32, kind: &Kind| -> Result<(), String> {
        let result = match kind {
            Kind::Dir => {
                tar.append_data(&mut header(tar::EntryType::Directory, mode, 0, time), format!("{path}/"), &[][..])
            }
            Kind::File(bytes) => {
                tar.append_data(&mut header(tar::EntryType::Regular, mode, bytes.len() as u64, time), path, &bytes[..])
            }
            Kind::Link(target) => {
                let mut link = header(tar::EntryType::Symlink, mode, 0, time);
                tar.append_link(&mut link, path, target)
            }
        };
        result.map_err(|error| format!("{path}: {error}"))
    };
    add(".PKGINFO", 0o644, &Kind::File(info.into_bytes()))?;
    add(".MTREE", 0o644, &Kind::File(mtree))?;
    for entry in entries {
        add(&entry.path, entry.mode, &entry.kind)?;
    }
    let tar = tar.into_inner().map_err(|error| error.to_string())?;
    Ok(ruzstd::encoding::compress_to_vec(&tar[..], ruzstd::encoding::CompressionLevel::Fastest))
}

pub(crate) type Found = (String, tar::EntryType, u32, Option<String>, Vec<u8>);

pub(crate) fn entries(package: &[u8]) -> Result<Vec<Found>, String> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(package).map_err(|error| format!("not zstd: {error}"))?;
    let mut archive = tar::Archive::new(decoder);
    let mut found = Vec::new();
    for entry in archive.entries().map_err(|error| error.to_string())? {
        let mut entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path().map_err(|error| error.to_string())?.display().to_string();
        let link = entry.link_name().map_err(|error| error.to_string())?.map(|link| link.display().to_string());
        let (kind, mode) = (entry.header().entry_type(), entry.header().mode().map_err(|error| error.to_string())?);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        found.push((path.trim_end_matches('/').to_owned(), kind, mode, link, bytes));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux_packages::tests::{fake_files, fake_package};

    #[test]
    fn a_package_reads_back_with_its_metadata_and_a_matching_mtree() {
        let dir = tempfile::tempdir().unwrap();
        let files = fake_files(dir.path());
        let package = fake_package();
        let tree = crate::linux_packages::tree(&package, &files).unwrap();
        let built = build(&package, &tree, 1_764_000_000).unwrap();
        assert_eq!(&built[..4], [0x28, 0xb5, 0x2f, 0xfd], "a zstd frame");
        let read = entries(&built).unwrap();
        assert_eq!(read[0].0, ".PKGINFO");
        assert_eq!(read[1].0, ".MTREE");
        let info = String::from_utf8(read[0].4.clone()).unwrap();
        for line in [
            "pkgname = rustronin\n",
            "pkgver = 26.11.9-1\n",
            "pkgdesc = RustRonin, a Zen IDE\n",
            "arch = x86_64\n",
            "license = MIT OR Apache-2.0\n",
            "builddate = 1764000000\n",
            "depend = glibc>=2.35\n",
            "depend = libx11\n",
            "depend = libxkbcommon\n",
        ] {
            assert!(info.contains(line), "{line:?} in {info}");
        }
        let size: u64 = tree.iter().map(Entry::size).sum();
        assert!(info.contains(&format!("size = {size}\n")));

        let paths: Vec<&str> = read.iter().skip(2).map(|entry| entry.0.as_str()).collect();
        let wanted: Vec<&str> = tree.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, wanted, "every file of the tree, in its order");
        let find = |path: &str| read.iter().find(|entry| entry.0 == path).unwrap_or_else(|| panic!("no {path}"));
        assert_eq!(find("opt/rustronin/bin/rustronin").2, 0o755);
        let link = find("usr/bin/rustronin");
        assert_eq!((link.1, link.3.as_deref()), (tar::EntryType::Symlink, Some("/opt/rustronin/bin/rustronin")));

        let mut mtree = String::new();
        flate2::read::GzDecoder::new(&read[1].4[..]).read_to_string(&mut mtree).unwrap();
        assert!(mtree.starts_with("#mtree\n./.PKGINFO time=1764000000.0 mode=644 uid=0 gid=0 type=file size="));
        assert!(mtree.contains(&format!(
            "./opt/rustronin/bin/rustronin time=1764000000.0 mode=755 uid=0 gid=0 type=file size=12 sha256digest={}\n",
            hex::encode(Sha256::digest(b"\x7fELF program"))
        )));
        assert!(mtree.contains(
            "./usr/bin/rustronin time=1764000000.0 mode=777 uid=0 gid=0 type=link link=/opt/rustronin/bin/rustronin\n"
        ));
        assert!(mtree.contains("./usr/share time=1764000000.0 mode=755 uid=0 gid=0 type=dir\n"));
        assert_eq!(mtree.lines().count(), 1 + 1 + tree.len());
        assert_eq!(build(&package, &tree, 1_764_000_000).unwrap(), built, "the same files make the same package");
    }

    #[test]
    fn mtree_paths_escape_what_its_reader_splits_on() {
        assert_eq!(escape("a b#c\\d"), "a\\040b\\043c\\134d");
        assert_eq!(escape("plain/path-1.0_x+y"), "plain/path-1.0_x+y");
    }
}
