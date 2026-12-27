//! Reads calendar feeds (RFC 5545) the way Google, Outlook and iCloud write them.
//!
//! Feeds come from the internet, so nothing here may panic or run without a bound.

use super::CalEvent;
use super::zones;
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Utc, Weekday};
use chrono_tz::Tz;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Days looked at while counting out `COUNT` rules, for a whole feed.
const COUNT_BUDGET: u32 = 5_000_000;
/// How far back a repeating event may have started and still reach the day.
const MAX_REPEATING_DAYS: i64 = 62;
const MAX_TEXT: usize = 500;

pub struct Feed {
    events: Vec<Event>,
}

struct Event {
    uid: String,
    title: String,
    location: String,
    join: String,
    start: Time,
    span: Span,
    rule: Option<Rule>,
    /// Extra dates (`RDATE`).
    extra: Vec<Time>,
    /// Dates that were removed (`EXDATE`), sorted.
    except: Vec<Time>,
    /// Dates of the series that have their own entry, sorted.
    replaced: Option<Arc<Vec<Time>>>,
    /// For such an entry: the date it replaces.
    original: Option<Time>,
    /// Cancelled, or declined by the owner.
    hidden: bool,
}

#[derive(Clone)]
struct Time {
    at: NaiveDateTime,
    zone: Zone,
    /// A whole day, without a time.
    date: bool,
}

#[derive(Clone)]
enum Zone {
    /// The same clock time wherever the user is.
    Floating,
    Named(Tz),
    /// Described by the feed itself.
    Custom(Arc<Vec<Shift>>),
}

/// A clock change in a `VTIMEZONE`, and the UTC offsets around it in seconds.
struct Shift {
    start: NaiveDateTime,
    rule: Option<Rule>,
    before: i64,
    after: i64,
}

/// Days last as long as the clock says; the rest is elapsed time.
#[derive(Clone, Copy)]
struct Span {
    wall: TimeDelta,
    exact: TimeDelta,
}

// ---- which events fall on a day --------------------------------------------

/// Milliseconds of a wall clock time. A time skipped by a clock change moves
/// forward with it, and one that happens twice is the first.
fn millis<Z: TimeZone>(tz: &Z, at: NaiveDateTime) -> Option<i64> {
    (0..=25).map(TimeDelta::hours).find_map(|back| {
        let t = tz.from_local_datetime(&at.checked_sub_signed(back)?).earliest()?;
        Some(t.timestamp_millis() + back.num_milliseconds())
    })
}

/// Start and end of a local day. The end belongs to the next day.
pub fn bounds<Z: TimeZone>(date: NaiveDate, tz: &Z) -> Option<(i64, i64)> {
    let next = date.checked_add_days(Days::new(1))?;
    Some((millis(tz, date.and_time(NaiveTime::MIN))?, millis(tz, next.and_time(NaiveTime::MIN))?))
}

impl Time {
    fn millis<Z: TimeZone>(&self, user: &Z) -> Option<i64> {
        match &self.zone {
            Zone::Floating => millis(user, self.at),
            Zone::Named(tz) => millis(tz, self.at),
            Zone::Custom(shifts) => Some(self.at.and_utc().timestamp_millis() - offset(shifts, self.at) * 1000),
        }
    }

    fn plus(&self, d: TimeDelta) -> Option<Time> {
        Some(Time { at: self.at.checked_add_signed(d)?, ..self.clone() })
    }

    fn same<Z: TimeZone>(&self, other: &Time, user: &Z) -> bool {
        if self.date || other.date {
            return self.at.date() == other.at.date();
        }
        self.millis(user) == other.millis(user)
    }
}

/// The UTC offset in force at a wall clock time.
fn offset(shifts: &[Shift], at: NaiveDateTime) -> i64 {
    let day = at.date();
    let from = day.checked_sub_days(Days::new(400)).unwrap_or(day);
    let latest = shifts.iter().filter_map(|s| {
        let time = s.start.time();
        let last = match &s.rule {
            Some(r) => r.dates(s.start, from, day).into_iter().map(|d| d.and_time(time)).rfind(|t| *t <= at),
            None => Some(s.start).filter(|t| *t <= at),
        };
        // A rule that ended long ago still sets the offset until the next one.
        let last = last.or_else(|| s.rule.as_ref()?.until.filter(|u| *u <= at));
        Some((last?, s.after))
    });
    match latest.max_by_key(|(t, _)| *t) {
        Some((_, after)) => after,
        None => shifts.iter().min_by_key(|s| s.start).map_or(0, |s| s.before),
    }
}

/// Whether a sorted list has this time. Zones differ by less than two days.
fn listed<Z: TimeZone>(list: &[Time], t: &Time, user: &Z) -> bool {
    let near = TimeDelta::days(2);
    let (Some(from), Some(to)) = (t.at.checked_sub_signed(near), t.at.checked_add_signed(near)) else { return false };
    let first = list.partition_point(|x| x.at < from);
    list[first..].iter().take_while(|x| x.at <= to).any(|x| x.same(t, user))
}

impl Feed {
    /// What is on the calendar on a local day: all-day events first, then by time.
    pub fn on<Z: TimeZone>(&self, date: NaiveDate, tz: &Z) -> Vec<CalEvent> {
        let Some(day) = bounds(date, tz) else { return vec![] };
        let mut out: Vec<CalEvent> =
            self.events.iter().filter(|e| !e.hidden).flat_map(|e| e.on(date, day, tz)).collect();
        let mut ids = HashSet::new();
        out.retain(|e| ids.insert(e.id.clone()));
        out.sort_by(|a, b| (!a.all_day, a.start, a.end, &a.title).cmp(&(!b.all_day, b.start, b.end, &b.title)));
        out
    }
}

impl Event {
    fn on<Z: TimeZone>(&self, date: NaiveDate, (from, to): (i64, i64), tz: &Z) -> Vec<CalEvent> {
        let instance = |t: Time| {
            let start = t.millis(tz)?;
            let end = t.plus(self.span.wall)?.millis(tz)? + self.span.exact.num_milliseconds();
            let end = end.max(start);
            let touches = start < to && (end > from || start >= from);
            let gone = || listed(&self.except, &t, tz) || self.replaced.as_ref().is_some_and(|r| listed(r, &t, tz));
            if !touches || gone() {
                return None;
            }
            let key = self.original.as_ref().unwrap_or(&t);
            let key = if key.date { key.at.date().to_string() } else { key.millis(tz)?.to_string() };
            Some(CalEvent {
                id: format!("{}@{key}", self.uid),
                title: self.title.clone(),
                start: start.max(0) as u64,
                end: end.max(0) as u64,
                all_day: self.start.date,
                location: self.location.clone(),
                join: self.join.clone(),
            })
        };
        self.starts_near(date).into_iter().filter_map(instance).collect()
    }

    /// Every start that could still reach the day, whatever the timezones are.
    fn starts_near(&self, date: NaiveDate) -> Vec<Time> {
        let repeats = self.rule.is_some() || !self.extra.is_empty();
        let mut reach = self.span.wall.num_days() + self.span.exact.num_days() + 3;
        if repeats {
            reach = reach.min(MAX_REPEATING_DAYS);
        }
        let (Some(first), Some(last)) = (date.checked_sub_signed(TimeDelta::days(reach)), date.checked_add_days(Days::new(2))) else {
            return vec![];
        };
        let near = |t: &&Time| (first..=last).contains(&t.at.date());
        let mut out: Vec<Time> = match &self.rule {
            Some(r) => {
                let time = self.start.at.time();
                r.dates(self.start.at, first, last).into_iter().map(|d| Time { at: d.and_time(time), ..self.start.clone() }).collect()
            }
            None => Some(&self.start).filter(near).cloned().into_iter().collect(),
        };
        out.extend(self.extra.iter().filter(near).cloned());
        out
    }
}

// ---- repeating rules --------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// An `RRULE`. Each period (a day, week, month or year) is a run of days, and
/// the rule says which of them count.
#[derive(Clone)]
struct Rule {
    freq: Freq,
    interval: i64,
    /// In the event's own clock time.
    until: Option<NaiveDateTime>,
    count: Option<u32>,
    week_start: Weekday,
    /// With which one in the month or year: `(-1, Fri)` is the last Friday, 0 is every.
    weekdays: Vec<(i32, Weekday)>,
    month_days: Vec<i32>,
    year_days: Vec<i32>,
    weeks: Vec<i32>,
    months: Vec<i32>,
    positions: Vec<i32>,
}

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s.to_ascii_uppercase().as_str() {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

/// Whether `n`, counted from 1 in a row of `len`, is listed from the front or the back.
fn picked(list: &[i32], n: u32, len: u32) -> bool {
    let n = n as i32;
    list.contains(&n) || list.contains(&(n - len as i32 - 1))
}

fn month_len(d: NaiveDate) -> u32 {
    d.num_days_in_month().into()
}

fn year_len(d: NaiveDate) -> u32 {
    if d.leap_year() { 366 } else { 365 }
}

impl Rule {
    /// `None` when it is broken or repeats within a day, which calendars don't do.
    fn parse(text: &str, start: &Time, budget: &mut u32) -> Option<Rule> {
        let parts: HashMap<String, &str> =
            text.split(';').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.trim().to_ascii_uppercase(), v.trim())).collect();
        let numbers = |key: &str, max: i32| -> Option<Vec<i32>> {
            let Some(list) = parts.get(key) else { return Some(vec![]) };
            let mut all = vec![];
            for n in list.split(',') {
                all.push(n.trim().parse().ok().filter(|n: &i32| *n != 0 && n.abs() <= max)?);
            }
            all.sort_unstable();
            all.dedup();
            Some(all)
        };
        let mut weekdays = vec![];
        for d in parts.get("BYDAY").into_iter().flat_map(|l| l.split(',')) {
            let d = d.trim();
            let (n, name) = d.split_at_checked(d.len().checked_sub(2)?)?;
            let n = if n.is_empty() { 0 } else { n.parse().ok().filter(|n: &i32| n.abs() <= 53)? };
            weekdays.push((n, weekday(name)?));
        }
        weekdays.sort_by_key(|(n, d)| (*n, d.num_days_from_monday()));
        weekdays.dedup();
        let until = match parts.get("UNTIL") {
            Some(u) => Some(end_of_rule(u, start)?),
            None => None,
        };
        let mut rule = Rule {
            freq: match parts.get("FREQ")?.to_ascii_uppercase().as_str() {
                "DAILY" => Freq::Daily,
                "WEEKLY" => Freq::Weekly,
                "MONTHLY" => Freq::Monthly,
                "YEARLY" => Freq::Yearly,
                _ => return None,
            },
            interval: match parts.get("INTERVAL") {
                Some(n) => n.parse::<u32>().ok().filter(|n| *n > 0)?.into(),
                None => 1,
            },
            until,
            count: match parts.get("COUNT") {
                Some(n) => Some(n.parse().ok()?),
                None => None,
            },
            week_start: parts.get("WKST").and_then(|d| weekday(d)).unwrap_or(Weekday::Mon),
            weekdays,
            month_days: numbers("BYMONTHDAY", 31)?,
            year_days: numbers("BYYEARDAY", 366)?,
            weeks: numbers("BYWEEKNO", 53)?,
            months: numbers("BYMONTH", 12)?,
            positions: numbers("BYSETPOS", 366)?,
        };
        rule.fill_from(start.at.date());
        rule.count_out(start.at, budget)?;
        Some(rule)
    }

    /// What a rule leaves out comes from the first date.
    fn fill_from(&mut self, start: NaiveDate) {
        let no_days = self.weekdays.is_empty() && self.month_days.is_empty() && self.year_days.is_empty();
        match self.freq {
            Freq::Weekly if self.weekdays.is_empty() => self.weekdays.push((0, start.weekday())),
            Freq::Yearly if no_days && !self.weeks.is_empty() => self.weekdays.push((0, start.weekday())),
            Freq::Monthly | Freq::Yearly if no_days => {
                self.month_days.push(start.day() as i32);
                if self.freq == Freq::Yearly && self.months.is_empty() {
                    self.months.push(start.month() as i32);
                }
            }
            _ => {}
        }
    }

    /// Turn `COUNT` into a last date once, so that looking at a day stays quick.
    fn count_out(&mut self, start: NaiveDateTime, budget: &mut u32) -> Option<()> {
        let Some(count) = self.count.take() else { return Some(()) };
        let mut left = count.saturating_sub(1);
        let mut last = start.date();
        for n in 0.. {
            if left == 0 {
                break;
            }
            let Some((begin, len)) = self.period(start.date(), n) else { break };
            *budget = budget.checked_sub(len)?;
            for d in self.matches(begin, len).into_iter().filter(|d| *d > start.date()).take(left as usize) {
                left -= 1;
                last = d;
            }
            if begin.year() > 2200 {
                break;
            }
        }
        let end = last.and_time(start.time());
        self.until = Some(self.until.map_or(end, |u| u.min(end)));
        Some(())
    }

    /// The first day and length of the `n`th period after the one with the first date.
    fn period(&self, start: NaiveDate, n: i64) -> Option<(NaiveDate, u32)> {
        let step = n.checked_mul(self.interval)?;
        let days = |from: NaiveDate, d: i64| from.checked_add_signed(TimeDelta::try_days(d)?);
        match self.freq {
            Freq::Daily => Some((days(start, step)?, 1)),
            Freq::Weekly => Some((days(start.week(self.week_start).checked_first_day()?, step.checked_mul(7)?)?, 7)),
            Freq::Monthly => {
                let month = months(start).checked_add(step)?;
                let first = NaiveDate::from_ymd_opt(month.div_euclid(12).try_into().ok()?, month.rem_euclid(12) as u32 + 1, 1)?;
                Some((first, month_len(first)))
            }
            Freq::Yearly => {
                let first = NaiveDate::from_ymd_opt(i64::from(start.year()).checked_add(step)?.try_into().ok()?, 1, 1)?;
                Some((first, year_len(first)))
            }
        }
    }

    /// The number of the last period that begins on or before a day.
    fn period_at(&self, start: NaiveDate, day: NaiveDate) -> i64 {
        let units = match self.freq {
            Freq::Daily => (day - start).num_days(),
            Freq::Weekly => (day - start.week(self.week_start).checked_first_day().unwrap_or(start)).num_days().div_euclid(7),
            Freq::Monthly => months(day) - months(start),
            Freq::Yearly => i64::from(day.year() - start.year()),
        };
        units.div_euclid(self.interval).max(0)
    }

    fn matches(&self, begin: NaiveDate, len: u32) -> Vec<NaiveDate> {
        let days: Vec<NaiveDate> = begin.iter_days().take(len as usize).filter(|d| self.has(*d)).collect();
        if self.positions.is_empty() {
            return days;
        }
        let total = days.len() as u32;
        (1..).zip(days).filter(|(n, _)| picked(&self.positions, *n, total)).map(|(_, d)| d).collect()
    }

    fn has(&self, d: NaiveDate) -> bool {
        let ok = |list: &[i32], n: u32, len: u32| list.is_empty() || picked(list, n, len);
        (self.months.is_empty() || self.months.contains(&(d.month() as i32)))
            && ok(&self.month_days, d.day(), month_len(d))
            && ok(&self.year_days, d.ordinal(), year_len(d))
            && (self.weeks.is_empty() || self.in_week(d))
            && (self.weekdays.is_empty() || self.weekdays.iter().any(|w| self.on_weekday(d, *w)))
    }

    fn in_week(&self, d: NaiveDate) -> bool {
        let week = d.iso_week();
        // The 28th of December is always in the last week of its year.
        let last = NaiveDate::from_ymd_opt(week.year(), 12, 28).map_or(52, |x| x.iso_week().week());
        picked(&self.weeks, week.week(), last)
    }

    fn on_weekday(&self, d: NaiveDate, (nth, day): (i32, Weekday)) -> bool {
        let in_month = self.freq == Freq::Monthly || (self.freq == Freq::Yearly && !self.months.is_empty());
        let in_year = self.freq == Freq::Yearly && self.weeks.is_empty();
        let (n, len) = if in_month { (d.day0(), month_len(d)) } else { (d.ordinal0(), year_len(d)) };
        d.weekday() == day
            && match nth {
                0 => true,
                _ if !in_month && !in_year => true,
                1.. => (n / 7 + 1) as i32 == nth,
                _ => ((len - 1 - n) / 7 + 1) as i32 == -nth,
            }
    }

    /// The dates between two days, both included. The first date always counts,
    /// even when the rule would not pick it.
    fn dates(&self, start: NaiveDateTime, first: NaiveDate, last: NaiveDate) -> Vec<NaiveDate> {
        let day = start.date();
        let mut out: Vec<NaiveDate> = Some(day).filter(|d| (first..=last).contains(d)).into_iter().collect();
        if last <= day {
            return out;
        }
        for n in self.period_at(day, first).. {
            let Some((begin, len)) = self.period(day, n).filter(|(b, _)| *b <= last) else { break };
            let ended = |d: &NaiveDate| self.until.is_some_and(|u| d.and_time(start.time()) > u);
            if ended(&begin) && begin > day {
                break;
            }
            out.extend(self.matches(begin, len).into_iter().filter(|d| *d > day && *d >= first && *d <= last && !ended(d)));
        }
        out
    }
}

fn months(d: NaiveDate) -> i64 {
    i64::from(d.year()) * 12 + i64::from(d.month0())
}

/// `UNTIL` in the event's own clock time. A plain date includes that whole day.
fn end_of_rule(text: &str, start: &Time) -> Option<NaiveDateTime> {
    let until = Time::parse(text, Zone::Floating)?;
    if until.date || start.date {
        return until.at.date().and_hms_opt(23, 59, 59);
    }
    match (&until.zone, &start.zone) {
        (Zone::Named(_), Zone::Named(tz)) => Some(tz.from_utc_datetime(&until.at).naive_local()),
        (Zone::Named(_), Zone::Custom(shifts)) => until.at.checked_add_signed(TimeDelta::seconds(offset(shifts, until.at))),
        _ => Some(until.at),
    }
}

// ---- reading the text ---------------------------------------------------------

/// One line: `NAME;PARAM=x:value`.
#[derive(Clone, Copy)]
struct Prop<'a> {
    name: &'a str,
    params: &'a str,
    value: &'a str,
}

/// Cut at the first of these characters outside quotes.
fn cut(s: &str, at: impl Fn(u8) -> bool) -> Option<(&str, &str)> {
    let mut quoted = false;
    let i = s.bytes().position(|b| {
        quoted ^= b == b'"';
        !quoted && at(b)
    })?;
    Some((&s[..i], &s[i + 1..]))
}

impl<'a> Prop<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let (head, value) = cut(line, |b| b == b':')?;
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        Some(Prop { name: name.trim(), params, value: value.trim() })
    }

    fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    fn param(&self, name: &str) -> Option<&'a str> {
        let mut rest = self.params;
        while !rest.is_empty() {
            let (one, next) = cut(rest, |b| b == b';').unwrap_or((rest, ""));
            if let Some((k, v)) = one.split_once('=')
                && k.trim().eq_ignore_ascii_case(name)
            {
                return Some(v.trim().trim_matches('"'));
            }
            rest = next;
        }
        None
    }
}

/// Long lines continue on the next one after a space, even inside a character.
fn unfold(raw: &[u8]) -> String {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let end = match &raw[i..] {
            [b'\r', b'\n', ..] => 2,
            [b'\n' | b'\r', ..] => 1,
            _ => 0,
        };
        if end == 0 {
            out.push(raw[i]);
            i += 1;
        } else if matches!(raw.get(i + end), Some(b' ' | b'\t')) {
            i += end + 1;
        } else {
            out.push(b'\n');
            i += end;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

/// Text for one line on the screen.
fn label(s: &str) -> String {
    unescape(s).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}

impl Time {
    /// `20260105`, `20260105T090000` or `20260105T090000Z`.
    fn parse(text: &str, zone: Zone) -> Option<Time> {
        let text = text.trim();
        let (text, utc) = match text.strip_suffix(['Z', 'z']) {
            Some(t) => (t, true),
            None => (text, false),
        };
        let (day, time) = text.split_once(['T', 't']).map_or((text, None), |(d, t)| (d, Some(t)));
        let digits = |s: &str, len: usize| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
        let num = |s: &str| s.parse::<u32>().unwrap_or(0);
        if !digits(day, 8) {
            return None;
        }
        let day = NaiveDate::from_ymd_opt(num(&day[..4]) as i32, num(&day[4..6]), num(&day[6..]))?;
        let Some(time) = time else {
            return Some(Time { at: day.and_time(NaiveTime::MIN), zone: Zone::Floating, date: true });
        };
        if !digits(time, 6) {
            return None;
        }
        let at = day.and_hms_opt(num(&time[..2]), num(&time[2..4]), num(&time[4..]).min(59))?;
        Some(Time { at, zone: if utc { Zone::Named(Tz::UTC) } else { zone }, date: false })
    }
}

/// `P1D`, `PT1H30M`, `P2W`. Days follow the clock, hours are elapsed time.
fn duration(text: &str) -> Option<Span> {
    let text = text.trim().to_ascii_uppercase();
    let mut rest = text.trim_start_matches('+').strip_prefix('P')?;
    let mut span = Span { wall: TimeDelta::zero(), exact: TimeDelta::zero() };
    let mut time = false;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('T') {
            time = true;
            rest = r;
            continue;
        }
        let i = rest.find(|c: char| !c.is_ascii_digit())?;
        let n: i64 = rest[..i].parse().ok()?;
        let (unit, part) = match (rest.as_bytes()[i], time) {
            (b'W', false) => (TimeDelta::try_weeks(n)?, &mut span.wall),
            (b'D', false) => (TimeDelta::try_days(n)?, &mut span.wall),
            (b'H', true) => (TimeDelta::try_hours(n)?, &mut span.exact),
            (b'M', true) => (TimeDelta::try_minutes(n)?, &mut span.exact),
            (b'S', true) => (TimeDelta::try_seconds(n)?, &mut span.exact),
            _ => return None,
        };
        *part = part.checked_add(&unit)?;
        rest = &rest[i + 1..];
    }
    let limit = TimeDelta::days(36_600);
    (span.wall < limit && span.exact < limit).then_some(span)
}

/// `+0100`, `-0330` or `+013045` in seconds.
fn utc_offset(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(d) => (-1, d),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |i: usize| digits.get(i..i + 2).and_then(|d| d.parse::<i64>().ok()).unwrap_or(0);
    Some(sign * (n(0) * 3600 + n(2) * 60 + n(4))).filter(|s| s.abs() < 86_400)
}

type Block<'a> = Vec<Prop<'a>>;

/// The parts of a feed that matter here, not read further yet.
#[derive(Default)]
struct Raw<'a> {
    name: &'a str,
    events: Vec<Block<'a>>,
    /// Clock changes with the name of their timezone.
    shifts: Vec<(&'a str, Block<'a>)>,
}

fn split(text: &str) -> Raw<'_> {
    let mut raw = Raw::default();
    let mut open: Vec<&str> = vec![];
    let (mut block, mut tzid) = (vec![], "");
    for p in text.lines().filter_map(Prop::parse) {
        if p.is("BEGIN") {
            // An event that never ended is broken; the next one may be fine.
            if p.value.eq_ignore_ascii_case("VEVENT") {
                open.truncate(1);
            }
            if open.len() > 16 {
                break;
            }
            open.push(p.value);
            // An alarm inside an event must not clear what the event has so far.
            match p.value.to_ascii_uppercase().as_str() {
                "VTIMEZONE" => tzid = "",
                "VEVENT" | "STANDARD" | "DAYLIGHT" => block = vec![],
                _ => {}
            }
        } else if p.is("END") {
            let Some(i) = open.iter().rposition(|n| n.eq_ignore_ascii_case(p.value)) else { continue };
            open.truncate(i);
            match p.value.to_ascii_uppercase().as_str() {
                "VEVENT" => raw.events.push(std::mem::take(&mut block)),
                "STANDARD" | "DAYLIGHT" => raw.shifts.push((tzid, std::mem::take(&mut block))),
                _ => {}
            }
        } else {
            match open.last().map(|n| n.to_ascii_uppercase()).as_deref() {
                Some("VEVENT" | "STANDARD" | "DAYLIGHT") => block.push(p),
                Some("VTIMEZONE") if p.is("TZID") => tzid = p.value,
                Some("VCALENDAR") if p.is("X-WR-CALNAME") => raw.name = p.value,
                _ => {}
            }
        }
    }
    raw
}

/// Finds the zone behind each `TZID`.
struct Zones<'a>(HashMap<&'a str, Zone>);

impl<'a> Zones<'a> {
    fn new(shifts: Vec<(&'a str, Block<'a>)>, budget: &mut u32) -> Self {
        let mut all: HashMap<&str, Vec<Shift>> = HashMap::new();
        for (id, block) in shifts {
            if let Some(s) = Shift::parse(&block, budget) {
                all.entry(id).or_default().push(s);
            }
        }
        Zones(all.into_iter().map(|(id, s)| (id, Zone::Custom(Arc::new(s)))).collect())
    }

    /// The timezone database is better than the feed's own description, which is
    /// often only right for the current year.
    fn get(&self, id: &str) -> Zone {
        match zones::find(id) {
            Some(tz) => Zone::Named(tz),
            None => self.0.get(id).cloned().unwrap_or(Zone::Floating),
        }
    }

    fn time(&self, p: &Prop, text: &str) -> Option<Time> {
        Time::parse(text, p.param("TZID").map_or(Zone::Floating, |id| self.get(id)))
    }
}

impl Shift {
    fn parse(block: &[Prop], budget: &mut u32) -> Option<Shift> {
        let get = |name: &str| block.iter().find(|p| p.is(name)).map(|p| p.value);
        let after = utc_offset(get("TZOFFSETTO")?)?;
        let start = Time::parse(get("DTSTART")?, Zone::Floating)?;
        let rule = get("RRULE").and_then(|r| Rule::parse(r, &start, budget));
        Some(Shift { start: start.at, rule, before: get("TZOFFSETFROM").and_then(utc_offset).unwrap_or(after), after })
    }
}

/// `None` if this is not a calendar. Events that make no sense are left out.
/// `owner` holds the user's own addresses, to tell which events they declined.
pub fn parse(raw: &[u8], owner: &[String]) -> Option<Feed> {
    let text = unfold(raw);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if !first.eq_ignore_ascii_case("BEGIN:VCALENDAR") {
        return None;
    }
    let raw = split(&text);
    let mut budget = COUNT_BUDGET;
    let zones = Zones::new(raw.shifts, &mut budget);
    // Google names a person's main calendar after their address.
    let mut owner: Vec<String> = owner.iter().map(|o| o.to_lowercase()).collect();
    owner.extend(Some(unescape(raw.name).to_lowercase()).filter(|n| n.contains('@')));

    let mut events: Vec<Event> = raw.events.iter().filter_map(|b| Event::parse(b, &zones, &owner, &mut budget)).collect();
    link_replaced(&mut events);
    Some(Feed { events })
}

/// Tell each series which of its dates have their own entry.
fn link_replaced(events: &mut [Event]) {
    let mut by_uid: HashMap<String, Vec<Time>> = HashMap::new();
    for e in events.iter() {
        if let Some(t) = &e.original {
            by_uid.entry(e.uid.clone()).or_default().push(t.clone());
        }
    }
    let by_uid: HashMap<String, Arc<Vec<Time>>> = by_uid
        .into_iter()
        .map(|(uid, mut times)| {
            times.sort_by_key(|t| t.at);
            (uid, Arc::new(times))
        })
        .collect();
    for e in events.iter_mut().filter(|e| e.original.is_none()) {
        e.replaced = by_uid.get(&e.uid).cloned();
    }
}

impl Event {
    fn parse(block: &[Prop], zones: &Zones, owner: &[String], budget: &mut u32) -> Option<Event> {
        let get = |name: &str| block.iter().find(|p| p.is(name));
        let text = |name: &str| get(name).map(|p| label(p.value)).unwrap_or_default();
        let list = |name: &str| -> Vec<Time> {
            let all = block.iter().filter(|p| p.is(name));
            // A period is `start/end`; the event's own length is used for it.
            let mut out: Vec<Time> =
                all.flat_map(|p| p.value.split(',').filter_map(|t| zones.time(p, t.split('/').next()?))).collect();
            out.sort_by_key(|t| t.at);
            out
        };
        let time = |name: &str| get(name).map(|p| zones.time(p, p.value));

        let mut start = time("DTSTART")??;
        let mut end = match time("DTEND") {
            Some(t) => Some(t?),
            None => None,
        };
        let all_day = get("X-MICROSOFT-CDO-ALLDAYEVENT").is_some_and(|p| p.value.eq_ignore_ascii_case("TRUE"));
        if all_day && [Some(&start), end.as_ref()].iter().flatten().all(|t| t.at.time() == NaiveTime::MIN) {
            for t in std::iter::once(&mut start).chain(&mut end) {
                (t.date, t.zone) = (true, Zone::Floating);
            }
        }
        let span = match (&end, get("DURATION")) {
            (Some(end), _) => Span::between(&start, end)?,
            (None, Some(d)) => duration(d.value)?,
            (None, None) => Span { wall: TimeDelta::zero(), exact: TimeDelta::zero() },
        };
        let title = Some(text("SUMMARY")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled event".into());
        // A rule that can't be read still has a first date.
        let original = time("RECURRENCE-ID").flatten();
        let rule = get("RRULE").filter(|_| original.is_none()).and_then(|p| Rule::parse(p.value, &start, budget));
        Some(Event {
            uid: get("UID").map(|p| p.value).filter(|u| !u.is_empty()).unwrap_or(&title).to_string(),
            title,
            location: text("LOCATION"),
            join: join_link(block),
            span: if start.date { span.whole_days() } else { span },
            rule,
            extra: list("RDATE"),
            except: list("EXDATE"),
            replaced: None,
            original,
            hidden: get("STATUS").is_some_and(|p| p.value.eq_ignore_ascii_case("CANCELLED")) || declined(block, owner),
            start,
        })
    }
}

impl Span {
    fn between(start: &Time, end: &Time) -> Option<Span> {
        let same = match (&start.zone, &end.zone) {
            (Zone::Floating, Zone::Floating) => true,
            (Zone::Named(a), Zone::Named(b)) => a == b,
            (Zone::Custom(a), Zone::Custom(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        let zero = TimeDelta::zero();
        Some(if same {
            Span { wall: (end.at - start.at).max(zero), exact: zero }
        } else {
            let ms = end.millis(&Utc)? - start.millis(&Utc)?;
            Span { wall: zero, exact: TimeDelta::try_milliseconds(ms)?.max(zero) }
        })
    }

    fn whole_days(self) -> Span {
        Span { wall: TimeDelta::days(self.wall.num_days().max(1)), exact: TimeDelta::zero() }
    }
}

fn declined(block: &[Prop], owner: &[String]) -> bool {
    block.iter().filter(|p| p.is("ATTENDEE")).any(|p| {
        let address = p.value.to_lowercase();
        let address = address.strip_prefix("mailto:").unwrap_or(&address);
        p.param("PARTSTAT").is_some_and(|s| s.eq_ignore_ascii_case("DECLINED"))
            && owner.iter().any(|o| o == address || p.param("EMAIL").is_some_and(|e| e.eq_ignore_ascii_case(o)))
    })
}

// ---- video links ----------------------------------------------------------------

fn join_link(block: &[Prop]) -> String {
    let named = ["X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL", "X-MICROSOFT-ONLINEMEETINGEXTERNALLINK"];
    let direct = block.iter().filter(|p| named.iter().any(|n| p.is(n))).find_map(|p| web_link(&unescape(p.value)));
    let places = ["CONFERENCE", "LOCATION", "URL", "DESCRIPTION", "X-ALT-DESC"];
    direct
        .or_else(|| {
            places.iter().flat_map(|n| block.iter().filter(move |p| p.is(n))).find_map(|p| meeting_in(&unescape(p.value)))
        })
        .unwrap_or_default()
}

fn web_link(s: &str) -> Option<String> {
    let url = reqwest::Url::parse(s.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then(|| url.to_string())
}

/// The first link in a text, plain or HTML, that opens a known video meeting.
fn meeting_in(text: &str) -> Option<String> {
    let stop = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']');
    text.split(stop).find_map(|word| {
        let start = word.find("https://").or_else(|| word.find("http://"))?;
        let link = word[start..].trim_end_matches(['.', ',', ';', ':', '!']).replace("&amp;", "&");
        web_link(&link).filter(|l| reqwest::Url::parse(l).is_ok_and(|u| is_meeting(&u)))
    })
}

fn is_meeting(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let at = |domain: &str| host == domain || host.strip_suffix(domain).is_some_and(|h| h.ends_with('.'));
    let path = url.path();
    let starts = |all: &[&str]| all.iter().any(|p| path.starts_with(p));
    if host == "meet.google.com" {
        path.len() > 1
    } else if at("zoom.us") || at("zoom.com") || at("zoomgov.com") {
        starts(&["/j/", "/my/", "/w/", "/wc/", "/s/"])
    } else if at("teams.microsoft.com") || at("teams.live.com") {
        starts(&["/l/meetup-join/", "/meet/"])
    } else if at("webex.com") {
        path.contains("/j.php") || ["/meet/", "/join/", "/wbxmjs/"].iter().any(|p| path.contains(p))
    } else {
        false
    }
}

#[cfg(test)]
mod tests;
