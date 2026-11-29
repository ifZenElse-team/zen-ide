#![allow(clippy::print_stderr, reason = "a test without the standard harness reports on its own")]

use std::process::ExitCode;

#[cfg(unix)]
fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let Some(code) = zen_env::session_helper_main(&args) {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    unix::main()
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    ExitCode::SUCCESS
}

#[cfg(unix)]
mod unix {
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitCode, Stdio};
    use std::time::{Duration, Instant};

    use rustix::fs::{Mode, OFlags};
    use rustix::process::Pid;
    use rustix::pty::OpenptFlags;

    const ROLE: &str = "ZEN_ENV_TEST_ROLE";
    const TERMINAL: &str = "ZEN_ENV_TEST_TERMINAL";
    const SHELL: &str = "ZEN_ENV_TEST_SHELL";
    const STAND_IN: &str = "ZEN_ENV_TEST_STAND_IN";
    const GROUP: &str = "ZEN_ENV_TEST_GROUP";
    const WAIT: Duration = Duration::from_secs(30);

    type Check = fn() -> Result<(), String>;

    pub(super) fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.len() == 4 && args[..3] == ["-l", "-i", "-c"] {
            return stand_in(&args[3]);
        }
        let role = std::env::var(ROLE).unwrap_or_default();
        if !role.is_empty() {
            let result = if role == "owner" { owner() } else { reader() };
            return match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            };
        }
        let checks: [(&str, Check); 2] = [
            (
                "reading_the_environment_never_takes_the_terminal_from_the_program_that_owns_it",
                reading_the_environment_never_takes_the_terminal_from_the_program_that_owns_it,
            ),
            (
                "a_shell_read_in_its_own_session_still_ends_at_the_timeout",
                a_shell_read_in_its_own_session_still_ends_at_the_timeout,
            ),
        ];
        let mut failed = false;
        for (name, check) in checks {
            if !args.iter().filter(|arg| !arg.starts_with('-')).all(|filter| name.contains(filter.as_str())) {
                continue;
            }
            match check() {
                Ok(()) => eprintln!("test {name} ... ok"),
                Err(error) => {
                    eprintln!("test {name} ... FAILED\n{error}");
                    failed = true;
                }
            }
        }
        if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
    }

    fn reading_the_environment_never_takes_the_terminal_from_the_program_that_owns_it() -> Result<(), String> {
        let mut cases = vec![(current_exe()?, "takes", "foreground")];
        for real in ["/bin/zsh", "/bin/bash"] {
            if Path::new(real).exists() {
                for group in ["foreground", "background"] {
                    cases.push((PathBuf::from(real), "real", group));
                }
            }
        }
        let errors: Vec<String> = cases
            .into_iter()
            .filter_map(|(shell, stand_in, group)| {
                run_owner(&shell, stand_in, group)
                    .err()
                    .map(|error| format!("{} read in the {group}: {error}", shell.display()))
            })
            .collect();
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }

    fn a_shell_read_in_its_own_session_still_ends_at_the_timeout() -> Result<(), String> {
        run_owner(&current_exe()?, "hangs", "foreground")
    }

    fn current_exe() -> Result<PathBuf, String> {
        std::env::current_exe().map_err(|error| error.to_string())
    }

    fn finish(mut child: std::process::Child, what: &str) -> Result<(), String> {
        let started = Instant::now();
        while child.try_wait().map_err(|error| error.to_string())?.is_none() {
            if started.elapsed() > WAIT {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the {what} never ended"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().map_err(|error| error.to_string())?;
        if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()) }
    }

    fn run_owner(shell: &Path, stand_in: &str, group: &str) -> Result<(), String> {
        let controller =
            rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).map_err(|error| error.to_string())?;
        rustix::pty::grantpt(&controller).map_err(|error| error.to_string())?;
        rustix::pty::unlockpt(&controller).map_err(|error| error.to_string())?;
        let terminal = rustix::pty::ptsname(&controller, Vec::new()).map_err(|error| error.to_string())?;
        let terminal = terminal.into_string().map_err(|error| error.to_string())?;
        let owner = Command::new(current_exe()?)
            .env(ROLE, "owner")
            .env(TERMINAL, &terminal)
            .env(SHELL, shell)
            .env(STAND_IN, stand_in)
            .env(GROUP, group)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        let result = finish(owner, "program that owns the terminal");
        drop(controller);
        result
    }

    fn owner() -> Result<(), String> {
        let terminal = std::env::var_os(TERMINAL).ok_or("no terminal")?;
        rustix::process::setsid().map_err(|error| format!("setsid: {error}"))?;
        let terminal = rustix::fs::open(Path::new(&terminal), OFlags::RDWR, Mode::empty())
            .map_err(|error| format!("open the terminal: {error}"))?;
        rustix::process::ioctl_tiocsctty(&terminal).map_err(|error| format!("take the terminal: {error}"))?;
        let before = rustix::termios::tcgetpgrp(&terminal).map_err(|error| error.to_string())?;
        if before != rustix::process::getpgrp() {
            return Err(format!("the owner is not in the foreground: {before:?}"));
        }
        let read = if std::env::var_os(GROUP).is_some_and(|group| group == "background") {
            let child = Command::new(current_exe()?)
                .env(ROLE, "reader")
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|error| error.to_string())?;
            finish(child, "reader in its own process group")
        } else {
            reader()
        };
        let after = rustix::termios::tcgetpgrp(&terminal);
        if after.as_ref().ok() != Some(&before) {
            return Err(format!("the terminal's foreground group was {before:?} and is {after:?} after the read"));
        }
        read
    }

    fn reader() -> Result<(), String> {
        let shell = PathBuf::from(std::env::var_os(SHELL).ok_or("no shell")?);
        let stand_in = std::env::var(STAND_IN).unwrap_or_default();
        let home = tempfile::tempdir().map_err(|error| error.to_string())?;
        for profile in [".zprofile", ".bash_profile"] {
            std::fs::write(home.path().join(profile), "export FROM_PROFILE=yes\n")
                .map_err(|error| error.to_string())?;
        }
        let timeout = if stand_in == "hangs" { Duration::from_millis(1500) } else { zen_env::TIMEOUT };
        let read = zen_env::read(&shell, home.path(), timeout);
        match stand_in.as_str() {
            "hangs" => {
                let error = read.err().ok_or("a shell that hangs gave an environment")?;
                if !error.contains("did not answer") {
                    return Err(error);
                }
                let pid =
                    std::fs::read_to_string(home.path().join("pid")).map_err(|error| format!("no pid: {error}"))?;
                let pid = pid.trim().parse::<i32>().ok().and_then(Pid::from_raw).ok_or("a bad pid")?;
                if rustix::process::test_kill_process(pid).is_ok() {
                    return Err(format!("the shell {pid:?} still runs after the timeout"));
                }
            }
            "takes" => {
                let environment = read?;
                if environment.get("FROM_STAND_IN") != Some("yes") {
                    return Err(format!("the read lost the shell's variables: {:?}", environment.variables));
                }
            }
            _ => {
                let environment = read?;
                if environment.get("FROM_PROFILE") != Some("yes") {
                    return Err(format!("the read lost the profile's variables: {:?}", environment.variables));
                }
            }
        }
        Ok(())
    }

    fn stand_in(script: &str) -> ExitCode {
        if std::env::var_os(STAND_IN).is_some_and(|stand_in| stand_in == "hangs") {
            let _ = std::fs::write("pid", std::process::id().to_string());
            std::thread::sleep(Duration::from_secs(60));
            return ExitCode::FAILURE;
        }
        if let Ok(tty) = rustix::fs::open("/dev/tty", OFlags::RDWR | OFlags::NOCTTY, Mode::empty()) {
            let holder = Command::new("/bin/sleep")
                .arg("30")
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut holder) = holder {
                let _ = rustix::termios::tcsetpgrp(&tty, Pid::from_child(&holder));
                let _ = holder.kill();
                let _ = holder.wait();
            }
        }
        let status = Command::new("/bin/sh").arg("-c").arg(script).env("FROM_STAND_IN", "yes").status();
        if status.is_ok_and(|status| status.success()) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }
}
