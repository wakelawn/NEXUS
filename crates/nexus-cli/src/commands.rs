use nexus_ipc::unix::{connect, read_frame, runtime_path, write_frame};
use nexus_ipc::{Op, decode_response, request};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn dispatch(args: &[OsString]) -> Option<Result<ExitCode, String>> {
    let command = args.first()?.to_str()?;
    let rest = &args[1..];
    let result = match command {
        "start" if rest.is_empty() => start().map(|()| println!("NEXUS daemon is running")),
        "start" if matches!(rest, [flag] if flag == "--foreground") => nexus_daemon::serve(false),
        "__daemon" if rest.is_empty() => nexus_daemon::serve(true),
        "stop" if rest.is_empty() => stop(),
        "status" if rest.is_empty() => show(Op::Status, b""),
        "tasks" if rest.is_empty() => show(Op::Tasks, b""),
        "history" if rest.is_empty() => show(Op::History, b""),
        "history" if matches!(rest, [flag] if flag == "--clear") => show(Op::ClearHistory, b""),
        "doctor" if rest.is_empty() => {
            println!(
                "Platform: Linux · session {}",
                env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into())
            );
            println!(
                "Daemon: {}",
                query(Op::Status, b"").unwrap_or_else(|error| format!("unavailable ({error})"))
            );
            println!("Agent approvals: disabled");
            Ok(())
        }
        "agents" if rest.is_empty() => {
            println!(
                "Codex, Claude Code, Gemini CLI: terminal monitoring only (must be installed on PATH)\nApprovals remain in the agent terminal."
            );
            Ok(())
        }
        "permissions" if rest.is_empty() => {
            println!(
                "No real permission adapters are enabled. Use --scenario review for the mock workflow."
            );
            Ok(())
        }
        "agent" => return Some(launch_agent(rest).map_err(|error| error.to_string())),
        "task" => manual(rest),
        "run" => return Some(run_command(rest).map_err(|error| error.to_string())),
        "start" | "stop" | "status" | "tasks" | "history" | "doctor" | "agents" | "permissions" => {
            Err(io::Error::new(
                ErrorKind::InvalidInput,
                "unexpected command arguments",
            ))
        }
        _ => return None,
    };
    Some(
        result
            .map(|()| ExitCode::SUCCESS)
            .map_err(|error| error.to_string()),
    )
}

fn manual(args: &[OsString]) -> io::Result<()> {
    if let [command, option, name] = args
        && command == "create"
        && option == "--name"
    {
        start()?;
        return show(Op::Create, utf8(name)?.as_bytes());
    }
    if let [command, handle, option, progress] = args
        && command == "update"
        && option == "--progress"
    {
        return show(
            Op::Progress,
            format!("{} {}", utf8(handle)?, utf8(progress)?).as_bytes(),
        );
    }
    if let [command, handle] = args
        && command == "complete"
    {
        return show(Op::Complete, utf8(handle)?.as_bytes());
    }
    Err(io::Error::new(
        ErrorKind::InvalidInput,
        "use task create --name NAME, task update HANDLE --progress N, or task complete HANDLE",
    ))
}

fn utf8(arg: &OsString) -> io::Result<&str> {
    arg.to_str()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "expected UTF-8 value"))
}

fn query(op: Op, data: &[u8]) -> io::Result<String> {
    let stream = connect()?;
    write_frame(&stream, &request(op, data))?;
    decode_response(&read_frame(&stream, false)?).map(str::to_owned)
}

fn show(op: Op, data: &[u8]) -> io::Result<()> {
    let message = query(op, data)?;
    if !message.is_empty() {
        println!("{}", message.trim_end());
    }
    Ok(())
}

fn stop() -> io::Result<()> {
    let path = nexus_ipc::unix::socket_path(&runtime_path(false)?);
    let original = fs::symlink_metadata(&path)?;
    let reply = query(Op::Stop, b"")?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match fs::symlink_metadata(&path) {
            Ok(meta) if (meta.dev(), meta.ino()) != (original.dev(), original.ino()) => break,
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                "daemon did not remove its socket",
            ));
        }
        thread::sleep(Duration::from_millis(15));
    }
    println!("{reply}");
    Ok(())
}

fn start() -> io::Result<()> {
    runtime_path(true)?;
    match connect() {
        Ok(_) => return Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::ConnectionRefused
            ) => {}
        Err(error) => return Err(error),
    }
    let mut process = Command::new(env::current_exe()?)
        .arg("__daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if connect().is_ok() {
            return Ok(());
        }
        if process.try_wait()?.is_some() {
            // Another concurrent start may have acquired the lock.
            if connect().is_ok() {
                return Ok(());
            }
            return Err(io::Error::other(
                "daemon exited during startup; run nexus start --foreground for details",
            ));
        }
        if Instant::now() >= deadline {
            process.kill()?;
            process.wait()?;
            return Err(io::Error::new(ErrorKind::TimedOut, "daemon did not start"));
        }
        thread::sleep(Duration::from_millis(15));
    }
}

fn run_command(args: &[OsString]) -> io::Result<ExitCode> {
    let [flag, program, arguments @ ..] = args else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "use nexus run -- PROGRAM [ARG ...]",
        ));
    };
    if flag != "--" || program.is_empty() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "use nexus run -- PROGRAM [ARG ...]",
        ));
    }
    launch(program, arguments)
}

fn launch_agent(args: &[OsString]) -> io::Result<ExitCode> {
    if let [agent] = args
        && matches!(agent.to_str(), Some("codex" | "claude" | "gemini"))
    {
        return launch(agent, &[]);
    }
    Err(io::Error::new(
        ErrorKind::InvalidInput,
        "use nexus agent codex|claude|gemini",
    ))
}

fn launch(program: &OsString, arguments: &[OsString]) -> io::Result<ExitCode> {
    let name = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 80
                && name.trim() == *name
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        })
        .unwrap_or("Managed command");
    start()?;
    let stream = connect()?;
    write_frame(&stream, &request(Op::Track, name.as_bytes()))?;
    decode_response(&read_frame(&stream, false)?)?;

    // Launch exactly the user's argv, never a shell expansion. The daemon
    // receives a display name and PID, not arguments, environment or output.
    let mut child = match Command::new(program).args(arguments).spawn() {
        Ok(child) => child,
        Err(error) => {
            let code: i32 = if error.kind() == ErrorKind::NotFound {
                127
            } else {
                126
            };
            let _ = write_frame(&stream, &request(Op::Finish, &code.to_be_bytes()));
            let _ = read_frame(&stream, false);
            eprintln!("nexus: could not start command: {error}");
            return Ok(ExitCode::from(code as u8));
        }
    };
    let tracked = write_frame(&stream, &request(Op::Pid, &child.id().to_be_bytes()));
    let status = child.wait()?;
    let code = status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
        .clamp(0, 255);
    if let Err(error) = tracked.and_then(|()| {
        write_frame(&stream, &request(Op::Finish, &code.to_be_bytes()))?;
        let response = read_frame(&stream, false)?;
        decode_response(&response).map(|_| ())
    }) {
        eprintln!("nexus: could not record task exit status: {error}");
    }
    Ok(ExitCode::from(code as u8))
}

/// Subscribe to metadata only. Call on a background thread, never the UI loop.
pub fn watch(mut receive: impl FnMut(usize, &str, &str)) -> io::Result<()> {
    start()?;
    let stream = connect()?;
    write_frame(&stream, &request(Op::Watch, b""))?;
    let mut subscribed = false;
    loop {
        let bytes = read_frame(&stream, subscribed)?;
        subscribed = true;
        let message = decode_response(&bytes)?;
        let (count, details) = message
            .split_once('\n')
            .ok_or_else(|| nexus_ipc::invalid("missing task count"))?;
        let count = count
            .parse::<usize>()
            .map_err(|_| nexus_ipc::invalid("invalid task count"))?;
        let (active, history) = details
            .split_once("\n\n")
            .or_else(|| details.strip_prefix('\n').map(|history| ("", history)))
            .ok_or_else(|| nexus_ipc::invalid("missing task list separator"))?;
        receive(count, active, history);
    }
}
