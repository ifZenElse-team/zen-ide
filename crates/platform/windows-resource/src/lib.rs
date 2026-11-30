use std::path::{Path, PathBuf};
use std::process::Command;

pub const ICON_VARIABLE: &str = "ZEN_WINDOWS_ICON";

pub const COMPANY: &str = "ifzenelse";

pub const COPYRIGHT: &str = "The ifzenelse team and the Zen IDE contributors. MIT OR Apache-2.0.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program<'a> {
    pub name: &'a str,
    pub binary: &'a str,
    pub version_variable: &'a str,
}

#[allow(clippy::print_stdout, reason = "the instructions a build script gives Cargo")]
pub fn embed(program: Program<'_>) {
    println!("cargo::rerun-if-env-changed={}", program.version_variable);
    println!("cargo::rerun-if-env-changed={ICON_VARIABLE}");
    println!("cargo::rerun-if-env-changed=RC");
    println!("cargo::rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let released = std::env::var_os(program.version_variable).is_some();
    match resource(program) {
        Ok(object) => println!("cargo::rustc-link-arg-bins={}", object.display()),
        Err(problem) if released => panic!("the Windows resource of {}.exe: {problem}", program.binary),
        Err(problem) => println!("cargo::warning={}.exe has no icon or version: {problem}", program.binary),
    }
}

#[allow(clippy::print_stdout, reason = "the instructions a build script gives Cargo")]
fn resource(program: Program<'_>) -> Result<PathBuf, String> {
    let out = PathBuf::from(std::env::var("OUT_DIR").map_err(|error| error.to_string())?);
    let version = std::env::var(program.version_variable).unwrap_or_else(|_| "0.0.0".to_owned());
    let icon = std::env::var_os(ICON_VARIABLE).map(PathBuf::from).filter(|path| !path.as_os_str().is_empty());
    if let Some(icon) = &icon {
        println!("cargo::rerun-if-changed={}", icon.display());
    }
    let resource = out.join(format!("{}.rc", program.binary));
    std::fs::write(&resource, script(program, &version, icon.as_deref())).map_err(|error| error.to_string())?;
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let compiled = out.join(format!("{}.res", program.binary));
        let compiler = resource_compiler()?;
        run(Command::new(&compiler).arg("/nologo").arg("/fo").arg(&compiled).arg(&resource), &compiler)?;
        Ok(compiled)
    } else {
        let compiled = out.join(format!("{}-resource.o", program.binary));
        let windres = std::env::var_os("WINDRES").map_or_else(|| PathBuf::from(gnu_windres()), PathBuf::from);
        run(
            Command::new(&windres).arg("--input-format=rc").arg("--output-format=coff").arg(&resource).arg(&compiled),
            &windres,
        )?;
        Ok(compiled)
    }
}

fn gnu_windres() -> String {
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_owned());
    if cfg!(windows) { "windres".to_owned() } else { format!("{arch}-w64-mingw32-windres") }
}

fn run(command: &mut Command, program: &Path) -> Result<(), String> {
    let output = command.output().map_err(|error| format!("cannot run {}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} failed: {}{}",
        program.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn resource_compiler() -> Result<PathBuf, String> {
    if let Some(given) = std::env::var_os("RC").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(given));
    }
    let on_path = Command::new("rc.exe").arg("/?").output().is_ok_and(|output| output.status.success());
    if on_path {
        return Ok(PathBuf::from("rc.exe"));
    }
    let kits = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
        .join(r"Windows Kits\10\bin");
    let host = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x64",
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(&kits)
        .map_err(|error| format!("no Windows SDK in {} ({error}); set RC to rc.exe", kits.display()))?
        .flatten()
        .map(|entry| entry.path().join(host).join("rc.exe"))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found.pop().ok_or_else(|| format!("no rc.exe under {}; set RC to rc.exe", kits.display()))
}

pub fn file_version(version: &str) -> String {
    let numbers: Vec<u16> =
        version.split(['-', '+']).next().unwrap_or_default().split('.').map(|part| part.parse().unwrap_or(0)).collect();
    let number = |at: usize| numbers.get(at).copied().unwrap_or(0);
    format!("{},{},{},0", number(0), number(1), number(2))
}

pub fn script(program: Program<'_>, version: &str, icon: Option<&Path>) -> String {
    let binary = file_version(version);
    let icon = icon.map_or_else(String::new, |path| format!("1 ICON \"{}\"\n", text(&path.display().to_string())));
    format!(
        "#pragma code_page(65001)\n\
         {icon}\
         1 VERSIONINFO\n\
         FILEVERSION {binary}\n\
         PRODUCTVERSION {binary}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904B0\"\n\
         BEGIN\n\
         VALUE \"CompanyName\", \"{COMPANY}\"\n\
         VALUE \"FileDescription\", \"{name}\"\n\
         VALUE \"FileVersion\", \"{version}\"\n\
         VALUE \"InternalName\", \"{internal}\"\n\
         VALUE \"LegalCopyright\", \"{COPYRIGHT}\"\n\
         VALUE \"OriginalFilename\", \"{internal}.exe\"\n\
         VALUE \"ProductName\", \"{name}\"\n\
         VALUE \"ProductVersion\", \"{version}\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n",
        name = text(program.name),
        internal = text(program.binary),
        version = text(version)
    )
}

fn text(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\"\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOOLBOX: Program<'static> = Program { name: "Zen Toolbox", binary: "zen-toolbox", version_variable: "V" };

    #[test]
    fn the_version_resource_names_the_program_its_maker_and_its_version() {
        let toolbox = script(TOOLBOX, "0.3.19", Some(Path::new(r"C:\t\zen-toolbox.ico")));
        assert!(
            toolbox.starts_with("#pragma code_page(65001)\n1 ICON \"C:\\\\t\\\\zen-toolbox.ico\"\n1 VERSIONINFO\n")
        );
        assert!(toolbox.contains("FILEVERSION 0,3,19,0\nPRODUCTVERSION 0,3,19,0\n"));
        for value in [
            "\"CompanyName\", \"ifzenelse\"",
            "\"FileDescription\", \"Zen Toolbox\"",
            "\"FileVersion\", \"0.3.19\"",
            "\"InternalName\", \"zen-toolbox\"",
            "\"OriginalFilename\", \"zen-toolbox.exe\"",
            "\"ProductName\", \"Zen Toolbox\"",
            "\"ProductVersion\", \"0.3.19\"",
        ] {
            assert!(toolbox.contains(&format!("VALUE {value}\n")), "{value}");
        }
        let ide = script(Program { name: "GoGarden", binary: "gogarden", version_variable: "V" }, "26.11.12", None);
        assert!(!ide.contains("ICON"), "no icon line without an icon");
        assert!(ide.contains("FILEVERSION 26,11,12,0\n") && ide.contains("\"OriginalFilename\", \"gogarden.exe\""));
    }

    #[test]
    fn the_numeric_version_has_four_parts_of_the_three_numbers() {
        assert_eq!(file_version("0.0.0"), "0,0,0,0");
        assert_eq!(file_version("26.11.12"), "26,11,12,0");
        assert_eq!(file_version("0.3.19-rc.1+abc"), "0,3,19,0");
        assert_eq!(file_version("1.2"), "1,2,0,0");
        assert_eq!(file_version("not a version"), "0,0,0,0");
    }

    #[test]
    fn quotes_and_backslashes_are_escaped_as_resource_scripts_read_them() {
        assert_eq!(text(r#"a "b" \c"#), r#"a ""b"" \\c"#);
    }
}
