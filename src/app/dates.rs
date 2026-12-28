//! Dates en toutes lettres, sans dépendance : jours comptés depuis le 1er janvier 1970.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::lang::word;

pub const DAY: i64 = 86_400;

/// Secondes écoulées depuis 1970 (UTC).
pub fn unix_now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs() as i64)
}

/// `(année, mois, jour)` du calendrier grégorien.
fn civil(day: i64) -> (i64, usize, i64) {
    // Années comptées depuis le 1er mars 0000 : le jour bissextile tombe en dernier.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as usize, doy - (153 * mp + 2) / 5 + 1)
}

/// Jour de cette date, l'inverse de `civil`. Rien si elle n'existe pas.
pub fn day_of(year: i64, month: usize, day: i64) -> Option<i64> {
    let y = year - i64::from(month <= 2);
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((month as i64 + 9) % 12) + 2) / 5 + day - 1;
    let at = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (civil(at) == (year, month, day)).then_some(at)
}

/// « 22 December 2026 », « 22 décembre 2026 ».
pub fn date(day: i64, french: bool) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (year, month, day) = civil(day);
    let first = if french && day == 1 { "er" } else { "" };
    format!("{day}{first} {} {year}", word(french, MONTHS[month - 1]))
}

/// « Today », « Yesterday », sinon « Tuesday 22 December 2026 ».
pub fn day_label(day: i64, today: i64, french: bool) -> String {
    const WEEK: [&str; 7] = [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ];
    match today - day {
        0 => word(french, "Today").into(),
        1 => word(french, "Yesterday").into(),
        _ => {
            let name = word(french, WEEK[day.rem_euclid(7) as usize]);
            format!("{name} {}", date(day, french))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_known_days() {
        assert_eq!(date(0, false), "1 January 1970");
        assert_eq!(date(11_016, false), "29 February 2000");
        assert_eq!(date(-1, false), "31 December 1969");
        // Jeudi 24 décembre 2026.
        assert_eq!(
            day_label(20_811, 20_813, false),
            "Thursday 24 December 2026"
        );
        assert_eq!(day_label(20_812, 20_813, false), "Yesterday");
        assert_eq!(day_label(20_813, 20_813, false), "Today");
        assert_eq!(day_label(20_811, 20_813, true), "Jeudi 24 décembre 2026");
        assert_eq!(day_label(20_812, 20_813, true), "Hier");
        assert_eq!(date(0, true), "1er janvier 1970");
        for day in (-800_000..800_000).step_by(37) {
            let (year, month, date) = civil(day);
            assert_eq!(day_of(year, month, date), Some(day));
        }
        for (month, day) in [(2, 29), (0, 1), (13, 1), (4, 31), (1, 0)] {
            assert_eq!(day_of(2026, month, day), None);
        }
    }
}
