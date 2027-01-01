//! Changes the time into the next one as if it were raining code: letters scramble before they
//! settle, and what falls from them runs down behind the overview.

use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use crate::theme::{RAIN_FRAME, RAIN_ROWS};

/// Letters start to change at some point within this.
const SPREAD: u64 = 500;
/// How long a letter scrambles for.
const SCRAMBLE: u64 = 380;
/// How long a drop takes to fall a row, and to fade after it has passed.
const FALL: u64 = 80;
const TRAIL: u64 = 620;
/// How long anything shows the same letter.
const FLICKER: u64 = 70;

/// All one column wide.
const LETTERS: &str = "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾅﾆﾇﾈﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾗﾘﾙﾚﾛﾜﾝ012345789:=*+<>";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    /// Part of the time.
    Time,
    /// On its way to being part of it.
    Scrambled,
    /// Falling, from 1 when it has just got here to 0 when it is gone.
    Drop(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    /// Columns from the right end, where the last one is 1.
    pub from_right: usize,
    /// Rows below the time.
    pub row: usize,
    pub letter: char,
    pub ink: Ink,
}

pub struct Rain {
    start: Instant,
    /// Decides what is random, which has to stay the same from one frame to the next.
    seed: RandomState,
}

impl Rain {
    pub fn start() -> Self {
        Rain {
            start: Instant::now(),
            seed: RandomState::new(),
        }
    }

    /// When to draw the next frame, while there is anything to see.
    pub fn next(&self, from: &str, to: &str) -> Option<Instant> {
        let length = SPREAD + SCRAMBLE.max(RAIN_ROWS as u64 * FALL + TRAIL);
        let falling = from != to && self.start.elapsed() < Duration::from_millis(length);
        falling.then(|| Instant::now() + RAIN_FRAME)
    }

    /// Everything to show now, for two times that end in the same place.
    pub fn letters(&self, from: &str, to: &str) -> Vec<Letter> {
        self.at(from, to, self.start.elapsed().as_millis() as u64)
    }

    fn at(&self, from: &str, to: &str, now: u64) -> Vec<Letter> {
        let length = from.chars().count().max(to.chars().count());
        let pad = |text: &str| format!("{text:>length$}").chars().collect::<Vec<_>>();
        let mut letters = Vec::new();
        for (i, (old, new)) in pad(from).into_iter().zip(pad(to)).enumerate() {
            let mut show = |row, letter, ink| {
                letters.push(Letter {
                    from_right: length - i,
                    row,
                    letter,
                    ink,
                });
            };
            let begin = self.seed.hash_one(i) % SPREAD;
            if old == new || now >= begin + SCRAMBLE {
                show(0, new, Ink::Time);
            } else if now < begin {
                show(0, old, Ink::Time);
            } else {
                show(0, self.random(i, 0, now), Ink::Scrambled);
            }
            if old == new {
                continue;
            }
            for row in 1..=RAIN_ROWS {
                let age = now.checked_sub(begin + row as u64 * FALL);
                if let Some(age) = age.filter(|age| *age < TRAIL) {
                    let left = 1.0 - age as f32 / TRAIL as f32;
                    show(row, self.random(i, row, now), Ink::Drop(left));
                }
            }
        }
        letters.retain(|each| each.letter != ' ');
        letters
    }

    fn random(&self, column: usize, row: usize, now: u64) -> char {
        let hash = self.seed.hash_one((column, row, now / FLICKER)) as usize;
        let count = LETTERS.chars().count();
        LETTERS.chars().nth(hash % count).unwrap_or(' ')
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthChar;

    /// The time as it reads at some point, without what falls from it.
    fn time(letters: &[Letter]) -> String {
        let row = letters.iter().filter(|each| each.row == 0);
        row.map(|each| each.letter).collect()
    }

    #[test]
    fn one_time_becomes_the_other() {
        let rain = Rain::start();
        let (from, to) = ("noon", "ten past one");
        assert_eq!(time(&rain.at(from, to, 0)).len().min(4), 4);
        let end = rain.at(from, to, SPREAD + SCRAMBLE);
        assert_eq!(time(&end), "tenpastone");
        assert_eq!(end.iter().find(|l| l.row == 0).unwrap().from_right, 12);
        // And then the rain dries up.
        let later = rain.at(from, to, SPREAD + RAIN_ROWS as u64 * FALL + TRAIL);
        assert!(later.iter().all(|each| each.ink == Ink::Time));
    }

    #[test]
    fn only_falls_from_letters_that_change() {
        let rain = Rain::start();
        for now in (0..2000).step_by(50) {
            for each in rain.at("five to two", "five to ten", now) {
                let same = each.from_right > 3;
                assert!(!same || (each.row == 0 && each.ink == Ink::Time));
            }
        }
        assert!(rain.next("noon", "noon").is_none());
    }

    #[test]
    fn letters_take_up_one_column() {
        assert!(LETTERS.chars().all(|letter| letter.width() == Some(1)));
    }
}
