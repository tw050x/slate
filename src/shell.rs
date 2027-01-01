//! Hooks slate into zsh without touching the user's own config files.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

const ZSHENV: &str = include_str!("zshenv.zsh");

/// Links the zsh hook puts on the first character of a line, to say what the line is.
pub mod link {
    /// Input being edited.
    pub const INPUT: &str = "slate:input";
    /// Empty line before a submitted command.
    pub const GAP: &str = "slate:gap";
    /// Time of a submitted command. The command follows it.
    pub const SENT: &str = "slate:sent";
    /// Line of a submitted command that starts with a prompt.
    pub const LINE: &str = "slate:line";
    /// Empty line between a submitted command and its output.
    pub const END: &str = "slate:end";
}

/// Starts a window title that the zsh hook sets to say which command was submitted.
pub const COMMAND_TITLE: &str = "slate:command ";

/// Environment variables that make zsh load the hook. Other shells run without it.
pub fn environment() -> Vec<(String, String)> {
    let is_zsh = env::var("SHELL").is_ok_and(|shell| shell.ends_with("/zsh"));
    let Some(home) = env::var_os("HOME").filter(|_| is_zsh) else {
        return Vec::new();
    };
    let dir = PathBuf::from(home).join("Library/Application Support/slate/zsh");
    if let Err(error) = install(&dir) {
        eprintln!("slate: no input field, could not write {dir:?}: {error}");
        return Vec::new();
    }
    let mut vars = vec![("ZDOTDIR".into(), dir.to_string_lossy().into_owned())];
    if let Ok(original) = env::var("ZDOTDIR") {
        vars.push(("SLATE_ZDOTDIR".into(), original));
    }
    vars
}

fn install(dir: &Path) -> io::Result<()> {
    let file = dir.join(".zshenv");
    if fs::read_to_string(&file).is_ok_and(|current| current == ZSHENV) {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    fs::write(file, ZSHENV)
}
