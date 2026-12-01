pub(crate) const RT_GROUP_ICON: u32 = 14;

pub(crate) const RT_VERSION: u32 = 16;

const IMPORTS: usize = 1;

const RESOURCES: usize = 2;

const DELAYED_IMPORTS: usize = 13;

const MOST_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Debug)]
struct Section {
    address: u32,
    size: u32,
    raw: u32,
}

#[derive(Debug)]
pub(crate) struct Image<'a> {
    bytes: &'a [u8],
    sections: Vec<Section>,
    directories: Vec<(u32, u32)>,
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(|| "a truncated program".to_owned())
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "a truncated program".to_owned())
}

impl<'a> Image<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.get(..2) != Some(b"MZ".as_slice()) {
            return Err("not a Windows program: no MZ header".to_owned());
        }
        let header = u32_at(bytes, 0x3c)? as usize;
        if bytes.get(header..header + 4) != Some(b"PE\0\0".as_slice()) {
            return Err("not a Windows program: no PE header".to_owned());
        }
        let coff = header + 4;
        let count = usize::from(u16_at(bytes, coff + 2)?);
        let optional_size = usize::from(u16_at(bytes, coff + 16)?);
        let optional = coff + 20;
        let (entries_at, directories_at) = match u16_at(bytes, optional)? {
            0x20b => (optional + 108, optional + 112),
            0x10b => (optional + 92, optional + 96),
            other => return Err(format!("an unknown optional header ({other:#x})")),
        };
        let entries = (u32_at(bytes, entries_at)? as usize).min(16);
        let directories = (0..entries)
            .map(|index| {
                Ok((u32_at(bytes, directories_at + 8 * index)?, u32_at(bytes, directories_at + 8 * index + 4)?))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let table = optional + optional_size;
        let sections = (0..count)
            .map(|index| {
                let at = table + 40 * index;
                let virtual_size = u32_at(bytes, at + 8)?;
                let raw_size = u32_at(bytes, at + 16)?;
                Ok(Section {
                    address: u32_at(bytes, at + 12)?,
                    size: virtual_size.max(raw_size),
                    raw: u32_at(bytes, at + 20)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { bytes, sections, directories })
    }

    fn offset(&self, address: u32) -> Result<usize, String> {
        self.sections
            .iter()
            .find(|section| address >= section.address && address - section.address < section.size)
            .map(|section| (address - section.address + section.raw) as usize)
            .ok_or_else(|| format!("the address {address:#x} is in no section"))
    }

    fn directory(&self, index: usize) -> Option<u32> {
        self.directories.get(index).map(|(address, _)| *address).filter(|address| *address != 0)
    }

    fn name_at(&self, address: u32) -> Result<String, String> {
        let at = self.offset(address)?;
        let rest = self.bytes.get(at..).ok_or("a truncated program")?;
        let end = rest.iter().position(|byte| *byte == 0).ok_or("a name without its end")?;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    fn descriptors(&self, directory: usize, size: usize, name: usize) -> Result<Vec<String>, String> {
        let Some(address) = self.directory(directory) else { return Ok(Vec::new()) };
        let mut at = self.offset(address)?;
        let mut names = Vec::new();
        for _ in 0..MOST_ENTRIES {
            let descriptor = self.bytes.get(at..at + size).ok_or("a truncated import table")?;
            if descriptor.iter().all(|byte| *byte == 0) {
                return Ok(names);
            }
            names.push(self.name_at(u32_at(self.bytes, at + name)?)?);
            at += size;
        }
        Err("an import table without its end".to_owned())
    }

    pub(crate) fn imports(&self) -> Result<Vec<String>, String> {
        let mut names = self.descriptors(IMPORTS, 20, 12)?;
        names.extend(self.descriptors(DELAYED_IMPORTS, 32, 4)?);
        Ok(names)
    }

    pub(crate) fn resource_types(&self) -> Result<Vec<u32>, String> {
        let Some(address) = self.directory(RESOURCES) else { return Ok(Vec::new()) };
        let at = self.offset(address)?;
        let count = usize::from(u16_at(self.bytes, at + 12)?) + usize::from(u16_at(self.bytes, at + 14)?);
        let mut types = Vec::new();
        for index in 0..count.min(MOST_ENTRIES) {
            let id = u32_at(self.bytes, at + 16 + 8 * index)?;
            if id & 0x8000_0000 == 0 {
                types.push(id);
            }
        }
        Ok(types)
    }
}

pub(crate) const C_RUNTIME_LIBRARIES: [&str; 4] = ["vcruntime", "msvcp", "ucrtbase", "api-ms-win-crt-"];

pub(crate) fn runtime_problem(imports: &[String]) -> Option<String> {
    let linked: Vec<&String> = imports
        .iter()
        .filter(|name| C_RUNTIME_LIBRARIES.iter().any(|library| name.to_ascii_lowercase().starts_with(library)))
        .collect();
    (!linked.is_empty()).then(|| {
        format!(
            "it loads the C runtime from {}: the C runtime must be linked statically (-C target-feature=+crt-static)",
            linked.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", ")
        )
    })
}

pub(crate) fn resource_problem(types: &[u32]) -> Option<String> {
    let missing: Vec<&str> = [(RT_GROUP_ICON, "icon"), (RT_VERSION, "version resource")]
        .into_iter()
        .filter(|(kind, _)| !types.contains(kind))
        .map(|(_, what)| what)
        .collect();
    (!missing.is_empty()).then(|| format!("it has no {} (zen-windows-resource)", missing.join(" and no ")))
}

pub(crate) fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub(crate) fn version_problem(bytes: &[u8], version: &str, company: &str) -> Option<String> {
    let has = |text: &str| {
        let wanted = utf16(text);
        bytes.windows(wanted.len()).any(|window| window == wanted.as_slice())
    };
    let missing: Vec<String> = [("FileVersion", version), ("CompanyName", company)]
        .into_iter()
        .filter(|(_, value)| !has(value))
        .map(|(name, value)| format!("{name} {value}"))
        .collect();
    (!missing.is_empty()).then(|| format!("its version resource lacks {}", missing.join(" and ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(bytes: &mut [u8], at: usize, value: u16) {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put32(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn program(imports: &[&str], resources: &[u32]) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x400];
        bytes[..2].copy_from_slice(b"MZ");
        put32(&mut bytes, 0x3c, 0x40);
        bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
        put16(&mut bytes, 0x44, 0x8664);
        put16(&mut bytes, 0x46, 1);
        put16(&mut bytes, 0x54, 0xf0);
        let optional = 0x58;
        put16(&mut bytes, optional, 0x20b);
        put32(&mut bytes, optional + 108, 16);
        let directories = optional + 112;
        put32(&mut bytes, directories + 8, 0x1000);
        if !resources.is_empty() {
            put32(&mut bytes, directories + 16, 0x1100);
        }
        let section = optional + 0xf0;
        put32(&mut bytes, section + 8, 0x200);
        put32(&mut bytes, section + 12, 0x1000);
        put32(&mut bytes, section + 16, 0x200);
        put32(&mut bytes, section + 20, 0x200);
        for (index, name) in imports.iter().enumerate() {
            let text = 0x280 + 0x18 * index;
            bytes[text..text + name.len()].copy_from_slice(name.as_bytes());
            put32(&mut bytes, 0x200 + 20 * index + 12, (text - 0x200 + 0x1000) as u32);
        }
        put16(&mut bytes, 0x300 + 14, resources.len() as u16);
        for (index, kind) in resources.iter().enumerate() {
            put32(&mut bytes, 0x310 + 8 * index, *kind);
        }
        bytes
    }

    #[test]
    fn the_libraries_a_program_loads_are_read_from_its_import_table() {
        let bytes = program(&["KERNEL32.dll", "VCRUNTIME140.dll", "api-ms-win-crt-heap-l1-1-0.dll"], &[3, 14, 16]);
        let image = Image::parse(&bytes).unwrap();
        assert_eq!(image.imports().unwrap(), ["KERNEL32.dll", "VCRUNTIME140.dll", "api-ms-win-crt-heap-l1-1-0.dll"]);
        let problem = runtime_problem(&image.imports().unwrap()).unwrap();
        assert!(problem.contains("VCRUNTIME140.dll, api-ms-win-crt-heap-l1-1-0.dll"), "{problem}");
        assert_eq!(image.resource_types().unwrap(), [3, 14, 16]);
        assert_eq!(resource_problem(&image.resource_types().unwrap()), None);
    }

    #[test]
    fn a_program_with_the_c_runtime_inside_loads_only_system_libraries() {
        let imports: Vec<String> = ["KERNEL32.dll", "ntdll.dll", "USER32.dll", "api-ms-win-core-synch-l1-2-0.dll"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        assert_eq!(runtime_problem(&imports), None);
        assert!(runtime_problem(&["msvcp140.dll".to_owned()]).is_some());
        assert!(runtime_problem(&["ucrtbase.dll".to_owned()]).is_some());
    }

    #[test]
    fn a_program_without_its_icon_or_version_is_refused() {
        let image = program(&["KERNEL32.dll"], &[]);
        let types = Image::parse(&image).unwrap().resource_types().unwrap();
        assert_eq!(types, Vec::<u32>::new());
        assert_eq!(resource_problem(&types).unwrap(), "it has no icon and no version resource (zen-windows-resource)");
        assert!(resource_problem(&[RT_VERSION]).unwrap().contains("no icon"));
        let mut with_version = image.clone();
        with_version.extend(utf16("ifzenelse"));
        with_version.extend(utf16("26.11.12"));
        assert_eq!(version_problem(&with_version, "26.11.12", "ifzenelse"), None);
        assert!(version_problem(&with_version, "26.11.13", "ifzenelse").unwrap().contains("FileVersion 26.11.13"));
    }

    #[test]
    fn what_is_not_a_windows_program_is_refused() {
        assert!(Image::parse(b"\x7fELF").unwrap_err().contains("no MZ header"));
        let mut bytes = program(&[], &[]);
        bytes[0x40] = b'X';
        assert!(Image::parse(&bytes).unwrap_err().contains("no PE header"));
        assert!(Image::parse(&bytes[..0x30]).is_err());
    }
}
