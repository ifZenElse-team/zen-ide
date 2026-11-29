use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR, Path, PathBuf, is_separator};

pub fn home_dir() -> Option<PathBuf> {
    home_dir_from(|name| std::env::var_os(name), cfg!(windows)).or_else(std::env::home_dir)
}

pub fn home_dir_from(var: impl Fn(&str) -> Option<OsString>, windows: bool) -> Option<PathBuf> {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    if !windows {
        return set("HOME").map(PathBuf::from);
    }
    set("USERPROFILE").map(PathBuf::from).or_else(|| {
        let mut drive = set("HOMEDRIVE")?;
        drive.push(set("HOMEPATH")?);
        Some(PathBuf::from(drive))
    })
}

pub fn expand_home(text: &str) -> PathBuf {
    expand_home_in(text, home_dir().as_deref())
}

pub fn expand_home_in(text: &str, home: Option<&Path>) -> PathBuf {
    let Some(home) = home else { return PathBuf::from(text) };
    match text.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with(is_separator) => home.join(rest.trim_start_matches(is_separator)),
        _ => PathBuf::from(text),
    }
}

pub fn with_tilde(path: &Path) -> String {
    with_tilde_in(path, home_dir().as_deref())
}

pub fn with_tilde_in(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => path.display().to_string(),
    }
}
