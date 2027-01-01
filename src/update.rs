//! Keeps slate up to date from its GitHub releases. A new version is put in place of the app on
//! disk while this one carries on running, and is there the next time slate opens.

use std::error::Error;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use std::{env, fs, io, thread};

const RELEASES: &str = "https://github.com/tw050x/slate/releases";
/// The same name in every release, so that the website can link to the latest one.
const DOWNLOAD: &str = "slate-mac-arm64.zip";
/// Only a build of slate signed with the owner's Apple certificate is installed or updated.
const SIGNED_BY_OWNER: &str = "-R=anchor apple generic \
    and certificate leaf[subject.OU] = \"AG73L2Q952\" and identifier \"com.tw050x.slate\"";
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);

type Version = (u32, u32, u32);

/// One check at a time.
static CHECKING: Mutex<()> = Mutex::new(());

/// What came of a check that was asked for.
#[derive(Debug)]
pub enum Outcome {
    /// There is nothing newer than this.
    Latest,
    /// This version is in place for the next time slate opens.
    Ready(String),
    /// This isn't a build from a release, so it doesn't update.
    NotReleased,
    Failed(String),
}

/// What happens when the user checks for updates.
#[derive(Debug)]
pub enum Step {
    /// They asked for a check.
    Asked,
    Checked(Outcome),
    /// They want the new version now.
    Restart,
}

/// Look for updates in the background. Builds that aren't from a release are left alone.
pub fn start() {
    let Some(app) = env::current_exe().ok().and_then(|exe| bundle(&exe)) else {
        return;
    };
    thread::spawn(move || {
        thread::sleep(FIRST_CHECK);
        while signed_by_owner(&app).is_ok() {
            if let Err(error) = update(&app) {
                eprintln!("slate: could not update: {error}");
            }
            thread::sleep(CHECK_EVERY);
        }
    });
}

/// Look for an update now, and wait for it.
pub fn check() -> Outcome {
    let app = env::current_exe().ok().and_then(|exe| bundle(&exe));
    match app.filter(|app| signed_by_owner(app).is_ok()) {
        Some(app) => check_app(&app, env!("CARGO_PKG_VERSION")),
        None => Outcome::NotReleased,
    }
}

/// Open the app again once this process is gone, which is up to the caller.
pub fn reopen() -> io::Result<()> {
    let app = env::current_exe()?;
    let app = bundle(&app).ok_or(io::ErrorKind::NotFound)?;
    Command::new("/bin/sh")
        .args([
            "-c",
            "while kill -0 $1; do sleep 0.1; done 2>/dev/null; open \"$2\"",
            "sh",
        ])
        .arg(std::process::id().to_string())
        .arg(app)
        // So that it isn't stopped along with this one.
        .process_group(0)
        .spawn()?;
    Ok(())
}

/// `running` is the version that is open, which may be older than the one on disk.
fn check_app(app: &Path, running: &str) -> Outcome {
    match update(app).and_then(|()| installed(app)) {
        Ok(new) if Some(new) > version(running) => {
            Outcome::Ready(format!("{}.{}.{}", new.0, new.1, new.2))
        }
        Ok(_) => Outcome::Latest,
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

/// The app that a program is the main executable of.
fn bundle(exe: &Path) -> Option<PathBuf> {
    let app = exe.ancestors().nth(3)?;
    (app.extension() == Some(OsStr::new("app"))).then(|| app.into())
}

fn update(app: &Path) -> Result<(), Box<dyn Error>> {
    let _checking = CHECKING.lock().unwrap_or_else(PoisonError::into_inner);
    // The page for the latest release redirects to the one for its tag.
    let latest = format!("{RELEASES}/latest");
    let page = curl(&["-o", "/dev/null", "-w", "%{url_effective}", &latest])?;
    let Some((_, tag)) = page.rsplit_once("/tag/") else {
        return Ok(()); // nothing released yet
    };
    let new = version(tag).ok_or("the latest release has no version")?;
    // Another slate may have updated the app since this one started.
    if new <= installed(app)? {
        return Ok(());
    }
    // Next to the app, so that the two can swap places.
    let folder = app.with_file_name(format!(".slate-update-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let result = install(app, &folder, tag, new);
    fs::remove_dir_all(&folder)?;
    result
}

fn install(app: &Path, folder: &Path, tag: &str, new: Version) -> Result<(), Box<dyn Error>> {
    let zip = folder.join(DOWNLOAD);
    let url = format!("{RELEASES}/download/{tag}/{DOWNLOAD}");
    curl(&["-o", &zip.to_string_lossy(), &url])?;
    run(Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .args([&zip, folder]))?;
    let download = folder.join("slate.app");
    signed_by_owner(&download)?;
    if installed(&download)? != new {
        return Err(format!("the download for {tag} is another version").into());
    }
    swap(&download, app)?;
    Ok(())
}

/// Swap two folders in one step, so that there is a whole app in place at every moment.
fn swap(a: &Path, b: &Path) -> io::Result<()> {
    let path = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes());
    let (a, b) = (path(a)?, path(b)?);
    // SAFETY: both are valid C strings that outlive the call.
    match unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn signed_by_owner(app: &Path) -> Result<String, Box<dyn Error>> {
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict", SIGNED_BY_OWNER])
        .arg(app))
}

/// Version of the app on disk.
fn installed(app: &Path) -> Result<Version, Box<dyn Error>> {
    let text = run(Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw"])
        .arg(app.join("Contents/Info.plist")))?;
    version(&text).ok_or_else(|| format!("{text:?} is not a version").into())
}

fn version(text: &str) -> Option<Version> {
    let text = text.trim();
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut part = || parts.next()?.parse().ok();
    let version = (part()?, part()?, part()?);
    parts.next().is_none().then_some(version)
}

fn curl(args: &[&str]) -> Result<String, Box<dyn Error>> {
    // `-q` ignores the user's own curl settings.
    run(Command::new("/usr/bin/curl")
        .args(["-q", "-fsSL", "--proto", "=https", "--max-time", "600"])
        .args(args))
}

fn run(command: &mut Command) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{:?}: {}", command.get_program(), error.trim()).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(version("v0.10.2"), Some((0, 10, 2)));
        assert_eq!(version("0.10.2\n"), Some((0, 10, 2)));
        assert!(version("v0.10.0") > version("v0.9.9"));
        for bad in ["", "v1.2", "1.2.3.4", "1.2.3-beta"] {
            assert_eq!(version(bad), None);
        }
    }

    #[test]
    fn only_an_app_has_a_bundle() {
        let exe = Path::new("/Applications/slate.app/Contents/MacOS/slate");
        assert_eq!(bundle(exe), Some("/Applications/slate.app".into()));
        assert_eq!(bundle(Path::new("/code/slate/target/release/slate")), None);
    }

    #[test]
    fn swaps_folders() {
        let dir = env::temp_dir().join(format!("slate-swap-{}", std::process::id()));
        for name in ["a", "b"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("name"), name).unwrap();
        }
        swap(&dir.join("a"), &dir.join("b")).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a/name")).unwrap(), "b");
        assert_eq!(fs::read_to_string(dir.join("b/name")).unwrap(), "a");
        fs::remove_dir_all(dir).unwrap();
    }
}
