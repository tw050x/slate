//! Whether a pane's program is working, has finished, or has nothing to do.
//!
//! Commands such as a build work until the prompt returns. Agents never return to it between
//! tasks, but they keep redrawing while they work and go quiet when they are done or have a
//! question, so for programs that read keys themselves, output is what counts. Claude says which
//! it is, which is better still.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Anything shorter than this isn't worth showing.
const SHORTEST: Duration = Duration::from_millis(500);
/// How long an agent has to be silent before it counts as done.
const QUIET: Duration = Duration::from_millis(1500);
/// Output this soon after input is taken as an answer to it, such as letters being typed.
const ANSWER: Duration = Duration::from_millis(300);
/// How often to ask an agent that reports being at work whether it still is.
const ASK: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Working,
    /// Stopped working, and hasn't been looked at since.
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Program {
    /// The shell, at its prompt.
    Prompt,
    /// Leaves the keyboard to the terminal, as most commands do.
    Command,
    /// Reads every key itself: an agent, an editor, or something asking for a password.
    Interactive,
    /// An agent that says whether it is working.
    Reports { working: bool },
}

#[derive(Debug, Default)]
pub struct Activity {
    pub status: Status,
    /// When the command that is running was first seen.
    command: Option<Instant>,
    /// The first and latest output without a long silence between.
    output: Option<(Instant, Instant)>,
    /// When something was last sent to the program.
    input: Cell<Option<Instant>>,
    /// When to ask an agent again.
    ask: Option<Instant>,
}

impl Activity {
    pub fn input(&self, now: Instant) {
        self.input.set(Some(now));
    }

    pub fn output(&mut self, now: Instant) {
        match &mut self.output {
            Some((_, last)) if now - *last < QUIET => *last = now,
            _ => {
                let answer = self.input.get().is_some_and(|input| now - input < ANSWER);
                self.output = (!answer).then_some((now, now));
            }
        }
    }

    /// Work out the status again. `watched` is whether the user is at this pane. Returns whether
    /// it changed.
    pub fn update(&mut self, now: Instant, program: Program, watched: bool) -> bool {
        if program != Program::Command {
            self.command = None;
        }
        self.ask = (program == Program::Reports { working: true }).then(|| now + ASK);
        if matches!(program, Program::Prompt | Program::Reports { .. })
            || self.output.is_some_and(|(_, last)| now - last >= QUIET)
        {
            self.output = None;
        }
        let working = match program {
            Program::Prompt => false,
            Program::Reports { working } => working,
            Program::Command => now - *self.command.get_or_insert(now) >= SHORTEST,
            Program::Interactive => self
                .output
                .is_some_and(|(first, last)| last - first >= SHORTEST),
        };
        let status = match self.status {
            _ if working => Status::Working,
            _ if watched => Status::Idle,
            Status::Working => Status::Finished,
            status => status,
        };
        std::mem::replace(&mut self.status, status) != status
    }

    /// When the status may change without anything else happening.
    pub fn next(&self) -> Option<Instant> {
        if self.ask.is_some() {
            return self.ask;
        }
        let command = self.command.filter(|_| self.status != Status::Working);
        let output = self.output.map(|(_, last)| last + QUIET);
        command
            .map(|start| start + SHORTEST)
            .or(output.filter(|_| self.command.is_none()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Program::*;

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_command_works_until_the_prompt_returns() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        activity.update(t, Command, false);
        assert_eq!(activity.status, Status::Idle);
        assert_eq!(activity.next(), Some(after(t, 500)));
        // Silent all along, as builds can be.
        assert!(activity.update(after(t, 500), Command, false));
        assert_eq!(activity.status, Status::Working);
        assert_eq!(activity.next(), None);
        activity.update(after(t, 60_000), Prompt, false);
        assert_eq!(activity.status, Status::Finished);
        activity.update(after(t, 60_001), Prompt, true);
        assert_eq!(activity.status, Status::Idle);
    }

    #[test]
    fn quick_commands_are_not_shown() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        activity.update(t, Command, false);
        assert!(!activity.update(after(t, 100), Prompt, false));
        assert_eq!(activity.status, Status::Idle);
    }

    #[test]
    fn an_agent_works_while_it_keeps_printing() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        for ms in (0..=3000).step_by(200) {
            activity.output(after(t, ms));
            activity.update(after(t, ms), Interactive, false);
            assert_eq!(activity.status == Status::Working, ms >= 500, "{ms}");
        }
        assert_eq!(activity.next(), Some(after(t, 4500)));
        activity.update(after(t, 4400), Interactive, false);
        assert_eq!(activity.status, Status::Working);
        activity.update(after(t, 4500), Interactive, false);
        assert_eq!(activity.status, Status::Finished);
        assert_eq!(activity.next(), None);
    }

    #[test]
    fn an_agent_that_reports_is_believed() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        activity.update(t, Reports { working: true }, false);
        assert_eq!(activity.status, Status::Working);
        assert_eq!(activity.next(), Some(after(t, 1000)));
        // However long it is silent.
        activity.update(after(t, 60_000), Reports { working: true }, false);
        assert_eq!(activity.status, Status::Working);
        // And however much it prints.
        activity.output(after(t, 61_000));
        activity.output(after(t, 62_000));
        activity.update(after(t, 62_000), Reports { working: false }, false);
        assert_eq!(activity.status, Status::Finished);
        assert_eq!(activity.next(), None);
    }

    #[test]
    fn nothing_is_left_to_see_when_watched() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        activity.output(t);
        activity.output(after(t, 600));
        activity.update(after(t, 600), Interactive, true);
        assert_eq!(activity.status, Status::Working);
        activity.update(after(t, 2100), Interactive, true);
        assert_eq!(activity.status, Status::Idle);
    }

    #[test]
    fn typing_to_an_agent_is_not_work() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        for ms in (0..3000).step_by(150) {
            activity.input(after(t, ms));
            activity.output(after(t, ms + 20));
            activity.update(after(t, ms + 20), Interactive, false);
            assert_eq!(activity.status, Status::Idle);
        }
    }
}
