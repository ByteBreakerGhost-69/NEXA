//! Units of measurement as products of named units with whole exponents.

use std::fmt;
use std::sync::Arc;

/// Bounds on one unit, so that types stay small.
const MAX_EXPONENT: i32 = 100;
const MAX_NAMES: usize = 32;

/// Names in alphabetical order, each with an exponent that is not zero. The empty
/// product stands for a plain number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Units(Vec<(Arc<str>, i32)>);

impl Units {
    pub(crate) fn one(name: &str) -> Units {
        Units(vec![(name.into(), 1)])
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The product of `self` and `other`, or their quotient. Gives nothing if the
    /// result is too large to be a sensible unit.
    pub(crate) fn combine(&self, other: &Units, divide: bool) -> Option<Units> {
        let sign = if divide { -1 } else { 1 };
        let mut result = self.0.clone();
        for (name, exponent) in &other.0 {
            match result.binary_search_by(|(n, _)| n.cmp(name)) {
                Ok(at) => {
                    result[at].1 += sign * exponent;
                    if result[at].1 == 0 {
                        result.remove(at);
                    }
                }
                Err(at) => result.insert(at, (name.clone(), sign * exponent)),
            }
        }
        let small = result.iter().all(|(_, e)| e.abs() <= MAX_EXPONENT);
        (small && result.len() <= MAX_NAMES).then_some(Units(result))
    }
}

/// Written as in a type, such as `Kilogram * Meter / Second / Second`.
impl fmt::Display for Units {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut first = true;
        for (name, exponent) in &self.0 {
            for _ in 0..*exponent {
                f.write_str(if first { "" } else { " * " })?;
                f.write_str(name)?;
                first = false;
            }
        }
        if first {
            f.write_str("1")?;
        }
        for (name, exponent) in &self.0 {
            for _ in *exponent..0 {
                write!(f, " / {name}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_multiply_and_cancel() {
        let (m, s) = (Units::one("Meter"), Units::one("Second"));
        let speed = m.combine(&s, true).unwrap();
        assert_eq!(speed.to_string(), "Meter / Second");
        let acceleration = speed.combine(&s, true).unwrap();
        assert_eq!(acceleration.to_string(), "Meter / Second / Second");
        assert_eq!(s.combine(&m, false), m.combine(&s, false));
        assert_eq!(speed.combine(&s, false), Some(m.clone()));
        assert!(m.combine(&m, true).unwrap().is_empty());
        let frequency = Units::default().combine(&s, true).unwrap();
        assert_eq!(frequency.to_string(), "1 / Second");
        let mut large = m.clone();
        for _ in 0..6 {
            large = large.combine(&large.clone(), false).unwrap();
        }
        assert_eq!(large.combine(&large, false), None);
    }
}
