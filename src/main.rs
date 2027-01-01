mod agents;
mod blocks;
mod info;
mod input;
mod layout;
mod pane;
mod render;
mod shell;
mod swap;
mod text;
mod theme;
mod update;
mod view;

use std::collections::HashMap;
use std::error::Error;
use std::io;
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
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::window::{CursorIcon, Window, WindowId};

use info::Info;
use layout::{Arrangement, Direction, Node, PaneId, Rect, Split};
use pane::{GridSize, Pane, PaneEvent};
use render::{PaneView, Renderer};
use swap::Swap;
use view::{INDENT, View};

const MULTI_CLICK: Duration = Duration::from_millis(400);
/// How long after output the folder, branch and program catch up. Batches bursts of output together.
const INFO_DELAY: Duration = Duration::from_millis(100);
/// How long the input field lingers after enter. Most commands finish sooner, and then the
/// field never visibly goes away.
const FIELD_LINGER: Duration = Duration::from_millis(60);
/// Columns between the folder and the branch.
const INFO_GAP: usize = 2;
/// Splits that would leave a pane smaller than this are refused.
const MIN_COLUMNS: usize = 10;
const MIN_LINES: usize = 3;

fn main() -> Result<(), Box<dyn Error>> {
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
                Ok(state) => self.state = Some(state),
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
        }
        if state.redraw_due.is_some_and(|due| due <= Instant::now()) {
            state.redraw_due = None;
            state.window.request_redraw();
        }
        let (clock, until_next) = info::clock();
        if clock != state.clock {
            state.old_clock = std::mem::replace(&mut state.clock, clock);
            state.clock_swap = Swap::start();
            state.window.request_redraw();
        }
        let next = Instant::now() + until_next;
        let next = [state.info_due, state.redraw_due]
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
    /// Pane the current drag started in, and the button held. Stays the target until release.
    drag: Option<(PaneId, MouseButton)>,
    /// Whether that drag is reported to the program rather than selecting text.
    reporting: bool,
    last_report: Option<(usize, i32)>,
    last_click: Option<(Instant, f32, f32)>,
    clicks: u8,
}

struct Tab {
    root: Node,
    /// The pane that has focus whenever the tab is showing.
    focus: PaneId,
}

impl Tab {
    fn new(pane: PaneId) -> Self {
        Tab {
            root: Node::Pane(pane),
            focus: pane,
        }
    }
}

struct State {
    window: Arc<Window>,
    renderer: Renderer,
    proxy: EventLoopProxy<PaneEvent>,
    clipboard: Clipboard,
    /// Never empty.
    tabs: Vec<Tab>,
    /// Index of the tab that is showing.
    current: usize,
    /// The panes of every tab.
    panes: HashMap<PaneId, Pane>,
    /// Where the panes of the current tab are.
    arrangement: Arrangement,
    next_id: PaneId,
    modifiers: ModifiersState,
    mouse: Mouse,
    cursor: CursorIcon,
    /// When to next look up folders and branches.
    info_due: Option<Instant>,
    /// When to draw a frame that was put off.
    redraw_due: Option<Instant>,
    clock: String,
    /// What the clock said before, and when it changed.
    old_clock: String,
    clock_swap: Swap,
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
            .with_min_inner_size(LogicalSize::new(240.0, 180.0))
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true);
        let window = Arc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        window.set_cursor(CursorIcon::Text);

        let first = 1;
        let clock = info::clock().0;
        let mut state = State {
            renderer: Renderer::new(window.clone())?,
            window,
            proxy,
            clipboard: Clipboard::new()?,
            tabs: vec![Tab::new(first)],
            current: 0,
            panes: HashMap::new(),
            arrangement: Arrangement::default(),
            next_id: first + 1,
            modifiers: ModifiersState::empty(),
            mouse: Mouse::default(),
            cursor: CursorIcon::Text,
            info_due: None,
            redraw_due: None,
            old_clock: clock.clone(),
            clock,
            clock_swap: Swap::start(),
        };
        state.rearrange();
        state.spawn(first)?;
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

    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }

    /// The pane with focus.
    fn focus(&self) -> PaneId {
        self.tabs[self.current].focus
    }

    fn arrange(&self, tab: &Tab) -> Arrangement {
        let size = self.window.inner_size();
        let top = self.points(theme::TOP_BAR);
        let area = Rect {
            x: 0.0,
            y: top,
            w: size.width as f32,
            h: (size.height as f32 - top).max(0.0),
        };
        tab.root.arrange(area, self.divider())
    }

    fn grid_size(&self, rect: Rect) -> GridSize {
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
            lines: (((rect.h - padding - self.field_gap()) / ch) as usize).max(1),
            cell_width: cw as u16,
            cell_height: ch as u16,
        }
    }

    /// Top left of a pane's text. Measured from the bottom, where the input field is.
    fn origin(&self, rect: Rect, size: GridSize) -> [f32; 2] {
        let padding = self.points(theme::PADDING);
        let height = size.lines as f32 * size.cell_height as f32;
        let bottom = rect.y + rect.h - padding - self.field_gap();
        [rect.x + padding, bottom - height]
    }

    /// Space between output and the box or card next to it: what is left of an empty line once
    /// a card has reached into it.
    fn space(&self) -> f32 {
        self.renderer.text.cell_height - self.points(theme::COMMAND_PADDING)
    }

    /// How far to move output down from its usual rows, so that the space between it and the
    /// input box is always the same.
    fn output_shift(&self, pane: &Pane) -> f32 {
        if pane.view.ends_with_command() {
            -self.points(theme::COMMAND_PADDING)
        } else if pane.view.field_row().is_none() {
            self.points(theme::BOX_ROW_GAP)
        } else {
            0.0
        }
    }

    /// Space between the output and the input field: the info row and what surrounds it.
    fn field_gap(&self) -> f32 {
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
                let field = self.origin(rect, pane.size)[1] + row as f32 * ch + self.field_gap();
                field - self.points(theme::BOX_ROW_GAP) - ch
            }
            None => rect.y + rect.h - self.points(theme::PADDING) - ch,
        }
    }

    /// Recompute where everything goes, and resize the terminals to fit.
    fn rearrange(&mut self) {
        for i in 0..self.tabs.len() {
            let arrangement = self.arrange(&self.tabs[i]);
            for (id, rect) in &arrangement.panes {
                let size = self.grid_size(*rect);
                if let Some(pane) = self.panes.get_mut(id) {
                    if i != self.current {
                        pane.update_view();
                    }
                    pane.resize(size);
                }
            }
            if i == self.current {
                self.arrangement = arrangement;
            }
        }
        self.window.request_redraw();
    }

    fn spawn(&mut self, id: PaneId) -> io::Result<()> {
        let rect = self.arrangement.rect(id).expect("pane is in the layout");
        let pane = Pane::spawn(id, self.grid_size(rect), self.proxy.clone())?;
        self.panes.insert(id, pane);
        Ok(())
    }

    fn split(&mut self, split: Split) {
        let (id, focus) = (self.next_id, self.focus());
        self.tab().root.split(focus, split, id);
        let arrangement = self.arrange(&self.tabs[self.current]);
        let fits = arrangement.rect(id).is_some_and(|rect| {
            let size = self.grid_size(rect);
            size.columns >= MIN_COLUMNS && size.lines >= MIN_LINES
        });
        if !fits {
            self.tab().root.remove(id);
            return;
        }
        self.next_id += 1;
        self.rearrange();
        if let Err(error) = self.spawn(id) {
            eprintln!("slate: could not start a shell: {error}");
            self.tab().root.remove(id);
            self.rearrange();
            return;
        }
        self.set_focus(id);
    }

    fn close(&mut self, id: PaneId) {
        if self.panes.remove(&id).is_none() {
            return;
        }
        if self.mouse.drag.is_some_and(|(pane, _)| pane == id) {
            self.mouse.drag = None;
        }
        let Some(i) = self.tabs.iter().position(|tab| tab.root.contains(id)) else {
            return;
        };
        let had_focus = id == self.focus();
        let tab = &mut self.tabs[i];
        if let Some(next) = tab.root.remove(id) {
            if tab.focus == id {
                tab.focus = next;
            }
        } else if self.tabs.len() > 1 {
            self.tabs.remove(i);
            if i < self.current || self.current == self.tabs.len() {
                self.current -= 1;
            }
            if had_focus {
                self.update_tab_views();
            }
        } else {
            // That was the last pane, so slate is about to quit.
            return;
        }
        self.rearrange();
        if had_focus {
            self.report_focus(true);
        }
    }

    fn set_focus(&mut self, id: PaneId) {
        if id != self.focus() {
            self.report_focus(false);
            self.tab().focus = id;
            self.report_focus(true);
            self.window.request_redraw();
        }
    }

    // --- Tabs ---

    fn new_tab(&mut self) {
        let (id, previous) = (self.next_id, self.current);
        self.next_id += 1;
        self.report_focus(false);
        self.mouse.drag = None;
        self.tabs.push(Tab::new(id));
        self.current = self.tabs.len() - 1;
        self.rearrange();
        if let Err(error) = self.spawn(id) {
            eprintln!("slate: could not start a shell: {error}");
            self.tabs.pop();
            self.current = previous;
            self.rearrange();
            self.report_focus(true);
        }
    }

    fn select_tab(&mut self, i: usize) {
        if i == self.current || i >= self.tabs.len() {
            return;
        }
        self.report_focus(false);
        self.mouse.drag = None;
        self.current = i;
        self.update_tab_views();
        self.rearrange();
        self.report_focus(true);
    }

    /// Bring the panes of a tab that is about to show up to date.
    fn update_tab_views(&mut self) {
        let root = &self.tabs[self.current].root;
        for (id, pane) in &mut self.panes {
            if root.contains(*id) {
                pane.update_view();
            }
        }
    }

    /// Where the tabs are in the top bar.
    /// Columns kept for the clock at the right of the top bar. Always enough for the longest time,
    /// so that tabs don't move when it changes. It gets shorter when space is short, and then goes.
    fn clock_columns(&self) -> usize {
        let bar = self.window.inner_size().width as f32 - self.points(theme::TABS_LEFT);
        let tabs = self.tabs.len() as f32 * self.points(theme::TAB_WIDTH_BY_CLOCK);
        [info::CLOCK_COLUMNS, info::PLAIN_CLOCK_COLUMNS]
            .into_iter()
            .find(|columns| tabs + self.clock_width(*columns) <= bar)
            .unwrap_or(0)
    }

    /// Width of the clock and the space to its right.
    fn clock_width(&self, columns: usize) -> f32 {
        if columns == 0 {
            return 0.0;
        }
        columns as f32 * self.renderer.text.small_width + self.points(theme::PADDING)
    }

    /// Where the top of small text goes for it to be in the middle of the top bar.
    fn top_bar_text(&self) -> f32 {
        // Small text sits on the baseline of normal text, so its middle is lower. Capitals are
        // about 0.7 of the font size tall.
        let lift = self.points(0.7 * (theme::FONT_SIZE - theme::SMALL_FONT_SIZE) / 2.0);
        let space = self.points(theme::TOP_BAR) - self.renderer.text.cell_height;
        (space / 2.0).round() - lift
    }

    fn draw_clock(&mut self) {
        let fitted = |clock: &str| match self.clock_columns() {
            0 => String::new(),
            info::PLAIN_CLOCK_COLUMNS => info::plain_clock(clock).into(),
            _ => clock.into(),
        };
        let (old, new) = (fitted(&self.old_clock), fitted(&self.clock));
        let clock = self.clock_swap.right_aligned(&old, &new);
        let right = self.window.inner_size().width as f32;
        let x = right - self.clock_width(clock.width());
        let y = self.top_bar_text();
        self.renderer.small_label(&clock, [x, y], theme::CLOCK);
    }

    fn tab_rects(&self) -> Vec<Rect> {
        let gap = self.points(theme::TAB_GAP);
        let left = self.points(theme::TABS_LEFT);
        let bar = Rect {
            x: left,
            y: gap,
            w: self.window.inner_size().width as f32
                - left
                - gap
                - self.clock_width(self.clock_columns()),
            h: self.points(theme::TOP_BAR) - 2.0 * gap,
        };
        layout::tabs(bar, self.tabs.len(), self.points(theme::TAB_WIDTH), gap)
    }

    fn draw_tabs(&mut self) {
        /// Columns a tab's name keeps before the pill gives way.
        const MIN_NAME: f32 = 5.0;
        let pill_gap = self.points(theme::PILL_GAP);
        let pill_padding = self.points(theme::PILL_PADDING);
        let pill_radius = self.points(theme::PILL_RADIUS);
        let padding = self.points(theme::TAB_PADDING);
        let radius = self.points(theme::TAB_RADIUS);
        let border = self.points(theme::BORDER_WIDTH).max(1.0);
        let cw = self.renderer.text.small_width;
        let y = self.top_bar_text();
        for (i, rect) in self.tab_rects().into_iter().enumerate() {
            let color = if i == self.current {
                self.renderer.card(rect, radius, theme::TAB);
                theme::FOREGROUND
            } else {
                theme::INFO
            };
            self.renderer.outline(rect, radius, border);
            let Some(pane) = self.panes.get(&self.tabs[i].focus) else {
                continue;
            };
            let mut room = rect.w - 2.0 * padding;

            // The focused pane's agent, or else the one in the oldest pane that has one.
            let agent = pane.info.agent.or_else(|| {
                let root = &self.tabs[i].root;
                let agents = self.panes.iter().filter(|(id, _)| root.contains(**id));
                let agents = agents.filter_map(|(id, pane)| Some((id, pane.info.agent?)));
                agents.min_by_key(|(id, _)| **id).map(|(_, agent)| agent)
            });
            if let Some(agent) = agent {
                let w = agent.label.len() as f32 * cw + 2.0 * pill_padding;
                // The name matters more when space is short.
                if room - w >= MIN_NAME * cw {
                    let pill = Rect {
                        x: rect.x + rect.w - pill_gap - w,
                        y: rect.y + pill_gap,
                        w,
                        h: rect.h - 2.0 * pill_gap,
                    };
                    self.renderer.card(pill, pill_radius, agent.color);
                    let text = [pill.x + pill_padding, y];
                    self.renderer
                        .small_label(agent.label, text, theme::BACKGROUND);
                    room = pill.x - padding - (rect.x + padding);
                }
            }
            let columns = (room / cw) as usize;
            let fitted =
                |name: &str| -> Vec<char> { info::fit_start(name, columns).chars().collect() };
            let new = fitted(pane.name());
            let old = pane.old_name.as_deref().map_or(new.clone(), fitted);
            let name = pane.name_swap.left_aligned(&old, &new, ' ');
            let name: String = name.into_iter().collect();
            self.renderer
                .small_label(&name, [rect.x + padding, y], color);
        }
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

    fn pane_event(&mut self, PaneEvent { pane: id, event }: PaneEvent) {
        let Some(pane) = self.panes.get_mut(&id) else {
            return;
        };
        match event {
            Event::Title(title) => {
                if pane.title_changed(&title) {
                    self.window.request_redraw();
                }
            }
            Event::Wakeup => {
                if self.arrangement.rect(id).is_some() {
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
    }

    // --- Window events ---

    fn window_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                self.renderer.resize(size.width, size.height);
                self.rearrange();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.renderer.set_scale(scale_factor as f32);
                self.rearrange();
            }
            WindowEvent::Occluded(false) => self.window.request_redraw(),
            WindowEvent::Focused(focused) => {
                self.report_focus(focused);
                self.update_info();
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
            WindowEvent::MouseWheel { delta, .. } => self.scrolled(delta),
            _ => {}
        }
    }

    fn draw(&mut self) {
        if let Some(due) = self.update_views() {
            self.redraw_due = Some(due);
            return;
        }
        let window_focused = self.window.has_focus();
        let field_gap = self.field_gap();

        self.renderer.begin();
        for (id, rect) in self.arrangement.panes.clone() {
            self.draw_input_box(id, rect);
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let origin = self.origin(rect, pane.size);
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
                field_gap,
                output_shift,
            });
        }
        // Lines that reach the top bar fade out below it.
        let top = self.arrangement.panes.iter().map(|(_, rect)| rect.y);
        let top = top.fold(f32::INFINITY, f32::min);
        let fade = self.points(theme::DIVIDER_FADE);
        for divider in &self.arrangement.dividers {
            let reaches_top = divider.h > divider.w && divider.y <= top;
            let fade = if reaches_top {
                fade.min(divider.h)
            } else {
                0.0
            };
            self.renderer.divider(*divider, fade);
        }
        if let Some(next) = self.next_swap() {
            self.redraw_due = Some(self.redraw_due.map_or(next, |due| due.min(next)));
        }
        self.draw_tabs();
        self.draw_clock();
        self.window.pre_present_notify();
        if !self.renderer.present() {
            self.window.request_redraw();
        }
    }

    /// Work out what every pane of the current tab shows. If a command was only just submitted, returns when to
    /// draw instead, leaving the last frame up until then.
    fn update_views(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let mut wait = None;
        let mut views = Vec::new();
        for (id, pane) in &mut self.panes {
            if self.arrangement.rect(*id).is_none() {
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

    /// When to draw the next letter of any text that is changing.
    fn next_swap(&self) -> Option<Instant> {
        let clock = self.clock.width().max(self.old_clock.width());
        let tab = self.points(theme::TAB_WIDTH) / self.renderer.text.small_width;
        let names = self.panes.values().filter_map(|pane| {
            let length = |name: &str| name.chars().count().min(tab as usize);
            let old = length(pane.old_name.as_deref()?);
            pane.name_swap.next(old.max(length(pane.name())))
        });
        let panes = self.panes.values().filter_map(|pane| {
            let length = |info: &Info| {
                let branch = info.branch.as_deref().unwrap_or_default();
                info.folder.chars().count() + INFO_GAP + branch.chars().count()
            };
            let length = length(&pane.info).max(length(&pane.old_info));
            pane.info_swap.next(length)
        });
        let clock = self.clock_swap.next(clock);
        panes.chain(names).chain(clock).min()
    }

    /// The box at the bottom of a pane: folder and branch, and room for the input field below
    /// them.
    fn draw_input_box(&mut self, id: PaneId, rect: Rect) {
        let Some(pane) = self.panes.get(&id) else {
            return;
        };
        let cw = self.renderer.text.cell_width;
        let padding = self.points(theme::PADDING);
        let inside = self.points(theme::BOX_PADDING);
        let outside = padding - inside;
        let (x, y) = (rect.x + padding, self.info_top(rect, pane));
        let top = y - inside;
        let border = Rect {
            x: rect.x + outside,
            y: top,
            w: rect.w - 2.0 * outside,
            h: rect.y + rect.h - outside - top,
        };

        let columns = pane.size.columns;
        let (old, new) = (
            info_letters(&pane.old_info, columns),
            info_letters(&pane.info, columns),
        );
        let letters = pane.info_swap.left_aligned(&old, &new, (' ', theme::INFO));

        let radius = self.points(theme::BOX_RADIUS);
        let width = self.points(theme::BORDER_WIDTH).max(1.0);
        // Only the corners in a corner of the window are rounded to follow it.
        let size = self.window.inner_size();
        let at_bottom = rect.y + rect.h >= size.height as f32;
        let at_left = rect.x <= 0.0;
        let at_right = rect.x + rect.w >= size.width as f32;
        let square = [!(at_bottom && at_left), !(at_bottom && at_right)];
        self.renderer.input_box(border, radius, width, square);
        let mut x = x;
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
            (CMD, "d", _) => self.split(Split::Vertical),
            (CMD_SHIFT, "d", _) => self.split(Split::Horizontal),
            (CMD, "w", _) => self.close(self.focus()),
            (CMD, "t", _) => self.new_tab(),
            (CMD_SHIFT, "[" | "{", _) => {
                self.select_tab((self.current + self.tabs.len() - 1) % self.tabs.len());
            }
            (CMD_SHIFT, "]" | "}", _) => self.select_tab((self.current + 1) % self.tabs.len()),
            // The last tab, however many there are.
            (CMD, "9", _) => self.select_tab(self.tabs.len() - 1),
            (CMD, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8", _) => {
                self.select_tab(usize::from(letter.as_bytes()[0] - b'1'));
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
            (CMD_ALT, _, Key::Named(NamedKey::ArrowLeft)) => self.focus_towards(Direction::Left),
            (CMD_ALT, _, Key::Named(NamedKey::ArrowRight)) => self.focus_towards(Direction::Right),
            (CMD_ALT, _, Key::Named(NamedKey::ArrowUp)) => self.focus_towards(Direction::Up),
            (CMD_ALT, _, Key::Named(NamedKey::ArrowDown)) => self.focus_towards(Direction::Down),
            _ => return false,
        }
        true
    }

    fn focus_towards(&mut self, direction: Direction) {
        let divider = self.divider();
        if let Some(id) = self.arrangement.neighbour(self.focus(), direction, divider) {
            self.set_focus(id);
        }
    }

    fn type_bytes(&mut self, bytes: Vec<u8>) {
        if let Some(pane) = self.panes.get(&self.focus()) {
            pane.write_input(bytes);
            self.window.request_redraw();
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
        let [left, top] = self.origin(rect, size);
        let y = self.mouse.y - top;
        let ch = size.cell_height as f32;
        let shift = self.output_shift(pane);
        let row = match pane.view.field_row() {
            Some(field) if self.mouse.y >= self.info_top(rect, pane) => {
                (((y - self.field_gap()) / ch) as usize).max(field)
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
            if button == MouseButton::Left {
                let tab = self.tab_rects().iter().position(|rect| rect.contains(x, y));
                if let Some(i) = tab {
                    self.select_tab(i);
                }
                let _ = self.window.drag_window();
            }
            return;
        }
        let Some(id) = self.arrangement.at(x, y) else {
            return;
        };
        self.set_focus(id);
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

    fn mouse_moved(&mut self, position: PhysicalPosition<f64>) {
        (self.mouse.x, self.mouse.y) = (position.x as f32, position.y as f32);

        let drag = self.mouse.drag;
        let in_top_bar = self.mouse.y < self.points(theme::TOP_BAR);
        let cursor = if in_top_bar && drag.is_none() {
            CursorIcon::Default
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

    fn mouse_released(&mut self, button: MouseButton) {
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

    fn scrolled(&mut self, delta: MouseScrollDelta) {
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
