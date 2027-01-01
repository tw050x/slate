//! What slate shows about a pane: its folder and git branch, the AI agent running in it, and
//! the time.

use std::ffi::CStr;
use std::fs;
use std::mem::{MaybeUninit, size_of};
use std::os::fd::{AsRawFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use unicode_width::UnicodeWidthStr;

use crate::agents;
use crate::theme::Agent;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub folder: String,
    pub branch: Option<String>,
    pub agent: Option<&'static Agent>,
}

impl Info {
    /// Look up what is running in the foreground of a terminal. `None` if that can't be read,
    /// such as for programs running as root.
    pub fn of_foreground(pty: BorrowedFd, home: Option<&Path>) -> Option<Self> {
        // SAFETY: the descriptor is borrowed, so it is open.
        let pid = unsafe { libc::tcgetpgrp(pty.as_raw_fd()) };
        if pid <= 0 {
            return None;
        }
        let folder = process_folder(pid)?;
        Some(Info {
            folder: abbreviate(&folder, home),
            branch: git_branch(&folder),
            agent: agents::identify(pid),
        })
    }

    /// The folder's own name, without the path to it.
    pub fn folder_name(&self) -> &str {
        match self.folder.rsplit('/').next() {
            Some(name) if !name.is_empty() => name,
            _ => &self.folder,
        }
    }
}

fn process_folder(pid: libc::pid_t) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    let mut paths = MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
    let size = size_of::<libc::proc_vnodepathinfo>() as i32;
    // SAFETY: the buffer is valid for `size` bytes, and all zeroes is a valid value for it.
    let (written, paths) = unsafe {
        let written = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            paths.as_mut_ptr().cast(),
            size,
        );
        (written, paths.assume_init())
    };
    if written != size {
        return None;
    }
    // SAFETY: the kernel writes a null-terminated path into this buffer.
    let path = unsafe { CStr::from_ptr(paths.pvi_cdir.vip_path.as_ptr().cast()) };
    (!path.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes())))
}

/// The time in words, and how long until the next minute.
pub fn clock() -> (String, Duration) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs() as libc::time_t;
    let mut time = MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both pointers are valid, and all zeroes is a valid `tm` if this fails.
    let time = unsafe {
        libc::localtime_r(&seconds, time.as_mut_ptr());
        time.assume_init()
    };
    let text = in_words(time.tm_hour as usize, time.tm_min as usize);
    let left = Duration::from_secs(60)
        .saturating_sub(Duration::from_secs(time.tm_sec as u64))
        .saturating_sub(Duration::from_nanos(now.subsec_nanos().into()));
    (text, left)
}

/// Columns of the longest time in words, with and without which side of it we are on.
pub const CLOCK_COLUMNS: usize = 33;
pub const PLAIN_CLOCK_COLUMNS: usize = 23;

const JUST_PAST: &str = "just past ";
const NEARLY: &str = "nearly ";

/// The time in words without saying which side of it we are on, for when space is short.
pub fn plain_clock(clock: &str) -> &str {
    let plain = clock.strip_prefix(JUST_PAST);
    plain.or(clock.strip_prefix(NEARLY)).unwrap_or(clock)
}

/// The time as you would say it: the nearest five minutes, and which side of that it is.
fn in_words(hour: usize, minute: usize) -> String {
    const HOURS: [&str; 12] = [
        "twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven",
    ];
    const MINUTES: [&str; 7] = [
        "",
        "five",
        "ten",
        "quarter",
        "twenty",
        "twenty-five",
        "half",
    ];
    let this = HOURS[hour % 12];
    let next = HOURS[(hour + 1) % 12];
    let side = match minute % 5 {
        0 => "",
        1 | 2 => JUST_PAST,
        _ => NEARLY,
    };
    let nearest = match (minute + 2) / 5 {
        0 => format!("{this} o’clock"),
        fives @ 1..=6 => format!("{} past {this}", MINUTES[fives]),
        fives @ 7..=11 => format!("{} to {next}", MINUTES[12 - fives]),
        _ => format!("{next} o’clock"),
    };
    format!("{side}{nearest}")
}

fn abbreviate(folder: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

/// The checked-out branch, or a short commit hash when no branch is checked out. Reads git's
/// own files, which is far cheaper than running git.
fn git_branch(folder: &Path) -> Option<String> {
    let dot_git = folder
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|path| path.exists())?;
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        // Worktrees and submodules have a file pointing at the real directory.
        let pointer = fs::read_to_string(&dot_git).ok()?;
        let target = pointer.strip_prefix("gitdir:")?.trim();
        dot_git.parent()?.join(target)
    };
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: ") {
        Some(name) => Some(name.strip_prefix("refs/heads/").unwrap_or(name).into()),
        None => head.get(..7).map(Into::into),
    }
}

/// Shorten `text` to at most `columns`, dropping the start because the end says the most.
pub fn fit(text: &str, columns: usize) -> String {
    if text.width() <= columns {
        return text.into();
    }
    let tail = text
        .char_indices()
        .map(|(i, _)| &text[i..])
        .find(|tail| tail.width() < columns)
        .unwrap_or_default();
    if columns == 0 {
        String::new()
    } else {
        format!("…{tail}")
    }
}

/// Shorten `text` to at most `columns`, dropping the end.
pub fn fit_start(text: &str, columns: usize) -> String {
    if text.width() <= columns {
        return text.into();
    }
    if columns == 0 {
        return String::new();
    }
    let head = text
        .char_indices()
        .map(|(i, _)| &text[..i])
        .take_while(|head| head.width() < columns)
        .last()
        .unwrap_or_default();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("slate-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn branch_of_a_normal_checkout() {
        let dir = TempDir::new("checkout");
        dir.write(".git/HEAD", "ref: refs/heads/feature/tabs\n");
        dir.write("src/main.rs", "");
        assert_eq!(git_branch(&dir.0.join("src")).unwrap(), "feature/tabs");

        dir.write(".git/HEAD", "a33df734cfcc4d9725d22c7d75b4036a59bfd1a1\n");
        assert_eq!(git_branch(&dir.0).unwrap(), "a33df73");
    }

    #[test]
    fn branch_of_a_worktree() {
        let dir = TempDir::new("worktree");
        dir.write(".git/HEAD", "ref: refs/heads/master\n");
        dir.write(".git/worktrees/fix/HEAD", "ref: refs/heads/fix\n");
        dir.write("fix/.git", "gitdir: ../.git/worktrees/fix\n");
        assert_eq!(git_branch(&dir.0.join("fix")).unwrap(), "fix");
    }

    #[test]
    fn no_branch_outside_git() {
        assert_eq!(git_branch(Path::new("/usr/bin")), None);
    }

    #[test]
    fn folders_are_shown_relative_to_home() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(abbreviate(Path::new("/Users/me"), home), "~");
        assert_eq!(abbreviate(Path::new("/Users/me/a/b"), home), "~/a/b");
        assert_eq!(abbreviate(Path::new("/Users/meg"), home), "/Users/meg");
    }

    #[test]
    fn long_text_keeps_its_end() {
        assert_eq!(fit("~/a/b", 5), "~/a/b");
        assert_eq!(fit("~/long/name", 6), "…/name");
        assert_eq!(fit("abc", 0), "");
    }

    #[test]
    fn long_names_keep_their_start() {
        assert_eq!(fit_start("slate", 5), "slate");
        assert_eq!(fit_start("slate-legacy", 6), "slate…");
        assert_eq!(fit_start("日本語", 4), "日…");
        assert_eq!(fit_start("abc", 0), "");
    }

    #[test]
    fn folder_names() {
        let name = |folder: &str| {
            let folder = folder.into();
            let info = Info {
                folder,
                ..Info::default()
            };
            info.folder_name().to_string()
        };
        assert_eq!(name("~/Repository/slate"), "slate");
        assert_eq!(name("~"), "~");
        assert_eq!(name("/"), "/");
    }

    #[test]
    fn folder_of_a_process() {
        let pid = std::process::id() as libc::pid_t;
        assert_eq!(process_folder(pid), std::env::current_dir().ok());
        assert_eq!(process_folder(-1), None);
    }

    #[test]
    fn time_in_words() {
        assert_eq!(in_words(0, 0), "twelve o’clock");
        assert_eq!(in_words(9, 2), "just past nine o’clock");
        assert_eq!(in_words(9, 3), "nearly five past nine");
        assert_eq!(in_words(13, 15), "quarter past one");
        assert_eq!(in_words(13, 32), "just past half past one");
        assert_eq!(in_words(13, 33), "nearly twenty-five to two");
        assert_eq!(in_words(13, 55), "five to two");
        assert_eq!(in_words(13, 56), "just past five to two");
        assert_eq!(in_words(13, 58), "nearly two o’clock");
        assert_eq!(in_words(23, 59), "nearly twelve o’clock");
    }

    #[test]
    fn longest_time_in_words() {
        let times = || (0..24 * 60).map(|minute| in_words(minute / 60, minute % 60));
        let columns = |clock: &str| clock.chars().count();
        assert_eq!(times().map(|t| columns(&t)).max(), Some(CLOCK_COLUMNS));
        let plain = times().map(|t| columns(plain_clock(&t))).max();
        assert_eq!(plain, Some(PLAIN_CLOCK_COLUMNS));
    }

    #[test]
    fn plain_time_in_words() {
        assert_eq!(plain_clock("just past five to two"), "five to two");
        assert_eq!(plain_clock("nearly half past one"), "half past one");
        assert_eq!(plain_clock("half past one"), "half past one");
    }
}
