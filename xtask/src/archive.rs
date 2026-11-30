use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) file: Option<PathBuf>,
    pub(crate) mode: u32,
    pub(crate) modified: u64,
}

pub(crate) fn mode_of(name: &str, folder: bool) -> u32 {
    if folder || name.ends_with(".exe") { 0o755 } else { 0o644 }
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs())
}

pub(crate) fn entries(root: &Path, prefix: &str) -> Result<Vec<Entry>, String> {
    fn walk(folder: &Path, prefix: &str, entries: &mut Vec<Entry>) -> Result<(), String> {
        let mut children: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?
            .flatten()
            .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
            .collect();
        children.sort();
        for (name, path) in children {
            if path.is_dir() {
                let inner = format!("{prefix}{name}/");
                entries.push(Entry { name: inner.clone(), file: None, mode: 0o755, modified: modified(&path) });
                walk(&path, &inner, entries)?;
            } else {
                let mode = mode_of(&name, false);
                entries.push(Entry {
                    name: format!("{prefix}{name}"),
                    modified: modified(&path),
                    file: Some(path),
                    mode,
                });
            }
        }
        Ok(())
    }
    let mut entries = vec![Entry { name: prefix.to_owned(), file: None, mode: 0o755, modified: modified(root) }];
    walk(root, prefix, &mut entries)?;
    Ok(entries)
}

pub(crate) fn tar_gz(folder: &Path, archive: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", archive.display());
    let file = std::fs::File::create(archive).map_err(failed)?;
    let encoder = flate2::write::GzEncoder::new(std::io::BufWriter::new(file), flate2::Compression::default());
    let mut builder = tar::Builder::new(encoder);
    for entry in entries(folder, "./")? {
        let data = match &entry.file {
            Some(path) => std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?,
            None => Vec::new(),
        };
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(if entry.file.is_some() { tar::EntryType::Regular } else { tar::EntryType::Directory });
        header.set_mode(entry.mode);
        header.set_mtime(entry.modified);
        header.set_uid(0);
        header.set_gid(0);
        header.set_size(data.len() as u64);
        let name = entry.name.as_bytes();
        let slot = &mut header.as_gnu_mut().ok_or("a GNU tar header")?.name;
        if name.len() < slot.len() {
            slot[..name.len()].copy_from_slice(name);
            header.set_cksum();
            builder.append(&header, data.as_slice()).map_err(failed)?;
        } else {
            let short = entry.name.trim_start_matches("./");
            builder.append_data(&mut header, short, data.as_slice()).map_err(failed)?;
        }
    }
    builder.into_inner().and_then(|encoder| encoder.finish()).and_then(|mut writer| writer.flush()).map_err(failed)
}

pub(crate) fn dos_time(seconds: u64) -> (u16, u16) {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    if year < 1980 {
        return ((1 << 5) | 1, 0);
    }
    let year = year.min(2107);
    let date = (((year - 1980) as u16) << 9) | ((month as u16) << 5) | day as u16;
    let (hour, minute, second) = (rest / 3600, rest % 3600 / 60, rest % 60);
    let time = ((hour as u16) << 11) | ((minute as u16) << 5) | (second / 2) as u16;
    (date, time)
}

const LOCAL: u32 = 0x0403_4b50;

const CENTRAL: u32 = 0x0201_4b50;

const END: u32 = 0x0605_4b50;

const UTF8_NAMES: u16 = 0x0800;

pub(crate) fn zip(parent: &Path, folder: &str, zip: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", zip.display());
    let too_big = || format!("{}: larger than a zip file without ZIP64 holds", zip.display());
    let entries = entries(&parent.join(folder), &format!("{folder}/"))?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(zip).map_err(failed)?);
    let mut central = Vec::new();
    let mut offset: u64 = 0;
    for entry in &entries {
        let (method, needed, crc, size, packed) = match &entry.file {
            Some(path) => {
                let data = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
                let mut crc = flate2::Crc::new();
                crc.update(&data);
                let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(&data).map_err(failed)?;
                (8u16, 20u16, crc.sum(), data.len(), encoder.finish().map_err(failed)?)
            }
            None => (0, 10, 0, 0, Vec::new()),
        };
        let size = u32::try_from(size).map_err(|_| too_big())?;
        let packed_size = u32::try_from(packed.len()).map_err(|_| too_big())?;
        let at = u32::try_from(offset).map_err(|_| too_big())?;
        let name = entry.name.as_bytes();
        let name_length = u16::try_from(name.len()).map_err(|_| too_big())?;
        let (date, time) = dos_time(entry.modified);
        let mut local = Vec::with_capacity(30 + name.len());
        local.extend(LOCAL.to_le_bytes());
        for value in [needed, UTF8_NAMES, method, time, date] {
            local.extend(value.to_le_bytes());
        }
        for value in [crc, packed_size, size] {
            local.extend(value.to_le_bytes());
        }
        local.extend(name_length.to_le_bytes());
        local.extend(0u16.to_le_bytes());
        local.extend(name);
        out.write_all(&local).map_err(failed)?;
        out.write_all(&packed).map_err(failed)?;
        let kind = if entry.file.is_some() { 0o100_000 } else { 0o040_000 };
        let attributes = ((kind | entry.mode) << 16) | if entry.file.is_some() { 0 } else { 0x10 };
        central.extend(CENTRAL.to_le_bytes());
        for value in [0x031e, needed, UTF8_NAMES, method, time, date] {
            central.extend(u16::to_le_bytes(value));
        }
        for value in [crc, packed_size, size] {
            central.extend(value.to_le_bytes());
        }
        for value in [name_length, 0, 0, 0, 0] {
            central.extend(u16::to_le_bytes(value));
        }
        central.extend(attributes.to_le_bytes());
        central.extend(at.to_le_bytes());
        central.extend(name);
        offset += local.len() as u64 + packed.len() as u64;
    }
    let count = u16::try_from(entries.len()).map_err(|_| too_big())?;
    let central_size = u32::try_from(central.len()).map_err(|_| too_big())?;
    let central_at = u32::try_from(offset).map_err(|_| too_big())?;
    out.write_all(&central).map_err(failed)?;
    let mut end = Vec::with_capacity(22);
    end.extend(END.to_le_bytes());
    for value in [0, 0, count, count] {
        end.extend(u16::to_le_bytes(value));
    }
    end.extend(central_size.to_le_bytes());
    end.extend(central_at.to_le_bytes());
    end.extend(0u16.to_le_bytes());
    out.write_all(&end).map_err(failed)?;
    out.flush().map_err(failed)
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(|| "a truncated zip file".to_owned())
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "a truncated zip file".to_owned())
}

pub(crate) fn zip_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    let lowest = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let end = (lowest..=bytes.len().saturating_sub(22))
        .rev()
        .find(|at| u32_at(bytes, *at).is_ok_and(|signature| signature == END))
        .ok_or("not a zip file: no end of its central directory")?;
    let count = u16_at(bytes, end + 10)?;
    let mut at = u32_at(bytes, end + 16)? as usize;
    let mut names = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        if u32_at(bytes, at)? != CENTRAL {
            return Err("a damaged zip file: its central directory is not where its end says".to_owned());
        }
        let name = usize::from(u16_at(bytes, at + 28)?);
        let extra = usize::from(u16_at(bytes, at + 30)?);
        let comment = usize::from(u16_at(bytes, at + 32)?);
        let text = bytes.get(at + 46..at + 46 + name).ok_or("a truncated zip file")?;
        names.push(String::from_utf8_lossy(text).into_owned());
        at += 46 + name + extra + comment;
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn layout(root: &Path) {
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("Licenses/fonts")).unwrap();
        std::fs::write(root.join("bin/gogarden.exe"), b"MZ the program".repeat(100)).unwrap();
        std::fs::write(root.join("Licenses/NOTICE"), b"notice").unwrap();
        std::fs::write(root.join("Licenses/fonts/OFL-Inter.txt"), b"").unwrap();
    }

    #[test]
    fn the_update_archive_lists_the_folder_as_tar_c_folder_dot_does() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("GoGarden");
        layout(&root);
        let archive = dir.path().join("gogarden.tar.gz");
        tar_gz(&root, &archive).unwrap();
        let bytes = std::fs::read(&archive).unwrap();
        let mut reader = tar::Archive::new(flate2::read::GzDecoder::new(bytes.as_slice()));
        let mut found = Vec::new();
        for entry in reader.entries().unwrap() {
            let mut entry = entry.unwrap();
            let name = String::from_utf8(entry.path_bytes().into_owned()).unwrap();
            let mode = entry.header().mode().unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            found.push((name, mode, data.len()));
        }
        let expected = [
            ("./", 0o755, 0),
            ("./Licenses/", 0o755, 0),
            ("./Licenses/NOTICE", 0o644, 6),
            ("./Licenses/fonts/", 0o755, 0),
            ("./Licenses/fonts/OFL-Inter.txt", 0o644, 0),
            ("./bin/", 0o755, 0),
            ("./bin/gogarden.exe", 0o755, 1400),
        ];
        let expected: Vec<(String, u32, usize)> =
            expected.iter().map(|(name, mode, size)| ((*name).to_owned(), *mode, *size)).collect();
        assert_eq!(found, expected);
        let unpacked = dir.path().join("unpacked");
        std::fs::create_dir_all(&unpacked).unwrap();
        let mut reader = tar::Archive::new(flate2::read::GzDecoder::new(bytes.as_slice()));
        reader.set_preserve_permissions(true);
        for entry in reader.entries().unwrap() {
            assert!(entry.unwrap().unpack_in(&unpacked).unwrap(), "inside its folder, as Zen Toolbox unpacks it");
        }
        assert_eq!(std::fs::read(unpacked.join("bin/gogarden.exe")).unwrap(), b"MZ the program".repeat(100));
    }

    #[test]
    fn a_long_name_is_kept_whole() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("x");
        let deep = root.join("Resources/plugins").join("p".repeat(60));
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("plugin.wasm"), b"wasm").unwrap();
        let archive = dir.path().join("x.tar.gz");
        tar_gz(&root, &archive).unwrap();
        let bytes = std::fs::read(&archive).unwrap();
        let names = crate::notices::tar_entries(&bytes).unwrap();
        assert!(names.contains(&format!("Resources/plugins/{}/plugin.wasm", "p".repeat(60))), "{names:?}");
    }

    #[test]
    fn the_zip_holds_the_named_folder_with_every_file_deflated_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        layout(&dir.path().join("Zen Toolbox"));
        let zip_file = dir.path().join("Zen-Toolbox-0.3.19-windows-x86_64.zip");
        zip(dir.path(), "Zen Toolbox", &zip_file).unwrap();
        let bytes = std::fs::read(&zip_file).unwrap();
        assert_eq!(
            zip_names(&bytes).unwrap(),
            [
                "Zen Toolbox/",
                "Zen Toolbox/Licenses/",
                "Zen Toolbox/Licenses/NOTICE",
                "Zen Toolbox/Licenses/fonts/",
                "Zen Toolbox/Licenses/fonts/OFL-Inter.txt",
                "Zen Toolbox/bin/",
                "Zen Toolbox/bin/gogarden.exe",
            ]
        );
        let mut at = 0;
        let mut files = Vec::new();
        while u32_at(&bytes, at).unwrap() == LOCAL {
            let method = u16_at(&bytes, at + 8).unwrap();
            let crc = u32_at(&bytes, at + 14).unwrap();
            let packed = u32_at(&bytes, at + 18).unwrap() as usize;
            let size = u32_at(&bytes, at + 22).unwrap() as usize;
            let name = u16_at(&bytes, at + 26).unwrap() as usize;
            let start = at + 30 + name;
            let mut data = Vec::new();
            if method == 8 {
                flate2::read::DeflateDecoder::new(&bytes[start..start + packed]).read_to_end(&mut data).unwrap();
            }
            let mut check = flate2::Crc::new();
            check.update(&data);
            assert_eq!((data.len(), check.sum()), (size, crc));
            files.push(String::from_utf8_lossy(&bytes[at + 30..start]).into_owned());
            at = start + packed;
        }
        assert_eq!(files.len(), 7, "every entry has its local header before the central directory");
        assert!(zip_names(b"not a zip").is_err());
    }

    #[test]
    fn zip_times_are_dos_dates_and_times_in_utc() {
        assert_eq!(dos_time(1_796_042_096), (23_934, 25_692), "2026-11-30 12:34:56");
        assert_eq!(dos_time(951_868_799), (10_333, 49_021), "2000-02-29 23:59:59");
        assert_eq!(dos_time(0), (33, 0), "before 1980 is 1980-01-01");
    }

    #[test]
    fn programs_and_folders_are_executable_and_other_files_are_not() {
        assert_eq!(mode_of("gogarden.exe", false), 0o755);
        assert_eq!(mode_of("NOTICE", false), 0o644);
        assert_eq!(mode_of("bin", true), 0o755);
    }
}
