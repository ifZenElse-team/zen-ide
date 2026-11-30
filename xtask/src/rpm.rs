use std::collections::BTreeMap;
use std::io::{Read, Write};

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::deb::Package;
use crate::linux_packages::{DESCRIPTION, Entry, HOMEPAGE, Kind, LICENCE, PACKAGER, RELEASE};

const HEADER_MAGIC: [u8; 8] = [0x8e, 0xad, 0xe8, 0x01, 0, 0, 0, 0];

const LEAD_MAGIC: [u8; 4] = [0xed, 0xab, 0xee, 0xdb];

const SIGNATURES: u32 = 62;

const IMMUTABLE: u32 = 63;

const SENSE_LESS: u32 = 0x02;

const SENSE_EQUAL: u32 = 0x08;

const SENSE_GREATER: u32 = 0x04;

const SENSE_RPMLIB: u32 = 0x0100_0000;

const FILE_LICENSE: u32 = 0x80;

const SHA256_ALGORITHM: u32 = 8;

pub(crate) const REQUIRES: &[(&str, &str)] =
    &[("libc.so.6(GLIBC_2.35)(64bit)", ""), ("libX11.so.6()(64bit)", ""), ("libxkbcommon.so.0()(64bit)", "")];

const RPMLIB: &[(&str, &str)] = &[
    ("rpmlib(CompressedFileNames)", "3.0.4-1"),
    ("rpmlib(FileDigests)", "4.6.0-1"),
    ("rpmlib(PayloadFilesHavePrefix)", "4.0-1"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Int16(Vec<u16>),
    Int32(Vec<u32>),
    Str(String),
    Bin(Vec<u8>),
    Strings(Vec<String>),
    I18n(String),
}

impl Value {
    fn kind(&self) -> u32 {
        match self {
            Self::Int16(_) => 3,
            Self::Int32(_) => 4,
            Self::Str(_) => 6,
            Self::Bin(_) => 7,
            Self::Strings(_) => 8,
            Self::I18n(_) => 9,
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Int16(values) => values.len(),
            Self::Int32(values) => values.len(),
            Self::Str(_) | Self::I18n(_) => 1,
            Self::Bin(bytes) => bytes.len(),
            Self::Strings(values) => values.len(),
        }
    }

    fn align(&self) -> usize {
        match self {
            Self::Int16(_) => 2,
            Self::Int32(_) => 4,
            _ => 1,
        }
    }

    fn write(&self, data: &mut Vec<u8>) {
        match self {
            Self::Int16(values) => values.iter().for_each(|value| data.extend_from_slice(&value.to_be_bytes())),
            Self::Int32(values) => values.iter().for_each(|value| data.extend_from_slice(&value.to_be_bytes())),
            Self::Str(text) | Self::I18n(text) => {
                data.extend_from_slice(text.as_bytes());
                data.push(0);
            }
            Self::Bin(bytes) => data.extend_from_slice(bytes),
            Self::Strings(values) => values.iter().for_each(|text| {
                data.extend_from_slice(text.as_bytes());
                data.push(0);
            }),
        }
    }
}

fn header(region: u32, tags: &BTreeMap<u32, Value>) -> Vec<u8> {
    let count = tags.len() + 1;
    let mut index = Vec::new();
    let mut data = Vec::new();
    for (tag, value) in tags {
        while !data.len().is_multiple_of(value.align()) {
            data.push(0);
        }
        for word in [*tag, value.kind(), data.len() as u32, value.count() as u32] {
            index.extend_from_slice(&word.to_be_bytes());
        }
        value.write(&mut data);
    }
    let trailer = data.len() as u32;
    for word in [region, 7, (-(count as i32 * 16)) as u32, 16] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    let mut blob = HEADER_MAGIC.to_vec();
    blob.extend_from_slice(&(count as u32).to_be_bytes());
    blob.extend_from_slice(&(data.len() as u32).to_be_bytes());
    for word in [region, 7, trailer, 16] {
        blob.extend_from_slice(&word.to_be_bytes());
    }
    blob.extend_from_slice(&index);
    blob.extend_from_slice(&data);
    blob
}

fn lead(name: &str) -> Vec<u8> {
    let mut lead = LEAD_MAGIC.to_vec();
    lead.extend_from_slice(&[3, 0, 0, 0, 0, 1]);
    let mut title = [0u8; 66];
    let bytes = name.as_bytes();
    let length = bytes.len().min(65);
    title[..length].copy_from_slice(&bytes[..length]);
    lead.extend_from_slice(&title);
    lead.extend_from_slice(&[0, 1, 0, 5]);
    lead.extend_from_slice(&[0; 16]);
    lead
}

fn cpio_entry(out: &mut Vec<u8>, inode: u32, mode: u32, nlink: u32, mtime: u32, name: &str, data: &[u8]) {
    let fields = [inode, mode, 0, 0, nlink, mtime, data.len() as u32, 0, 0, 0, 0, name.len() as u32 + 1, 0];
    out.extend_from_slice(b"070701");
    for field in fields {
        out.extend_from_slice(format!("{field:08X}").as_bytes());
    }
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn file_mode(entry: &Entry) -> u32 {
    entry.mode
        | match entry.kind {
            Kind::Dir => 0o040000,
            Kind::File(_) => 0o100000,
            Kind::Link(_) => 0o120000,
        }
}

pub(crate) fn build(package: &Package<'_>, entries: &[Entry], time: u32) -> Result<Vec<u8>, String> {
    let name = package.name;
    let version = package.version;
    let full = format!("{version}-{RELEASE}");
    let owned: Vec<&Entry> = entries.iter().filter(|entry| !entry.is_shared()).collect();
    if owned.windows(2).any(|pair| pair[0].path >= pair[1].path) {
        return Err("the files of an RPM package are sorted, each once".to_owned());
    }
    let mut cpio = Vec::new();
    let (mut sizes, mut modes, mut digests, mut links, mut flags) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut dirnames, mut dirindexes, mut basenames): (Vec<String>, Vec<u32>, Vec<String>) =
        (Vec::new(), Vec::new(), Vec::new());
    for (at, entry) in owned.iter().enumerate() {
        let inode = at as u32 + 1;
        let (folder, base) = match entry.path.rsplit_once('/') {
            Some((folder, base)) => (format!("/{folder}/"), base.to_owned()),
            None => ("/".to_owned(), entry.path.clone()),
        };
        let folder_at = match dirnames.iter().position(|known| *known == folder) {
            Some(known) => known,
            None => {
                dirnames.push(folder);
                dirnames.len() - 1
            }
        };
        dirindexes.push(folder_at as u32);
        basenames.push(base);
        let mode = file_mode(entry);
        modes.push(mode as u16);
        let (size, digest, link, content): (u64, String, String, &[u8]) = match &entry.kind {
            Kind::Dir => (4096, String::new(), String::new(), &[]),
            Kind::File(bytes) => (bytes.len() as u64, hex::encode(Sha256::digest(bytes)), String::new(), bytes),
            Kind::Link(target) => (target.len() as u64, String::new(), target.clone(), target.as_bytes()),
        };
        sizes.push(u32::try_from(size).map_err(|_| format!("{} is larger than an RPM file entry holds", entry.path))?);
        digests.push(digest);
        links.push(link);
        flags.push(if entry.path.ends_with("/copyright") && entry.path.starts_with("usr/share/doc/") {
            FILE_LICENSE
        } else {
            0
        });
        let nlink = if matches!(entry.kind, Kind::Dir) { 2 } else { 1 };
        cpio_entry(&mut cpio, inode, mode, nlink, time, &format!("./{}", entry.path), content);
    }
    cpio_entry(&mut cpio, 0, 0, 1, 0, "TRAILER!!!", &[]);
    let mut payload = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    payload.write_all(&cpio).map_err(|error| error.to_string())?;
    let payload = payload.finish().map_err(|error| error.to_string())?;

    let count = owned.len();
    let installed: u64 = owned.iter().map(|entry| entry.size()).sum();
    let mut requires: Vec<(String, u32, String)> = REQUIRES
        .iter()
        .map(|(name, version)| {
            (
                (*name).to_owned(),
                if version.is_empty() { 0 } else { SENSE_GREATER | SENSE_EQUAL },
                (*version).to_owned(),
            )
        })
        .chain(RPMLIB.iter().map(|(name, version)| {
            ((*name).to_owned(), SENSE_RPMLIB | SENSE_LESS | SENSE_EQUAL, (*version).to_owned())
        }))
        .collect();
    requires.sort();
    let strings = |values: &[&str]| Value::Strings(values.iter().map(|value| (*value).to_owned()).collect());
    let same = |value: String| Value::Strings(vec![value; count]);
    let mut tags = BTreeMap::new();
    tags.insert(100, strings(&["C"]));
    tags.insert(1000, Value::Str(name.to_owned()));
    tags.insert(1001, Value::Str(version.to_owned()));
    tags.insert(1002, Value::Str(RELEASE.to_owned()));
    tags.insert(1004, Value::I18n(package.summary.to_owned()));
    tags.insert(1005, Value::I18n(DESCRIPTION.to_owned()));
    tags.insert(1006, Value::Int32(vec![time]));
    tags.insert(1007, Value::Str("ide.ifzenelse.space".to_owned()));
    tags.insert(1009, Value::Int32(vec![u32::try_from(installed).map_err(|_| "the package is too large")?]));
    tags.insert(1011, Value::Str(PACKAGER.to_owned()));
    tags.insert(1014, Value::Str(LICENCE.to_owned()));
    tags.insert(1015, Value::Str(PACKAGER.to_owned()));
    tags.insert(1016, Value::I18n("Development/Tools".to_owned()));
    tags.insert(1020, Value::Str(HOMEPAGE.to_owned()));
    tags.insert(1021, Value::Str("linux".to_owned()));
    tags.insert(1022, Value::Str("x86_64".to_owned()));
    tags.insert(1028, Value::Int32(sizes));
    tags.insert(1030, Value::Int16(modes));
    tags.insert(1033, Value::Int16(vec![0; count]));
    tags.insert(1034, Value::Int32(vec![time; count]));
    tags.insert(1035, Value::Strings(digests));
    tags.insert(1036, Value::Strings(links));
    tags.insert(1037, Value::Int32(flags));
    tags.insert(1039, same("root".to_owned()));
    tags.insert(1040, same("root".to_owned()));
    tags.insert(1044, Value::Str(format!("{name}-{full}.src.rpm")));
    tags.insert(1045, Value::Int32(vec![u32::MAX; count]));
    tags.insert(1047, strings(&[name, &format!("{name}(x86-64)")]));
    tags.insert(1048, Value::Int32(requires.iter().map(|require| require.1).collect()));
    tags.insert(1049, Value::Strings(requires.iter().map(|require| require.0.clone()).collect()));
    tags.insert(1050, Value::Strings(requires.iter().map(|require| require.2.clone()).collect()));
    tags.insert(1095, Value::Int32(vec![1; count]));
    tags.insert(1096, Value::Int32((1..=count as u32).collect()));
    tags.insert(1097, same(String::new()));
    tags.insert(1112, Value::Int32(vec![SENSE_EQUAL; 2]));
    tags.insert(1113, Value::Strings(vec![full.clone(), full.clone()]));
    tags.insert(1116, Value::Int32(dirindexes));
    tags.insert(1117, Value::Strings(basenames));
    tags.insert(1118, Value::Strings(dirnames));
    tags.insert(1124, Value::Str("cpio".to_owned()));
    tags.insert(1125, Value::Str("gzip".to_owned()));
    tags.insert(1126, Value::Str("6".to_owned()));
    tags.insert(5011, Value::Int32(vec![SHA256_ALGORITHM]));
    tags.insert(5062, Value::Str("utf-8".to_owned()));
    tags.insert(5092, Value::Strings(vec![hex::encode(Sha256::digest(&payload))]));
    tags.insert(5093, Value::Int32(vec![SHA256_ALGORITHM]));
    tags.insert(5097, Value::Strings(vec![hex::encode(Sha256::digest(&cpio))]));
    let main = header(IMMUTABLE, &tags);

    let mut signed = main.clone();
    signed.extend_from_slice(&payload);
    let mut signature = BTreeMap::new();
    signature.insert(269, Value::Str(hex::encode(Sha1::digest(&main))));
    signature.insert(273, Value::Str(hex::encode(Sha256::digest(&main))));
    signature.insert(1000, Value::Int32(vec![u32::try_from(signed.len()).map_err(|_| "the package is too large")?]));
    signature.insert(1004, Value::Bin(Md5::digest(&signed).to_vec()));
    signature.insert(1007, Value::Int32(vec![u32::try_from(cpio.len()).map_err(|_| "the package is too large")?]));
    let mut rpm = lead(&format!("{name}-{full}"));
    rpm.extend_from_slice(&header(SIGNATURES, &signature));
    while !rpm.len().is_multiple_of(8) {
        rpm.push(0);
    }
    rpm.extend_from_slice(&signed);
    Ok(rpm)
}

pub(crate) type Files = Vec<(String, u32, Vec<u8>)>;

fn be(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|word| u32::from_be_bytes([word[0], word[1], word[2], word[3]]))
        .ok_or_else(|| "a truncated RPM header".to_owned())
}

fn read_header(bytes: &[u8], at: usize, region: u32) -> Result<(BTreeMap<u32, Value>, usize), String> {
    if bytes.get(at..at + 8) != Some(&HEADER_MAGIC[..]) {
        return Err("not an RPM header".to_owned());
    }
    let count = be(bytes, at + 8)? as usize;
    let size = be(bytes, at + 12)? as usize;
    let index = at + 16;
    let data = index + count * 16;
    let store = bytes.get(data..data + size).ok_or("a truncated RPM header")?;
    if be(bytes, index)? != region || be(bytes, index + 4)? != 7 || be(bytes, index + 12)? != 16 {
        return Err(format!("the header does not start with its region tag {region}"));
    }
    let trailer = be(bytes, index + 8)? as usize;
    if be(store, trailer)? != region || be(store, trailer + 8)? as i32 != -(count as i32 * 16) || trailer + 16 != size {
        return Err("a bad region trailer".to_owned());
    }
    let mut tags = BTreeMap::new();
    let mut end = 0;
    for entry in 1..count {
        let at = index + entry * 16;
        let (tag, kind, offset, number) =
            (be(bytes, at)?, be(bytes, at + 4)?, be(bytes, at + 8)? as usize, be(bytes, at + 12)? as usize);
        if offset < end {
            return Err(format!("tag {tag}: its data overlaps the tag before"));
        }
        let strings = |many: usize| -> Result<(Vec<String>, usize), String> {
            let mut values = Vec::new();
            let mut at = offset;
            for _ in 0..many {
                let length = store
                    .get(at..)
                    .and_then(|rest| rest.iter().position(|byte| *byte == 0))
                    .ok_or("an unterminated string")?;
                values.push(String::from_utf8_lossy(&store[at..at + length]).into_owned());
                at += length + 1;
            }
            Ok((values, at))
        };
        let (value, next) = match kind {
            3 => (
                Value::Int16(
                    (0..number)
                        .map(|n| u16::from_be_bytes([store[offset + 2 * n], store[offset + 2 * n + 1]]))
                        .collect(),
                ),
                offset + 2 * number,
            ),
            4 => (
                Value::Int32((0..number).map(|n| be(store, offset + 4 * n)).collect::<Result<_, _>>()?),
                offset + 4 * number,
            ),
            6 | 9 => {
                let (mut values, next) = strings(1)?;
                let text = values.remove(0);
                (if kind == 6 { Value::Str(text) } else { Value::I18n(text) }, next)
            }
            7 => (
                Value::Bin(store.get(offset..offset + number).ok_or("truncated binary data")?.to_vec()),
                offset + number,
            ),
            8 => {
                let (values, next) = strings(number)?;
                (Value::Strings(values), next)
            }
            other => return Err(format!("tag {tag}: an unexpected type {other}")),
        };
        if (kind == 3 && offset % 2 != 0) || (kind == 4 && offset % 4 != 0) {
            return Err(format!("tag {tag}: misaligned data"));
        }
        end = next;
        tags.insert(tag, value);
    }
    Ok((tags, data + size))
}

pub(crate) fn read(rpm: &[u8]) -> Result<(BTreeMap<u32, Value>, Files), String> {
    if rpm.get(..4) != Some(&LEAD_MAGIC[..]) || rpm.len() < 96 {
        return Err("not an RPM package".to_owned());
    }
    let (signature, end) = read_header(rpm, 96, SIGNATURES)?;
    let start = end.div_ceil(8) * 8;
    let (tags, payload_at) = read_header(rpm, start, IMMUTABLE)?;
    let main = &rpm[start..payload_at];
    let payload = &rpm[payload_at..];
    if signature.get(&273) != Some(&Value::Str(hex::encode(Sha256::digest(main)))) {
        return Err("the header's SHA-256 is not the one signed".to_owned());
    }
    if signature.get(&269) != Some(&Value::Str(hex::encode(Sha1::digest(main)))) {
        return Err("the header's SHA-1 is not the one signed".to_owned());
    }
    if signature.get(&1004) != Some(&Value::Bin(Md5::digest(&rpm[start..]).to_vec())) {
        return Err("the MD5 of the header and payload is not the one signed".to_owned());
    }
    if signature.get(&1000) != Some(&Value::Int32(vec![(rpm.len() - start) as u32])) {
        return Err("the size of the header and payload is not the one signed".to_owned());
    }
    if tags.get(&5092) != Some(&Value::Strings(vec![hex::encode(Sha256::digest(payload))])) {
        return Err("the payload's SHA-256 is not the one in the header".to_owned());
    }
    let mut cpio = Vec::new();
    flate2::read::GzDecoder::new(payload).read_to_end(&mut cpio).map_err(|error| format!("the payload: {error}"))?;
    let mut files = Vec::new();
    let mut at = 0;
    loop {
        let head = cpio.get(at..at + 110).ok_or("a truncated cpio archive")?;
        if &head[..6] != b"070701" {
            return Err("not a cpio (newc) archive".to_owned());
        }
        let field = |n: usize| {
            u32::from_str_radix(&String::from_utf8_lossy(&head[6 + 8 * n..14 + 8 * n]), 16)
                .map_err(|_| "a bad cpio header".to_owned())
        };
        let (mode, size, name_size) = (field(1)?, field(6)? as usize, field(11)? as usize);
        let name = String::from_utf8_lossy(&cpio[at + 110..at + 110 + name_size - 1]).into_owned();
        at = (at + 110 + name_size).div_ceil(4) * 4;
        if name == "TRAILER!!!" {
            break;
        }
        files.push((name, mode, cpio.get(at..at + size).ok_or("a truncated cpio entry")?.to_vec()));
        at = (at + size).div_ceil(4) * 4;
    }
    Ok((tags, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux_packages::tests::{fake_files, fake_package};

    struct Contents {
        tags: BTreeMap<u32, Value>,
        files: Files,
    }

    fn strings(read: &Contents, tag: u32) -> Vec<String> {
        match read.tags.get(&tag) {
            Some(Value::Strings(values)) => values.clone(),
            other => panic!("tag {tag}: {other:?}"),
        }
    }

    fn text(read: &Contents, tag: u32) -> String {
        match read.tags.get(&tag) {
            Some(Value::Str(text) | Value::I18n(text)) => text.clone(),
            other => panic!("tag {tag}: {other:?}"),
        }
    }

    #[test]
    fn a_package_reads_back_with_its_metadata_files_and_digests() {
        let dir = tempfile::tempdir().unwrap();
        let files = fake_files(dir.path());
        let package = fake_package();
        let entries = crate::linux_packages::tree(&package, &files).unwrap();
        let rpm = build(&package, &entries, 1_764_000_000).unwrap();
        assert_eq!(&rpm[..4], LEAD_MAGIC);
        assert_eq!(&rpm[10..28], b"rustronin-26.11.9-");
        let (tags, files) = read(&rpm).unwrap();
        let read = Contents { tags, files };
        assert_eq!(
            (text(&read, 1000), text(&read, 1001), text(&read, 1002), text(&read, 1022)),
            ("rustronin".to_owned(), "26.11.9".to_owned(), "1".to_owned(), "x86_64".to_owned())
        );
        assert_eq!(text(&read, 1004), "RustRonin, a Zen IDE");
        assert_eq!(text(&read, 1014), "MIT OR Apache-2.0");
        assert_eq!(text(&read, 1020), "https://ide.ifzenelse.space");
        assert_eq!(text(&read, 1044), "rustronin-26.11.9-1.src.rpm", "a binary package names its source");
        assert_eq!(strings(&read, 1047), ["rustronin", "rustronin(x86-64)"]);
        let requires = strings(&read, 1049);
        for wanted in [
            "libc.so.6(GLIBC_2.35)(64bit)",
            "libX11.so.6()(64bit)",
            "libxkbcommon.so.0()(64bit)",
            "rpmlib(CompressedFileNames)",
        ] {
            assert!(requires.iter().any(|require| require == wanted), "{wanted} in {requires:?}");
        }
        assert_eq!(read.tags.get(&1006), Some(&Value::Int32(vec![1_764_000_000])));

        let dirs = strings(&read, 1118);
        let bases = strings(&read, 1117);
        let Some(Value::Int32(indexes)) = read.tags.get(&1116) else { panic!() };
        let listed: Vec<String> =
            bases.iter().zip(indexes).map(|(base, index)| format!("{}{base}", dirs[*index as usize])).collect();
        let payload: Vec<String> = read.files.iter().map(|file| file.0.trim_start_matches('.').to_owned()).collect();
        assert_eq!(listed, payload, "the header lists the payload, in its order");
        assert!(listed.windows(2).all(|pair| pair[0] < pair[1]), "sorted for lookups");
        assert!(!listed.iter().any(|path| path == "/usr/bin" || path == "/opt" || path == "/usr/share/applications"));
        let find = |path: &str| read.files.iter().find(|file| file.0 == path).unwrap_or_else(|| panic!("no {path}"));
        assert_eq!(find("./opt/rustronin/bin/rustronin").1, 0o100755);
        assert_eq!(find("./opt/rustronin/bin/rustronin").2, b"\x7fELF program");
        assert_eq!(find("./opt/rustronin/Resources/plugins/json/plugin.wasm").1, 0o100644);
        assert_eq!(find("./opt/rustronin").1, 0o040755);
        assert_eq!(
            (find("./usr/bin/rustronin").1, find("./usr/bin/rustronin").2.as_slice()),
            (0o120777, &b"/opt/rustronin/bin/rustronin"[..])
        );
        assert!(
            String::from_utf8_lossy(&find("./usr/share/doc/rustronin/copyright").2)
                .contains("text of THIRD-PARTY-NOTICES")
        );
        let at = listed.iter().position(|path| path == "/usr/share/doc/rustronin/copyright").unwrap();
        let Some(Value::Int32(flags)) = read.tags.get(&1037) else { panic!() };
        assert_eq!(flags[at], FILE_LICENSE);
        let digests = strings(&read, 1035);
        let program = listed.iter().position(|path| path == "/opt/rustronin/bin/rustronin").unwrap();
        assert_eq!(digests[program], hex::encode(Sha256::digest(b"\x7fELF program")));
        assert_eq!(build(&package, &entries, 1_764_000_000).unwrap(), rpm, "the same files make the same package");

        let mut broken = rpm.clone();
        let last = broken.len() - 1;
        broken[last] ^= 1;
        assert!(super::read(&broken).is_err(), "a changed payload is found");
    }

    #[test]
    fn a_header_keeps_its_region_and_aligns_its_numbers() {
        let mut tags = BTreeMap::new();
        tags.insert(1000, Value::Str("a".to_owned()));
        tags.insert(1030, Value::Int16(vec![0o100644]));
        tags.insert(1028, Value::Int32(vec![7]));
        let blob = header(IMMUTABLE, &tags);
        let (read, end) = read_header(&blob, 0, IMMUTABLE).unwrap();
        assert_eq!(end, blob.len());
        assert_eq!(read, tags);
    }
}
