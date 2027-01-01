//! What programs say about themselves, in the Program Status Protocol (OSC 7501):
//! https://www.superlogical.com/rex/docs/build/program-status
//!
//! The terminal library passes over sequences it doesn't know, so these are picked out of what a
//! program prints on its way there.

use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};

/// The answer to a program that asks whether this is understood.
pub const SUPPORTED: &str =
    "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

/// The longest a sequence can be.
const LONGEST: usize = 4096;
/// How many parts of a program can have a state of their own.
const MOST_RECORDS: usize = 256;
const PREFIX: &[u8] = b"7501;";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Whether this is understood.
    Query,
    /// The state of a program, or of the part of it with this id.
    Report(String, State),
    /// Forget about the part with this id and those below it, or about everything.
    Clear(String),
}

/// What a pane's program last said about itself and its parts, the latest at the end.
#[derive(Debug, Default)]
pub struct Records(Vec<(String, State)>);

impl Records {
    pub fn apply(&mut self, message: Message) {
        match message {
            Message::Query => {}
            Message::Report(id, state) => {
                self.0.retain(|(other, _)| *other != id);
                if self.0.len() == MOST_RECORDS {
                    self.0.remove(0);
                }
                self.0.push((id, state));
            }
            Message::Clear(id) => self.0.retain(|(other, _)| {
                let below = other.strip_prefix(&id).is_some_and(|r| r.starts_with('/'));
                !id.is_empty() && *other != id && !below
            }),
        }
    }

    /// The program is gone. What it finished is still there to look at.
    pub fn ended(&mut self) {
        self.0
            .retain(|(_, state)| matches!(state, State::Done | State::Error));
    }

    /// The user has looked at what was finished.
    pub fn seen(&mut self) {
        for (_, state) in &mut self.0 {
            if matches!(state, State::Done | State::Error) {
                *state = State::Idle;
            }
        }
    }

    /// The one state to show for all of it: what needs the user most.
    pub fn state(&self) -> Option<State> {
        let states = [
            State::Blocked,
            State::Working,
            State::Error,
            State::Done,
            State::Idle,
        ];
        let has = |state: &State| self.0.iter().any(|(_, other)| other == state);
        states.into_iter().find(has)
    }
}

#[derive(Debug, Default)]
enum Place {
    #[default]
    Text,
    Escape,
    /// In an operating system command, with what there is of it so far if it may be a message.
    Command(Option<Vec<u8>>),
    /// An escape in one of those, which should be its end.
    CommandEscape(Option<Vec<u8>>),
}

/// Finds messages in what a program prints, which arrives in pieces.
#[derive(Debug, Default)]
struct Scanner(Place);

impl Scanner {
    fn scan(&mut self, bytes: &[u8], mut found: impl FnMut(Message)) {
        let mut rest = bytes;
        while let Some((&byte, after)) = rest.split_first() {
            self.0 = match (std::mem::take(&mut self.0), byte) {
                (Place::Text, _) => {
                    // Nearly everything is text, so get through that quickly.
                    let Some(escape) = rest.iter().position(|byte| *byte == 0x1b) else {
                        return;
                    };
                    rest = &rest[escape + 1..];
                    self.0 = Place::Escape;
                    continue;
                }
                (Place::Escape, b']') => Place::Command(Some(Vec::new())),
                (Place::Escape, 0x1b) => Place::Escape,
                (Place::Escape, byte) => {
                    // A full reset.
                    if byte == b'c' {
                        found(Message::Clear(String::new()));
                    }
                    Place::Text
                }
                (Place::Command(body), 0x07) | (Place::CommandEscape(body), b'\\') => {
                    if let Some(message) = body.as_deref().and_then(parse) {
                        found(message);
                    }
                    Place::Text
                }
                (Place::Command(body), 0x1b) => Place::CommandEscape(body),
                // Cancelled.
                (Place::Command(_), 0x18 | 0x1a) => Place::Text,
                // Others can be very long, and there is no need to keep them.
                (Place::Command(body), byte) => Place::Command(body.and_then(|mut body| {
                    let ours = PREFIX.get(body.len()).is_none_or(|next| *next == byte);
                    body.push(byte);
                    (ours && body.len() <= LONGEST).then_some(body)
                })),
                // Something else began instead of the end.
                (Place::CommandEscape(_), _) => {
                    self.0 = Place::Escape;
                    continue;
                }
            };
            rest = after;
        }
    }
}

fn parse(body: &[u8]) -> Option<Message> {
    let body = std::str::from_utf8(body.strip_prefix(PREFIX)?).ok()?;
    if body.trim() == "?" {
        return Some(Message::Query);
    }
    let (mut state, mut id) = ("", "");
    for (key, value) in body.split(':').filter_map(|pair| pair.split_once('=')) {
        match key.trim() {
            "state" => state = value.trim(),
            "id" => id = value.trim(),
            _ => {}
        }
    }
    if !id.is_empty() && !valid_id(id) {
        return None;
    }
    let id = id.to_string();
    let state = match state {
        "idle" => State::Idle,
        "working" => State::Working,
        "done" => State::Done,
        "blocked" => State::Blocked,
        "error" => State::Error,
        "clear" => return Some(Message::Clear(id)),
        _ => return None,
    };
    Some(Message::Report(id, state))
}

fn valid_id(id: &str) -> bool {
    let valid = |part: &str| {
        (1..=32).contains(&part.len())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte))
    };
    id.len() <= 128 && id.split('/').count() <= 8 && id.split('/').all(valid)
}

/// What a program prints, listened in on.
pub struct Output {
    file: File,
    scanner: Scanner,
    found: Box<dyn FnMut(Message) + Send>,
}

impl Read for Output {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = self.file.read(buffer)?;
        self.scanner.scan(&buffer[..length], &mut self.found);
        Ok(length)
    }
}

/// A pty that passes on the messages in what is printed, before the terminal gets to see it.
pub struct Listening {
    pty: Pty,
    output: Output,
}

impl Listening {
    pub fn new(pty: Pty, found: impl FnMut(Message) + Send + 'static) -> io::Result<Self> {
        let output = Output {
            file: pty.file().try_clone()?,
            scanner: Scanner::default(),
            found: Box::new(found),
        };
        Ok(Listening { pty, output })
    }
}

impl EventedReadWrite for Listening {
    type Reader = Output;
    type Writer = File;

    unsafe fn register(
        &mut self,
        poller: &Arc<Poller>,
        event: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: what is registered belongs to the pty, so this asks the same of the caller.
        unsafe { self.pty.register(poller, event, mode) }
    }

    fn reregister(&mut self, poller: &Arc<Poller>, event: Event, mode: PollMode) -> io::Result<()> {
        self.pty.reregister(poller, event, mode)
    }

    fn deregister(&mut self, poller: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poller)
    }

    fn reader(&mut self) -> &mut Output {
        &mut self.output
    }

    fn writer(&mut self) -> &mut File {
        self.pty.writer()
    }
}

impl EventedPty for Listening {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for Listening {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(pieces: &[&[u8]]) -> Vec<Message> {
        let (mut scanner, mut all) = (Scanner::default(), Vec::new());
        for piece in pieces {
            scanner.scan(piece, |message| all.push(message));
        }
        all
    }

    fn report(id: &str, state: State) -> Message {
        Message::Report(id.into(), state)
    }

    #[test]
    fn messages_are_found_in_output() {
        let output = b"hi\x1b[1m\x1b]7501;state=blocked:kind=permission:app=x:msg=QQ==\x1b\\there\
            \x1b]0;a title\x07\x1b]7501;?\x07\x1b]7501; state = done :id=a/b\x07\x1bc";
        let expected = vec![
            report("", State::Blocked),
            Message::Query,
            report("a/b", State::Done),
            Message::Clear(String::new()),
        ];
        assert_eq!(scan(&[output]), expected);
        // However it is cut up.
        let bytes: Vec<&[u8]> = output.chunks(1).collect();
        assert_eq!(scan(&bytes), expected);
    }

    #[test]
    fn anything_else_is_ignored() {
        for other in [
            &b"7501;state=done"[..],
            b"\x1b]7501;state=asleep\x07",
            b"\x1b]7501;app=x\x07",
            b"\x1b]7501;state=done:id=a//b\x07",
            b"\x1b]75010;state=done\x07",
            b"\x1b]52;c;7501;state=done\x07",
            b"\x1b]7501;state=done\x18\x07",
            b"\x1b]7501;state=done\x1b[0m\x07",
        ] {
            assert_eq!(scan(&[other]), [], "{}", other.escape_ascii());
        }
        let long = [b"\x1b]7501;state=done:msg=", &[b'A'; 5000][..], b"\x07"].concat();
        assert_eq!(scan(&[&long]), []);
        // And doesn't get in the way of what follows.
        let next = b"\x1b]7501;state=idle\x07";
        assert_eq!(scan(&[&long, next]), [report("", State::Idle)]);
        let broken_off = b"\x1b]0;title\x1b]7501;state=idle\x07";
        assert_eq!(scan(&[broken_off]), [report("", State::Idle)]);
    }

    #[test]
    fn what_needs_the_user_most_comes_first() {
        let mut records = Records::default();
        assert_eq!(records.state(), None);
        records.apply(report("", State::Working));
        records.apply(report("a", State::Done));
        assert_eq!(records.state(), Some(State::Working));
        records.apply(report("a/b", State::Blocked));
        assert_eq!(records.state(), Some(State::Blocked));
        records.apply(Message::Clear("a".into()));
        assert_eq!(records.state(), Some(State::Working));
        records.apply(report("", State::Done));
        records.ended();
        assert_eq!(records.state(), Some(State::Done));
        records.seen();
        assert_eq!(records.state(), Some(State::Idle));
        records.ended();
        assert_eq!(records.state(), None);
    }

    #[test]
    fn records_are_limited() {
        let mut records = Records::default();
        for i in 0..1000 {
            records.apply(report(&i.to_string(), State::Idle));
        }
        assert_eq!(records.0.len(), MOST_RECORDS);
        assert_eq!(records.0.last().unwrap().0, "999");
        records.apply(Message::Clear(String::new()));
        assert!(records.0.is_empty());
    }
}
