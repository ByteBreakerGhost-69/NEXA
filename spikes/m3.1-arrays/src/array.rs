//! The proposed array: a shared typed buffer, an optional bitmap for missing
//! values, and a range, so that a slice needs no copy. Changes follow ADR-003.

use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Array {
    values: Rc<Vec<f64>>,
    /// One bit per place of `values`, set when present. `None`: nothing is missing.
    present: Option<Rc<Vec<u64>>>,
    start: usize,
    length: usize,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "changes are only tested, not timed")
)]
impl Array {
    pub fn new(items: &[Option<f64>]) -> Self {
        let mut present = vec![0u64; items.len().div_ceil(64)];
        for (i, item) in items.iter().enumerate() {
            present[i / 64] |= u64::from(item.is_some()) << (i % 64);
        }
        let complete = items.iter().all(Option::is_some);
        Array {
            values: Rc::new(items.iter().map(|x| x.unwrap_or(0.0)).collect()),
            present: (!complete).then(|| Rc::new(present)),
            start: 0,
            length: items.len(),
        }
    }

    pub fn len(&self) -> usize {
        self.length
    }

    /// Shares the storage. `from..to` must lie within the array.
    pub fn slice(&self, from: usize, to: usize) -> Self {
        assert!(from <= to && to <= self.length);
        Array {
            start: self.start + from,
            length: to - from,
            ..self.clone()
        }
    }

    pub fn get(&self, i: usize) -> Option<f64> {
        assert!(i < self.length);
        let at = self.start + i;
        let bit = |bits: &Rc<Vec<u64>>| bits[at / 64] >> (at % 64) & 1 == 1;
        self.present
            .as_ref()
            .is_none_or(bit)
            .then(|| self.values[at])
    }

    /// Replaces one element. Returns the array and the number of elements copied:
    /// none if nothing else holds the storage, and otherwise only this range.
    /// (The first missing value also copies here; adding only a bitmap would do.)
    pub fn set(mut self, i: usize, value: Option<f64>) -> (Self, usize) {
        assert!(i < self.length);
        let shared = Rc::strong_count(&self.values) > 1
            || self
                .present
                .as_ref()
                .is_some_and(|p| Rc::strong_count(p) > 1);
        let mut copied = 0;
        if shared || value.is_none() && self.present.is_none() {
            let items: Vec<_> = (0..self.length).map(|i| self.get(i)).collect();
            copied = self.length;
            self = Array::new(&items);
            if self.present.is_none() && value.is_none() {
                self.present = Some(Rc::new(vec![u64::MAX; self.length.div_ceil(64)]));
            }
        }
        let at = self.start + i;
        let unique = "checked or copied above";
        Rc::get_mut(&mut self.values).expect(unique)[at] = value.unwrap_or(0.0);
        if let Some(present) = &mut self.present {
            let word = &mut Rc::get_mut(present).expect(unique)[at / 64];
            *word = *word & !(1 << (at % 64)) | u64::from(value.is_some()) << (at % 64);
        }
        (self, copied)
    }

    /// Up to 64 presence bits from place `i` of the array, wherever it starts.
    fn bits(&self, i: usize) -> u64 {
        let Some(present) = &self.present else {
            return u64::MAX;
        };
        let at = self.start + i;
        let low = present[at / 64] >> (at % 64);
        match (at % 64, present.get(at / 64 + 1)) {
            (0, _) | (_, None) => low,
            (shift, Some(next)) => low | next << (64 - shift),
        }
    }

    /// Sum and count of the present values.
    pub fn sum(&self) -> (f64, usize) {
        let (mut sum, mut count) = (0.0, 0);
        let values = &self.values[self.start..self.start + self.length];
        for (block, values) in values.chunks(64).enumerate() {
            let inside = u64::MAX >> (64 - values.len());
            let mut left = self.bits(block * 64) & inside;
            count += left.count_ones() as usize;
            if left == inside {
                values.iter().for_each(|x| sum += x);
                continue;
            }
            while left != 0 {
                sum += values[left.trailing_zeros() as usize];
                left &= left - 1;
            }
        }
        (sum, count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(a: &Array) -> Vec<Option<f64>> {
        (0..a.len()).map(|i| a.get(i)).collect()
    }

    fn sample(n: usize) -> Vec<Option<f64>> {
        let item = |i: usize| (!i.is_multiple_of(3)).then_some(i as f64);
        (0..n).map(item).collect()
    }

    #[test]
    fn slices_at_every_offset_match_plain_lists() {
        let list = sample(200);
        let array = Array::new(&list);
        for from in (0..=200).step_by(7) {
            for to in (from..=200).step_by(9) {
                let slice = array.slice(from, to);
                assert_eq!(items(&slice), list[from..to]);
                let present = list[from..to].iter().flatten();
                assert_eq!(slice.sum(), (present.clone().sum(), present.count()));
            }
        }
    }

    #[test]
    fn a_change_to_a_slice_copies_only_the_slice() {
        let list = sample(1000);
        let array = Array::new(&list);
        let (slice, copied) = array.slice(100, 110).set(0, Some(-1.0));
        assert_eq!((slice.get(0), copied), (Some(-1.0), 10));
        assert_eq!(items(&array), list, "the original must not change");
        assert_eq!(items(&slice)[1..], list[101..110]);
    }

    #[test]
    fn a_slice_that_outlives_its_array_changes_in_place() {
        let slice = Array::new(&sample(1000)).slice(70, 80);
        let (slice, copied) = slice.set(3, None);
        assert_eq!((slice.get(3), copied), (None, 0));
        let (slice, copied) = slice.set(3, Some(5.0));
        assert_eq!((slice.get(3), copied), (Some(5.0), 0));
    }

    #[test]
    fn a_complete_array_can_gain_a_missing_value() {
        let array = Array::new(&[Some(1.0), Some(2.0), Some(3.0)]);
        assert!(array.present.is_none());
        let (array, _) = array.set(1, None);
        assert_eq!(items(&array), [Some(1.0), None, Some(3.0)]);
        assert_eq!(array.sum(), (4.0, 2));
    }

    #[test]
    fn random_changes_match_plain_lists() {
        let mut random = crate::Random(9);
        let mut held: Vec<(Array, Vec<Option<f64>>)> = Vec::new();
        for _ in 0..3000 {
            if held.len() >= 8 {
                // Make room for new arrays, some of which share storage.
                held.truncate((random.number() * 7.0) as usize);
            }
            if held.is_empty() || random.number() < 0.1 {
                let mut list = sample((random.number() * 150.0) as usize + 1);
                if random.number() < 0.5 {
                    // No bitmap at all until a value goes missing.
                    list.iter_mut().for_each(|x| *x = x.or(Some(0.5)));
                }
                held.push((Array::new(&list), list));
                continue;
            }
            let at = (random.number() * held.len() as f64) as usize;
            let (array, mut list) = held.swap_remove(at);
            let n = list.len() as f64;
            if random.number() < 0.4 {
                // Keep the original beside a slice of it.
                let from = (random.number() * n) as usize;
                held.push((array.slice(from, list.len()), list[from..].to_vec()));
                held.push((array, list));
            } else {
                let i = (random.number() * n) as usize;
                let value = (random.number() < 0.7).then(|| random.number());
                list[i] = value;
                held.push((array.set(i, value).0, list));
            }
            for (array, list) in &held {
                assert_eq!(items(array), *list);
            }
        }
    }
}
