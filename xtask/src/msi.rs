use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::release::run;

pub(crate) const TARGET: &str = "x86_64-pc-windows-msvc";

pub(crate) const PRODUCT: &str = "Zen Toolbox";

pub(crate) const PUBLISHER: &str = "ifzenelse";

pub(crate) const UPGRADE_CODE: &str = "0AD6F945-D0DC-4667-9FD4-4B983E249529";

pub(crate) const WIX_VERSION: &str = "5.0.2";

pub(crate) const WIX_SHA256: &str = "f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173";

pub(crate) const REGISTRY_KEY: &str = r"Software\ifzenelse\Zen Toolbox\Installer";

pub(crate) const LEFTOVERS: [&str; 3] = ["zen-toolbox.new", "zen-toolbox.zen-old", "zen-toolbox.previous"];

const USAGE: &str = "usage: cargo xtask windows-installer build [--version <version>] [--out <dir>] [--package-only]\n       \
                     cargo xtask windows-installer check <installer.msi> [--older <installer.msi>] [--screenshot <file.png>]\n       \
                     cargo xtask windows-installer preview <version> <installer.msi.sha256>";

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let option = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned();
    match args.first().map(String::as_str) {
        Some("build") => {
            let version = match option("--version") {
                Some(version) => version,
                None => published_version()?,
            };
            let out = option("--out").map_or_else(|| PathBuf::from("target/windows-installer/out"), PathBuf::from);
            build(&version, &out, args.iter().any(|arg| arg == "--package-only"))
        }
        Some("check") => {
            let installer = args.get(1).filter(|arg| !arg.starts_with("--")).ok_or(USAGE)?;
            check(Path::new(installer), option("--older").as_deref().map(Path::new), option("--screenshot"))
        }
        Some("preview") => match (args.get(1), args.get(2)) {
            (Some(version), Some(file)) => preview_command(version, Path::new(file)),
            _ => Err(USAGE.to_owned()),
        },
        _ => Err(USAGE.to_owned()),
    }
}

pub(crate) fn installer_name(version: &str) -> String {
    format!("Zen-Toolbox-{version}-windows-x86_64.msi")
}

fn published_version() -> Result<String, String> {
    let manifest = crate::release::public_manifest()?;
    newest_toolbox(&manifest).ok_or_else(|| "the release list has no Zen Toolbox for Windows".to_owned())
}

pub(crate) fn newest_toolbox(manifest: &serde_json::Value) -> Option<String> {
    manifest["products"].as_array()?.iter().find(|product| product["id"] == "toolbox")?["releases"]
        .as_array()?
        .iter()
        .filter(|release| release["channel"] == "stable")
        .filter(|release| {
            release["artifacts"]
                .as_array()
                .is_some_and(|artifacts| artifacts.iter().any(|artifact| artifact["platform"] == "windows-x86_64"))
        })
        .filter_map(|release| semver::Version::parse(release["version"].as_str()?).ok())
        .max()
        .map(|version| version.to_string())
}

pub(crate) fn msi_version_problem(version: &str) -> Option<String> {
    let Ok(parsed) = semver::Version::parse(version) else {
        return Some(format!("`{version}` is not a version such as 0.3.18"));
    };
    if !parsed.pre.is_empty() || !parsed.build.is_empty() {
        return Some(format!("an installer's version has three numbers only, not `{version}`"));
    }
    (parsed.major > 255 || parsed.minor > 255 || parsed.patch > 65535)
        .then(|| format!("{version}: an installer's version is at most 255.255.65535"))
}

fn work_dir() -> PathBuf {
    PathBuf::from("target/windows-installer")
}

fn build(version: &str, out: &Path, package_only: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the installer is built on Windows, with the MSVC toolchain (docs/building.md, Windows)".to_owned());
    }
    if let Some(problem) = msi_version_problem(version) {
        return Err(problem);
    }
    let work = std::path::absolute(work_dir()).map_err(|error| error.to_string())?;
    let layout = work.join("layout").join(PRODUCT);
    std::fs::create_dir_all(&work).map_err(|error| format!("{}: {error}", work.display()))?;
    let icon = work.join("zen-toolbox.ico");
    std::fs::write(&icon, crate::icon::product_ico("toolbox")?).map_err(|error| error.to_string())?;
    if package_only {
        if !layout.join("bin").join("zen-toolbox.exe").is_file() {
            return Err(format!("--package-only needs an earlier build's {}", layout.display()));
        }
    } else {
        compile(version, &icon, &layout)?;
    }
    let wix = wix(&work)?;
    let source = work.join(format!("zen-toolbox-{version}.wxs"));
    std::fs::write(&source, wxs(version, &icon, &layout)?).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(out).map_err(|error| format!("{}: {error}", out.display()))?;
    let installer = out.join(installer_name(version));
    println!("==> Packing {}", installer.display());
    run(Command::new(&wix).args(["build", "-nologo", "-arch", "x64", "-o"]).arg(&installer).arg(&source), "wix build")?;
    let _ = std::fs::remove_file(installer.with_extension("wixpdb"));
    let digest = sha256(&std::fs::read(&installer).map_err(|error| error.to_string())?);
    let name = installer_name(version);
    std::fs::write(out.join(format!("{name}.sha256")), format!("{digest}  {name}\n"))
        .map_err(|error| error.to_string())?;
    let size = std::fs::metadata(&installer).map_err(|error| error.to_string())?.len();
    println!("{name}: {size} bytes, SHA-256 {digest}");
    Ok(())
}

fn compile(version: &str, icon: &Path, layout: &Path) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let target_dir = crate::bench::target_dir(&cargo)?;
    let variable = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS";
    let flags = match std::env::var(variable) {
        Ok(given) if given.contains("crt-static") => given,
        Ok(given) if !given.trim().is_empty() => format!("{given} -C target-feature=+crt-static"),
        _ => "-C target-feature=+crt-static".to_owned(),
    };
    println!("==> Building Zen Toolbox {version} for {TARGET}");
    let started = std::time::Instant::now();
    run(
        Command::new(&cargo)
            .args(["build", "--release", "--locked", "--target", TARGET, "--package", "zen-toolbox-app"])
            .env("ZEN_BUILD_VERSION", version)
            .env("ZEN_WINDOWS_ICON", icon)
            .env(variable, flags),
        "cargo build",
    )?;
    println!("built in {} s", started.elapsed().as_secs());
    let _ = std::fs::remove_dir_all(layout);
    std::fs::create_dir_all(layout.join("bin")).map_err(|error| error.to_string())?;
    let exe = target_dir.join(TARGET).join("release").join("zen-toolbox.exe");
    std::fs::copy(&exe, layout.join("bin").join("zen-toolbox.exe"))
        .map_err(|error| format!("{}: {error}", exe.display()))?;
    crate::notices::lay_out(
        &layout.join(crate::notices::LICENCES_FOLDER),
        PRODUCT,
        &crate::notices::product_shipped("toolbox", Some(TARGET))?,
        true,
    )
}

fn wix(work: &Path) -> Result<PathBuf, String> {
    if let Some(given) = std::env::var_os("ZEN_WIX").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(given));
    }
    let tools = work.join(format!("wix-{WIX_VERSION}"));
    let program = tools.join("wix.exe");
    let works = Command::new(&program).arg("--version").output().is_ok_and(|output| {
        output.status.success() && String::from_utf8_lossy(&output.stdout).trim().starts_with(WIX_VERSION)
    });
    if works {
        return Ok(program);
    }
    let _ = std::fs::remove_dir_all(&tools);
    let feed = work.join("wix-feed");
    std::fs::create_dir_all(&feed).map_err(|error| error.to_string())?;
    let package = feed.join(format!("wix.{WIX_VERSION}.nupkg"));
    println!("==> Downloading WiX Toolset {WIX_VERSION} (MS-RL) from nuget.org");
    run(
        Command::new("curl")
            .args(["-fsSL", "--max-time", "300", "-o"])
            .arg(&package)
            .arg(format!("https://api.nuget.org/v3-flatcontainer/wix/{WIX_VERSION}/wix.{WIX_VERSION}.nupkg")),
        "curl",
    )?;
    let digest = sha256(&std::fs::read(&package).map_err(|error| error.to_string())?);
    if digest != WIX_SHA256 {
        let _ = std::fs::remove_file(&package);
        return Err(format!(
            "wix.{WIX_VERSION}.nupkg has SHA-256 {digest}, expected {WIX_SHA256}; nothing was installed"
        ));
    }
    let config = feed.join("nuget.config");
    std::fs::write(
        &config,
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration>\n  <packageSources>\n    <clear />\n    \
             <add key=\"checked\" value=\"{}\" />\n  </packageSources>\n</configuration>\n",
            xml(&feed.display().to_string())
        ),
    )
    .map_err(|error| error.to_string())?;
    run(
        Command::new("dotnet")
            .args(["tool", "install", "wix", "--version", WIX_VERSION, "--tool-path"])
            .arg(&tools)
            .arg("--configfile")
            .arg(&config),
        "dotnet tool install wix",
    )?;
    Ok(program)
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn guid(name: &str) -> String {
    let digest = Sha256::digest(format!("{UPGRADE_CODE}/{name}").as_bytes());
    let mut bytes: [u8; 16] = digest[..16].try_into().unwrap_or_default();
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let text = hex::encode_upper(bytes);
    format!("{}-{}-{}-{}-{}", &text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..])
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

struct Folder {
    relative: String,
    files: Vec<PathBuf>,
    folders: Vec<Folder>,
}

fn read_folder(root: &Path, relative: &str) -> Result<Folder, String> {
    let path = if relative.is_empty() { root.to_owned() } else { root.join(relative) };
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    let mut folder = Folder { relative: relative.to_owned(), files: Vec::new(), folders: Vec::new() };
    for entry in entries {
        let name = entry.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if entry.is_dir() {
            let child = if relative.is_empty() { name } else { format!("{relative}/{name}") };
            folder.folders.push(read_folder(root, &child)?);
        } else {
            folder.files.push(entry);
        }
    }
    Ok(folder)
}

pub(crate) fn wxs(version: &str, icon: &Path, layout: &Path) -> Result<String, String> {
    let root = read_folder(layout, "")?;
    if !root.folders.iter().any(|folder| folder.relative == "bin" && folder.files.iter().any(|file| is_exe(file))) {
        return Err(format!("{} has no bin\\zen-toolbox.exe", layout.display()));
    }
    let mut directories = String::new();
    let mut components = String::new();
    let mut references = Vec::new();
    let mut files = 0usize;
    tree(&root, 5, &mut directories, &mut components, &mut references, &mut files);
    let refs: String =
        references.iter().map(|id| format!("      <ComponentRef Id=\"{id}\" />\n")).collect::<Vec<_>>().concat();
    Ok(format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">
  <Package Name="{PRODUCT}" Manufacturer="{PUBLISHER}" Version="{version}" UpgradeCode="{{{UPGRADE_CODE}}}" Scope="perUser" Language="1033">
    <SummaryInformation Description="{PRODUCT} {version}: installs, updates and launches the Zen IDEs." Manufacturer="{PUBLISHER}" />
    <MajorUpgrade DowngradeErrorMessage="A newer version of {PRODUCT} is already installed." />
    <MediaTemplate EmbedCab="yes" />
    <Icon Id="ZenToolbox.ico" SourceFile="{icon}" />
    <Property Id="ARPPRODUCTICON" Value="ZenToolbox.ico" />
    <Property Id="ARPNOMODIFY" Value="1" />
    <Property Id="ARPURLINFOABOUT" Value="https://ide.ifzenelse.space/" />
    <Property Id="ARPHELPLINK" Value="https://ide.ifzenelse.space/docs/" />
    <StandardDirectory Id="LocalAppDataFolder">
      <Directory Id="ProgramsDir" Name="Programs">
        <Component Id="ProgramsDir" Guid="{{{programs}}}">
          <RemoveFolder Id="RemoveProgramsDir" On="uninstall" />
          <RegistryValue Root="HKCU" Key="{REGISTRY_KEY}" Name="ProgramsDir" Type="integer" Value="1" KeyPath="yes" />
        </Component>
        <Directory Id="INSTALLFOLDER" Name="{PRODUCT}">
{directories}        </Directory>
      </Directory>
    </StandardDirectory>
    <StandardDirectory Id="ProgramMenuFolder">
      <Component Id="StartMenuShortcut" Guid="{{{shortcut}}}">
        <Shortcut Id="StartMenuShortcut" Name="{PRODUCT}" Description="Installs, updates and launches the Zen IDEs" Target="[#ZenToolboxExe]" WorkingDirectory="INSTALLFOLDER" Icon="ZenToolbox.ico" />
        <RegistryValue Root="HKCU" Key="{REGISTRY_KEY}" Name="StartMenuShortcut" Type="integer" Value="1" KeyPath="yes" />
      </Component>
    </StandardDirectory>
{components}    <Feature Id="Main" Title="{PRODUCT}">
      <ComponentRef Id="ProgramsDir" />
      <ComponentRef Id="StartMenuShortcut" />
{refs}    </Feature>
  </Package>
</Wix>
"#,
        icon = xml(&icon.display().to_string()),
        programs = guid("ProgramsDir"),
        shortcut = guid("StartMenuShortcut"),
    ))
}

fn is_exe(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "zen-toolbox.exe")
}

fn tree(
    folder: &Folder,
    depth: usize,
    directories: &mut String,
    components: &mut String,
    references: &mut Vec<String>,
    files: &mut usize,
) {
    let id = directory_id(&folder.relative);
    let pad = "  ".repeat(depth);
    let mut component = format!(
        "    <DirectoryRef Id=\"{id}\">\n      <Component Id=\"C{id}\" Guid=\"{{{}}}\">\n",
        guid(&format!("folder/{}", folder.relative))
    );
    for file in &folder.files {
        *files += 1;
        let file_id = if is_exe(file) { "ZenToolboxExe".to_owned() } else { format!("F{files}") };
        component
            .push_str(&format!("        <File Id=\"{file_id}\" Source=\"{}\" />\n", xml(&file.display().to_string())));
    }
    if folder.relative == "bin" {
        for (at, leftover) in LEFTOVERS.iter().enumerate() {
            component.push_str(&format!(
                "        <RemoveFile Id=\"Leftover{at}\" Name=\"{leftover}\" On=\"uninstall\" />\n"
            ));
        }
    }
    component.push_str(&format!(
        "        <RemoveFolder Id=\"R{id}\" On=\"uninstall\" />\n        \
         <RegistryValue Root=\"HKCU\" Key=\"{REGISTRY_KEY}\" Name=\"{id}\" Type=\"integer\" Value=\"1\" KeyPath=\"yes\" />\n      \
         </Component>\n    </DirectoryRef>\n"
    ));
    components.push_str(&component);
    references.push(format!("C{id}"));
    for child in &folder.folders {
        let name = child.relative.rsplit('/').next().unwrap_or_default();
        directories.push_str(&format!(
            "{pad}<Directory Id=\"{}\" Name=\"{}\">\n",
            directory_id(&child.relative),
            xml(name)
        ));
        tree(child, depth + 1, directories, components, references, files);
        directories.push_str(&format!("{pad}</Directory>\n"));
    }
}

fn directory_id(relative: &str) -> String {
    if relative.is_empty() {
        return "INSTALLFOLDER".to_owned();
    }
    let clean: String = relative.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("D_{clean}")
}

pub(crate) struct Installed {
    pub(crate) folder: PathBuf,
    pub(crate) shortcut: PathBuf,
    pub(crate) data: PathBuf,
}

fn installed() -> Result<Installed, String> {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from).ok_or_else(|| format!("{name} is not set"));
    let local = env("LOCALAPPDATA")?;
    Ok(Installed {
        folder: local.join("Programs").join(PRODUCT),
        shortcut: env("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs").join(format!("{PRODUCT}.lnk")),
        data: local.join(PRODUCT),
    })
}

fn msiexec(args: &[&str], installer: &Path, log: &Path) -> Result<i32, String> {
    let status = Command::new("msiexec")
        .args(args)
        .arg(installer)
        .arg("/qn")
        .arg("/l*v")
        .arg(log)
        .status()
        .map_err(|error| format!("cannot run msiexec: {error}"))?;
    Ok(status.code().unwrap_or(-1))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct UninstallEntry {
    pub(crate) key: String,
    pub(crate) values: Vec<(String, String)>,
}

impl UninstallEntry {
    pub(crate) fn value(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

pub(crate) fn parse_reg_query(output: &str) -> Vec<UninstallEntry> {
    let mut entries: Vec<UninstallEntry> = Vec::new();
    for line in output.lines() {
        if line.starts_with("HKEY_") {
            entries.push(UninstallEntry { key: line.trim().to_owned(), values: Vec::new() });
        } else if let Some(entry) = entries.last_mut() {
            let mut parts = line.trim().splitn(3, "    ");
            if let (Some(name), Some(kind), Some(value)) = (parts.next(), parts.next(), parts.next())
                && kind.starts_with("REG_")
            {
                entry.values.push((name.trim().to_owned(), value.trim().to_owned()));
            }
        }
    }
    entries
}

fn reg_entries(key: &str, name: &str) -> Vec<UninstallEntry> {
    let Ok(output) = Command::new("reg").args(["query", key, "/s"]).output() else { return Vec::new() };
    parse_reg_query(&String::from_utf8_lossy(&output.stdout))
        .into_iter()
        .filter(|entry| entry.value(name) == Some(PRODUCT))
        .collect()
}

pub(crate) fn sid_of(whoami: &str) -> Option<String> {
    whoami
        .trim()
        .rsplit(',')
        .next()
        .map(|field| field.trim().trim_matches('"').to_owned())
        .filter(|sid| sid.starts_with("S-1-"))
}

fn current_sid() -> Result<String, String> {
    let output = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|error| format!("cannot run whoami: {error}"))?;
    sid_of(&String::from_utf8_lossy(&output.stdout)).ok_or_else(|| "whoami names no SID".to_owned())
}

const USER_DATA: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData";

fn uninstall_entries(sid: &str) -> Vec<UninstallEntry> {
    reg_entries(&format!(r"{USER_DATA}\{sid}\Products"), "DisplayName")
}

fn machine_entries() -> Vec<UninstallEntry> {
    reg_entries(&format!(r"{USER_DATA}\S-1-5-18\Products"), "DisplayName")
}

fn uninstall_key_entries() -> Vec<UninstallEntry> {
    let mut entries = Vec::new();
    for root in ["HKLM", "HKCU"] {
        entries.extend(reg_entries(
            &format!(r"{root}\Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            "DisplayName",
        ));
    }
    entries
}

fn advertised_icon() -> Option<String> {
    reg_entries(r"HKCU\Software\Microsoft\Installer\Products", "ProductName")
        .first()
        .and_then(|entry| entry.value("ProductIcon").map(str::to_owned))
}

fn expect(condition: bool, what: &str) -> Result<(), String> {
    if condition {
        println!("ok: {what}");
        Ok(())
    } else {
        Err(format!("not so: {what}"))
    }
}

fn check(installer: &Path, older: Option<&Path>, screenshot: Option<String>) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the installer is checked on Windows".to_owned());
    }
    let places = installed()?;
    let sid = current_sid()?;
    let logs = std::path::absolute(work_dir().join("logs")).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&logs).map_err(|error| error.to_string())?;
    expect(!places.folder.exists() && uninstall_entries(&sid).is_empty(), "Zen Toolbox is not installed yet")?;
    std::fs::create_dir_all(&places.data).map_err(|error| error.to_string())?;
    let keep = places.data.join("kept-by-the-uninstaller.txt");
    std::fs::write(&keep, "the user's data\n").map_err(|error| error.to_string())?;

    if let Some(older) = older {
        let code = msiexec(&["/i"], older, &logs.join("install-older.log"))?;
        expect(code == 0, &format!("the older installer installs (exit code {code})"))?;
        let entries = uninstall_entries(&sid);
        expect(entries.len() == 1, "one entry in Installed apps")?;
        println!("older: {:?}", entries[0].value("DisplayVersion"));
    }
    let code = msiexec(&["/i"], installer, &logs.join("install.log"))?;
    expect(code == 0, &format!("the installer installs for this user (exit code {code})"))?;
    let exe = places.folder.join("bin").join("zen-toolbox.exe");
    expect(exe.is_file(), &format!("{} exists", exe.display()))?;
    expect(places.folder.join(r"Licenses\THIRD-PARTY-NOTICES").is_file(), "the licence notices are installed")?;
    expect(places.shortcut.is_file(), &format!("the Start menu shortcut {} exists", places.shortcut.display()))?;
    let entries = uninstall_entries(&sid);
    expect(entries.len() == 1, &format!("one entry in Installed apps, for this user ({sid}): {entries:?}"))?;
    let entry = &entries[0];
    println!("{}", entry.key);
    for (name, value) in &entry.values {
        println!("  {name} = {value}");
    }
    expect(entry.value("Publisher") == Some(PUBLISHER), "the publisher is ifzenelse")?;
    expect(entry.value("UninstallString").is_some_and(|line| line.contains("MsiExec")), "it uninstalls with msiexec")?;
    let icon = advertised_icon();
    expect(icon.as_deref().is_some_and(|icon| icon.ends_with(".ico")), &format!("the product has its icon: {icon:?}"))?;
    let machine = machine_entries();
    expect(machine.is_empty(), &format!("it is not installed for the whole machine: {machine:?}"))?;
    for other in uninstall_key_entries() {
        println!("note: also listed under {}", other.key);
        for (name, value) in &other.values {
            println!("  {name} = {value}");
        }
    }
    let version = entry.value("DisplayVersion").unwrap_or_default().to_owned();
    expect(
        installer.file_name().is_some_and(|name| name.to_string_lossy() == installer_name(&version)),
        &format!("the entry's version {version} is the installer's"),
    )?;

    if let Some(older) = older {
        let code = msiexec(&["/i"], older, &logs.join("downgrade.log"))?;
        expect(code != 0, &format!("an older installer does not downgrade (exit code {code})"))?;
        expect(
            uninstall_entries(&sid).first().and_then(|e| e.value("DisplayVersion")) == Some(&version),
            "the version stays",
        )?;
    }

    if let Some(screenshot) = screenshot {
        start(&exe, Path::new(&screenshot))?;
    }

    let code = msiexec(&["/x"], installer, &logs.join("uninstall.log"))?;
    expect(code == 0, &format!("the uninstaller runs (exit code {code})"))?;
    expect(!exe.exists(), "the program is gone")?;
    expect(!places.folder.exists(), &format!("{} is gone", places.folder.display()))?;
    expect(!places.shortcut.exists(), "the shortcut is gone")?;
    expect(uninstall_entries(&sid).is_empty(), "the entry in Installed apps is gone")?;
    let key = format!(r"HKCU\{REGISTRY_KEY}");
    let left = Command::new("reg").args(["query", &key]).output().is_ok_and(|output| output.status.success());
    expect(!left, &format!("{key} is gone"))?;
    expect(keep.is_file(), &format!("the user's data in {} is kept", places.data.display()))?;
    Ok(())
}

fn start(exe: &Path, screenshot: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(screenshot);
    let started = std::time::Instant::now();
    let mut child = Command::new(exe)
        .env("ZEN_UI_SCREENSHOT", screenshot)
        .env("ZEN_UI_SCREENSHOT_DELAY", "6")
        .spawn()
        .map_err(|error| format!("cannot start {}: {error}", exe.display()))?;
    loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            println!("the installed Zen Toolbox exited with {status} after {} s", started.elapsed().as_secs());
            expect(status.success(), "it exits cleanly after the screenshot")?;
            break;
        }
        if started.elapsed().as_secs() > 120 {
            let _ = child.kill();
            return Err("the installed Zen Toolbox did not draw its window in 120 s".to_owned());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    expect(screenshot.is_file(), &format!("it drew its window into {}", screenshot.display()))
}

pub(crate) const PREVIEWS: &str = "deploy/releases/site/previews.json";

pub(crate) fn preview_tag(version: &str) -> String {
    format!("toolbox-windows-preview-{version}")
}

pub(crate) fn preview_entry(version: &str, sha256: &str) -> serde_json::Value {
    let tag = preview_tag(version);
    let file = installer_name(version);
    serde_json::json!({
        "product": "toolbox",
        "platform": "windows-x86_64",
        "version": version,
        "tag": tag,
        "label": "Installer (preview, unsigned)",
        "file": file,
        "url": format!("https://github.com/ifZenElse-team/zen-ide/releases/download/{tag}/{file}"),
        "sha256": sha256,
        "note": "It installs Zen Toolbox for your user, without administrator rights, with a Start menu shortcut; \
                 removing it from the installed apps keeps your IDEs and settings.",
    })
}

pub(crate) fn with_preview(previews: &serde_json::Value, entry: serde_json::Value) -> serde_json::Value {
    let same =
        |other: &serde_json::Value| other["product"] == entry["product"] && other["platform"] == entry["platform"];
    let mut list: Vec<serde_json::Value> =
        previews["previews"].as_array().into_iter().flatten().filter(|other| !same(other)).cloned().collect();
    list.push(entry);
    serde_json::json!({ "previews": list })
}

fn preview_command(version: &str, sha256_file: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(sha256_file).map_err(|error| format!("{}: {error}", sha256_file.display()))?;
    let mut words = text.split_whitespace();
    let (Some(digest), Some(name)) = (words.next(), words.next()) else {
        return Err(format!("{}: expected `<sha256>  <file>`", sha256_file.display()));
    };
    if name != installer_name(version) {
        return Err(format!("{} is of {name}, not of {}", sha256_file.display(), installer_name(version)));
    }
    let entry = preview_entry(version, digest);
    if let Some(problem) = preview_problem(&entry) {
        return Err(problem);
    }
    let current: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(PREVIEWS).map_err(|error| format!("{PREVIEWS}: {error}"))?)
            .map_err(|error| format!("{PREVIEWS}: {error}"))?;
    let updated = with_preview(&current, entry);
    let mut text = serde_json::to_string_pretty(&updated).map_err(|error| error.to_string())?;
    text.push('\n');
    std::fs::write(PREVIEWS, text).map_err(|error| format!("{PREVIEWS}: {error}"))?;
    println!("{PREVIEWS} now offers Zen Toolbox {version}'s installer on the Windows pane.");
    Ok(())
}

pub(crate) fn preview_problem(entry: &serde_json::Value) -> Option<String> {
    let text = |name: &str| entry[name].as_str().unwrap_or_default();
    let version = text("version");
    let file = text("file");
    let problems = [
        (text("product") != "toolbox", "only Zen Toolbox has previews"),
        (!["macos-aarch64", "linux-x86_64", "windows-x86_64"].contains(&text("platform")), "a known platform"),
        (semver::Version::parse(version).is_err(), "a version"),
        (!file.contains(version) || file.contains('/'), "a file name with the version"),
        (
            text("url")
                != format!("https://github.com/ifZenElse-team/zen-ide/releases/download/{}/{file}", text("tag")),
            "the asset of a pre-release of this repository",
        ),
        (text("tag").starts_with('v'), "a tag outside the release tags v*"),
        (text("sha256").len() != 64 || !text("sha256").chars().all(|c| c.is_ascii_hexdigit()), "a SHA-256"),
        (!text("label").contains("preview") || !text("label").contains("unsigned"), "says preview and unsigned"),
    ];
    problems.iter().find(|(wrong, _)| *wrong).map(|(_, what)| format!("the entry needs {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_entry_is_written_for_the_website_and_replaces_the_one_before() {
        let digest = "f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173";
        let entry = preview_entry("0.3.18", digest);
        assert_eq!(preview_problem(&entry), None);
        assert_eq!(
            entry["url"],
            "https://github.com/ifZenElse-team/zen-ide/releases/download/toolbox-windows-preview-0.3.18/Zen-Toolbox-0.3.18-windows-x86_64.msi"
        );
        let once = with_preview(&serde_json::json!({"previews": []}), entry);
        let twice = with_preview(&once, preview_entry("0.3.19", digest));
        let list = twice["previews"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["version"], "0.3.19");
    }

    #[test]
    fn component_guids_are_stable_and_distinct() {
        assert_eq!(guid("folder/bin"), guid("folder/bin"));
        assert_ne!(guid("folder/bin"), guid("folder/Licenses"));
        let text = guid("folder/bin");
        assert_eq!(text.len(), 36);
        assert_eq!(&text[14..15], "5");
        assert!(text.chars().all(|c| c == '-' || (c.is_ascii_hexdigit() && !c.is_ascii_lowercase())));
    }

    #[test]
    fn the_installer_source_installs_per_user_with_a_shortcut_and_registry_key_paths() {
        let dir = tempfile::tempdir().unwrap();
        let layout = dir.path().join(PRODUCT);
        std::fs::create_dir_all(layout.join("bin")).unwrap();
        std::fs::create_dir_all(layout.join("Licenses/fonts")).unwrap();
        std::fs::write(layout.join("bin/zen-toolbox.exe"), "exe").unwrap();
        std::fs::write(layout.join("Licenses/LICENSE-MIT"), "mit").unwrap();
        std::fs::write(layout.join("Licenses/fonts/OFL-Inter.txt"), "ofl").unwrap();
        let source = wxs("0.3.18", Path::new("icon.ico"), &layout).unwrap();
        assert!(source.contains("Scope=\"perUser\""));
        assert!(source.contains(&format!("UpgradeCode=\"{{{UPGRADE_CODE}}}\"")));
        assert!(source.contains("Manufacturer=\"ifzenelse\" Version=\"0.3.18\""));
        assert!(source.contains("<StandardDirectory Id=\"LocalAppDataFolder\">"));
        assert!(!source.contains("ProgramFiles"), "never a folder that needs an administrator");
        assert!(source.contains("<MajorUpgrade "));
        assert!(source.contains("Target=\"[#ZenToolboxExe]\""));
        assert!(source.contains("<Directory Id=\"D_Licenses_fonts\" Name=\"fonts\">"));
        assert_eq!(source.matches("<Component ").count(), 6, "Programs, the shortcut and four folders");
        assert_eq!(source.matches("KeyPath=\"yes\"").count(), 6, "every component is keyed by a value under HKCU");
        assert_eq!(source.matches("<RemoveFolder ").count(), 5);
        assert_eq!(source.matches("<ComponentRef ").count(), 6);
        for leftover in LEFTOVERS {
            assert!(source.contains(&format!("Name=\"{leftover}\" On=\"uninstall\"")), "{leftover}");
        }
        assert!(!source.contains("Launch") && !source.contains("\\Run"), "nothing starts with Windows");
        std::fs::remove_file(layout.join("bin/zen-toolbox.exe")).unwrap();
        assert!(wxs("0.3.18", Path::new("icon.ico"), &layout).is_err());
    }

    #[test]
    fn the_version_is_the_newest_stable_toolbox_for_windows() {
        let manifest = serde_json::json!({"products": [
            {"id": "gogarden", "releases": [{"version": "9.0.0", "channel": "stable", "artifacts": [{"platform": "windows-x86_64"}]}]},
            {"id": "toolbox", "releases": [
                {"version": "0.3.9", "channel": "stable", "artifacts": [{"platform": "windows-x86_64"}]},
                {"version": "0.3.18", "channel": "stable", "artifacts": [{"platform": "windows-x86_64"}]},
                {"version": "0.3.19", "channel": "stable", "artifacts": [{"platform": "macos-aarch64"}]},
                {"version": "0.4.0", "channel": "beta", "artifacts": [{"platform": "windows-x86_64"}]}
            ]}
        ]});
        assert_eq!(newest_toolbox(&manifest).as_deref(), Some("0.3.18"));
        assert_eq!(newest_toolbox(&serde_json::json!({"products": []})), None);
    }

    #[test]
    fn an_installer_version_has_three_small_numbers() {
        assert_eq!(msi_version_problem("0.3.18"), None);
        assert!(msi_version_problem("0.3.18-rc.1").is_some());
        assert!(msi_version_problem("256.0.0").is_some());
        assert!(msi_version_problem("26.11").is_some());
        assert_eq!(installer_name("0.3.18"), "Zen-Toolbox-0.3.18-windows-x86_64.msi");
    }

    #[test]
    fn the_sid_is_read_from_whoami() {
        assert_eq!(sid_of("\"runner\\runneradmin\",\"S-1-5-21-1-2-3-500\"\r\n").as_deref(), Some("S-1-5-21-1-2-3-500"));
        assert_eq!(sid_of("ERROR"), None);
    }

    #[test]
    fn the_uninstall_entries_are_read_from_reg_query() {
        let output = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{ABC}\r\n    \
                      DisplayName    REG_SZ    Zen Toolbox\r\n    DisplayVersion    REG_SZ    0.3.18\r\n    \
                      Publisher    REG_SZ    ifzenelse\r\n\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Other\r\n    \
                      DisplayName    REG_SZ    Other app\r\n";
        let entries = parse_reg_query(output);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].value("DisplayVersion"), Some("0.3.18"));
        assert_eq!(entries[0].value("Publisher"), Some("ifzenelse"));
        assert_eq!(entries[1].value("DisplayName"), Some("Other app"));
    }
}
