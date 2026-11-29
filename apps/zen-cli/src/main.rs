use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(code) = zen_env::session_helper_main(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    zen_cli::set_language(std::env::var(zen_cli::LANGUAGE_ENV).ok().as_deref());
    let code = zen_cli::run(
        std::env::args_os(),
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    ExitCode::from(code)
}
