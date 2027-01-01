//! Whether a pane's program is working, has finished, or has nothing to do.
//!
//! Commands such as a build work until the prompt returns. Agents never return to it between
//! tasks, but they keep redrawing while they work and go quiet when they are done or have a
//! question, so for programs that read keys themselves, output is what counts. Some say which it
//! is (`src/status.rs`), which is better still.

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
/// How long something has to last before it is worth a notification.
const SETTLED: Duration = Duration::from_secs(1);
/// How long something has to be at rest before it counts as done for who waits for it. Agents rest
/// for a moment before they start.
const RESTED: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Working,
    /// Can't go on without the user.
    Waiting,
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
    /// Says what it is doing.
    Reports(Said),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Idle,
    Working,
    Waiting,
    /// Not working, which is news if it was.
    Stopped,
    Done,
    Failed,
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
    /// When the status last changed.
    since: Option<Instant>,
    /// Whether that is still to be told to a user who is elsewhere.
    news: bool,
    /// Since when it has had nothing to do, or nothing it can do without the user.
    rest: Option<Instant>,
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
        self.ask = (program == Program::Reports(Said::Working)).then(|| now + ASK);
        if matches!(program, Program::Prompt | Program::Reports(_))
            || self.output.is_some_and(|(_, last)| now - last >= QUIET)
        {
            self.output = None;
        }
        let working = match program {
            Program::Prompt | Program::Reports(_) => false,
            // One that slate was asked to run was already shown as working.
            Program::Command => {
                let start = *self.command.get_or_insert(now);
                self.status == Status::Working || now - start >= SHORTEST
            }
            Program::Interactive => self
                .output
                .is_some_and(|(first, last)| last - first >= SHORTEST),
        };
        let busy = match program {
            Program::Prompt => false,
            Program::Command => true,
            Program::Interactive => self.output.is_some(),
            Program::Reports(said) => said == Said::Working,
        };
        self.rest = (!busy).then(|| self.rest.unwrap_or(now));
        let said = match program {
            Program::Reports(said) => said,
            _ if working => Said::Working,
            _ => Said::Stopped,
        };
        let status = match (said, self.status) {
            (Said::Working, _) => Status::Working,
            (Said::Waiting, _) => Status::Waiting,
            (Said::Idle, _) => Status::Idle,
            _ if watched => Status::Idle,
            (Said::Failed, _) => Status::Waiting,
            (Said::Done, _) | (_, Status::Working | Status::Waiting) => Status::Finished,
            (Said::Stopped, status) => status,
        };
        let changed = status != self.status;
        if changed {
            self.status = status;
            self.since = Some(now);
            // Without being told, what is taken for the end may only be a pause.
            self.news = matches!(program, Program::Reports(_))
                && matches!(status, Status::Waiting | Status::Finished);
        }
        changed
    }

    /// When it started to need the user, if it does.
    pub fn waiting_since(&self) -> Option<Instant> {
        self.since.filter(|_| self.status == Status::Waiting)
    }

    /// When it has been at rest for long enough to be done, if it is at rest.
    pub fn rested(&self) -> Option<Instant> {
        self.rest.map(|rest| rest + RESTED)
    }

    /// Whether the user should be told that it needs them or is done. Only once for each time, and
    /// never for what happens while they are `here`.
    pub fn take_news(&mut self, now: Instant, here: bool) -> bool {
        self.news &= !here;
        let settled = self.since.is_some_and(|since| now - since >= SETTLED);
        let news = self.news && settled;
        self.news &= !settled;
        news
    }

    /// When the status may change without anything else happening.
    pub fn next(&self) -> Option<Instant> {
        if self.news {
            return self.since.map(|since| since + SETTLED);
        }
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
    fn a_command_that_was_asked_for_works_from_the_start() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        for (ms, program) in [(0, Reports(Said::Working)), (100, Command), (200, Command)] {
            activity.update(after(t, ms), program, false);
            assert_eq!(activity.status, Status::Working);
        }
        activity.update(after(t, 300), Prompt, false);
        assert_eq!(activity.status, Status::Finished);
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
        activity.update(t, Reports(Said::Working), false);
        assert_eq!(activity.status, Status::Working);
        assert_eq!(activity.next(), Some(after(t, 1000)));
        // However long it is silent.
        activity.update(after(t, 60_000), Reports(Said::Working), false);
        assert_eq!(activity.status, Status::Working);
        // And however much it prints.
        activity.output(after(t, 61_000));
        activity.output(after(t, 62_000));
        activity.update(after(t, 62_000), Reports(Said::Stopped), false);
        assert_eq!(activity.status, Status::Finished);
        assert!(activity.take_news(after(t, 63_000), false));
        assert_eq!(activity.next(), None);
    }

    #[test]
    fn an_agent_can_need_the_user() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        // Still so while being looked at, unlike something that is done.
        for watched in [false, true] {
            activity.update(t, Reports(Said::Waiting), watched);
            assert_eq!(activity.status, Status::Waiting);
            assert_eq!(activity.waiting_since(), Some(t));
        }
        activity.update(after(t, 10), Reports(Said::Done), false);
        assert_eq!(activity.status, Status::Finished);
        assert_eq!(activity.waiting_since(), None);
        // Interrupted by the user, so there is nothing to tell.
        activity.update(after(t, 20), Reports(Said::Idle), false);
        assert_eq!(activity.status, Status::Idle);
        activity.update(after(t, 30), Reports(Said::Failed), false);
        assert_eq!(activity.status, Status::Waiting);
        activity.update(after(t, 40), Reports(Said::Failed), true);
        assert_eq!(activity.status, Status::Idle);
    }

    #[test]
    fn waiting_for_it_takes_until_it_rests_for_a_while() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        for (ms, program, rested) in [
            (0, Reports(Said::Working), None),
            (100, Prompt, Some(1600)),
            (200, Command, None),
            (900, Prompt, Some(2400)),
            (1000, Prompt, Some(2400)),
            (1100, Reports(Said::Waiting), Some(2400)),
        ] {
            activity.update(after(t, ms), program, false);
            assert_eq!(activity.rested(), rested.map(|ms| after(t, ms)), "{ms}");
        }
    }

    #[test]
    fn news_is_told_once_to_someone_elsewhere() {
        let (mut activity, t) = (Activity::default(), Instant::now());
        activity.update(t, Reports(Said::Waiting), false);
        assert_eq!(activity.next(), Some(after(t, 1000)));
        assert!(!activity.take_news(after(t, 999), false));
        assert!(activity.take_news(after(t, 1000), false));
        assert!(!activity.take_news(after(t, 2000), false));
        // Not when they were here for it, even if they leave.
        activity.update(after(t, 3000), Reports(Said::Done), false);
        assert!(!activity.take_news(after(t, 3000), true));
        assert!(!activity.take_news(after(t, 9000), false));
        // Nor when it was over at once.
        activity.update(after(t, 10_000), Reports(Said::Waiting), false);
        activity.update(after(t, 10_200), Reports(Said::Working), false);
        assert!(!activity.take_news(after(t, 12_000), false));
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
