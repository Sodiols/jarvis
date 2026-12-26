//! Reads times such as "tomorrow at 9", "in 20 minutes" or "on Friday evening" from the start or end of a request.
use jiff::{
    civil::{Date, Weekday},
    ToSpan, ZonedDateTime,
};

const LONGEST: usize = 8;

/// Splits a request into what to do and when (milliseconds since 1970).
pub fn split(body: &str, now: &ZonedDateTime) -> (String, Option<i64>) {
    let words: Vec<&str> = body.split_whitespace().collect();
    let n = words.len();
    let front = (1..=n.min(LONGEST)).rev().find_map(|i| Some((&words[i..], time(&words[..i], now)?)));
    let found = front
        .or_else(|| (n.saturating_sub(LONGEST)..n).find_map(|i| Some((&words[..i], time(&words[i..], now)?))));
    let (rest, due) = match found {
        Some((rest, due)) => (rest, Some(due)),
        None => (&words[..], None),
    };
    let rest = match rest {
        [first, tail @ ..] if ["to", "that", "about"].iter().any(|w| first.eq_ignore_ascii_case(w)) => tail,
        all => all,
    };
    (rest.join(" "), due)
}

/// An hour as written. `exact` means it can't be read as both morning and evening.
struct Clock {
    hour: i8,
    minute: i8,
    exact: bool,
    /// False for a bare number such as "6", which only counts as a time after "at".
    plain: bool,
}

fn clock(word: &str, next: Option<&str>) -> Option<(Clock, usize)> {
    let half = |w: &str| match w {
        "am" | "a.m." => Some(false),
        "pm" | "p.m." => Some(true),
        _ => None,
    };
    let (digits, pm, used) = if let Some(d) = word.strip_suffix("am") {
        (d, Some(false), 1)
    } else if let Some(d) = word.strip_suffix("pm") {
        (d, Some(true), 1)
    } else if let Some(pm) = next.and_then(half) {
        (word, Some(pm), 2)
    } else {
        (word, None, 1)
    };
    let (h, m) = digits.split_once(':').unwrap_or((digits, "00"));
    if m.len() != 2 || h.is_empty() || h.len() > 2 || !(h.to_owned() + m).bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (hour, minute): (i8, i8) = (h.parse().ok()?, m.parse().ok()?);
    if minute > 59 || hour > 23 || (pm.is_some() && !(1..=12).contains(&hour)) {
        return None;
    }
    let exact = pm.is_some() || hour == 0 || hour > 12 || h.starts_with('0');
    let hour = pm.map_or(hour, |pm| hour % 12 + if pm { 12 } else { 0 });
    Some((Clock { hour, minute, exact, plain: pm.is_some() || digits.contains(':') }, used))
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" => Weekday::Monday,
        "tuesday" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" => Weekday::Thursday,
        "friday" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        _ => return None,
    })
}

/// Reads the words as a time, or returns None unless every one of them is part of it.
fn time(words: &[&str], now: &ZonedDateTime) -> Option<i64> {
    let words: Vec<String> = words.iter().map(|w| w.trim_matches(',').to_lowercase()).collect();
    const NUMBERS: [&str; 12] =
        ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    const DIGITS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"];
    let words: Vec<&str> =
        words.iter().map(|w| NUMBERS.iter().position(|n| n == w).map_or(w.as_str(), |i| DIGITS[i])).collect();
    if let ["in", count, unit] = words[..] {
        let count: i64 = if ["a", "an"].contains(&count) { 1 } else { count.parse().ok()? };
        let span = match unit.trim_end_matches('s') {
            _ if !(1..=100_000).contains(&count) => return None,
            "second" | "sec" => count.seconds(),
            "minute" | "min" => count.minutes(),
            "hour" | "hr" => count.hours(),
            "day" => count.days(),
            "week" => count.weeks(),
            _ => return None,
        };
        return now.checked_add(span).ok().map(|t| t.timestamp().as_millisecond());
    }

    let today = now.date();
    let (mut day, mut at, mut part): (Option<Date>, Option<Clock>, Option<i8>) = (None, None, None);
    let mut i = 0;
    while i < words.len() {
        let next = words.get(i + 1).copied();
        i += 1;
        match words[i - 1] {
            "today" if day.is_none() => day = Some(today),
            "tonight" if day.is_none() && part.is_none() => (day, part) = (Some(today), Some(21)),
            "tomorrow" if day.is_none() => day = Some(today.tomorrow().ok()?),
            "morning" if part.is_none() => part = Some(9),
            "afternoon" if part.is_none() => part = Some(15),
            "evening" if part.is_none() => part = Some(18),
            "noon" if at.is_none() => at = Some(Clock { hour: 12, minute: 0, exact: true, plain: true }),
            "on" | "next" if next.and_then(weekday).is_some() => {}
            "at" if next == Some("noon") => {}
            "in" if next == Some("the") && words.get(i + 1).is_some_and(|w| ["morning", "afternoon", "evening"].contains(w)) => i += 1,
            "at" if at.is_none() => {
                let (c, used) = clock(next?, words.get(i + 1).copied())?;
                at = Some(c);
                i += used;
            }
            word => {
                if let (Some(d), None) = (weekday(word), day) {
                    day = Some((1..=7).find_map(|n| today.checked_add(n.days()).ok().filter(|x| x.weekday() == d))?);
                } else if let (Some((c, used)), None) = (clock(word, next).filter(|(c, _)| c.plain), &at) {
                    at = Some(c);
                    i += used - 1;
                } else {
                    return None;
                }
            }
        }
    }
    if day.is_none() && at.is_none() && part.is_none() {
        return None;
    }

    let on = |d: Date, h: i8, m: i8| d.at(h, m, 0, 0).to_zoned_datetime(now.time_zone().clone()).ok();
    let ahead = |t: &ZonedDateTime| t > now;
    let due = match at {
        None => on(day.unwrap_or(today), part.unwrap_or(9), 0)?,
        Some(c) if c.exact => on(day.unwrap_or(today), c.hour, c.minute)?,
        Some(c) => {
            let (early, late) = (c.hour % 12, c.hour % 12 + 12);
            let likely = if (7..=11).contains(&c.hour) { early } else { late };
            match (part, day) {
                (Some(p), d) => on(d.unwrap_or(today), if p < 12 { early } else { late }, c.minute)?,
                // "at 6" with no day means whichever 6 comes next.
                (None, None) => [early, late]
                    .iter()
                    .find_map(|h| on(today, *h, c.minute).filter(ahead))
                    .or_else(|| on(today.tomorrow().ok()?, likely, c.minute))?,
                (None, Some(d)) if d == today => {
                    on(d, early, c.minute).filter(ahead).or_else(|| on(d, late, c.minute))?
                }
                (None, Some(d)) => on(d, likely, c.minute)?,
            }
        }
    };
    // No day was named and the time has passed, so it can only mean tomorrow.
    let due = if day.is_none() && !ahead(&due) { due.checked_add(1.day()).ok()? } else { due };
    Some(due.timestamp().as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times_the_way_people_say_them() {
        // A Friday, 3 pm in Sylhet.
        let now: ZonedDateTime = "2026-12-25T15:00:00[Asia/Dhaka]".parse().unwrap();
        let cases = [
            ("at 6 pm to upload the video", "upload the video", "12-25 18:00"),
            ("to upload the video at 6", "upload the video", "12-25 18:00"),
            ("to stretch in 20 minutes", "stretch", "12-25 15:20"),
            ("in an hour to stretch", "stretch", "12-25 16:00"),
            ("to call Rafi tomorrow at 9", "call Rafi", "12-26 09:00"),
            ("to call Rafi at 9:30am tomorrow", "call Rafi", "12-26 09:30"),
            ("tomorrow morning to pay rent", "pay rent", "12-26 09:00"),
            ("tomorrow at 7 in 2 parts", "in 2 parts", "12-26 07:00"),
            ("to back up on friday", "back up", "01-01 09:00"),
            ("on Sunday evening at 7 to call home", "call home", "12-27 19:00"),
            ("to sleep tonight at 11", "sleep", "12-25 23:00"),
            ("to eat at noon", "eat", "12-26 12:00"),
            ("to leave at 14:30", "leave", "12-26 14:30"),
            ("to check at 2 pm", "check", "12-26 14:00"),
            ("to check at 3", "check", "12-26 15:00"),
            ("to call Rafi tomorrow at nine in the morning", "call Rafi", "12-26 09:00"),
            ("to stretch in five minutes", "stretch", "12-25 15:05"),
            ("to buy milk at 7 tonight", "buy milk", "12-25 19:00"),
        ];
        for (text, what, when) in cases {
            let (rest, due) = split(text, &now);
            let due = jiff::Timestamp::from_millisecond(due.unwrap_or(0)).unwrap().to_zoned_datetime(now.time_zone().clone());
            assert_eq!((rest.as_str(), due.strftime("%m-%d %H:%M").to_string().as_str()), (what, when), "{text}");
        }
    }

    #[test]
    fn does_not_invent_times() {
        let now: ZonedDateTime = "2026-12-25T15:00:00[Asia/Dhaka]".parse().unwrap();
        for text in ["buy 6 eggs", "read chapter 12", "meet at the office", "call at 25:00", "wait in 0 minutes", "finish in style", ""] {
            assert_eq!(split(text, &now).1, None, "{text}");
        }
    }
}
