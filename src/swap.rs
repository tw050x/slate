//! Changes one text into another a letter at a time, in a random order.

use std::hash::{BuildHasher, RandomState};
use std::time::Instant;

use crate::theme::SWAP_STEP;

/// A change of text that started at some point, and may be over.
#[derive(Clone, Debug)]
pub struct Swap {
    start: Instant,
    /// Decides the order, which has to stay the same from one frame to the next.
    order: RandomState,
}

impl Swap {
    pub fn start() -> Self {
        Swap {
            start: Instant::now(),
            order: RandomState::new(),
        }
    }

    /// How many letters have changed by now.
    fn done(&self) -> usize {
        (self.start.elapsed().as_millis() / SWAP_STEP.as_millis()) as usize
    }

    /// When the next letter changes, for texts of up to `length` letters.
    pub fn next(&self, length: usize) -> Option<Instant> {
        let done = self.done();
        (done < length).then(|| self.start + SWAP_STEP * (done as u32 + 1))
    }

    /// What to show now, for texts that start in the same place.
    pub fn left_aligned<T: Copy + PartialEq>(&self, from: &[T], to: &[T], blank: T) -> Vec<T> {
        let length = from.len().max(to.len());
        let pad = |text: &[T]| [text, &vec![blank; length - text.len()]].concat();
        self.mix(pad(from), &pad(to), self.done())
    }

    /// What to show now, for texts that end in the same place.
    pub fn right_aligned(&self, from: &str, to: &str) -> String {
        let length = from.chars().count().max(to.chars().count());
        let pad = |text: &str| format!("{text:>length$}").chars().collect::<Vec<_>>();
        let text = self.mix(pad(from), &pad(to), self.done());
        text.into_iter().collect::<String>().trim_start().into()
    }

    /// Change `count` of the letters in `text` that differ from `target`.
    fn mix<T: Copy + PartialEq>(&self, mut text: Vec<T>, target: &[T], count: usize) -> Vec<T> {
        let mut differ: Vec<usize> = (0..text.len()).filter(|i| text[*i] != target[*i]).collect();
        differ.sort_by_cached_key(|i| self.order.hash_one(i));
        for i in differ.into_iter().take(count) {
            text[i] = target[i];
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_more_letter_changes_each_time() {
        let chars = |text: &str| text.chars().collect::<Vec<_>>();
        let (from, to) = (chars("five to two"), chars("ten past one"));
        let from = [vec![' '], from].concat();
        let swap = Swap::start();
        let steps: Vec<_> = (0..=12).map(|n| swap.mix(from.clone(), &to, n)).collect();
        assert_eq!(steps[0], from);
        assert_eq!(steps[12], to);
        let total = from.iter().zip(&to).filter(|(a, b)| a != b).count();
        for (n, pair) in steps.windows(2).enumerate() {
            let changed = pair[0].iter().zip(&pair[1]).filter(|(a, b)| a != b);
            assert_eq!(changed.count(), usize::from(n < total));
        }
    }

    #[test]
    fn texts_line_up_on_their_side() {
        let swap = Swap::start();
        assert_eq!(swap.left_aligned(&[1, 2], &[1, 2, 3], 0), [1, 2, 0]);
        assert_eq!(swap.right_aligned("to", "a to"), "to");
    }
}
