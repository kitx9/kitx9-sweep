//! Human-readable values: sizes, durations, times and short hashes.
//!
//! Every surface that prints one of these (CLI, TUI, desktop) calls this
//! module, so a value looks the same everywhere.
//!
//! Time policy: instants are shown in the user's local time with the UTC
//! offset spelled out (`2026-12-07 06:00 +07:00`). The caller supplies the
//! offset (the platform crate reads it); core does no I/O. JSON documents
//! keep `Timestamp` (UTC milliseconds).

use crate::Timestamp;
use crate::i18n::{Lang, format, text};

/// Characters of a plan hash shown on every screen and in every listing.
pub const SHORT_HASH_LEN: usize = 12;

/// Formats a byte count in binary units, e.g. `1.5 GiB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// The time from `now` to `until` in words, e.g. `23 h 59 min`, `5 min` or
/// `<1 min`, backed by the `duration.*` keys.
pub fn duration(lang: Lang, now: Timestamp, until: Timestamp) -> String {
    let minutes = (until.unix_ms().saturating_sub(now.unix_ms())).max(0) / 60_000;
    match minutes {
        0 => text(lang, "duration.under_min"),
        1..=59 => format(lang, "duration.mins", &[("mins", &minutes.to_string())]),
        _ => format(
            lang,
            "duration.hours_mins",
            &[
                ("hours", &(minutes / 60).to_string()),
                ("mins", &(minutes % 60).to_string()),
            ],
        ),
    }
}

/// The first [`SHORT_HASH_LEN`] characters of a plan hash.
pub fn short_hash(hash: &str) -> String {
    hash.chars().take(SHORT_HASH_LEN).collect()
}

/// The year, month, day, hour and minute of `ts` shifted by `offset_secs`.
fn civil(ts: Timestamp, offset_secs: i64) -> (i64, i64, i64, i64, i64) {
    let secs = ts.unix_ms().div_euclid(1000).saturating_add(offset_secs);
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year,
        month,
        day,
        sec_of_day / 3600,
        (sec_of_day % 3600) / 60,
    )
}

/// `ts` in local time with its offset: `2026-12-07 06:00 +07:00`.
/// `offset_secs` is the local UTC offset at `ts` (positive east of UTC).
pub fn local_time(ts: Timestamp, offset_secs: i64) -> String {
    let (year, month, day, hour, minute) = civil(ts, offset_secs);
    let sign = if offset_secs < 0 { '-' } else { '+' };
    let off = offset_secs.unsigned_abs() / 60;
    format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} {sign}{:02}:{:02}",
        off / 60,
        off % 60
    )
}

/// [`local_time`] plus the distance from `now`: `2026-12-07 06:00 +07:00 (in 23 h)`.
pub fn when(ts: Timestamp, now: Timestamp, offset_secs: i64, lang: Lang) -> String {
    format(
        lang,
        "time.when",
        &[
            ("date", &local_time(ts, offset_secs)),
            ("relative", &relative(ts, now, lang)),
        ],
    )
}

/// `in 23 h`, `5 min ago`, `now`: the distance from `now` to `ts`.
pub fn relative(ts: Timestamp, now: Timestamp, lang: Lang) -> String {
    let delta_secs = (ts.unix_ms().saturating_sub(now.unix_ms())) / 1000;
    let future = delta_secs >= 0;
    let secs = delta_secs.unsigned_abs();
    if secs < 60 {
        return text(lang, "time.now");
    }
    let (unit, n) = if secs < 3600 {
        ("minutes", secs / 60)
    } else if secs < 48 * 3600 {
        ("hours", secs / 3600)
    } else {
        ("days", secs / 86_400)
    };
    let key = format!("time.{}_{unit}", if future { "in" } else { "ago" });
    format(lang, &key, &[("n", &n.to_string())])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::from_unix_ms(1_796_515_200_000); // 2026-12-06 00:00 UTC

    #[test]
    fn sizes_use_binary_units() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1023), "1023 B");
        assert_eq!(size(1536), "1.5 KiB");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn durations_come_from_keys_in_both_languages() {
        let in_mins = |m: i64| NOW.plus_ms(m * 60_000);
        assert_eq!(duration(Lang::En, NOW, in_mins(0)), "<1 min");
        assert_eq!(duration(Lang::En, NOW, in_mins(5)), "5 min");
        assert_eq!(duration(Lang::En, NOW, in_mins(125)), "2 h 5 min");
        assert_eq!(duration(Lang::En, in_mins(9), NOW), "<1 min");
        assert_ne!(duration(Lang::Vi, NOW, in_mins(125)), "2 h 5 min");
    }

    #[test]
    fn short_hashes_have_one_length() {
        assert_eq!(short_hash("0123456789abcdef0123"), "0123456789ab");
        assert_eq!(short_hash("abc"), "abc");
    }

    #[test]
    fn local_time_shows_the_offset() {
        assert_eq!(local_time(NOW, 0), "2026-12-06 00:00 +00:00");
        assert_eq!(local_time(NOW, 7 * 3600), "2026-12-06 07:00 +07:00");
        assert_eq!(local_time(NOW, -5 * 3600), "2026-12-05 19:00 -05:00");
        assert_eq!(local_time(NOW, 5 * 3600 + 1800), "2026-12-06 05:30 +05:30");
        assert_eq!(
            local_time(Timestamp::from_unix_ms(0), 0),
            "1970-01-01 00:00 +00:00"
        );
    }

    #[test]
    fn when_shows_local_time_and_relative_distance() {
        let hours = |h: i64| NOW.plus_hours(h);
        assert_eq!(
            when(hours(23), NOW, 7 * 3600, Lang::En),
            "2026-12-07 06:00 +07:00 (in 23 h)"
        );
        assert_eq!(
            when(hours(-2), NOW, -5 * 3600, Lang::En),
            "2026-12-05 17:00 -05:00 (2 h ago)"
        );
        assert_eq!(
            when(NOW.plus_ms(90_000), NOW, 0, Lang::En),
            "2026-12-06 00:01 +00:00 (in 1 min)"
        );
        assert_eq!(
            when(NOW.plus_ms(10_000), NOW, 0, Lang::En),
            "2026-12-06 00:00 +00:00 (now)"
        );
        assert_eq!(
            when(hours(72), NOW, 0, Lang::En),
            "2026-12-09 00:00 +00:00 (in 3 d)"
        );
        let vi = when(hours(23), NOW, 0, Lang::Vi);
        assert!(vi.starts_with("2026-12-06 23:00 +00:00 ("), "{vi}");
        assert_ne!(vi, when(hours(23), NOW, 0, Lang::En));
    }
}
