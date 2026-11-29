use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};

pub const SESSION_HELPER: &str = "ZEN_SESSION_HELPER";

static SERVED: AtomicBool = AtomicBool::new(false);

static FELL_BACK: AtomicBool = AtomicBool::new(false);

pub fn session_helper_main(args: &[OsString]) -> Option<i32> {
    if cfg!(unix) && std::env::var_os(SESSION_HELPER).is_some() {
        return Some(run_in_own_session(args));
    }
    SERVED.store(true, Ordering::SeqCst);
    None
}

#[cfg(unix)]
fn run_in_own_session(args: &[OsString]) -> i32 {
    use std::os::unix::process::CommandExt;
    let Some((program, args)) = args.split_first() else { return 2 };
    if rustix::process::setsid().is_err() {
        return 126;
    }
    let _ = Command::new(program).args(args).env_remove(SESSION_HELPER).exec();
    127
}

#[cfg(not(unix))]
fn run_in_own_session(_args: &[OsString]) -> i32 {
    2
}

fn fell_back(error: &io::Error) {
    if !FELL_BACK.swap(true, Ordering::SeqCst) {
        log::warn!("the session helper did not start ({error}); the login shell starts in the IDE's own session");
    }
}

pub fn session_helper() -> Option<PathBuf> {
    if !cfg!(unix) || !SERVED.load(Ordering::SeqCst) {
        return None;
    }
    std::env::current_exe().map_err(|error| fell_back(&error)).ok()
}

pub fn spawn_in_own_session(
    helper: Option<&Path>,
    program: &Path,
    configure: impl Fn(&mut Command),
) -> io::Result<Child> {
    if let Some(helper) = helper {
        let mut command = Command::new(helper);
        command.arg(program);
        configure(&mut command);
        match command.env(SESSION_HELPER, "1").spawn() {
            Ok(child) => return Ok(child),
            Err(error) => fell_back(&error),
        }
    }
    let mut command = Command::new(program);
    configure(&mut command);
    command.spawn()
}

pub fn spawn_shell(program: &Path, configure: impl Fn(&mut Command)) -> io::Result<Child> {
    spawn_in_own_session(session_helper().as_deref(), program, configure)
}
