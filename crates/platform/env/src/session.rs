use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

pub const SESSION_HELPER: &str = "ZEN_SESSION_HELPER";

static SERVED: AtomicBool = AtomicBool::new(false);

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

pub fn in_own_session(program: &Path) -> Command {
    if cfg!(unix)
        && SERVED.load(Ordering::SeqCst)
        && let Ok(helper) = std::env::current_exe()
    {
        let mut command = Command::new(helper);
        command.arg(program).env(SESSION_HELPER, "1");
        return command;
    }
    Command::new(program)
}
