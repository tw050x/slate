//! Every look-and-feel decision lives here. There is no config file by design.

use std::ops::Range;
use std::time::Duration;

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use winit::dpi::LogicalSize;

pub const FONT: &str = "Menlo";
/// Tried in order for symbols that would otherwise come out as emoji, such as `⏺`.
pub const SYMBOL_FONTS: [&str; 2] = ["STIX Two Math", "Apple Symbols"];
/// Nominal size in points. Nudged slightly so that a cell is a whole number of pixels wide.
pub const FONT_SIZE: f32 = 13.0;
/// Nominal size of the clock, and the time and folder on command cards, in points.
pub const SMALL_FONT_SIZE: f32 = 10.5;
/// Space between a pane's edge and its text, in points.
pub const PADDING: f32 = 14.0;
/// How far the card behind a submitted command reaches above and below its text, in points. The
/// rest of the empty line on each side is left as space.
pub const COMMAND_PADDING: f32 = 5.0;
/// Space between the edge of a command card and its text, and above the info row, in points.
pub const BOX_PADDING: f32 = 8.0;
/// Space between the info row and the input row, in points.
pub const BOX_ROW_GAP: f32 = 4.0;
/// Corner radius macOS gives the window, in points.
const WINDOW_RADIUS: f32 = 16.0;
/// Corner radius of command cards, in points. Shares a centre with the window's
/// corners, so the gap between the two stays even all the way round.
pub const BOX_RADIUS: f32 = WINDOW_RADIUS - (PADDING - BOX_PADDING);
/// Empty strip along the top of the window that holds the traffic lights and drags it, in points.
/// Matches the system title bar height.
pub const TOP_BAR: f32 = 32.0;
/// Space at the right of the top bar, in points. The same as macOS leaves beside the traffic
/// lights.
pub const HEADER_MARGIN: f32 = 9.0;
/// Left end of the top bar, where the traffic lights are, in points.
pub const LIGHTS_WIDTH: f32 = 80.0;
/// The button beside them that goes to the next pane that needs you: its height, its corner radius
/// and the space on each side of its text, in points.
pub const BUTTON: f32 = 18.0;
pub const BUTTON_RADIUS: f32 = 5.0;
pub const BUTTON_PADDING: f32 = 7.0;
/// How long the top bar says that it is checking for updates at least, so that it can be seen.
pub const CHECKING: Duration = Duration::from_millis(1200);
/// The row below the top bar that shows the whole strip, in points.
pub const OVERVIEW_ROW: f32 = 12.0;
/// Space between panes in the overview, in points.
pub const OVERVIEW_GAP: f32 = 2.0;
/// The window that slides over the overview, in points.
pub const OVERVIEW_FRAME_RADIUS: f32 = 3.0;
pub const OVERVIEW_FRAME_LINE: f32 = 1.5;
/// How strongly it shows, from 0 to 1: its border, what is inside, and how far it is about to slide
/// by itself to line up.
pub const OVERVIEW_FRAME: f32 = 0.45;
pub const OVERVIEW_TINT: f32 = 0.1;
pub const OVERVIEW_SETTLING: f32 = 0.8;
/// How long it stays once the strip is still, and then takes to fade away.
pub const OVERVIEW_HOLD: Duration = Duration::from_millis(500);
pub const OVERVIEW_FADE: Duration = Duration::from_millis(300);
/// How much lighter a pane in the overview gets under the mouse, from 0 to 1.
pub const OVERVIEW_HOVER: f32 = 0.14;
/// The flash when one is double clicked: how long it takes, the part of that in which it gets
/// brighter, how bright that is from 0 to 1, and how far it grows on every side, in points.
pub const FLASH: Duration = Duration::from_millis(450);
pub const FLASH_RISE: f32 = 0.2;
pub const FLASH_STRENGTH: f32 = 0.6;
pub const FLASH_GROWTH: f32 = 12.0;
/// How often things that fade are redrawn.
pub const FRAME: Duration = Duration::from_millis(16);
/// How long a working pane takes to glow and fade again, and how often that is redrawn.
pub const PULSE: Duration = Duration::from_millis(1600);
pub const PULSE_STEP: Duration = Duration::from_millis(66);
/// The smallest the window can be made, in points. One pane is then about 54 columns by 11 lines.
pub const MIN_WINDOW: LogicalSize<f64> = LogicalSize::new(480.0, 300.0);
/// Columns a new pane has at least, even when that is more than half the window.
pub const NEW_PANE_COLUMNS: usize = 80;
/// The narrowest a pane can be dragged, in points.
pub const MIN_PANE_WIDTH: f32 = 160.0;
/// How close to the line between panes the mouse has to be to drag it, in points.
pub const DIVIDER_REACH: f32 = 4.0;
/// How close a pane has to stop to the edge of the window for the strip to slide the rest of the
/// way, in points.
pub const SETTLE_REACH: f32 = 48.0;
/// How long after a swipe it does so. Long enough to tell that the strip isn't about to coast.
pub const SETTLE_DELAY: Duration = Duration::from_millis(80);
/// How long the panes take to slide to the one you go to.
pub const SLIDE: Duration = Duration::from_millis(220);
/// Thickness of the line between panes, in points.
pub const DIVIDER: f32 = 1.0;
/// How far a line between panes takes to fade in below the top bar, in points.
pub const DIVIDER_FADE: f32 = 64.0;
pub const SCROLLBACK: usize = 10_000;

pub const BACKGROUND: Rgb = rgb(0x121416);
pub const FOREGROUND: Rgb = rgb(0xdfe2e6);
pub const CURSOR: Rgb = rgb(0xc5cad0);
/// Behind submitted commands.
pub const CARD: Rgb = rgb(0x1b1e22);
/// The clock in the top bar. The same green as the time on submitted commands.
pub const CLOCK: Rgb = ANSI[2];
/// The folder above the input.
pub const INFO: Rgb = rgb(0x8b939b);
/// The git branch above the input.
pub const BRANCH: Rgb = rgb(0xf87171);
/// How much panes other than the focused one fade into the background, from 0 to 1.
pub const INACTIVE_FADE: f32 = 0.45;
pub const SELECTION: Rgb = rgb(0x3a4047);
pub const DIVIDER_COLOR: Rgb = rgb(0x2e3237);
/// Panes in the overview with nothing going on.
pub const IDLE: Rgb = rgb(0x282c31);
/// The focused one of several.
pub const IDLE_FOCUSED: Rgb = rgb(0x3a4047);
/// Panes whose work has finished since they were last looked at.
pub const FINISHED: Rgb = ANSI[2];
/// Panes that can't go on without you, and the button that goes to them.
pub const WAITING: Rgb = ANSI[3];
/// Panes that are working, when it isn't an agent with a colour of its own.
pub const WORKING: Rgb = ANSI[4];
/// Letters of the time while they are changing.
pub const SCRAMBLED: Rgb = rgb(0xb5f2c9);
/// How brightly letters fall through those at first, from 0 to 1.
pub const RAIN: f32 = 0.8;
/// How many rows they fall on each side, and the height of a row in points.
pub const RAIN_ROWS: i32 = 2;
pub const RAIN_ROW: f32 = 9.5;
pub const RAIN_FRAME: Duration = Duration::from_millis(33);
/// How long until the time next gets a letter wrong, at random, and how long until that is put
/// right.
pub const ERROR_EVERY: Range<Duration> = Duration::from_secs(20)..Duration::from_secs(60);
pub const ERROR_HOLD: Duration = Duration::from_millis(2400);
/// How strongly the focused pane glows while it works or waits, next to 1 for the others. You are already
/// looking at it.
pub const FOCUSED_GLOW: f32 = 0.45;

/// An AI agent, which gets a pane to itself while it runs.
#[derive(Debug, PartialEq)]
pub struct Agent {
    /// Name of its program or script.
    pub command: &'static str,
    /// Of its pane in the overview while it works.
    pub color: Rgb,
}

pub const AGENTS: [Agent; 17] = [
    agent("claude", 0xd97757),
    agent("codex", 0xdfe2e6),
    agent("copilot", 0xc084fc),
    agent("opencode", 0xfab283),
    agent("gemini", 0x7baaf7),
    agent("cursor-agent", 0xb8bec5),
    agent("aider", 0x4ade80),
    agent("amp", 0xf87171),
    agent("goose", 0x5eead4),
    agent("crush", 0xf472b6),
    agent("qwen", 0xa78bfa),
    agent("droid", 0xfb923c),
    agent("kiro-cli", 0xb794f6),
    agent("auggie", 0x86efac),
    agent("grok", 0xc8cdd2),
    agent("vibe", 0xfbbf24),
    agent("kimi", 0x67e8f9),
];

const fn agent(command: &'static str, color: u32) -> Agent {
    Agent {
        command,
        color: rgb(color),
    }
}

const ANSI: [Rgb; 16] = [
    rgb(0x060708), // black
    rgb(0xf87171), // red
    rgb(0x4ade80), // green
    rgb(0xfacc15), // yellow
    rgb(0x60a5fa), // blue
    rgb(0xc084fc), // magenta
    rgb(0x22d3ee), // cyan
    rgb(0xc8cdd2), // white
    rgb(0x818991), // bright black
    rgb(0xfca5a5), // bright red
    rgb(0x86efac), // bright green
    rgb(0xfde047), // bright yellow
    rgb(0x93c5fd), // bright blue
    rgb(0xd8b4fe), // bright magenta
    rgb(0x67e8f9), // bright cyan
    rgb(0xf8fafc), // bright white
];

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// Resolve a cell colour, honouring any palette overrides set by the running program.
pub fn resolve(color: Color, overrides: &Colors) -> Rgb {
    match color {
        Color::Spec(rgb) => rgb,
        Color::Indexed(index) => palette(index as usize, overrides),
        Color::Named(name) => palette(name as usize, overrides),
    }
}

/// Look up a colour by its index in alacritty's extended palette.
pub fn palette(index: usize, overrides: &Colors) -> Rgb {
    const FG: usize = NamedColor::Foreground as usize;
    const BG: usize = NamedColor::Background as usize;
    const CUR: usize = NamedColor::Cursor as usize;
    const DIM_BLACK: usize = NamedColor::DimBlack as usize;
    const DIM_WHITE: usize = NamedColor::DimWhite as usize;
    const DIM_FG: usize = NamedColor::DimForeground as usize;

    if index < alacritty_terminal::term::color::COUNT
        && let Some(rgb) = overrides[index]
    {
        return rgb;
    }
    match index {
        0..=15 => ANSI[index],
        16..=231 => {
            let i = index - 16;
            let level = |n: usize| if n == 0 { 0 } else { (55 + n * 40) as u8 };
            Rgb {
                r: level(i / 36),
                g: level(i / 6 % 6),
                b: level(i % 6),
            }
        }
        232..=255 => {
            let v = (8 + (index - 232) * 10) as u8;
            Rgb { r: v, g: v, b: v }
        }
        BG => BACKGROUND,
        CUR => CURSOR,
        DIM_BLACK..=DIM_WHITE => dim(ANSI[index - DIM_BLACK]),
        DIM_FG => dim(FOREGROUND),
        FG => FOREGROUND,
        _ => FOREGROUND,
    }
}

/// A colour part of the way from `a` to `b`.
pub fn blend(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * part).round() as u8;
    Rgb {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
    }
}

/// Fade a colour towards the background.
pub fn dim(c: Rgb) -> Rgb {
    let mix = |a: u8, b: u8| ((a as u16 * 2 + b as u16) / 3) as u8;
    Rgb {
        r: mix(c.r, BACKGROUND.r),
        g: mix(c.g, BACKGROUND.g),
        b: mix(c.b, BACKGROUND.b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_palette() {
        let none = Colors::default();
        assert_eq!(palette(16, &none), rgb(0x000000));
        assert_eq!(palette(196, &none), rgb(0xff0000));
        assert_eq!(palette(231, &none), rgb(0xffffff));
        assert_eq!(palette(232, &none), rgb(0x080808));
        assert_eq!(palette(255, &none), rgb(0xeeeeee));
    }

    #[test]
    fn programs_can_override_colours() {
        let mut colors = Colors::default();
        colors[1] = Some(rgb(0x123456));
        assert_eq!(resolve(Color::Indexed(1), &colors), rgb(0x123456));
        assert_eq!(
            resolve(Color::Named(NamedColor::Background), &colors),
            BACKGROUND
        );
    }
}
