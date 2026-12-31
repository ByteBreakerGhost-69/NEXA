//! Calendar dates as a number of days, in the Gregorian calendar extended to all
//! years from 1 to 9999.

/// Days before the first of March in year 0, counted from 1970-01-01.
const EPOCH: i64 = 719_468;

/// The days from 1970-01-01, or nothing if there is no such date.
pub(crate) fn days(year: i64, month: i64, day: i64) -> Option<i64> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=9999).contains(&year) || !(1..=last).contains(&day) {
        return None;
    }
    // Counting years from March puts the leap day at the end.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let before_month = (153 * month + 2) / 5;
    let before_year = 365 * year + year / 4 - year / 100 + year / 400;
    Some(before_year + before_month + day - 1 - EPOCH)
}

/// The year, month, and day of a number from [`days`].
pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + EPOCH;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let year = year + era * 400;
    match month {
        10 | 11 => (year + 1, month - 9, day),
        _ => (year, month + 3, day),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Walks through every day of 9,999 years.
    #[test]
    fn dates_and_day_numbers_agree() {
        assert_eq!(days(1970, 1, 1), Some(0));
        assert_eq!(days(2000, 2, 29), Some(11_016));
        let mut expected = days(1, 1, 1).unwrap();
        assert_eq!(expected, -719_162);
        for year in 1..=9999 {
            for month in 1..=12 {
                for day in 1..=31 {
                    let Some(number) = days(year, month, day) else {
                        assert!(day > 28);
                        continue;
                    };
                    assert_eq!(number, expected);
                    assert_eq!(civil(number), (year, month, day));
                    expected += 1;
                }
            }
        }
        assert_eq!(expected, days(9999, 12, 31).unwrap() + 1);
        for (y, m, d) in [
            (1900, 2, 29),
            (2026, 2, 30),
            (2026, 13, 1),
            (2026, 0, 1),
            (2026, 1, 0),
            (0, 1, 1),
            (10_000, 1, 1),
            (i64::MAX, 1, 1),
        ] {
            assert_eq!(days(y, m, d), None);
        }
    }
}
