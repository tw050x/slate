//! The time in the top bar. It changes with a little code rain, and now and then gets a letter
//! wrong, which is put right a moment later.

use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use crate::rain::{Place, Rain};
use crate::theme::{ERROR_EVERY, ERROR_HOLD};
use crate::words;

/// What the clock says.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    time: String,
    wrong: Option<Wrong>,
}

/// A letter that isn't what it should be.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wrong {
    /// Counted from the end, where the last letter is 1.
    from_right: usize,
    letter: char,
}

pub struct Clock {
    now: Said,
    /// What it said before, and how it changes from that.
    before: Said,
    rain: Rain,
    /// When to get a letter wrong, or to put it right.
    error_due: Instant,
}

impl Clock {
    pub fn new(time: String) -> Self {
        let now = Said { time, wrong: None };
        Clock {
            before: now.clone(),
            now,
            rain: Rain::start(),
            error_due: next_error(),
        }
    }

    /// Returns whether it starts to change. `seen` is whether anyone could be looking, as there is
    /// no point in getting things wrong otherwise.
    pub fn update(&mut self, time: String, seen: bool) -> bool {
        let over = self.error_due <= Instant::now();
        let wrong = if time != self.now.time {
            self.error_due = next_error();
            None
        } else if !over {
            return false;
        } else if self.now.wrong.is_none() && seen {
            self.error_due = Instant::now() + ERROR_HOLD;
            mistake(&time, random())
        } else {
            self.error_due = next_error();
            None
        };
        let said = Said { time, wrong };
        if said == self.now {
            return false;
        }
        self.before = std::mem::replace(&mut self.now, said);
        self.rain = Rain::start();
        true
    }

    /// When it next has to be updated, if the time stays the same.
    pub fn due(&self) -> Instant {
        self.error_due
    }

    /// When to draw the next frame, while it is changing.
    pub fn next_frame(&self) -> Option<Instant> {
        self.rain.next().filter(|_| self.before != self.now)
    }

    /// Everything to show now, and how many letters there are. `fit` shortens a time to the space
    /// there is for it.
    pub fn places(&self, fit: impl Fn(&str) -> String) -> (Vec<Place>, usize) {
        let [from, to] = [&self.before, &self.now].map(|said| {
            let mut letters: Vec<char> = fit(&said.time).chars().collect();
            if let Some(wrong) = said.wrong
                && let Some(index) = letters.len().checked_sub(wrong.from_right)
            {
                letters[index] = wrong.letter;
            }
            letters
        });
        // They end in the same place.
        let length = from.len().max(to.len());
        let pad = |text: Vec<char>| [vec![' '; length - text.len()], text].concat();
        // A mistake is only a single line.
        let all = self.before.time != self.now.time;
        (self.rain.places(&pad(from), &pad(to), all), length)
    }
}

fn random() -> u64 {
    RandomState::new().hash_one(0)
}

fn next_error() -> Instant {
    let range = (ERROR_EVERY.end - ERROR_EVERY.start).as_millis() as u64;
    Instant::now() + ERROR_EVERY.start + Duration::from_millis(random() % range)
}

/// One of the mistakes there are to make in a time.
fn mistake(time: &str, random: u64) -> Option<Wrong> {
    let mistakes = words::mistakes(time);
    let index = random as usize % mistakes.len().max(1);
    let (from_right, letter) = *mistakes.get(index)?;
    Some(Wrong { from_right, letter })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_a_mistake_right() {
        let [now, later] = [9, 10].map(|hour| words::time(hour, 0));
        let mut clock = Clock::new(now.clone());
        assert!(!clock.update(now.clone(), true));
        assert!(clock.next_frame().is_none());

        clock.error_due = Instant::now();
        assert!(!clock.update(now.clone(), false));
        clock.error_due = Instant::now();
        assert!(clock.update(now.clone(), true));
        assert!(clock.now.wrong.is_some() && clock.next_frame().is_some());
        assert!(clock.due() <= Instant::now() + ERROR_HOLD);

        // Even when nobody is looking.
        clock.error_due = Instant::now();
        assert!(clock.update(now.clone(), false));
        assert_eq!(clock.now.wrong, None);

        // The time changing puts it right too.
        clock.error_due = Instant::now();
        assert!(clock.update(now.clone(), true));
        assert!(clock.update(later, true));
        assert_eq!(clock.now.wrong, None);
        assert!(clock.due() > Instant::now() + ERROR_HOLD);
    }
}
