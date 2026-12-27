use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: agent-engine <folder for the socket>");
        return ExitCode::from(2);
    };
    // Closing the terminal or app that started the engine must not end it.
    unsafe {
        libc::setsid();
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    match agent_engine::server::run(&folder) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("an engine is already running for this folder");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("engine failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}
