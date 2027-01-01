//! One shell: its pty, its I/O thread and its terminal state.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::tty::{self, Options};
use winit::event_loop::EventLoopProxy;

use crate::activity::{Activity, Program, Said};
use crate::agents;
use crate::cli;
use crate::info::Info;
use crate::layout::PaneId;
use crate::shell;
use crate::status::{self, Listening, Records};
use crate::theme;
use crate::update;
use crate::view::View;

/// Something that happened to a pane, delivered to the main thread.
#[derive(Debug)]
pub struct PaneEvent {
    pub pane: PaneId,
    pub event: Happened,
}

#[derive(Debug)]
pub enum Happened {
    /// To its terminal.
    Terminal(Event),
    /// Its program said something about itself.
    Said(status::Message),
    /// The user clicked its notification.
    Called,
    /// Something in it ran the `slate` command.
    Asked(cli::Request),
    /// Not to a pane: the user is checking for updates.
    Updating(update::Step),
}

#[derive(Clone)]
pub struct Listener {
    pane: PaneId,
    proxy: EventLoopProxy<PaneEvent>,
}

impl Listener {
    fn send(&self, event: Happened) {
        let pane = self.pane;
        // Only fails once the app is exiting.
        let _ = self.proxy.send_event(PaneEvent { pane, event });
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.send(Happened::Terminal(event));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSize {
    pub columns: usize,
    pub lines: usize,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

impl From<GridSize> for WindowSize {
    fn from(s: GridSize) -> Self {
        WindowSize {
            num_lines: s.lines as u16,
            num_cols: s.columns as u16,
            cell_width: s.cell_width,
            cell_height: s.cell_height,
        }
    }
}

/// What a new pane starts with.
#[derive(Default)]
pub struct Start<'a> {
    /// The folder to start in, rather than home.
    pub folder: Option<PathBuf>,
    /// A command to run first.
    pub command: Option<String>,
    /// Where slate listens for the `slate` command.
    pub socket: Option<&'a Path>,
}

pub struct Pane {
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub size: GridSize,
    /// How the terminal was last drawn.
    pub view: View,
    /// Fraction of a line left over from trackpad scrolling.
    pub scroll_remainder: f32,
    sender: EventLoopSender,
    pty: File,
    /// The folder and branch the pane is in, or the last ones known.
    pub info: Info,
    /// When the input field went away, until that is shown.
    pub submitted: Option<Instant>,
    pub activity: Activity,
    /// What the program says about itself.
    records: Records,
    /// Whether it is laid out without the info row.
    pub bare: bool,
}

impl Pane {
    pub fn spawn(
        id: PaneId,
        size: GridSize,
        proxy: EventLoopProxy<PaneEvent>,
        start: Start,
    ) -> io::Result<Self> {
        let mut env = HashMap::from(
            [
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "slate"),
                ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string())),
        );
        // Apps opened from Finder get no locale, which breaks non-ASCII text in many programs.
        if ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .all(|k| std::env::var_os(k).is_none())
        {
            env.insert("LC_CTYPE".into(), "UTF-8".into());
        }
        let hook = shell::environment();
        let hooked = !hook.is_empty();
        env.extend(hook);
        env.extend(cli::environment(id, start.socket));
        // The hook types it, once the shell is ready for that.
        if let Some(command) = start.command.clone().filter(|_| hooked) {
            env.insert("SLATE_RUN".into(), command);
        }
        let home = || std::env::var_os("HOME").map(PathBuf::from);
        let folder = start.folder.filter(|folder| folder.is_dir()).or_else(home);
        let info = folder.as_deref().map(Info::of_folder).unwrap_or_default();
        let options = Options {
            working_directory: folder,
            env,
            ..Options::default()
        };

        let listener = Listener { pane: id, proxy };
        let config = Config {
            scrolling_history: theme::SCROLLBACK,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        let pty = tty::new(&options, size.into(), id)?;
        let pty_handle = pty.file().try_clone()?;
        let teller = listener.clone();
        let pty = Listening::new(pty, move |message| teller.send(Happened::Said(message)))?;
        let io = EventLoop::new(term.clone(), listener, pty, false, false)?;
        let sender = io.channel();
        io.spawn();
        let records = match start.command {
            Some(_) if hooked => Records::starting(),
            Some(command) => {
                let _ = sender.send(Msg::Input(format!("{command}\r").into_bytes().into()));
                Records::default()
            }
            None => Records::default(),
        };

        Ok(Pane {
            term,
            size,
            view: View::default(),
            scroll_remainder: 0.0,
            sender,
            pty: pty_handle,
            info,
            submitted: None,
            activity: Activity::default(),
            records,
            bare: false,
        })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            self.activity.input(Instant::now());
            // Only fails if the shell has exited, and then the pane is about to close.
            let _ = self.sender.send(Msg::Input(bytes));
        }
    }

    /// Write something the user typed or pasted: jumps to the prompt and drops the selection.
    pub fn write_input(&self, bytes: Vec<u8>) {
        {
            let mut term = self.term.lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.write(bytes);
    }

    /// Catch up on output that arrived while the pane was out of view.
    pub fn update_view(&mut self) {
        self.view = View::new(&self.term.lock(), &self.view);
        self.submitted = None;
    }

    pub fn resize(&mut self, size: GridSize) {
        if size != self.size {
            self.size = size;
            // Programs redraw to fit, which isn't work.
            self.activity.input(Instant::now());
            self.view.resize(&mut self.term.lock(), size);
            let _ = self.sender.send(Msg::Resize(size.into()));
        }
    }

    /// Look up the folder, branch and program again. Returns whether they changed.
    pub fn update_info(&mut self) -> bool {
        let home = std::env::var_os("HOME");
        let Some(info) = Info::of_foreground(self.pty.as_fd(), home.as_deref().map(Path::new))
        else {
            return false;
        };
        let changed = info != self.info;
        self.info = info;
        changed
    }

    /// The program said something about itself.
    pub fn told(&mut self, message: status::Message) {
        if message == status::Message::Query {
            self.write(status::SUPPORTED.as_bytes());
        }
        self.records.apply(message);
    }

    /// Work out again what the program is doing. Returns whether that changed.
    pub fn update_activity(&mut self, watched: bool) -> bool {
        let at_prompt = View::new(&self.term.lock(), &self.view)
            .field_row()
            .is_some();
        if at_prompt {
            self.records.ended();
        }
        let program = if let Some(said) = self.said() {
            if watched {
                self.records.seen();
            }
            Program::Reports(said)
        } else if at_prompt {
            Program::Prompt
        } else if self.reads_lines() {
            Program::Command
        } else {
            Program::Interactive
        };
        self.activity.update(Instant::now(), program, watched)
    }

    /// Whether something runs in it, other than the shell at its prompt.
    pub fn in_use(&self) -> bool {
        let view = View::new(&self.term.lock(), &self.view);
        view.field_row().is_none()
    }

    pub fn has_agent(&self) -> bool {
        self.info.agent.is_some()
    }

    /// What the program says about what it is doing, in words.
    pub fn text(&self) -> Option<&str> {
        self.records.first()?.text.as_deref()
    }

    /// Name of the program in the foreground.
    pub fn program(&self) -> String {
        match self.info.agent {
            Some(agent) => agent.command.into(),
            // SAFETY: the descriptor is open.
            None => agents::process_name(unsafe { libc::tcgetpgrp(self.pty.as_raw_fd()) }),
        }
    }

    /// What the program itself says, if it does.
    fn said(&self) -> Option<Said> {
        if let Some(record) = self.records.first() {
            return Some(match record.state {
                status::State::Idle => Said::Idle,
                status::State::Working => Said::Working,
                status::State::Blocked => Said::Waiting,
                status::State::Done => Said::Done,
                status::State::Error => Said::Failed,
            });
        }
        // SAFETY: the descriptor is open.
        let pid = unsafe { libc::tcgetpgrp(self.pty.as_raw_fd()) };
        agents::says(self.info.agent?, pid)
    }

    /// Whether the terminal handles typing for the program: letters show up, and arrive with enter.
    fn reads_lines(&self) -> bool {
        let mut settings = std::mem::MaybeUninit::uninit();
        // SAFETY: the descriptor is open, and the settings are only read once filled in.
        let flags = unsafe {
            if libc::tcgetattr(self.pty.as_raw_fd(), settings.as_mut_ptr()) != 0 {
                return false;
            }
            settings.assume_init().c_lflag
        };
        flags & libc::ICANON != 0 && flags & libc::ECHO != 0
    }

    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // The I/O thread hangs up the shell on its way out.
        let _ = self.sender.send(Msg::Shutdown);
    }
}
