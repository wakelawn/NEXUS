#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod animations;
#[cfg(target_os = "linux")]
mod island;
#[cfg(target_os = "linux")]
mod live;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod options;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    let args: Vec<_> = std::env::args_os().skip(1).collect();

    #[cfg(target_os = "linux")]
    if let Some(result) = nexus_cli::dispatch(&args) {
        return report(result);
    }

    report(
        options::Options::parse(args.into_iter()).and_then(|options| {
            if let Some(options) = options {
                #[cfg(target_os = "linux")]
                island::run(options)?;
                #[cfg(target_os = "windows")]
                windows::run(options)?;
            }
            Ok(ExitCode::SUCCESS)
        }),
    )
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn report(result: Result<std::process::ExitCode, String>) -> std::process::ExitCode {
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("nexus: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn main() -> std::process::ExitCode {
    eprintln!("nexus: no native backend for this platform");
    std::process::ExitCode::FAILURE
}
