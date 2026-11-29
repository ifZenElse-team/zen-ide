use std::path::{Path, PathBuf};
use std::process::Command;

const ICON_VARIABLE: &str = "ZEN_WINDOWS_ICON";

#[allow(clippy::print_stdout, reason = "the instructions a build script gives Cargo")]
fn main() {
    println!("cargo::rerun-if-env-changed=ZEN_BUILD_VERSION");
    println!("cargo::rerun-if-env-changed={ICON_VARIABLE}");
    println!("cargo::rerun-if-env-changed=RC");
    println!("cargo::rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let released = std::env::var_os("ZEN_BUILD_VERSION").is_some();
    match resource() {
        Ok(object) => println!("cargo::rustc-link-arg-bins={}", object.display()),
        Err(problem) if released => panic!("the Windows resource of zen-toolbox.exe: {problem}"),
        Err(problem) => println!("cargo::warning=zen-toolbox.exe has no icon or version: {problem}"),
    }
}

fn resource() -> Result<PathBuf, String> {
    let out = PathBuf::from(std::env::var("OUT_DIR").map_err(|error| error.to_string())?);
    let version = std::env::var("ZEN_BUILD_VERSION").unwrap_or_else(|_| "0.0.0".to_owned());
    let icon = std::env::var_os(ICON_VARIABLE).map(PathBuf::from).filter(|path| !path.as_os_str().is_empty());
    if let Some(icon) = &icon {
        println!("cargo::rerun-if-changed={}", icon.display());
    }
    let script = out.join("zen-toolbox.rc");
    std::fs::write(&script, rc(&version, icon.as_deref())).map_err(|error| error.to_string())?;
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let compiled = out.join("zen-toolbox.res");
        let compiler = resource_compiler()?;
        run(Command::new(&compiler).arg("/nologo").arg("/fo").arg(&compiled).arg(&script), &compiler)?;
        Ok(compiled)
    } else {
        let compiled = out.join("zen-toolbox-resource.o");
        let windres = std::env::var_os("WINDRES").map_or_else(|| PathBuf::from(gnu_windres()), PathBuf::from);
        run(
            Command::new(&windres).arg("--input-format=rc").arg("--output-format=coff").arg(&script).arg(&compiled),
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

fn rc(version: &str, icon: Option<&Path>) -> String {
    let numbers: Vec<u16> =
        version.split(['-', '+']).next().unwrap_or_default().split('.').map(|part| part.parse().unwrap_or(0)).collect();
    let number = |at: usize| numbers.get(at).copied().unwrap_or(0);
    let binary = format!("{},{},{},0", number(0), number(1), number(2));
    let icon = icon.map_or_else(String::new, |path| format!("1 ICON \"{}\"\n", rc_string(&path.display().to_string())));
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
         VALUE \"CompanyName\", \"ifzenelse\"\n\
         VALUE \"FileDescription\", \"Zen Toolbox\"\n\
         VALUE \"FileVersion\", \"{version}\"\n\
         VALUE \"InternalName\", \"zen-toolbox\"\n\
         VALUE \"LegalCopyright\", \"The ifzenelse team and the Zen IDE contributors. MIT OR Apache-2.0.\"\n\
         VALUE \"OriginalFilename\", \"zen-toolbox.exe\"\n\
         VALUE \"ProductName\", \"Zen Toolbox\"\n\
         VALUE \"ProductVersion\", \"{version}\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n",
        version = rc_string(version)
    )
}

fn rc_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\"\"")
}
