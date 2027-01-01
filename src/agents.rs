//! Recognises the AI agents that run in a terminal, and whether they are working.

use std::path::Path;
use std::ptr::null_mut;

use crate::activity::Said;
use crate::theme::{AGENTS, Agent};

/// The agent that a process is, if it is one.
pub fn identify(pid: libc::pid_t) -> Option<&'static Agent> {
    find(&process_name(pid), &process_arguments(pid))
}

fn find(name: &str, arguments: &[String]) -> Option<&'static Agent> {
    let named = |name: &str| AGENTS.iter().find(|agent| agent.command == name);
    let started_as = file_name(arguments.first().map_or("", |path| path));
    named(name).or_else(|| named(started_as)).or_else(|| {
        // Scripts run as their interpreter, followed by any options for it and then the script.
        let interpreter = started_as.to_lowercase();
        if !["node", "bun", "deno", "python"]
            .iter()
            .any(|known| interpreter.starts_with(known))
        {
            return None;
        }
        let script = arguments.iter().skip(1).find(|arg| !arg.starts_with('-'))?;
        let script = file_name(script);
        named(script.split_once('.').map_or(script, |(stem, _)| stem))
    })
}

/// What an agent that doesn't tell the terminal says elsewhere. Claude keeps a small file for each
/// session. That isn't a documented feature, so this has to cope with it changing or going away.
pub fn says(agent: &Agent, pid: libc::pid_t) -> Option<Said> {
    if agent.command != "claude" {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    let file = Path::new(&home).join(format!(".claude/sessions/{pid}.json"));
    Some(match status(&std::fs::read_to_string(file).ok()?)? {
        "busy" => Said::Working,
        "waiting" => Said::Waiting,
        _ => Said::Stopped,
    })
}

/// The status in a session file. Quotes within other values are escaped, so they can't be mistaken
/// for it.
fn status(session: &str) -> Option<&str> {
    let (_, rest) = session.split_once("\"status\"")?;
    let value = rest.trim_start().strip_prefix(':')?.trim_start();
    Some(value.strip_prefix('"')?.split_once('"')?.0)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn process_name(pid: libc::pid_t) -> String {
    let mut name = vec![0; 64];
    // SAFETY: the buffer is valid for the length given.
    let length = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
    name.truncate(length.max(0) as usize);
    String::from_utf8_lossy(&name).into_owned()
}

/// What a process was started with, its own name first. Empty if that can't be read.
fn process_arguments(pid: libc::pid_t) -> Vec<String> {
    let mut query = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut read = |buffer: *mut u8, size: &mut usize| {
        let length = query.len() as u32;
        // SAFETY: `buffer` is null, which asks for the size, or valid for `size` bytes.
        unsafe {
            libc::sysctl(
                query.as_mut_ptr(),
                length,
                buffer.cast(),
                size,
                null_mut(),
                0,
            ) == 0
        }
    };
    let mut size = 0;
    if !read(null_mut(), &mut size) {
        return Vec::new();
    }
    let mut buffer = vec![0; size];
    if !read(buffer.as_mut_ptr(), &mut size) {
        return Vec::new();
    }
    buffer.truncate(size);
    parse_arguments(&buffer).unwrap_or_default()
}

/// The kernel gives the number of arguments, the program's path, some padding and then the
/// arguments, followed by the environment.
fn parse_arguments(buffer: &[u8]) -> Option<Vec<String>> {
    let (count, rest) = buffer.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_end = rest.iter().position(|byte| *byte == 0)?;
    let rest = &rest[path_end..];
    let start = rest.iter().position(|byte| *byte != 0)?;
    let arguments = rest[start..].split(|byte| *byte == 0).take(count);
    Some(
        arguments
            .map(|argument| String::from_utf8_lossy(argument).into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(name: &str, arguments: &[&str]) -> Option<&'static str> {
        let arguments: Vec<String> = arguments.iter().map(|arg| arg.to_string()).collect();
        find(name, &arguments).map(|agent| agent.command)
    }

    #[test]
    fn programs() {
        assert_eq!(command("claude", &["claude"]), Some("claude"));
        assert_eq!(command("opencode", &[]), Some("opencode"));
        assert_eq!(command("zsh", &["-zsh"]), None);
    }

    #[test]
    fn scripts() {
        assert_eq!(command("node", &["node", "/x/bin/codex"]), Some("codex"));
        assert_eq!(
            command("node", &["node", "--no-warnings", "/x/codex.js", "hi"]),
            Some("codex")
        );
        assert_eq!(
            command("python3.12", &["/x/python3.12", "/x/bin/aider"]),
            Some("aider")
        );
        assert_eq!(
            command("node", &["/x/bin/cursor-agent"]),
            Some("cursor-agent")
        );
    }

    #[test]
    fn only_the_program_itself_counts() {
        assert_eq!(command("vim", &["vim", "codex"]), None);
        assert_eq!(command("node", &["node", "server.js", "codex"]), None);
        assert_eq!(command("node", &["node", "/x/codex/server.js"]), None);
    }

    #[test]
    fn session_status() {
        let session = r#"{"pid":1,"name":"a \"status\":\"idle\" b","status":"busy","at":2}"#;
        assert_eq!(status(session), Some("busy"));
        assert_eq!(status("{\n  \"status\": \"idle\"\n}"), Some("idle"));
        assert_eq!(status(r#"{"pid":1}"#), None);
        assert_eq!(status(r#"{"status":3}"#), None);
        assert_eq!(status(""), None);
    }

    #[test]
    fn reads_real_processes() {
        let pid = std::process::id() as libc::pid_t;
        assert!(process_name(pid).starts_with("slate"));
        assert_eq!(process_arguments(pid), std::env::args().collect::<Vec<_>>());
        assert_eq!(process_name(-1), "");
        assert!(process_arguments(-1).is_empty());
    }
}
