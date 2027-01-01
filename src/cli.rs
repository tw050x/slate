//! The `slate` command, for programs in a pane: it asks the slate they run in to do something.
//!
//! It is the app itself, found through a link in the app that is on the path of every pane. Each
//! slate listens on a socket of its own, in a folder only its user can get into.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process;
use std::thread;
use std::time::Duration;

use winit::event_loop::EventLoopProxy;

use crate::layout::PaneId;
use crate::pane::{Happened, PaneEvent};
use crate::status::{self, State};

const SOCKET: &str = "SLATE_SOCKET";
const PANE: &str = "SLATE_PANE";
/// The longest a request can be.
const LONGEST: u64 = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(2);

/// What the command exits with.
pub const OK: u8 = 0;
pub const FAILED: u8 = 1;
/// A pane that was waited for needs the user.
pub const NEEDS_USER: u8 = 2;

const HELP: &str = "\
slate open \"cargo test\"         run it in a new column, and print its number
slate list                      every column: number, state, program, folder
slate wait 2                    until column 2 is done, or needs you (exits with 2)
slate status blocked \"Deploy?\"  say what this column is doing:
                                idle, working, done, blocked, error or clear
";

#[derive(Debug, PartialEq)]
pub enum Command {
    Open(String),
    List,
    /// The place of a pane in the strip, from 0.
    Wait(usize),
    Status(status::Message),
}

/// A command from a pane, and where its answer goes.
#[derive(Debug)]
pub struct Request {
    pub folder: PathBuf,
    pub command: Result<Command, String>,
    pub answer: Answer,
}

#[derive(Debug)]
pub struct Answer(UnixStream);

impl Answer {
    pub fn send(mut self, code: u8, text: &str) {
        // Only fails when whoever asked is gone.
        let _ = self.0.write_all(&[&[code], text.as_bytes()].concat());
    }
}

/// Run as the command rather than the app, if that is how this was started. Returns what to exit
/// with.
pub fn run() -> Option<u8> {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let exe = env::current_exe().ok()?;
    let linked = exe.parent().is_some_and(|folder| folder.ends_with("bin"));
    if !linked && arguments.is_empty() {
        return None;
    }
    let help = ["help", "-h", "--help"];
    if arguments
        .first()
        .is_none_or(|first| help.iter().any(|help| first == help))
    {
        print!("{HELP}");
        return Some(OK);
    }
    Some(match ask(&arguments) {
        Ok((code, text)) if code == FAILED => {
            eprintln!("slate: {text}");
            code
        }
        Ok((code, text)) => {
            if !text.is_empty() {
                // Fails when nobody is reading, and then there is nobody to tell.
                let _ = writeln!(io::stdout(), "{text}");
            }
            code
        }
        Err(error) => {
            eprintln!("slate: {error}");
            FAILED
        }
    })
}

fn ask(arguments: &[OsString]) -> Result<(u8, String), String> {
    let (Some(socket), Some(pane)) = (env::var_os(SOCKET), env::var_os(PANE)) else {
        return Err("this only works in a column of slate".into());
    };
    let gone = |_| "the slate this ran in is gone".to_string();
    let mut stream = UnixStream::connect(socket).map_err(|error| match error.kind() {
        io::ErrorKind::PermissionDenied => "not allowed to talk to slate from here".into(),
        _ => gone(error),
    })?;
    let folder = env::current_dir().unwrap_or_default().into_os_string();
    let parts: Vec<&[u8]> = [&pane, &folder]
        .into_iter()
        .chain(arguments)
        .map(|part| part.as_encoded_bytes())
        .collect();
    // Arguments and paths can't contain this.
    stream.write_all(&parts.join(&0)).map_err(gone)?;
    stream.shutdown(Shutdown::Write).map_err(gone)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(gone)?;
    let (code, text) = answer.split_first().ok_or("slate gave no answer")?;
    Ok((*code, String::from_utf8_lossy(text).into_owned()))
}

/// Listen for commands. Returns the socket, or nothing if that isn't possible and there is no
/// command.
pub fn listen(proxy: EventLoopProxy<PaneEvent>) -> Option<PathBuf> {
    let folder = env::temp_dir();
    remove_leftovers(&folder);
    let socket = folder.join(format!("slate-{}.sock", process::id()));
    let listener = UnixListener::bind(&socket)
        .inspect_err(|error| eprintln!("slate: no slate command: {error}"))
        .ok()?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Some((pane, request)) = receive(stream) {
                let event = Happened::Asked(request);
                if proxy.send_event(PaneEvent { pane, event }).is_err() {
                    return;
                }
            }
        }
    });
    Some(socket)
}

/// Sockets stay behind when slate quits.
fn remove_leftovers(folder: &Path) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let ours = name.to_str().is_some_and(|name| {
            let pid = name
                .strip_prefix("slate-")
                .and_then(|n| n.strip_suffix(".sock"));
            pid.is_some_and(|pid| pid.parse::<u32>().is_ok())
        });
        if ours && UnixStream::connect(file.path()).is_err() {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn receive(stream: UnixStream) -> Option<(PaneId, Request)> {
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let mut request = Vec::new();
    (&stream).take(LONGEST).read_to_end(&mut request).ok()?;
    let request = String::from_utf8_lossy(&request);
    let mut parts = request.split('\0');
    let (pane, folder) = (parts.next()?.parse().ok()?, parts.next()?.into());
    let arguments: Vec<&str> = parts.collect();
    let request = Request {
        folder,
        command: parse(&arguments),
        answer: Answer(stream),
    };
    Some((pane, request))
}

fn parse(arguments: &[&str]) -> Result<Command, String> {
    match arguments {
        ["open", command @ ..] if command.iter().any(|part| !part.trim().is_empty()) => {
            Ok(Command::Open(command.join(" ")))
        }
        ["open", ..] => Err("open what? Such as: slate open \"cargo test\"".into()),
        ["list"] => Ok(Command::List),
        ["wait", number] => match number.parse::<usize>() {
            Ok(number) if number > 0 => Ok(Command::Wait(number - 1)),
            _ => Err(format!("{number} isn't the number of a column")),
        },
        ["wait"] => Err("wait for which column? slate list has their numbers".into()),
        ["status", state, message @ ..] => {
            let id = status::SCRIPT.to_string();
            if *state == "clear" {
                return Ok(Command::Status(status::Message::Clear(id)));
            }
            let state = State::named(state).ok_or_else(|| {
                format!("{state} isn't one of idle, working, done, blocked, error or clear")
            })?;
            let message = status::readable(&message.join(" "));
            Ok(Command::Status(status::Message::Report(id, state, message)))
        }
        ["status"] => Err("what is the status? Such as: slate status working".into()),
        _ => Err("there is no such command. slate help has all of them".into()),
    }
}

/// Environment variables with which the command in a pane finds its way back.
pub fn environment(pane: PaneId, socket: Option<&Path>) -> Vec<(String, String)> {
    let Some(socket) = socket else {
        return Vec::new();
    };
    let mut variables = vec![
        (SOCKET.into(), socket.to_string_lossy().into_owned()),
        (PANE.into(), pane.to_string()),
    ];
    if let Some(bin) = bin() {
        let path = env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
        variables.push(("PATH".into(), format!("{bin}:{path}")));
        // For when the user's own files set the path from nothing.
        variables.push(("SLATE_BIN".into(), bin));
    }
    variables
}

/// The folder in the app with the link.
fn bin() -> Option<String> {
    let bin = env::current_exe()
        .ok()?
        .parent()?
        .with_file_name("Resources")
        .join("bin");
    bin.join("slate")
        .exists()
        .then(|| bin.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        assert_eq!(
            parse(&["open", "cargo test"]),
            Ok(Command::Open("cargo test".into()))
        );
        assert_eq!(
            parse(&["open", "cargo", "test"]),
            Ok(Command::Open("cargo test".into()))
        );
        assert_eq!(parse(&["list"]), Ok(Command::List));
        assert_eq!(parse(&["wait", "2"]), Ok(Command::Wait(1)));
        let report = |state, text: Option<&str>| {
            let text = text.map(String::from);
            Ok(Command::Status(status::Message::Report(
                status::SCRIPT.into(),
                state,
                text,
            )))
        };
        assert_eq!(
            parse(&["status", "blocked", "Deploy?"]),
            report(State::Blocked, Some("Deploy?"))
        );
        assert_eq!(parse(&["status", "working"]), report(State::Working, None));
        let clear = Ok(Command::Status(status::Message::Clear(
            status::SCRIPT.into(),
        )));
        assert_eq!(parse(&["status", "clear"]), clear);
    }

    #[test]
    fn mistakes() {
        for wrong in [
            &[][..],
            &["open"],
            &["open", " "],
            &["wait"],
            &["wait", "0"],
            &["wait", "two"],
            &["wait", "1", "2"],
            &["status"],
            &["status", "asleep"],
            &["send", "2", "hi"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
