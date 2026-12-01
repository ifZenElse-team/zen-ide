use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cross::Product;

pub(crate) const FOLDER: &str = "windows-start";

pub(crate) const LIMIT: Duration = Duration::from_secs(300);

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(crate) fn folder() -> Result<PathBuf, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    Ok(crate::bench::target_dir(&cargo)?.join(FOLDER))
}

pub(crate) fn check_program(bytes: &[u8], version: &str) -> Result<Vec<String>, String> {
    let image = crate::pe::Image::parse(bytes)?;
    let imports = image.imports()?;
    let problems: Vec<String> = [
        crate::pe::runtime_problem(&imports),
        crate::pe::resource_problem(&image.resource_types()?),
        crate::pe::version_problem(bytes, version, zen_windows_resource::COMPANY),
    ]
    .into_iter()
    .flatten()
    .collect();
    if problems.is_empty() { Ok(imports) } else { Err(problems.join("; ")) }
}

pub(crate) fn environment(product: &Product, data: &Path, screenshot: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut variables = vec![
        ("ZEN_DATA_DIR", data.to_owned()),
        ("ZEN_UI_SCREENSHOT", screenshot.to_owned()),
        ("ZEN_UI_SCREENSHOT_DELAY", PathBuf::from("6")),
    ];
    if product.id != "toolbox" {
        variables.push(("ZEN_RELEASES", PathBuf::from("none")));
        variables.push(("ZEN_PLUGINS_CATALOG", PathBuf::from("none")));
    }
    variables
}

pub(crate) fn screenshot_problem(bytes: Option<&[u8]>) -> Option<&'static str> {
    match bytes {
        None => Some("it wrote no screenshot of its window"),
        Some(bytes) if !bytes.starts_with(PNG) => Some("its screenshot is not a PNG image"),
        Some(_) => None,
    }
}

pub(crate) fn accept(product: &Product, version: &str, exe: &Path) -> Result<(), String> {
    let refused = |problem: String| format!("{} for Windows is refused: {problem}; nothing was recorded", product.name);
    let bytes = std::fs::read(exe).map_err(|error| format!("{}: {error}", exe.display()))?;
    let imports = check_program(&bytes, version).map_err(refused)?;
    println!(
        "==> {} ({} bytes) loads only {}; it carries its icon and its version {version}",
        exe.display(),
        bytes.len(),
        imports.join(", ")
    );
    let folder = folder()?;
    let data = folder.join(format!("{}-data", product.id));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).map_err(|error| format!("{}: {error}", data.display()))?;
    let screenshot = folder.join(format!("{}-{version}.png", product.id));
    let _ = std::fs::remove_file(&screenshot);
    let log = folder.join(format!("{}-{version}.txt", product.id));
    let output = std::fs::File::create(&log).map_err(|error| format!("{}: {error}", log.display()))?;
    let errors = output.try_clone().map_err(|error| error.to_string())?;
    println!("==> Starting {} with a throwaway data folder, until it draws its window", exe.display());
    let mut start = Command::new(exe);
    start
        .current_dir(&folder)
        .env_remove("ZEN_AUTOMATION")
        .env_remove("ZEN_HANDOFF_ONLY")
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors);
    for (name, value) in environment(product, &data, &screenshot) {
        start.env(name, value);
    }
    let started = Instant::now();
    let mut child = start.spawn().map_err(|error| refused(format!("it does not start: {error}")))?;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(refused(format!("it did not draw its window in {} s ({})", LIMIT.as_secs(), log.display())));
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let seconds = started.elapsed().as_secs();
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    if !said.trim().is_empty() {
        println!("{}", said.trim_end());
    }
    if !status.success() {
        return Err(refused(format!("it exited with {status} after {seconds} s")));
    }
    let shot = std::fs::read(&screenshot).ok();
    if let Some(problem) = screenshot_problem(shot.as_deref()) {
        return Err(refused(problem.to_owned()));
    }
    println!(
        "==> It drew its window and exited cleanly after {seconds} s: {} ({} bytes)",
        screenshot.display(),
        shot.map_or(0, |shot| shot.len())
    );
    let _ = std::fs::remove_dir_all(&data);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ide_starts_offline_with_a_throwaway_data_folder_and_zen_toolbox_as_people_start_it() {
        let ide = crate::cross::product("gogarden").unwrap();
        let names = |product: &Product| -> Vec<&str> {
            environment(product, Path::new("d"), Path::new("s.png")).into_iter().map(|(name, _)| name).collect()
        };
        assert_eq!(
            names(&ide),
            ["ZEN_DATA_DIR", "ZEN_UI_SCREENSHOT", "ZEN_UI_SCREENSHOT_DELAY", "ZEN_RELEASES", "ZEN_PLUGINS_CATALOG"]
        );
        let toolbox = crate::cross::product("toolbox").unwrap();
        assert_eq!(names(&toolbox), ["ZEN_DATA_DIR", "ZEN_UI_SCREENSHOT", "ZEN_UI_SCREENSHOT_DELAY"]);
        let environment = environment(&ide, Path::new("d"), Path::new("s.png"));
        assert_eq!(environment[0].1, Path::new("d"), "never the person's data folder");
    }

    #[test]
    fn a_start_counts_only_with_a_png_of_the_window() {
        assert_eq!(screenshot_problem(None), Some("it wrote no screenshot of its window"));
        assert_eq!(screenshot_problem(Some(b"GIF89a")), Some("its screenshot is not a PNG image"));
        assert_eq!(screenshot_problem(Some(b"\x89PNG\r\n\x1a\n....")), None);
    }

    #[test]
    fn a_program_is_checked_before_it_is_started() {
        assert!(check_program(b"\x7fELF", "26.11.12").unwrap_err().contains("not a Windows program"));
    }
}
