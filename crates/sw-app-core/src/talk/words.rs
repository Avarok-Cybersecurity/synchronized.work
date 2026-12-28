//! Times as they are said, in the computer's own time zone.

use super::ports::Now;

const DAY_MS: i64 = 86_400_000;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn local(at_ms: u64, now: Now) -> i64 {
    i64::try_from(at_ms).unwrap_or(i64::MAX - DAY_MS) + i64::from(now.offset_min) * 60_000
}

/// "14:05"
pub fn clock(at_ms: u64, now: Now) -> String {
    let minutes = local(at_ms, now).rem_euclid(DAY_MS) / 60_000;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// "26 Dec": days since 1970 to a civil date (Hinnant, `civil_from_days`).
pub fn day(at_ms: u64, now: Now) -> String {
    let days = local(at_ms, now).div_euclid(DAY_MS) + 719_468;
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = usize::try_from((shifted + 2) % 12).unwrap_or_default();
    format!("{day} {}", MONTHS[month])
}

/// "14:05" today, "26 Dec" before.
pub fn when(at_ms: u64, now: Now) -> String {
    let same_day = local(at_ms, now).div_euclid(DAY_MS) == local(now.ms, now).div_euclid(DAY_MS);
    if same_day {
        clock(at_ms, now)
    } else {
        day(at_ms, now)
    }
}

/// "a", "a and b", "a, b and c"
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-28 13:05 UTC.
    const AT: u64 = 1_798_463_100_000;

    fn at(offset_min: i32) -> Now {
        Now { ms: AT, offset_min }
    }

    #[test]
    fn times_are_the_computers_own() {
        assert_eq!(
            (clock(AT, at(0)), day(AT, at(0))),
            ("13:05".into(), "28 Dec".into())
        );
        assert_eq!(clock(AT, at(60)), "14:05");
        assert_eq!(
            (clock(AT, at(-14 * 60)), day(AT, at(-14 * 60))),
            ("23:05".into(), "27 Dec".into())
        );
        assert_eq!(day(1_709_164_800_000, at(0)), "29 Feb", "a leap day");
        assert_eq!(day(1_767_225_600_000, at(0)), "1 Jan");
    }

    #[test]
    fn only_another_day_is_named() {
        assert_eq!(when(AT - 60_000, at(0)), "13:04");
        assert_eq!(when(AT - 14 * 3_600_000, at(0)), "27 Dec");
    }

    #[test]
    fn names_read_as_a_list() {
        let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(list(&names[..1]), "a");
        assert_eq!(list(&names[..2]), "a and b");
        assert_eq!(list(&names), "a, b and c");
    }
}
