//! Changes one text into another as if it were raining code: letters fall through it from above,
//! and the ones they hit scramble before they settle.

use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use crate::theme::{RAIN_FRAME, RAIN_ROWS};

/// Letters start to fall at some point within this.
const SPREAD: u64 = 250;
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
pub enum Shown {
    /// Part of the text.
    Letter(char),
    /// On its way to being part of it.
    Scrambled(char),
    /// Falling, from 1 when it has just got here to 0 when it is gone.
    Drop(char, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Which letter of the text this is, or falls through.
    pub index: usize,
    /// Rows below the text, or above it if negative.
    pub row: i32,
    pub shown: Shown,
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
    pub fn next(&self) -> Option<Instant> {
        let length = SPREAD + reaches(0) + SCRAMBLE.max(reaches(RAIN_ROWS) - reaches(0) + TRAIL);
        let falling = self.start.elapsed() < Duration::from_millis(length);
        falling.then(|| Instant::now() + RAIN_FRAME)
    }

    /// Everything to show now, for two texts of the same length. What is in row 0 is in order. Falls
    /// through `all` of the text, or only what differs.
    pub fn places(&self, from: &[char], to: &[char], all: bool) -> Vec<Place> {
        self.at(from, to, all, self.start.elapsed().as_millis() as u64)
    }

    fn at(&self, from: &[char], to: &[char], all: bool, now: u64) -> Vec<Place> {
        let mut places = Vec::new();
        for (index, (old, new)) in from.iter().zip(to).enumerate() {
            let mut show = |row, shown| places.push(Place { index, row, shown });
            let begin = self.seed.hash_one(index) % SPREAD;
            let hit = begin + reaches(0);
            let falls = all || old != new;
            if !falls || now >= hit + SCRAMBLE {
                show(0, Shown::Letter(*new));
            } else if now < hit {
                show(0, Shown::Letter(*old));
            } else {
                show(0, Shown::Scrambled(self.random(index, 0, now)));
            }
            if !falls {
                continue;
            }
            for row in (-RAIN_ROWS..=RAIN_ROWS).filter(|row| *row != 0) {
                let age = now.checked_sub(begin + reaches(row));
                if let Some(age) = age.filter(|age| *age < TRAIL) {
                    let left = 1.0 - age as f32 / TRAIL as f32;
                    show(row, Shown::Drop(self.random(index, row, now), left));
                }
            }
        }
        places
    }

    fn random(&self, column: usize, row: i32, now: u64) -> char {
        let hash = self.seed.hash_one((column, row, now / FLICKER)) as usize;
        let count = LETTERS.chars().count();
        LETTERS.chars().nth(hash % count).unwrap_or(' ')
    }
}

/// How long it takes to fall to a row from the highest one.
fn reaches(row: i32) -> u64 {
    (row + RAIN_ROWS) as u64 * FALL
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthChar;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    /// The text as it reads at some point, if none of it is scrambled.
    fn text(places: &[Place]) -> Option<String> {
        let row = places.iter().filter(|each| each.row == 0);
        row.map(|each| match each.shown {
            Shown::Letter(letter) => Some(letter),
            _ => None,
        })
        .collect()
    }

    #[test]
    fn one_text_becomes_the_other() {
        let rain = Rain::start();
        let (from, to) = (chars("        noon"), chars("ten past one"));
        let end = rain.at(&from, &to, true, SPREAD + reaches(0) + SCRAMBLE);
        assert_eq!(text(&end).as_deref(), Some("ten past one"));
        // And then the rain dries up.
        let later = rain.at(&from, &to, true, SPREAD + reaches(RAIN_ROWS) + TRAIL);
        assert!(later.iter().all(|each| each.row == 0));
    }

    #[test]
    fn falls_through_from_above() {
        let rain = Rain::start();
        let first = |wanted: i32| {
            let mut times = (0..2000).step_by(5);
            times.find(|now| {
                let places = rain.at(&['a'], &['b'], false, *now);
                let mut row = places.iter().filter(|each| each.row == wanted);
                row.any(|each| !matches!(each.shown, Shown::Letter(_)))
            })
        };
        let rows: Vec<_> = (-RAIN_ROWS..=RAIN_ROWS).map(first).collect();
        assert!(rows.iter().all(Option::is_some));
        assert!(rows.is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn can_fall_through_everything() {
        let rain = Rain::start();
        let text = chars("five to ten");
        // All of it at once.
        let places = rain.at(&text, &text, true, SPREAD + reaches(0));
        let mut row = places.iter().filter(|each| each.row == 0);
        assert!(row.all(|each| matches!(each.shown, Shown::Scrambled(_))));
        assert_eq!(places.iter().filter(|each| each.row == -1).count(), 11);
    }

    #[test]
    fn only_falls_through_letters_that_change() {
        let rain = Rain::start();
        let (from, to) = (chars("five to two"), chars("five to ten"));
        for now in (0..2000).step_by(50) {
            for each in rain.at(&from, &to, false, now) {
                let same = each.index <= 8;
                assert!(!same || (each.row == 0 && each.shown == Shown::Letter(to[each.index])));
            }
        }
    }

    #[test]
    fn letters_take_up_one_column() {
        assert!(LETTERS.chars().all(|letter| letter.width() == Some(1)));
    }
}
