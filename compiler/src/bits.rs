//! A list of bits. In an array that may have gaps, a bit is set where a value is
//! present (ADR-008).

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bits {
    /// Bits after the last one are zero.
    words: Vec<u64>,
    length: usize,
}

impl Bits {
    pub fn with_capacity(length: usize) -> Self {
        Bits {
            words: Vec::with_capacity(length.div_ceil(64)),
            length: 0,
        }
    }

    pub fn repeat(bit: bool, length: usize) -> Self {
        let word = if bit { u64::MAX } else { 0 };
        let mut bits = Bits {
            words: vec![word; length.div_ceil(64)],
            length,
        };
        bits.clear_rest();
        bits
    }

    fn clear_rest(&mut self) {
        if !self.length.is_multiple_of(64)
            && let Some(last) = self.words.last_mut()
        {
            *last &= (1 << (self.length % 64)) - 1;
        }
    }

    pub fn get(&self, i: usize) -> bool {
        self.words[i / 64] >> (i % 64) & 1 == 1
    }

    pub fn set(&mut self, i: usize, bit: bool) {
        let mask = 1 << (i % 64);
        match bit {
            true => self.words[i / 64] |= mask,
            false => self.words[i / 64] &= !mask,
        }
    }

    pub fn push(&mut self, bit: bool) {
        if self.length.is_multiple_of(64) {
            self.words.push(0);
        }
        self.length += 1;
        self.set(self.length - 1, bit);
    }

    pub fn truncate(&mut self, length: usize) {
        self.words.truncate(length.div_ceil(64));
        self.length = length;
        self.clear_rest();
    }

    /// The bits from `start` up to but not including `end`.
    pub fn slice(&self, start: usize, end: usize) -> Bits {
        let (first, shift) = (start / 64, start % 64);
        let count = (end - start).div_ceil(64);
        let word = |i: usize| self.words.get(i).copied().unwrap_or(0);
        let shifted = (first..first + count).map(|i| match shift {
            0 => word(i),
            _ => word(i) >> shift | word(i + 1) << (64 - shift),
        });
        let mut bits = Bits {
            words: shifted.collect(),
            length: end - start,
        };
        bits.clear_rest();
        bits
    }

    /// Keeps a bit only where `other`, which is as long, has it too.
    pub fn and(&mut self, other: &Bits) {
        for (a, b) in self.words.iter_mut().zip(&other.words) {
            *a &= b;
        }
    }

    pub fn count_ones(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_behave_like_a_list_of_booleans() {
        let mut state = 1_u64;
        let mut next = |n: usize| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
            (state >> 33) as usize % n
        };
        for _ in 0..300 {
            let plain: Vec<bool> = (0..next(200)).map(|_| next(3) > 0).collect();
            let mut bits = Bits::with_capacity(0);
            plain.iter().for_each(|b| bits.push(*b));
            let list = |b: &Bits| (0..b.length).map(|i| b.get(i)).collect::<Vec<_>>();
            let ones = |v: &[bool]| v.iter().filter(|b| **b).count();
            assert_eq!(
                (list(&bits), bits.count_ones()),
                (plain.clone(), ones(&plain))
            );

            let start = next(plain.len() + 1);
            let end = start + next(plain.len() - start + 1);
            let slice = bits.slice(start, end);
            assert_eq!(list(&slice), plain[start..end]);
            assert_eq!(slice.count_ones(), ones(&plain[start..end]));

            let mut short = bits.clone();
            short.truncate(end);
            short.push(true);
            let expected = [&plain[..end], &[true]].concat();
            assert_eq!(list(&short), expected);

            let mut both = Bits::repeat(true, plain.len());
            both.and(&bits);
            assert_eq!(both, bits);
            if !plain.is_empty() {
                let i = next(plain.len());
                bits.set(i, !plain[i]);
                assert_eq!(bits.get(i), !plain[i]);
                bits.set(i, plain[i]);
                assert_eq!(both, bits);
            }
            assert_eq!(Bits::repeat(false, plain.len()).count_ones(), 0);
        }
    }
}
