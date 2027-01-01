//! One shell: its pty, its I/O thread and its terminal state.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::fd::AsFd;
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

use crate::info::Info;
use crate::layout::PaneId;
use crate::shell;
use crate::swap::Swap;
use crate::theme;
use crate::view::View;

/// An event from a pane's terminal, delivered to the main thread.
#[derive(Debug)]
pub struct PaneEvent {
    pub pane: PaneId,
    pub event: Event,
}

#[derive(Clone)]
pub struct Listener {
    pane: PaneId,
    proxy: EventLoopProxy<PaneEvent>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let pane = self.pane;
        // Only fails once the app is exiting.
        let _ = self.proxy.send_event(PaneEvent { pane, event });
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
    /// What they were before, and when they changed.
    pub old_info: Info,
    pub info_swap: Swap,
    /// The last command submitted.
    command: Option<String>,
    /// What the pane was called before its last command, and when that changed.
    pub old_name: Option<String>,
    pub name_swap: Swap,
    /// When the input field went away, until that is shown.
    pub submitted: Option<Instant>,
}

impl Pane {
    pub fn spawn(id: PaneId, size: GridSize, proxy: EventLoopProxy<PaneEvent>) -> io::Result<Self> {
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
        env.extend(shell::environment());
        let options = Options {
            working_directory: std::env::var_os("HOME").map(PathBuf::from),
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
        let io = EventLoop::new(term.clone(), listener, pty, false, false)?;
        let sender = io.channel();
        io.spawn();

        Ok(Pane {
            term,
            size,
            view: View::default(),
            scroll_remainder: 0.0,
            sender,
            pty: pty_handle,
            info: Info::default(),
            old_info: Info::default(),
            info_swap: Swap::start(),
            command: None,
            old_name: None,
            name_swap: Swap::start(),
            submitted: None,
        })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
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

    /// Catch up on output that arrived while the pane was in a background tab.
    pub fn update_view(&mut self) {
        self.view = View::new(&self.term.lock(), &self.view);
        self.submitted = None;
    }

    pub fn resize(&mut self, size: GridSize) {
        if size != self.size {
            self.size = size;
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
        let moved = info.folder != self.info.folder || info.branch != self.info.branch;
        let old = std::mem::replace(&mut self.info, info);
        if old.folder.is_empty() {
            // Only just opened, so there is nothing to change from.
            self.old_info = self.info.clone();
        } else if moved {
            self.old_info = old;
            self.info_swap = Swap::start();
        }
        changed
    }

    /// What its tab is called: the last command, or the folder until there is one.
    pub fn name(&self) -> &str {
        let command = self.command.as_deref();
        command.unwrap_or_else(|| self.info.folder_name())
    }

    /// Take note of a submitted command, if that is what this window title says.
    pub fn title_changed(&mut self, title: &str) -> bool {
        let Some(command) = title.strip_prefix(shell::COMMAND_TITLE) else {
            return false;
        };
        self.old_name = Some(self.name().into());
        self.name_swap = Swap::start();
        self.command = Some(command.trim().into());
        true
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
