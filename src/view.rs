//! Which line of a terminal appears on which row of its pane.
//!
//! Output sits at the bottom of the pane and builds upwards. While the shell waits for a
//! command, the lines being edited are the input field, which stays put when the output above
//! it is scrolled.

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;

use crate::shell::link;

/// Width of the arrow and the space after it. Panes keep this many columns spare on the right.
pub const INDENT: usize = 2;

/// How far above the pane to look for the start of a command that runs into it.
const MAX_COMMAND_LINES: i32 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    /// Line of the terminal. Negative in the scrollback.
    pub line: i32,
    /// Whether it belongs to a submitted command, including its time.
    pub command: bool,
    /// Whether to shift it right by `INDENT`, to line up with the text after the arrow.
    pub indent: bool,
    /// Whether it is the time and folder of a submitted command, shown in small text.
    pub small: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// What each row of the pane shows, from the top. `None` is empty.
    rows: Vec<Option<Row>>,
    /// Unused lines at the end of the screen, shown as empty rows at the top instead.
    blank: i32,
    /// Height of the input field. Zero when there isn't one.
    field: usize,
    top: Option<Top>,
}

/// The first line worth showing after a resize, which can push lines into the scrollback even
/// though there is room for them. While there is room, only clearing the screen adds to the
/// scrollback, so this holds for as long as the scrollback stays the same size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Top {
    line: i32,
    history: i32,
}

impl View {
    pub fn new<T>(term: &Term<T>, previous: &View) -> View {
        let grid = term.grid();
        let rows = grid.screen_lines() as i32;
        // Full-screen programs place everything themselves.
        if term.mode().contains(TermMode::ALT_SCREEN) {
            let row = |line| {
                Some(Row {
                    line,
                    command: false,
                    indent: false,
                    small: false,
                })
            };
            return View {
                rows: (0..rows).map(row).collect(),
                blank: previous.blank,
                field: 0,
                top: previous.top,
            };
        }

        let history = grid.history_size() as i32;
        let scrolled = grid.display_offset() as i32;
        let is_clear = |line: i32| grid[Line(line)].is_clear();
        let hyperlink = |line: i32| grid[Line(line)][Column(0)].hyperlink();
        let has_link = |line: i32, uri: &str| hyperlink(line).is_some_and(|l| l.uri() == uri);

        let cursor = grid.cursor.point.line.0;
        let last = (cursor + 1..rows)
            .rev()
            .find(|line| !is_clear(*line))
            .unwrap_or(cursor);
        let blank = rows - 1 - last;
        let field_start = (0..=cursor)
            .rev()
            .find(|line| has_link(*line, link::INPUT) || has_link(*line, link::SENT))
            .filter(|line| has_link(*line, link::INPUT));
        let (blank, field, bottom) = match field_start {
            Some(start) => {
                // Leave out empty lines above the field, so the space there is always the same.
                let bottom = (-history..start).rev().find(|line| !is_clear(*line));
                (blank, last - start + 1, bottom.unwrap_or(-history - 1))
            }
            // Programs often erase lines before redrawing them. Only ever moving up while one
            // runs stops its output from bouncing.
            None => {
                let blank = blank.min(previous.blank);
                (blank, 0, rows - 1 - blank)
            }
        };
        let bottom = bottom - scrolled;

        // Nothing above a part-filled screen shows until you scroll, so clearing it works.
        let first = if scrolled > 0 || blank == 0 {
            -history
        } else {
            previous.first_line(history)
        };
        // One empty line before a command is enough.
        let is_spare =
            |line: i32| has_link(line, link::GAP) && line > -history && is_clear(line - 1);
        let mut output: Vec<i32> = (first..=bottom)
            .rev()
            .filter(|line| !is_spare(*line))
            .take((rows - field) as usize)
            .collect();
        output.reverse();

        let mut shown = vec![None; (rows - field) as usize - output.len()];
        if let Some(&top) = output.first() {
            let mut command = false;
            let mut next = output.iter().copied().peekable();
            for line in (top - MAX_COMMAND_LINES).max(-history)..=bottom {
                let link = hyperlink(line);
                let link = link.as_ref().map(|link| link.uri());
                match link {
                    Some(link::SENT) => command = true,
                    Some(link::INPUT | link::GAP | link::END) => command = false,
                    _ => {}
                }
                let indent = command && !matches!(link, Some(link::SENT | link::LINE));
                if next.next_if_eq(&line).is_some() {
                    shown.push(Some(Row {
                        line,
                        command,
                        indent,
                        small: link == Some(link::SENT),
                    }));
                }
            }
        }
        shown.extend((last + 1 - field..=last).map(|line| {
            Some(Row {
                line,
                command: false,
                indent: !has_link(line, link::INPUT),
                small: false,
            })
        }));
        View {
            rows: shown,
            blank,
            field: field as usize,
            top: previous.top,
        }
    }

    fn first_line(&self, history: i32) -> i32 {
        self.top
            .filter(|top| top.history == history)
            .map_or(0, |top| top.line.max(-history))
    }

    /// Resize the terminal, keeping track of what was at the top.
    pub fn resize<T, S: Dimensions>(&mut self, term: &mut Term<T>, size: S) {
        // Long lines wrap differently afterwards, so count lines as they were before wrapping.
        fn ends_line<T>(term: &Term<T>, line: i32) -> bool {
            let row = &term.grid()[Line(line)];
            !row[term.last_column()].flags.contains(Flags::WRAPLINE)
        }
        let cursor = |term: &Term<T>| term.grid().cursor.point.line.0;
        let history = |term: &Term<T>| term.grid().history_size() as i32;

        if term.mode().contains(TermMode::ALT_SCREEN) || self.blank == 0 {
            self.top = None;
            term.resize(size);
            return;
        }
        let first = self.first_line(history(term));
        let count = (first..cursor(term))
            .filter(|line| ends_line(term, *line))
            .count();
        term.resize(size);

        let history = history(term);
        let mut line = cursor(term);
        let mut left = count;
        while line > -history {
            if ends_line(term, line - 1) {
                if left == 0 {
                    break;
                }
                left -= 1;
            }
            line -= 1;
        }
        self.top = Some(Top { line, history });
    }

    /// Every row that isn't empty.
    pub fn rows(&self) -> impl Iterator<Item = (usize, Row)> {
        let rows = self.rows.iter().enumerate();
        rows.filter_map(|(i, row)| Some((i, (*row)?)))
    }

    /// The row where the input field starts, if there is one.
    pub fn field_row(&self) -> Option<usize> {
        (self.field > 0).then(|| self.rows.len() - self.field)
    }

    /// Whether a submitted command is the last thing above the input field.
    pub fn ends_with_command(&self) -> bool {
        let above = self.field_row().and_then(|row| row.checked_sub(1));
        above.is_some_and(|row| self.rows[row].is_some_and(|row| row.command))
    }

    /// First and last row of each submitted command.
    pub fn commands(&self) -> Vec<(usize, usize)> {
        let mut commands: Vec<(usize, usize)> = Vec::new();
        for (i, _) in self.rows().filter(|(_, row)| row.command) {
            match commands.last_mut() {
                Some((_, end)) if *end + 1 == i => *end = i,
                _ => commands.push((i, i)),
            }
        }
        commands
    }

    /// What `row` shows, or the closest one to it that isn't empty.
    pub fn nearest(&self, row: usize) -> Row {
        self.rows()
            .min_by_key(|(i, _)| i.abs_diff(row))
            .map_or_else(Row::default, |(_, row)| row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::grid::Scroll;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::vte::ansi::Processor;

    const INPUT: &str = "\x1b]8;;slate:input\x07→\x1b]8;;\x07 ";
    const SENT: &str = "\x1b]8;;slate:sent\x07→\x1b]8;;\x07 ";

    struct Screen(Term<VoidListener>, Processor, View);

    impl Screen {
        fn new() -> Self {
            let term = Term::new(Config::default(), &TermSize::new(20, 5), VoidListener);
            Screen(term, Processor::new(), View::default())
        }
        fn print(&mut self, text: &str) -> View {
            self.1.advance(&mut self.0, text.as_bytes());
            self.2 = View::new(&self.0, &self.2);
            self.2.clone()
        }
        fn lines(&self) -> Vec<Option<i32>> {
            self.2.rows.iter().map(|r| r.map(|r| r.line)).collect()
        }
    }

    #[test]
    fn prompt_sits_at_the_bottom() {
        let mut screen = Screen::new();
        let view = screen.print(&format!("hello\r\n{INPUT}ls"));
        assert_eq!(view.field_row(), Some(4));
        assert_eq!(screen.lines(), [None, None, None, Some(0), Some(1)]);
        assert_eq!(view.nearest(0).line, 0);
    }

    #[test]
    fn long_input_makes_the_field_taller() {
        let mut screen = Screen::new();
        let view = screen.print(&format!("{INPUT}{}", "x".repeat(30)));
        assert_eq!(view.field_row(), Some(3));
    }

    #[test]
    fn no_field_while_a_command_runs() {
        let mut screen = Screen::new();
        // An abandoned prompt further up must not count.
        let view = screen.print(&format!("{INPUT}old\r\n{SENT}ls\r\n"));
        assert_eq!(view.field_row(), None);
    }

    #[test]
    fn running_output_never_moves_down() {
        let mut screen = Screen::new();
        screen.print(INPUT);
        screen.print(&format!("\r{SENT}x\r\na\r\nb"));
        assert_eq!(screen.lines()[4], Some(2));
        screen.print("\r\x1b[K\x1b[A\x1b[K");
        assert_eq!(screen.lines()[4], Some(2));
    }

    #[test]
    fn field_stays_put_when_scrolling() {
        let mut screen = Screen::new();
        screen.print(&format!("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n{INPUT}"));
        assert_eq!(screen.lines(), [0, 1, 2, 3, 4].map(Some));
        screen.0.scroll_display(Scroll::Delta(2));
        screen.print("");
        assert_eq!(screen.lines(), [-2, -1, 0, 1, 4].map(Some));
    }

    #[test]
    fn full_screen_programs_are_left_alone() {
        let mut screen = Screen::new();
        let view = screen.print(&format!("{INPUT}vim\x1b[?1049h\x1b[H"));
        assert_eq!(view.field_row(), None);
        assert_eq!(screen.lines(), [0, 1, 2, 3, 4].map(Some));
    }

    const GAP: &str = "\x1b]8;;slate:gap\x07 \x1b]8;;\x07\r\n";
    const END: &str = "\x1b]8;;slate:end\x07 \x1b]8;;\x07\r\n";

    #[test]
    fn commands_cover_their_time_and_every_line() {
        let mut screen = Screen::new();
        let long = "x".repeat(25);
        let view = screen.print(&format!("{GAP}{SENT}\r\n{long}\r\n{END}out"));
        // The gap has scrolled off: time, two lines of command, gap, output.
        assert_eq!(view.commands(), [(0, 2)]);
    }

    #[test]
    fn gaps_do_not_double_up() {
        let mut screen = Screen::new();
        screen.print(INPUT);
        // `a` printed nothing, so the gap after it is enough.
        let view = screen.print(&format!("\r{SENT}a\r\n{END}{GAP}{SENT}b\r\n{INPUT}"));
        assert_eq!(screen.lines(), [None, Some(0), Some(1), Some(3), Some(4)]);
        assert_eq!(view.commands(), [(1, 1), (3, 3)]);
    }

    #[test]
    fn resizing_keeps_the_same_output_in_view() {
        let mut screen = Screen::new();
        // Old output that was cleared, then a line that will wrap when the pane narrows.
        screen.print("old\r\nold\r\n\x1b[2J\x1b[H");
        screen.print(&format!("top\r\n{}\r\n{INPUT}", "x".repeat(18)));
        let text = |screen: &Screen| -> Vec<char> {
            let grid = screen.0.grid();
            let rows = screen.2.rows();
            rows.map(|(_, r)| grid[Line(r.line)][Column(0)].c).collect()
        };
        assert_eq!(text(&screen), ['t', 'x', '→']);
        screen.2.resize(&mut screen.0, TermSize::new(10, 5));
        screen.print("");
        assert_eq!(text(&screen), ['t', 'x', 'x', '→']);
        screen.2.resize(&mut screen.0, TermSize::new(20, 5));
        screen.print("");
        assert_eq!(text(&screen), ['t', 'x', '→']);
    }

    #[test]
    fn later_lines_line_up_with_the_first() {
        const LINE: &str = "\x1b]8;;slate:line\x07→\x1b]8;;\x07 ";
        let indents = |view: &View| view.rows().map(|(_, r)| r.indent).collect::<Vec<_>>();
        let mut screen = Screen::new();
        let view = screen.print(&format!("out\r\n{INPUT}a\r\nb"));
        assert_eq!(indents(&view), [false, false, true]);
        let mut screen = Screen::new();
        let view = screen.print(&format!("{SENT}\r\n{LINE}a\r\nb\r\n{END}out"));
        assert_eq!(indents(&view), [false, false, true, false, false]);
    }

    #[test]
    fn empty_lines_above_the_field_are_left_out() {
        let mut screen = Screen::new();
        let view = screen.print(&format!("{SENT}\r\n{END}\r\n{INPUT}"));
        assert_eq!(screen.lines(), [None, None, None, Some(0), Some(3)]);
        assert!(view.ends_with_command());
        let mut screen = Screen::new();
        let view = screen.print(&format!("{SENT}\r\n{END}out\r\n\r\n{INPUT}"));
        assert_eq!(screen.lines(), [None, Some(0), Some(1), Some(2), Some(4)]);
        assert!(!view.ends_with_command());
    }
}
