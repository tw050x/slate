mod activity;
mod agents;
mod blocks;
mod cli;
mod clock;
mod info;
mod input;
mod layout;
mod menu;
mod notify;
mod pane;
mod rain;
mod render;
mod shell;
mod status;
mod text;
mod theme;
mod update;
mod view;
mod words;

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::event::Event;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::Rgb;
use arboard::Clipboard;
use unicode_width::UnicodeWidthStr;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{
    ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::window::{CursorIcon, Window, WindowId};

use activity::Status;
use clock::Clock;
use info::Info;
use layout::{Arrangement, Frame, Overview, PaneId, Rect, Resize, Strip};
use pane::{GridSize, Happened, Pane, PaneEvent, Start};
use rain::Shown;
use render::{PaneView, Renderer};
use view::{INDENT, View};

const MULTI_CLICK: Duration = Duration::from_millis(400);
/// How long after output the folder, branch and program catch up. Batches bursts of output together.
const INFO_DELAY: Duration = Duration::from_millis(100);
/// How long the input field lingers after enter. Most commands finish sooner, and then the
/// field never visibly goes away.
const FIELD_LINGER: Duration = Duration::from_millis(60);
/// Columns between the folder and the branch.
const INFO_GAP: usize = 2;

fn main() -> Result<(), Box<dyn Error>> {
    if let Some(code) = cli::run() {
        std::process::exit(code.into());
    }
    repeat_held_keys();
    update::start();
    let event_loop = EventLoop::<PaneEvent>::with_user_event().build()?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        state: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// What Mission Control calls the window: "slate", or "slate development" for a local build.
fn app_name() -> String {
    let exe = std::env::current_exe().ok();
    let name = exe.as_ref().and_then(|exe| exe.file_name());
    name.map_or("slate".into(), |name| name.to_string_lossy().into_owned())
}

/// A status in the words that the website explains the colours with.
fn describe(status: Status) -> &'static str {
    match status {
        Status::Idle => "resting",
        Status::Working => "working",
        Status::Waiting => "needs you",
        Status::Finished => "done",
    }
}

/// Whether macOS moves the window when its top bar is dragged. While it does, it keeps clicks there
/// to itself.
fn set_movable(movable: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let app = MainThreadMarker::new().map(NSApplication::sharedApplication);
    if let Some(window) = app.and_then(|app| app.windows().firstObject()) {
        window.setMovable(movable);
    }
}

/// By default macOS shows an accent picker when a key is held down, instead of repeating it.
fn repeat_held_keys() {
    use objc2_foundation::{NSDictionary, NSNumber, NSUserDefaults, ns_string};
    let off = NSNumber::new_bool(false);
    let defaults =
        NSDictionary::from_slices(&[ns_string!("ApplePressAndHoldEnabled")], &[off.as_ref()]);
    // SAFETY: the value is an NSNumber, which is a valid property list type.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

struct App {
    proxy: EventLoopProxy<PaneEvent>,
    state: Option<State>,
    error: Option<Box<dyn Error>>,
}

impl ApplicationHandler<PaneEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_none() {
            match State::new(event_loop, self.proxy.clone()) {
                Ok(state) => {
                    self.state = Some(state);
                    menu::add_update_check(self.proxy.clone());
                    notify::start(self.proxy.clone());
                }
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: PaneEvent) {
        if let Some(state) = &mut self.state {
            state.pane_event(event);
            if state.panes.is_empty() {
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(state) = &mut self.state {
            if event == WindowEvent::CloseRequested {
                state.panes.clear();
            } else {
                state.window_event(event);
            }
            if state.panes.is_empty() {
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = &mut self.state else {
            return;
        };
        if state.info_due.is_some_and(|due| due <= Instant::now()) {
            state.info_due = None;
            state.update_info();
            state.update_activity();
        }
        if state.activity_due.is_some_and(|due| due <= Instant::now()) {
            state.update_activity();
        }
        if state.settle_due.is_some_and(|due| due <= Instant::now()) {
            state.settle_due = None;
            state.settle();
        }
        if state.redraw_due.is_some_and(|due| due <= Instant::now()) {
            state.redraw_due = None;
            state.window.request_redraw();
        }
        let (clock, until_next) = info::clock();
        if state.clock.update(clock, !state.covered) {
            state.window.request_redraw();
        }
        let next = (Instant::now() + until_next).min(state.clock.due());
        let next = [
            state.info_due,
            state.activity_due,
            state.settle_due,
            state.redraw_due,
        ]
        .into_iter()
        .flatten()
        .fold(next, Instant::min);
        event_loop.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

/// Where the mouse is within a pane's grid.
#[derive(Clone, Copy, PartialEq)]
struct Cell {
    column: usize,
    /// Negative in the scrollback.
    line: i32,
    side: Side,
}

#[derive(Default)]
struct Mouse {
    x: f32,
    y: f32,
    /// Whether it is over the window.
    inside: bool,
    /// Pane the current drag started in, and the button held. Stays the target until release.
    drag: Option<(PaneId, MouseButton)>,
    /// Whether that drag is reported to the program rather than selecting text.
    reporting: bool,
    last_report: Option<(usize, i32)>,
    last_click: Option<(Instant, f32, f32)>,
    clicks: u8,
    /// The last click in the overview: when, on which pane, and whether that went to the pane
    /// rather than already being there.
    overview_click: Option<(Instant, PaneId, bool)>,
    /// The line between panes being dragged.
    resize: Option<Resize>,
    /// Whether the current swipe moves the strip, rather than scrolling a pane.
    sideways: Option<bool>,
}

/// The strip moving by itself to bring a pane into view.
struct Slide {
    from: f32,
    to: f32,
    start: Instant,
}

struct State {
    window: Arc<Window>,
    renderer: Renderer,
    proxy: EventLoopProxy<PaneEvent>,
    clipboard: Clipboard,
    /// Width of the window that the strip was last laid out for.
    width: f32,
    strip: Strip,
    slide: Option<Slide>,
    /// Whether the strip is being swiped, or is lining up after that.
    swiping: bool,
    /// When the last swipe came to rest, unless the strip has moved by itself since.
    swiped: Option<Instant>,
    /// The pane that was last double clicked in the overview, and when.
    flash: Option<(PaneId, Instant)>,
    /// When to line up with the nearest pane, after a swipe.
    settle_due: Option<Instant>,
    /// The pane that has the keyboard.
    focus: PaneId,
    panes: HashMap<PaneId, Pane>,
    /// Where panes are in the window, or how far outside it.
    arrangement: Arrangement,
    next_id: PaneId,
    modifiers: ModifiersState,
    mouse: Mouse,
    cursor: CursorIcon,
    /// Whether macOS has been told that the mouse is over the button.
    button_ready: bool,
    /// When to next look up folders and branches.
    info_due: Option<Instant>,
    /// When a pane may next stop or start working without any output to tell.
    activity_due: Option<Instant>,
    /// How many panes need the user, as far as the Dock icon shows.
    badge: usize,
    /// Where slate listens for the `slate` command.
    socket: Option<PathBuf>,
    /// Since when it is checking for updates, if the user asked for that.
    checking: Option<Instant>,
    /// Who waits for a pane to be done.
    waiters: Vec<(PaneId, cli::Answer)>,
    /// Panes there is a notification for.
    notified: HashSet<PaneId>,
    /// What working panes pulse in time with.
    opened: Instant,
    /// Whether the window is entirely covered.
    covered: bool,
    /// When to draw a frame that was put off.
    redraw_due: Option<Instant>,
    clock: Clock,
}

impl State {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<PaneEvent>,
    ) -> Result<Self, Box<dyn Error>> {
        // The title bar is transparent and drawn over, leaving only the traffic lights. Unlike a
        // borderless window this keeps the system's resizing, shadow, tiling and full screen.
        let attributes = Window::default_attributes()
            .with_title(app_name())
            .with_inner_size(LogicalSize::new(960.0, 640.0))
            .with_min_inner_size(theme::MIN_WINDOW)
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true);
        let window = Arc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        window.set_cursor(CursorIcon::Text);

        let first = 1;
        let width = window.inner_size().width as f32;
        let clock = info::clock().0;
        let mut state = State {
            renderer: Renderer::new(window.clone())?,
            window,
            socket: cli::listen(proxy.clone()),
            checking: None,
            waiters: Vec::new(),
            proxy,
            clipboard: Clipboard::new()?,
            width,
            strip: Strip::new(first, 0.0),
            slide: None,
            swiping: false,
            swiped: None,
            flash: None,
            settle_due: None,
            focus: first,
            panes: HashMap::new(),
            arrangement: Arrangement::default(),
            next_id: first + 1,
            modifiers: ModifiersState::empty(),
            mouse: Mouse::default(),
            cursor: CursorIcon::Text,
            button_ready: false,
            info_due: None,
            activity_due: None,
            badge: 0,
            notified: HashSet::new(),
            opened: Instant::now(),
            covered: false,
            redraw_due: None,
            clock: Clock::new(clock),
        };
        state.strip = Strip::new(first, state.new_share());
        state.rearrange();
        state.spawn(first, None, None)?;
        state.window.request_redraw();
        Ok(state)
    }

    // --- Panes ---

    fn points(&self, v: f32) -> f32 {
        (v * self.window.scale_factor() as f32).round()
    }

    fn divider(&self) -> f32 {
        self.points(theme::DIVIDER).max(1.0)
    }

    /// The pane with focus.
    fn focus(&self) -> PaneId {
        self.focus
    }

    fn frame(&self) -> Frame {
        let size = self.window.inner_size();
        let top = self.points(theme::TOP_BAR) + self.points(theme::OVERVIEW_ROW);
        Frame {
            area: Rect {
                x: 0.0,
                y: top,
                w: size.width as f32,
                h: (size.height as f32 - top).max(0.0),
            },
            divider: self.divider(),
            min: self.points(theme::MIN_PANE_WIDTH),
        }
    }

    /// How much of the window a new pane gets: half, or more if that is too narrow for most
    /// programs, but never more than all of it.
    fn new_share(&self) -> f32 {
        let columns = (theme::NEW_PANE_COLUMNS + INDENT) as f32;
        let text = columns * self.renderer.text.cell_width + 2.0 * self.points(theme::PADDING);
        self.frame().share(text).clamp(0.5, 1.0)
    }

    /// Whether any of a pane is in the window.
    fn visible(&self, id: PaneId) -> bool {
        let width = self.window.inner_size().width as f32;
        let rect = self.arrangement.rect(id);
        rect.is_some_and(|rect| rect.x < width && rect.x + rect.w > 0.0)
    }

    /// `bare` is for panes without an info row.
    fn grid_size(&self, rect: Rect, bare: bool) -> GridSize {
        let padding = 2.0 * self.points(theme::PADDING);
        let (cw, ch) = (
            self.renderer.text.cell_width,
            self.renderer.text.cell_height,
        );
        GridSize {
            // The terminal needs at least two columns to hold a wide character.
            columns: (((rect.w - padding) / cw) as usize)
                .saturating_sub(INDENT)
                .max(2),
            lines: (((rect.h - padding - self.field_gap(bare)) / ch) as usize).max(1),
            cell_width: cw as u16,
            cell_height: ch as u16,
        }
    }

    /// Top left of a pane's text. Measured from the bottom, where the input field is.
    fn origin(&self, rect: Rect, pane: &Pane) -> [f32; 2] {
        let size = pane.size;
        let padding = self.points(theme::PADDING);
        let height = size.lines as f32 * size.cell_height as f32;
        let bottom = rect.y + rect.h - padding - self.field_gap(pane.bare);
        [rect.x + padding, bottom - height]
    }

    /// Space between output and the input or card next to it: what is left of an empty line once
    /// a card has reached into it.
    fn space(&self) -> f32 {
        self.renderer.text.cell_height - self.points(theme::COMMAND_PADDING)
    }

    /// How far to move output down from its usual rows, so that the space between it and the
    /// info row is always the same.
    fn output_shift(&self, pane: &Pane) -> f32 {
        if pane.bare {
            0.0
        } else if pane.view.ends_with_command() {
            -self.points(theme::COMMAND_PADDING)
        } else if pane.view.field_row().is_none() {
            self.points(theme::BOX_ROW_GAP)
        } else {
            0.0
        }
    }

    /// Space between the output and the input field: the info row and what surrounds it.
    fn field_gap(&self, bare: bool) -> f32 {
        if bare {
            return 0.0;
        }
        self.space()
            + self.points(theme::BOX_PADDING)
            + self.renderer.text.cell_height
            + self.points(theme::BOX_ROW_GAP)
    }

    /// Top of the info row's text. It sits above the input field, or at the bottom of the pane
    /// while a command runs.
    fn info_top(&self, rect: Rect, pane: &Pane) -> f32 {
        let ch = self.renderer.text.cell_height;
        match pane.view.field_row() {
            Some(row) => {
                let field =
                    self.origin(rect, pane)[1] + row as f32 * ch + self.field_gap(pane.bare);
                field - self.points(theme::BOX_ROW_GAP) - ch
            }
            None => rect.y + rect.h - self.points(theme::PADDING) - ch,
        }
    }

    /// Recompute where everything goes, and resize the terminals to fit.
    fn rearrange(&mut self) {
        let frame = self.frame();
        self.strip.scroll = self.strip.clamp(self.strip.scroll, &frame);
        let arrangement = self.strip.arrange(&frame);
        for (id, rect) in &arrangement.panes {
            let visible = self.visible(*id);
            let bare = self.panes.get(id).is_some_and(Pane::has_agent);
            let size = self.grid_size(*rect, bare);
            if let Some(pane) = self.panes.get_mut(id) {
                pane.bare = bare;
                if !visible {
                    pane.update_view();
                }
                pane.resize(size);
            }
        }
        self.arrangement = arrangement;
        self.window.request_redraw();
    }

    /// Keep the panes in proportion to the window, and the same ones in view.
    fn fit_window(&mut self) {
        let frame = self.frame();
        self.slide = None;
        self.strip.scroll *= frame.area.w / self.width.max(1.0);
        self.width = frame.area.w;
        self.rearrange();
        self.scroll_to(self.strip.reveal(self.focus, self.strip.scroll, &frame));
    }

    /// Move the strip, which changes where panes are but not their size.
    fn scroll_to(&mut self, scroll: f32) {
        let frame = self.frame();
        self.strip.scroll = self.strip.clamp(scroll, &frame).round();
        self.arrangement = self.strip.arrange(&frame);
        self.window.request_redraw();
    }

    /// Slide the strip until all of a pane is in view. Returns whether it has to move.
    fn reveal(&mut self, id: PaneId) -> bool {
        let heading = self.slide.as_ref().map_or(self.strip.scroll, |s| s.to);
        let to = self.strip.reveal(id, heading, &self.frame()).round();
        if to == heading {
            return false;
        }
        self.stop_swiping();
        self.slide_to(to);
        true
    }

    /// Forget about a swipe when the strip moves for another reason.
    fn stop_swiping(&mut self) {
        self.swiping = false;
        self.swiped = None;
    }

    /// Slide the last bit when a swipe ends with a pane nearly lined up with the window.
    fn settle(&mut self) {
        if !self.swiping {
            return;
        }
        match self.settling() {
            Some(to) if to != self.strip.scroll && self.mouse.resize.is_none() => self.slide_to(to),
            _ => {
                self.swiping = false;
                self.swiped = Some(Instant::now());
            }
        }
        self.window.request_redraw();
    }

    /// Where the strip will line up if the swipe ends here, or is doing so now.
    fn settling(&self) -> Option<f32> {
        if !self.swiping {
            return None;
        }
        let reach = self.points(theme::SETTLE_REACH);
        match &self.slide {
            Some(slide) => Some(slide.to),
            None => self.strip.settle(self.strip.scroll, reach, &self.frame()),
        }
    }

    fn slide_to(&mut self, to: f32) {
        self.slide = Some(Slide {
            from: self.strip.scroll,
            to,
            start: Instant::now(),
        });
        self.window.request_redraw();
    }

    /// Move the strip to where a slide has got to. Returns whether there is more to come.
    fn advance_slide(&mut self) -> bool {
        let Some(slide) = &self.slide else {
            return false;
        };
        let time = slide.start.elapsed().as_secs_f32() / theme::SLIDE.as_secs_f32();
        let part = 1.0 - (1.0 - time.min(1.0)).powi(3);
        let scroll = slide.from + (slide.to - slide.from) * part;
        if part >= 1.0 {
            self.slide = None;
            if self.swiping {
                self.swiping = false;
                self.swiped = Some(Instant::now());
            }
        }
        self.scroll_to(scroll);
        self.slide.is_some()
    }

    fn spawn(
        &mut self,
        id: PaneId,
        folder: Option<PathBuf>,
        command: Option<String>,
    ) -> io::Result<()> {
        let rect = self.arrangement.rect(id).expect("pane is in the layout");
        let start = Start {
            folder,
            command,
            socket: self.socket.as_deref(),
        };
        let pane = Pane::spawn(id, self.grid_size(rect, false), self.proxy.clone(), start)?;
        self.panes.insert(id, pane);
        Ok(())
    }

    /// Open a pane to the right of the focused one.
    fn open(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        self.strip.insert_after(self.focus, id, self.new_share());
        self.rearrange();
        if let Err(error) = self.spawn(id, None, None) {
            eprintln!("slate: could not start a shell: {error}");
            self.strip.remove(id);
            self.rearrange();
            return;
        }
        self.set_focus(id);
    }

    /// Open a pane to the right of another that runs a command. The user may be in the middle of
    /// something, so the one they are in keeps the keyboard and its place.
    fn open_beside(
        &mut self,
        pane: PaneId,
        folder: PathBuf,
        command: String,
    ) -> io::Result<PaneId> {
        let id = self.next_id;
        self.next_id += 1;
        let place = |state: &State| state.arrangement.rect(state.focus).map_or(0.0, |r| r.x);
        let before = place(self);
        self.strip.insert_after(pane, id, self.new_share());
        self.rearrange();
        if let Err(error) = self.spawn(id, Some(folder), Some(command)) {
            self.strip.remove(id);
            self.rearrange();
            return Err(error);
        }
        let moved = place(self) - before;
        if let Some(slide) = &mut self.slide {
            slide.from += moved;
            slide.to += moved;
        }
        self.scroll_to(self.strip.scroll + moved);
        self.update_activity();
        Ok(id)
    }

    // --- The slate command ---

    fn asked(&mut self, pane: PaneId, request: cli::Request) {
        let cli::Request {
            folder,
            command,
            answer,
        } = request;
        let number = |state: &State, id| state.strip.index(id).map_or(0, |index| index + 1);
        match command {
            Err(mistake) => answer.send(cli::FAILED, &mistake),
            Ok(cli::Command::Open(command)) => match self.open_beside(pane, folder, command) {
                Ok(id) => answer.send(cli::OK, &number(self, id).to_string()),
                Err(error) => answer.send(cli::FAILED, &format!("could not open it: {error}")),
            },
            Ok(cli::Command::List) => answer.send(cli::OK, &self.list(pane)),
            Ok(cli::Command::Wait(index)) => match self.strip.pane(index) {
                None => answer.send(cli::FAILED, &format!("there is no column {}", index + 1)),
                Some(id) if id == pane => answer.send(cli::FAILED, "that is this column"),
                Some(id) => {
                    self.waiters.push((id, answer));
                    self.update_activity();
                }
            },
            Ok(cli::Command::Status(message)) => {
                if let Some(pane) = self.panes.get_mut(&pane) {
                    pane.told(message);
                }
                self.update_activity();
                answer.send(cli::OK, "");
            }
        }
    }

    /// Every pane on a line, with a mark at the one that asks.
    fn list(&self, asking: PaneId) -> String {
        let mut lines = Vec::new();
        for index in 0..self.strip.len() {
            let Some((id, pane)) = self
                .strip
                .pane(index)
                .and_then(|id| Some((id, self.panes.get(&id)?)))
            else {
                continue;
            };
            let mark = if id == asking { '*' } else { ' ' };
            let (number, state) = (index + 1, describe(pane.activity.status));
            let (program, folder) = (pane.program(), &pane.info.folder);
            let text = pane
                .text()
                .map_or(String::new(), |text| format!("  {text}"));
            lines.push(format!(
                "{mark} {number:<2} {state:<9}  {program:<12}  {folder}{text}"
            ));
        }
        lines.join("\n")
    }

    /// Answer those who wait for a pane that is done. Returns when there may be more.
    fn answer_waiters(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let mut next = None;
        for (id, answer) in std::mem::take(&mut self.waiters) {
            let Some(pane) = self.panes.get(&id) else {
                answer.send(cli::FAILED, "that column was closed");
                continue;
            };
            match pane.activity.rested() {
                Some(due) if due <= now && pane.activity.status == Status::Waiting => {
                    answer.send(cli::NEEDS_USER, describe(Status::Waiting));
                }
                Some(due) if due <= now => answer.send(cli::OK, describe(Status::Finished)),
                due => {
                    next = next.into_iter().chain(due).min();
                    self.waiters.push((id, answer));
                }
            }
        }
        next
    }

    fn close(&mut self, id: PaneId) {
        if self.panes.remove(&id).is_none() {
            return;
        }
        if self.mouse.drag.is_some_and(|(pane, _)| pane == id) {
            self.mouse.drag = None;
        }
        self.mouse.resize = None;
        if self.notified.remove(&id) {
            notify::forget(id);
        }
        let Some(next) = self.strip.remove(id) else {
            // That was the last pane, so slate is about to quit.
            return;
        };
        self.slide = None;
        self.rearrange();
        if id == self.focus {
            self.focus = next;
            self.report_focus(true);
            self.reveal(next);
        }
        self.update_activity();
    }

    /// Go to a pane, bringing it into view. Returns whether the strip has to move for that.
    fn set_focus(&mut self, id: PaneId) -> bool {
        if id != self.focus {
            self.report_focus(false);
            self.focus = id;
            self.report_focus(true);
            self.update_activity();
            self.window.request_redraw();
        }
        self.reveal(id)
    }

    /// Make a pane fill the window, or go back to what it was before.
    fn toggle_full(&mut self, id: PaneId) {
        let (frame, share) = (self.frame(), self.new_share());
        let heading = self.slide.take().map_or(self.strip.scroll, |s| s.to);
        let to = self.strip.toggle_full(id, share, heading, &frame).round();
        self.stop_swiping();
        self.rearrange();
        if to != self.strip.scroll {
            self.slide_to(to);
        }
    }

    /// Go to a pane by its place in the strip, if there is one there.
    fn go_to(&mut self, index: usize) {
        if let Some(id) = self.strip.pane(index) {
            self.set_focus(id);
        }
    }

    /// Every pane that can't go on without the user, the one that has been for longest first.
    fn waiting(&self) -> Vec<PaneId> {
        let since = |(id, pane): (&PaneId, &Pane)| Some((pane.activity.waiting_since()?, *id));
        let mut waiting: Vec<_> = self.panes.iter().filter_map(since).collect();
        waiting.sort();
        waiting.into_iter().map(|(_, id)| id).collect()
    }

    /// How many of those the user isn't already looking at.
    fn waiting_elsewhere(&self) -> usize {
        let here = |id: PaneId| id == self.focus && self.window.has_focus() && self.visible(id);
        self.waiting().into_iter().filter(|id| !here(*id)).count()
    }

    /// Go to the pane that has needed the user for longest, or from there to the next.
    fn go_to_waiting(&mut self) {
        let waiting = self.waiting();
        let here = waiting.iter().position(|id| *id == self.focus);
        let next = here.map_or(0, |index| (index + 1) % waiting.len());
        if let Some(id) = waiting.get(next) {
            self.set_focus(*id);
        }
    }

    fn focused_index(&self) -> usize {
        self.strip.index(self.focus).unwrap_or(0)
    }

    // --- Top bar ---

    /// Columns there are for the clock, which gets shorter when space is short, and then goes.
    fn clock_columns(&self) -> usize {
        let bar = self.window.inner_size().width as f32 - self.free_from();
        words::columns()
            .into_iter()
            .find(|columns| self.clock_width(*columns) <= bar)
            .unwrap_or(0)
    }

    /// Width of the clock and the space to its right.
    fn clock_width(&self, columns: usize) -> f32 {
        if columns == 0 {
            return 0.0;
        }
        columns as f32 * self.renderer.text.small_width + self.points(theme::HEADER_MARGIN)
    }

    /// Where the top of small text goes for it to be in the middle of the top bar.
    fn top_bar_text(&self) -> f32 {
        let space = self.points(theme::TOP_BAR) - self.renderer.text.cell_height;
        (space / 2.0).round() - self.small_text_drop()
    }

    /// How much lower the middle of small text is than that of normal text, as it sits on the
    /// same baseline. Capitals are about 0.7 of the font size tall.
    fn small_text_drop(&self) -> f32 {
        self.points(0.7 * (theme::FONT_SIZE - theme::SMALL_FONT_SIZE) / 2.0)
    }

    /// The button that goes to the next pane that needs the user, and what it says. Only there when
    /// one does.
    fn button(&self) -> Option<(Rect, String)> {
        let count = self.waiting_elsewhere();
        if count == 0 {
            return None;
        }
        let text = format!("→ {count}");
        let height = self.points(theme::BUTTON);
        let button = Rect {
            x: self.points(theme::LIGHTS_WIDTH),
            y: ((self.points(theme::TOP_BAR) - height) / 2.0).round(),
            w: text.width() as f32 * self.renderer.text.small_width
                + 2.0 * self.points(theme::BUTTON_PADDING),
            h: height,
        };
        Some((button, text))
    }

    fn over_button(&self) -> bool {
        let Mouse { x, y, inside, .. } = self.mouse;
        inside
            && self
                .button()
                .is_some_and(|(button, _)| button.contains(x, y))
    }

    fn draw_button(&mut self) {
        // Every change to either of them is drawn.
        let over = self.over_button();
        if over != self.button_ready {
            self.button_ready = over;
            set_movable(!over);
        }
        let Some((button, text)) = self.button() else {
            return;
        };
        let color = if over {
            theme::blend(
                theme::WAITING,
                theme::FOREGROUND,
                2.0 * theme::OVERVIEW_HOVER,
            )
        } else {
            theme::WAITING
        };
        let radius = self.points(theme::BUTTON_RADIUS);
        self.renderer.card(button, radius, color);
        let place = [
            button.x + self.points(theme::BUTTON_PADDING),
            self.top_bar_text(),
        ];
        self.renderer
            .small_label(&text, place, theme::BACKGROUND, 1.0);
    }

    /// Where the top bar is free, to the right of the traffic lights and the button.
    fn free_from(&self) -> f32 {
        match self.button() {
            Some((button, _)) => button.x + button.w + self.points(theme::HEADER_MARGIN),
            None => self.points(theme::LIGHTS_WIDTH),
        }
    }

    /// Say that it is checking for updates, as long as it is and there is room. Returns when the
    /// next frame is due.
    fn draw_checking(&mut self) -> Option<Instant> {
        let start = self.checking?;
        let text = "checking for updates…";
        let left = self.free_from();
        let width = text.width() as f32 * self.renderer.text.small_width;
        let clock = self.clock_width(self.clock_columns());
        if left + width + clock < self.window.inner_size().width as f32 {
            let time = start.elapsed().as_secs_f32() / theme::PULSE.as_secs_f32();
            let glow = 0.5 + 0.5 * (time * std::f32::consts::TAU).cos();
            let place = [left, self.top_bar_text()];
            self.renderer
                .small_label(text, place, theme::INFO, 0.3 + 0.7 * glow);
        }
        Some(Instant::now() + theme::PULSE_STEP)
    }

    fn draw_clock(&mut self) {
        let room = self.clock_columns();
        let [full, _] = words::columns();
        let fitted = |clock: &str| match room {
            0 => String::new(),
            room if room < full => words::plain(clock).into(),
            _ => clock.into(),
        };
        let (places, length) = self.clock.places(fitted);
        let right = self.window.inner_size().width as f32;
        let (y, fall) = (self.top_bar_text(), self.points(theme::RAIN_ROW));
        for each in places {
            let (letter, color, strength) = match each.shown {
                Shown::Letter(letter) => (letter, theme::CLOCK, 1.0),
                Shown::Scrambled(letter) => (letter, theme::SCRAMBLED, 1.0),
                Shown::Drop(letter, left) => (letter, theme::CLOCK, left * theme::RAIN),
            };
            let place = [
                right - self.clock_width(length - each.index),
                y + each.row as f32 * fall,
            ];
            let letter = letter.to_string();
            self.renderer.small_label(&letter, place, color, strength);
        }
    }

    // --- Overview ---

    /// Where panes are in the overview. Each is as tall as its row, to be easy to click.
    fn overview(&self) -> Overview {
        self.overview_at(self.strip.scroll)
    }

    fn overview_at(&self, scroll: f32) -> Overview {
        let row = Rect {
            x: 0.0,
            y: self.points(theme::TOP_BAR),
            w: self.window.inner_size().width as f32,
            h: self.points(theme::OVERVIEW_ROW),
        };
        self.strip.overview(scroll, &self.frame(), row)
    }

    /// Returns when the next frame is due, if something in it is changing.
    fn draw_overview(&mut self) -> Option<Instant> {
        let overview = self.overview();
        let half_gap = self.points(theme::OVERVIEW_GAP / 2.0);
        let time = self.opened.elapsed().as_secs_f32() / theme::PULSE.as_secs_f32();
        let glow = 0.5 - 0.5 * (time * std::f32::consts::TAU).cos();
        let mut pulsing = false;
        let last = overview.panes.len() - 1;
        let hovered = self.hovered().filter(|id| *id != self.focus);
        let flash = self.flash.and_then(|(id, start)| {
            let part = start.elapsed().as_secs_f32() / theme::FLASH.as_secs_f32();
            let pane = overview.panes.iter().find(|(pane, _)| *pane == id)?;
            (part < 1.0).then_some((pane.1, part))
        });
        for (i, (id, rect)) in overview.panes.into_iter().enumerate() {
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let focused = id == self.focus;
            // With only one there is no need to say which.
            let idle = if focused && last > 0 {
                theme::IDLE_FOCUSED
            } else {
                theme::IDLE
            };
            let strength = if focused { theme::FOCUSED_GLOW } else { 1.0 };
            let color = match pane.activity.status {
                Status::Idle => idle,
                Status::Finished => theme::FINISHED,
                Status::Waiting => theme::blend(idle, theme::WAITING, strength),
                Status::Working => {
                    pulsing = true;
                    let color = pane.info.agent.map_or(theme::WORKING, |agent| agent.color);
                    theme::blend(idle, color, (0.25 + 0.75 * glow) * strength)
                }
            };
            let color = match hovered {
                Some(pane) if pane == id => {
                    theme::blend(color, theme::FOREGROUND, theme::OVERVIEW_HOVER)
                }
                _ => color,
            };
            let left = rect.x.round() + if i == 0 { 0.0 } else { half_gap };
            let right = (rect.x + rect.w).round() - if i == last { 0.0 } else { half_gap };
            let bar = Rect {
                x: left,
                w: (right - left).max(1.0),
                ..rect
            };
            self.renderer.fill(bar, color);
        }

        let strength = self.frame_strength();
        if let Some(window) = overview.window
            && strength > 0.0
        {
            let radius = self.points(theme::OVERVIEW_FRAME_RADIUS);
            let line = self.points(theme::OVERVIEW_FRAME_LINE);
            self.renderer
                .veil(window, radius, None, strength * theme::OVERVIEW_TINT);
            self.renderer
                .veil(window, radius, Some(line), strength * theme::OVERVIEW_FRAME);

            // The stretch that an edge will slide over by itself when the swipe ends.
            if let Some(to) = self.settling()
                && let Some(goal) = self.overview_at(to).window
            {
                let [left, right] = self.strip.lined_up(to, &self.frame());
                let edges = [
                    (left, window.x, goal.x),
                    (right, window.x + window.w, goal.x + goal.w),
                ];
                for (_, from, to) in edges.into_iter().filter(|(lines_up, ..)| *lines_up) {
                    let stretch = Rect {
                        x: from.min(to),
                        w: (to - from).abs(),
                        ..window
                    };
                    self.renderer.tint(stretch, theme::OVERVIEW_SETTLING);
                }
            }
        }

        if let Some((pane, part)) = flash {
            self.draw_flash(pane, part);
        } else {
            self.flash = None;
        }

        let now = Instant::now();
        let flashing = flash.map(|_| now + theme::FRAME);
        let pulse = (pulsing && !self.covered).then(|| now + theme::PULSE_STEP);
        let fading = self.swiped.filter(|_| strength > 0.0 && !self.swiping);
        let fading = fading.map(|at| (at + theme::OVERVIEW_HOLD).max(now + theme::FRAME));
        pulse.into_iter().chain(fading).chain(flashing).min()
    }

    /// Light that gets brighter, and then grows out of a pane in the overview as it fades.
    fn draw_flash(&mut self, pane: Rect, part: f32) {
        let rise = (part / theme::FLASH_RISE).min(1.0);
        let fall = ((part - theme::FLASH_RISE) / (1.0 - theme::FLASH_RISE)).max(0.0);
        let grown = self.points(theme::FLASH_GROWTH) * (1.0 - (1.0 - fall).powi(2));
        let light = Rect {
            x: pane.x - grown,
            y: pane.y - grown,
            w: pane.w + 2.0 * grown,
            h: pane.h + 2.0 * grown,
        };
        let radius = self.points(theme::OVERVIEW_FRAME_RADIUS) + grown;
        let strength = theme::FLASH_STRENGTH * rise * (1.0 - fall).powi(2);
        self.renderer.veil(light, radius, None, strength);
    }

    /// How much of the sliding window there is to see in the overview: all during a swipe, and
    /// nothing once that has been over for a while.
    fn frame_strength(&self) -> f32 {
        if self.swiping {
            return 1.0;
        }
        let Some(at) = self.swiped else {
            return 0.0;
        };
        let still = at.elapsed().saturating_sub(theme::OVERVIEW_HOLD);
        (1.0 - still.as_secs_f32() / theme::OVERVIEW_FADE.as_secs_f32()).max(0.0)
    }

    /// Tell the focused program it gained or lost focus, if it asked to know.
    fn report_focus(&self, focused: bool) {
        if let Some(pane) = self.panes.get(&self.focus())
            && pane.mode().contains(TermMode::FOCUS_IN_OUT)
        {
            pane.write(if focused {
                &b"\x1b[I"[..]
            } else {
                &b"\x1b[O"[..]
            });
        }
    }

    fn updating(&mut self, step: update::Step) {
        match step {
            update::Step::Asked if self.checking.is_none() => {
                self.checking = Some(Instant::now());
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let start = Instant::now();
                    let event = Happened::Updating(update::Step::Checked(update::check()));
                    std::thread::sleep(theme::CHECKING.saturating_sub(start.elapsed()));
                    // Only fails once the app is exiting.
                    let _ = proxy.send_event(PaneEvent { pane: 0, event });
                });
            }
            update::Step::Asked => {}
            update::Step::Checked(outcome) => {
                self.checking = None;
                let running = self.panes.values().filter(|pane| pane.in_use()).count();
                menu::show(&outcome, running, self.proxy.clone());
            }
            update::Step::Restart => match update::reopen() {
                Ok(()) => menu::quit(),
                Err(error) => {
                    let outcome = update::Outcome::Failed(error.to_string());
                    menu::show(&outcome, 0, self.proxy.clone());
                }
            },
        }
        self.window.request_redraw();
    }

    fn pane_event(&mut self, PaneEvent { pane: id, event }: PaneEvent) {
        let event = match event {
            Happened::Updating(step) => return self.updating(step),
            event => event,
        };
        let Some(pane) = self.panes.get_mut(&id) else {
            return;
        };
        let event = match event {
            Happened::Terminal(event) => event,
            Happened::Said(message) => {
                pane.told(message);
                self.update_activity();
                return;
            }
            Happened::Asked(request) => {
                self.asked(id, request);
                return;
            }
            Happened::Updating(_) => return,
            Happened::Called => {
                self.set_focus(id);
                return;
            }
        };
        match event {
            Event::Wakeup => {
                pane.activity.output(Instant::now());
                if self.visible(id) {
                    self.window.request_redraw();
                }
                // Changing folder or branch ends with a new prompt, so output is the cue to look.
                self.info_due
                    .get_or_insert_with(|| Instant::now() + INFO_DELAY);
            }
            Event::PtyWrite(text) => pane.write(text.into_bytes()),
            Event::ColorRequest(index, format) => {
                let color = theme::palette(index, pane.term.lock().colors());
                pane.write(format(color).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                pane.write(format(pane.size.into()).into_bytes());
            }
            Event::ClipboardStore(_, text) => self.copy(text),
            Event::Exit => self.close(id),
            _ => {}
        }
    }

    fn update_info(&mut self) {
        for pane in self.panes.values_mut() {
            if pane.update_info() {
                self.window.request_redraw();
            }
        }
        self.fit_agents();
    }

    /// Give agents the space of the info row, and take it back after. Returns whether any pane
    /// changed.
    fn fit_agents(&mut self) -> bool {
        let changed = self.panes.values().any(|p| p.bare != p.has_agent());
        if changed {
            self.rearrange();
        }
        changed
    }

    /// Work out again what panes are doing, and when to next do so.
    fn update_activity(&mut self) {
        let window_focused = self.window.has_focus();
        for (id, pane) in &mut self.panes {
            if pane.update_activity(window_focused && *id == self.focus) {
                self.window.request_redraw();
                if self.notified.remove(id) {
                    notify::forget(*id);
                }
            }
            if pane.activity.take_news(Instant::now(), window_focused) {
                let who = pane.info.agent.map_or("a command", |agent| agent.command);
                let what = match pane.activity.status {
                    Status::Waiting => "needs you",
                    _ => "is done",
                };
                let text = pane.text().map(String::from);
                notify::tell(*id, format!("{who} {what}"), pane.info.folder.clone(), text);
                self.notified.insert(*id);
            }
        }
        let badge = self.waiting_elsewhere();
        if badge != self.badge {
            self.badge = badge;
            notify::badge(badge);
            self.window.request_redraw();
        }
        let answers = self.answer_waiters();
        let next = self.panes.values().filter_map(|pane| pane.activity.next());
        self.activity_due = next.chain(answers).min();
    }

    // --- Window events ---

    fn window_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                self.renderer.resize(size.width, size.height);
                self.fit_window();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.renderer.set_scale(scale_factor as f32);
                self.fit_window();
            }
            WindowEvent::Occluded(covered) => {
                self.covered = covered;
                if !covered {
                    self.window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                self.report_focus(focused);
                self.update_info();
                self.update_activity();
                if focused {
                    self.notified.drain().for_each(notify::forget);
                }
                self.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                self.key_pressed(event)
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.type_bytes(text.into_bytes()),
            WindowEvent::CursorMoved { position, .. } => self.mouse_moved(position),
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => self.mouse_pressed(button),
                ElementState::Released => self.mouse_released(button),
            },
            WindowEvent::CursorLeft { .. } => {
                self.mouse.inside = false;
                self.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.scrolled(delta, phase),
            _ => {}
        }
    }

    fn draw(&mut self) {
        let sliding = self.advance_slide();
        let mut wait = self.update_views();
        // That can find that an agent has just quit.
        if self.fit_agents() {
            wait = self.update_views();
        }
        if let Some(due) = wait {
            self.redraw_due = Some(due);
            return;
        }
        let window_focused = self.window.has_focus();

        self.renderer.begin();
        for (id, rect) in self.arrangement.panes.clone() {
            if !self.visible(id) {
                continue;
            }
            self.draw_info(id, rect);
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let origin = self.origin(rect, pane);
            let output_shift = self.output_shift(pane);
            let ch = pane.size.cell_height as f32;
            let outside = self.points(theme::PADDING) - self.points(theme::BOX_PADDING);
            let padding = self.points(theme::COMMAND_PADDING);
            let radius = self.points(theme::BOX_RADIUS);
            for (first, last) in pane.view.commands() {
                let card = Rect {
                    x: rect.x + outside,
                    y: origin[1] + output_shift + first as f32 * ch - padding,
                    w: rect.w - 2.0 * outside,
                    h: (last + 1 - first) as f32 * ch + 2.0 * padding,
                };
                self.renderer.card(card, radius, theme::CARD);
            }
            let term = pane.term.lock();
            self.renderer.pane(&PaneView {
                term: &term,
                origin,
                focused: window_focused && id == self.focus(),
                view: &pane.view,
                field_gap: self.field_gap(pane.bare),
                output_shift,
            });
            drop(term);
            if id != self.focus() {
                self.renderer.fade(rect);
            }
        }
        let fade = self.points(theme::DIVIDER_FADE);
        for divider in &self.arrangement.dividers {
            self.renderer.divider(*divider, fade.min(divider.h));
        }
        // The card of a command at the very top of a pane can reach past it.
        let header = Rect {
            x: 0.0,
            y: 0.0,
            w: self.window.inner_size().width as f32,
            h: self.frame().area.y,
        };
        self.renderer.fill(header, theme::BACKGROUND);
        // What falls from the time passes behind the overview.
        self.draw_clock();
        self.draw_button();
        let checking = self.draw_checking();
        let pulse = self.draw_overview();
        let next = self.clock.next_frame().into_iter();
        if let Some(next) = next.chain(checking).chain(pulse).min() {
            self.redraw_due = Some(self.redraw_due.map_or(next, |due| due.min(next)));
        }
        self.window.pre_present_notify();
        if !self.renderer.present() || sliding {
            self.window.request_redraw();
        }
    }

    /// Work out what every pane shows. If a command was only just submitted, returns when to
    /// draw instead, leaving the last frame up until then.
    fn update_views(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let mut wait = None;
        let mut views = Vec::new();
        let visible: Vec<_> = self.panes.keys().map(|id| self.visible(*id)).collect();
        for ((id, pane), visible) in self.panes.iter_mut().zip(visible) {
            if !visible {
                pane.update_view();
                continue;
            }
            let view = View::new(&pane.term.lock(), &pane.view);
            let (had_field, has_field) =
                (pane.view.field_row().is_some(), view.field_row().is_some());
            if had_field && !has_field {
                let due = *pane.submitted.get_or_insert(now) + FIELD_LINGER;
                if due > now {
                    wait = Some(due);
                }
            } else {
                if pane.submitted.is_some() || !had_field && has_field {
                    // A command just finished, and may have changed folder or branch.
                    pane.update_info();
                }
                pane.submitted = None;
            }
            views.push((*id, view));
        }
        if wait.is_none() {
            for (id, view) in views {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.view = view;
                    pane.submitted = None;
                }
            }
        }
        wait
    }

    /// The folder and branch at the bottom of a pane, with the input field below them. Agents have
    /// their own idea of where they are, so they go without.
    fn draw_info(&mut self, id: PaneId, rect: Rect) {
        let Some(pane) = self.panes.get(&id).filter(|pane| !pane.bare) else {
            return;
        };
        let cw = self.renderer.text.cell_width;
        let padding = self.points(theme::PADDING);
        let (mut x, y) = (rect.x + padding, self.info_top(rect, pane));
        let columns = pane.size.columns;
        let letters = info_letters(&pane.info, columns);
        for run in letters.chunk_by(|a, b| a.1 == b.1) {
            let text: String = run.iter().map(|(letter, _)| letter).collect();
            self.renderer.label(&text, [x, y], run[0].1);
            x += text.width() as f32 * cw;
        }
    }

    // --- Keyboard ---

    fn key_pressed(&mut self, event: KeyEvent) {
        if self.modifiers.super_key() && self.shortcut(&event.logical_key) {
            return;
        }
        let Some(pane) = self.panes.get(&self.focus()) else {
            return;
        };
        let text = event.text.as_deref();
        if let Some(bytes) = input::key(&event.logical_key, text, self.modifiers, pane.mode()) {
            self.type_bytes(bytes);
        }
    }

    /// Every shortcut slate has. Cmd+Q and cmd+H come from the standard app menu.
    fn shortcut(&mut self, key: &Key) -> bool {
        const CMD: ModifiersState = ModifiersState::SUPER;
        const CMD_SHIFT: ModifiersState = CMD.union(ModifiersState::SHIFT);
        const CMD_ALT: ModifiersState = CMD.union(ModifiersState::ALT);

        let letter = match key {
            Key::Character(s) => s.to_lowercase(),
            _ => String::new(),
        };
        match (self.modifiers, letter.as_str(), key) {
            (CMD, "d", _) => self.open(),
            (CMD, "j", _) => self.go_to_waiting(),
            (CMD, "w", _) => self.close(self.focus()),
            (CMD_SHIFT, "[" | "{", _) => {
                self.go_to((self.focused_index() + self.strip.len() - 1) % self.strip.len());
            }
            (CMD_SHIFT, "]" | "}", _) => self.go_to((self.focused_index() + 1) % self.strip.len()),
            // The last pane, however many there are.
            (CMD, "9", _) => self.go_to(self.strip.len() - 1),
            (CMD, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8", _) => {
                self.go_to(usize::from(letter.as_bytes()[0] - b'1'));
            }
            (CMD, "c", _) => {
                let text = self
                    .panes
                    .get(&self.focus())
                    .and_then(|pane| pane.term.lock().selection_to_string());
                if let Some(text) = text.filter(|t| !t.is_empty()) {
                    self.copy(text);
                }
            }
            (CMD, "v", _) => {
                // Fails when the clipboard holds no text, and then there is nothing to paste.
                if let Ok(text) = self.clipboard.get_text()
                    && let Some(pane) = self.panes.get(&self.focus())
                {
                    self.type_bytes(input::paste(&text, pane.mode()));
                }
            }
            (CMD_ALT, _, Key::Named(NamedKey::ArrowLeft)) => {
                self.go_to(self.focused_index().saturating_sub(1));
            }
            (CMD_ALT, _, Key::Named(NamedKey::ArrowRight)) => self.go_to(self.focused_index() + 1),
            _ => return false,
        }
        true
    }

    fn type_bytes(&mut self, bytes: Vec<u8>) {
        if let Some(pane) = self.panes.get(&self.focus()) {
            pane.write_input(bytes);
            self.window.request_redraw();
            self.reveal(self.focus);
        }
    }

    fn copy(&mut self, text: String) {
        if let Err(error) = self.clipboard.set_text(text) {
            eprintln!("slate: could not copy: {error}");
        }
    }

    // --- Mouse ---

    /// The cell of `id` nearest to the mouse.
    fn cell(&self, id: PaneId) -> Option<Cell> {
        let (rect, pane) = (self.arrangement.rect(id)?, self.panes.get(&id)?);
        let size = pane.size;
        let [left, top] = self.origin(rect, pane);
        let y = self.mouse.y - top;
        let ch = size.cell_height as f32;
        let shift = self.output_shift(pane);
        let row = match pane.view.field_row() {
            Some(field) if self.mouse.y >= self.info_top(rect, pane) => {
                (((y - self.field_gap(pane.bare)) / ch) as usize).max(field)
            }
            Some(field) => (((y - shift) / ch) as usize).min(field.saturating_sub(1)),
            None => ((y - shift) / ch) as usize,
        };
        let row = pane.view.nearest(row.min(size.lines - 1));
        let indent = if row.indent { INDENT as f32 } else { 0.0 };
        let text = &self.renderer.text;
        let width = if row.small {
            text.small_width
        } else {
            text.cell_width
        };
        let x = (self.mouse.x - left) / width - indent;
        let side = if x >= size.columns as f32 || (x > 0.0 && x.fract() >= 0.5) {
            Side::Right
        } else {
            Side::Left
        };
        // Casting a negative float to usize gives zero.
        Some(Cell {
            column: (x as usize).min(size.columns - 1),
            line: row.line,
            side,
        })
    }

    fn mouse_pressed(&mut self, button: MouseButton) {
        let (x, y) = (self.mouse.x, self.mouse.y);
        if y < self.points(theme::TOP_BAR) {
            if button == MouseButton::Left && self.over_button() {
                self.go_to_waiting();
            } else if button == MouseButton::Left {
                let _ = self.window.drag_window();
            }
            return;
        }
        if y < self.frame().area.y {
            if button == MouseButton::Left
                && let Some(id) = self.overview().at(x)
            {
                self.overview_clicked(id);
            }
            return;
        }
        if button == MouseButton::Left
            && let Some(line) = self.divider_under_mouse()
        {
            self.slide = None;
            let frame = self.frame();
            self.mouse.resize = Some(self.strip.start_resize(line, x, &frame));
            return;
        }
        let Some(id) = self.arrangement.at(x, y) else {
            return;
        };
        if id != self.focus && self.set_focus(id) {
            // It is about to move from under the mouse, so this only brings it into view.
            return;
        }
        let (Some(cell), Some(pane)) = (self.cell(id), self.panes.get(&id)) else {
            return;
        };

        let mode = pane.mode();
        // Shift selects text even when the program wants the mouse.
        let reporting = mode.intersects(TermMode::MOUSE_MODE) && !self.modifiers.shift_key();
        self.mouse.drag = Some((id, button));
        self.mouse.reporting = reporting;
        self.mouse.last_report = Some((cell.column, cell.line));
        if reporting {
            self.report_mouse(id, button_code(button), true, cell);
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        let now = Instant::now();
        let near = self.points(4.0);
        let again = self.mouse.last_click.is_some_and(|(t, cx, cy)| {
            now - t < MULTI_CLICK && (x - cx).abs() < near && (y - cy).abs() < near
        });
        self.mouse.clicks = if again { self.mouse.clicks % 3 + 1 } else { 1 };
        self.mouse.last_click = Some((now, x, y));
        let kind = match self.mouse.clicks {
            1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        let mut term = pane.term.lock();
        let point = grid_point(cell);
        term.selection = Some(Selection::new(kind, point, cell.side));
        drop(term);
        self.window.request_redraw();
    }

    /// One click goes to a pane, and two make it fill the window or go back to what it was.
    fn overview_clicked(&mut self, id: PaneId) {
        let now = Instant::now();
        let last = self.mouse.overview_click.take();
        if let Some((time, pane, went)) = last
            && pane == id
            && now - time < MULTI_CLICK
        {
            if self.strip.len() > 1 {
                self.flash = Some((id, now));
                self.window.request_redraw();
            }
            // One that already fills the window was only being gone to.
            if !(went && self.strip.is_full(id, &self.frame())) {
                self.toggle_full(id);
            }
            return;
        }
        let elsewhere = id != self.focus;
        let moved = self.set_focus(id);
        self.mouse.overview_click = Some((now, id, elsewhere || moved));
    }

    /// The pane under the mouse in the overview.
    fn hovered(&self) -> Option<PaneId> {
        let mouse = &self.mouse;
        let row = self.points(theme::TOP_BAR)..self.frame().area.y;
        let over = mouse.inside && mouse.drag.is_none() && mouse.resize.is_none();
        let over = over && row.contains(&mouse.y);
        over.then(|| self.overview().at(mouse.x)).flatten()
    }

    fn mouse_moved(&mut self, position: PhysicalPosition<f64>) {
        let hovered = (self.hovered(), self.over_button());
        self.mouse.inside = true;
        (self.mouse.x, self.mouse.y) = (position.x as f32, position.y as f32);
        if (self.hovered(), self.over_button()) != hovered {
            self.window.request_redraw();
        }

        if let Some(resize) = self.mouse.resize {
            let frame = self.frame();
            self.strip.resize(&resize, self.mouse.x, &frame);
            self.rearrange();
            return;
        }

        let drag = self.mouse.drag;
        let above_panes = self.mouse.y < self.frame().area.y;
        let cursor = if above_panes && drag.is_none() {
            CursorIcon::Default
        } else if drag.is_none() && self.divider_under_mouse().is_some() {
            CursorIcon::ColResize
        } else {
            CursorIcon::Text
        };
        if cursor != self.cursor {
            self.cursor = cursor;
            self.window.set_cursor(cursor);
        }
        let hovered = self.arrangement.at(self.mouse.x, self.mouse.y);
        let Some(id) = drag.map(|(id, _)| id).or(hovered) else {
            return;
        };
        let (Some(cell), Some(pane)) = (self.cell(id), self.panes.get(&id)) else {
            return;
        };

        match drag {
            Some((_, MouseButton::Left)) if !self.mouse.reporting => {
                let mut term = pane.term.lock();
                let point = grid_point(cell);
                if let Some(selection) = &mut term.selection {
                    selection.update(point, cell.side);
                    drop(term);
                    self.window.request_redraw();
                }
            }
            Some(_) if !self.mouse.reporting => {}
            _ => {
                let mode = pane.mode();
                let wanted = match drag {
                    Some(_) => mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION),
                    None => mode.contains(TermMode::MOUSE_MOTION) && !self.modifiers.shift_key(),
                };
                let at = Some((cell.column, cell.line));
                if wanted && self.mouse.last_report != at {
                    self.mouse.last_report = at;
                    // 32 marks motion, and 3 means no button.
                    let button = drag.map_or(3, |(_, button)| button_code(button));
                    self.report_mouse(id, 32 + button, true, cell);
                }
            }
        }
    }

    fn divider_under_mouse(&self) -> Option<usize> {
        let reach = self.points(theme::DIVIDER_REACH);
        self.arrangement
            .divider_at(self.mouse.x, self.mouse.y, reach)
    }

    fn mouse_released(&mut self, button: MouseButton) {
        if button == MouseButton::Left && self.mouse.resize.take().is_some() {
            return;
        }
        let Some((id, held)) = self.mouse.drag else {
            return;
        };
        if held != button {
            return;
        }
        self.mouse.drag = None;
        if self.mouse.reporting
            && let Some(cell) = self.cell(id)
        {
            self.report_mouse(id, button_code(button), false, cell);
        }
    }

    fn report_mouse(&self, id: PaneId, button: u8, pressed: bool, cell: Cell) {
        if let Some(pane) = self.panes.get(&id)
            && let Some(bytes) = input::mouse(
                button,
                pressed,
                cell.column,
                cell.line.max(0) as usize,
                self.modifiers,
                pane.mode(),
            )
        {
            pane.write(bytes);
        }
    }

    fn scrolled(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        let (x, y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x * 3.0 * self.renderer.text.cell_width, y),
            MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
        };
        // A swipe keeps to the direction it starts in.
        if phase == TouchPhase::Started || matches!(delta, MouseScrollDelta::LineDelta(..)) {
            self.mouse.sideways = None;
        }
        if x != 0.0 || y != 0.0 {
            self.mouse.sideways.get_or_insert(x.abs() > y.abs());
        }
        if self.mouse.sideways == Some(true) {
            if self.mouse.resize.is_none() && self.mouse.drag.is_none() {
                self.slide = None;
                self.swiping = true;
                self.scroll_to(self.strip.scroll - x);
                // A mouse wheel doesn't say when it stops.
                let over =
                    phase == TouchPhase::Ended || matches!(delta, MouseScrollDelta::LineDelta(..));
                self.settle_due = over.then(|| Instant::now() + theme::SETTLE_DELAY);
            }
            return;
        }
        let Some(id) = self.arrangement.at(self.mouse.x, self.mouse.y) else {
            return;
        };
        let (Some(cell), Some(pane)) = (self.cell(id), self.panes.get_mut(&id)) else {
            return;
        };
        pane.scroll_remainder += match delta {
            MouseScrollDelta::LineDelta(_, y) => y * 3.0,
            MouseScrollDelta::PixelDelta(p) => p.y as f32 / pane.size.cell_height as f32,
        };
        let lines = pane.scroll_remainder.trunc();
        pane.scroll_remainder -= lines;
        let lines = lines as i32;
        if lines == 0 {
            return;
        }

        let mode = pane.mode();
        let count = lines.unsigned_abs() as usize;
        if mode.intersects(TermMode::MOUSE_MODE) && !self.modifiers.shift_key() {
            let button = if lines > 0 { 64 } else { 65 };
            for _ in 0..count {
                self.report_mouse(id, button, true, cell);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // Full-screen programs have no scrollback, so scroll with the arrow keys.
            let arrow = if lines > 0 {
                NamedKey::ArrowUp
            } else {
                NamedKey::ArrowDown
            };
            let none = ModifiersState::empty();
            if let Some(bytes) = input::key(&Key::Named(arrow), None, none, mode) {
                pane.write(bytes.repeat(count));
            }
        } else {
            pane.term.lock().scroll_display(Scroll::Delta(lines));
            self.window.request_redraw();
        }
    }
}

/// The folder and then the branch, each in its colour, in at most `columns`.
fn info_letters(info: &Info, columns: usize) -> Vec<(char, Rgb)> {
    let branch = info::fit(info.branch.as_deref().unwrap_or_default(), columns);
    let gap = if branch.is_empty() { 0 } else { INFO_GAP };
    let folder = info::fit(&info.folder, columns.saturating_sub(branch.width() + gap));
    let folder = folder.chars().map(|letter| (letter, theme::INFO));
    let gap = std::iter::repeat_n((' ', theme::INFO), gap);
    let branch = branch.chars().map(|letter| (letter, theme::BRANCH));
    folder.chain(gap).chain(branch).collect()
}

fn button_code(button: MouseButton) -> u8 {
    match button {
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        _ => 0,
    }
}

fn grid_point(cell: Cell) -> Point {
    Point::new(Line(cell.line), Column(cell.column))
}
