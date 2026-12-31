//! The bytes of a text a mask covers (D-29(5)): what every reading of the text finds is merged in as it is found, so a
//! line dense with credentials holds no list of them, only two bits per byte.

use std::ops::Range;

/// A set of byte ranges of a text of `len` bytes, merged as they are added: a range that overlaps another is one with
/// it, and two that only touch stay two (`‹masked›‹masked›`), as a sort and a sweep of the ranges would merge them.
/// Two bits per byte, allocated when the first range is added.
pub(super) struct Covered {
    len: usize,
    /// Bit `n`: byte `n` is in a range.
    covered: Vec<u64>,
    /// Bit `n`: bytes `n - 1` and `n` are in one range.
    joined: Vec<u64>,
}

impl Covered {
    /// No range, over a text of `len` bytes.
    pub(super) fn new(len: usize) -> Self {
        Covered {
            len,
            covered: Vec::new(),
            joined: Vec::new(),
        }
    }

    /// Whether it holds no range.
    pub(super) fn is_empty(&self) -> bool {
        self.covered.is_empty()
    }

    /// `range` added.
    pub(super) fn add(&mut self, range: Range<usize>) {
        self.add_joined(range, false);
    }

    /// `range` added, one with the range that ends where it starts when `joined`: what a reading's character that is
    /// one range with the character before it maps to.
    pub(super) fn add_joined(&mut self, range: Range<usize>, joined: bool) {
        if range.is_empty() {
            return;
        }
        if self.covered.is_empty() {
            let words = self.len.div_ceil(64);
            self.covered = vec![0; words];
            self.joined = vec![0; words];
        }
        let from = if joined { range.start } else { range.start + 1 };
        set(&mut self.joined, from..range.end);
        set(&mut self.covered, range);
    }

    /// Whether byte `at` is in a range.
    pub(super) fn covers(&self, at: usize) -> bool {
        get(&self.covered, at)
    }

    /// Whether bytes `at - 1` and `at` are in one range.
    pub(super) fn joins(&self, at: usize) -> bool {
        get(&self.joined, at)
    }

    /// The ranges, in order and disjoint.
    pub(super) fn ranges(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let mut at = 0;
        std::iter::from_fn(move || {
            let start = self.next_covered(at)?;
            let mut end = start + 1;
            while end < self.len && self.covers(end) && self.joins(end) {
                end += 1;
            }
            at = end;
            Some(start..end)
        })
    }

    /// The first byte at or after `from` that is in a range: a word of 64 bytes read at a time.
    fn next_covered(&self, from: usize) -> Option<usize> {
        let mut word = from / 64;
        let mut bits = self.covered.get(word)? & (u64::MAX << (from % 64));
        while bits == 0 {
            word += 1;
            bits = *self.covered.get(word)?;
        }
        Some(word * 64 + bits.trailing_zeros() as usize)
    }
}

fn set(bits: &mut [u64], range: Range<usize>) {
    for n in range {
        bits[n / 64] |= 1 << (n % 64);
    }
}

fn get(bits: &[u64], at: usize) -> bool {
    bits.get(at / 64)
        .is_some_and(|word| (word >> (at % 64)) & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Overlapping ranges are one, touching ranges stay two, a range inside another is gone, in any order added.
    #[test]
    fn ranges_merge_as_a_sort_and_a_sweep_would() {
        let mut covered = Covered::new(200);
        assert!(covered.is_empty());
        for range in [
            70..80,
            0..10,
            10..20,
            5..8,
            15..25,
            64..66,
            66..70,
            130..131,
            199..200,
        ] {
            covered.add(range);
        }
        assert_eq!(
            covered.ranges().collect::<Vec<_>>(),
            [0..10, 10..25, 64..66, 66..70, 70..80, 130..131, 199..200]
        );
        // A range joined to the one that ends where it starts is one with it.
        covered.add_joined(80..90, true);
        assert_eq!(covered.ranges().nth(4), Some(70..90));
        assert!(
            covered.covers(89) && !covered.covers(90) && covered.joins(80) && !covered.joins(70)
        );
    }
}
