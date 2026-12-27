use super::*;
use chrono_tz::{America, Asia, Europe};

fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn feed(body: &str) -> Feed {
    let text = format!("BEGIN:VCALENDAR\nVERSION:2.0\n{body}\nEND:VCALENDAR\n").replace('\n', "\r\n");
    parse(text.as_bytes(), &["maya@example.com".into()]).unwrap()
}

fn event(lines: &str) -> Feed {
    feed(&format!("BEGIN:VEVENT\nUID:e1\nSUMMARY:Standup\n{lines}\nEND:VEVENT"))
}

/// Local start and end of what is on that day, such as `Standup 09:00-09:15`.
fn on(feed: &Feed, day: &str, tz: Tz) -> Vec<String> {
    let clock = |ms: u64| tz.timestamp_millis_opt(ms as i64).unwrap();
    let show = |e: &CalEvent| {
        let format = if e.all_day { "%m-%d" } else { "%H:%M" };
        format!("{} {}-{}", e.title, clock(e.start).format(format), clock(e.end).format(format))
    };
    feed.on(date(day), &tz).iter().map(show).collect()
}

fn days(feed: &Feed, from: &str, count: usize, tz: Tz) -> Vec<String> {
    date(from).iter_days().take(count).filter(|d| !feed.on(*d, &tz).is_empty()).map(|d| d.format("%m-%d").to_string()).collect()
}

const NONE: [&str; 0] = [];

#[test]
fn google_export() {
    let f = feed(
        "PRODID:-//Google Inc//Google Calendar 70.9054//EN
X-WR-CALNAME:sam@example.com
X-WR-TIMEZONE:Europe/Amsterdam
BEGIN:VTIMEZONE
TZID:Europe/Amsterdam
BEGIN:DAYLIGHT
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
DTSTART:19700329T020000
RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
DTSTART;TZID=Europe/Amsterdam:20260105T093000
DTEND;TZID=Europe/Amsterdam:20260105T094500
RRULE:FREQ=WEEKLY;UNTIL=20260630T215959Z;BYDAY=MO,WE,FR
EXDATE;TZID=Europe/Amsterdam:20260109T093000
UID:standup@google.com
ATTENDEE;CUTYPE=INDIVIDUAL;PARTSTAT=ACCEPTED;CN=\"Sam; the: owner\";X-NUM-GUES
 TS=0:mailto:sam@example.com
X-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij
DESCRIPTION:Notes: see https://example.com/doc
SUMMARY:Stand\\, up\\; daily
LOCATION:Room 4\\nFloor 2
STATUS:CONFIRMED
BEGIN:VALARM
ACTION:DISPLAY
DESCRIPTION:Alarm https://zoom.us/j/1
TRIGGER:-P0DT0H10M0S
DURATION:PT5H
SUMMARY:Alarm
END:VALARM
END:VEVENT
BEGIN:VEVENT
DTSTART;TZID=Europe/Amsterdam:20260113T150000
DTEND;TZID=Europe/Amsterdam:20260113T151500
UID:standup@google.com
RECURRENCE-ID;TZID=Europe/Amsterdam:20260112T093000
SUMMARY:Standup (moved)
END:VEVENT
BEGIN:VEVENT
DTSTART;TZID=Europe/Amsterdam:20260114T093000
DTEND;TZID=Europe/Amsterdam:20260114T094500
UID:standup@google.com
RECURRENCE-ID:20260114T083000Z
SUMMARY:Standup
STATUS:CANCELLED
END:VEVENT
BEGIN:VEVENT
DTSTART;TZID=Europe/Amsterdam:20260116T093000
DTEND;TZID=Europe/Amsterdam:20260116T094500
UID:standup@google.com
RECURRENCE-ID;TZID=Europe/Amsterdam:20260116T093000
ATTENDEE;PARTSTAT=DECLINED;CN=Sam:mailto:Sam@example.com
SUMMARY:Standup
END:VEVENT",
    );
    let tz = Europe::Amsterdam;
    let monday = &f.on(date("2026-01-05"), &tz)[0];
    assert_eq!(monday.title, "Stand, up; daily");
    assert_eq!(monday.location, "Room 4 Floor 2");
    assert_eq!(monday.join, "https://meet.google.com/abc-defg-hij");
    assert_eq!(on(&f, "2026-01-05", tz), ["Stand, up; daily 09:30-09:45"]);
    // Removed, moved to the next day, cancelled, declined.
    assert_eq!(days(&f, "2026-01-05", 14, tz), ["01-05", "01-07", "01-13"]);
    assert_eq!(on(&f, "2026-01-13", tz), ["Standup (moved) 15:00-15:15"]);
    // Summer time keeps 09:30, and the last date is included.
    assert_eq!(on(&f, "2026-06-29", tz), ["Stand, up; daily 09:30-09:45"]);
    assert_eq!(on(&f, "2026-07-01", tz), NONE);
    assert_eq!(on(&f, "2026-06-29", America::New_York), ["Stand, up; daily 03:30-03:45"]);
}

#[test]
fn outlook_export() {
    let f = feed(
        "METHOD:PUBLISH
PRODID:Microsoft Exchange Server 2010
X-WR-CALNAME:Calendar
BEGIN:VTIMEZONE
TZID:Customized Time Zone
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
DESCRIPTION:______\\nMicrosoft Teams meeting\\nJoin: <https://teams.microsoft.c
 om/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=%7b%22Tid%22%3a%221%22%7d>\\nOptions <https://teams.microsoft.com/meetingOptions/?x=1>
RRULE:FREQ=MONTHLY;UNTIL=20261231T090000Z;INTERVAL=1;BYDAY=2TU
UID:040000008200E00074C5B7101A82E008
SUMMARY:Planning
DTSTART;TZID=W. Europe Standard Time:20260113T100000
DTEND;TZID=W. Europe Standard Time:20260113T110000
LOCATION:Microsoft Teams Meeting
X-MICROSOFT-CDO-ALLDAYEVENT:FALSE
END:VEVENT
BEGIN:VEVENT
UID:custom
SUMMARY:Custom
DTSTART;TZID=Customized Time Zone:20260113T120000
DTEND;TZID=Customized Time Zone:20260113T130000
RRULE:FREQ=DAILY;COUNT=200
EXDATE;TZID=Customized Time Zone:20260114T120000
END:VEVENT
BEGIN:VEVENT
UID:off
SUMMARY:Holiday
DTSTART;TZID=W. Europe Standard Time:20260309T000000
DTEND;TZID=W. Europe Standard Time:20260311T000000
X-MICROSOFT-CDO-ALLDAYEVENT:TRUE
END:VEVENT",
    );
    let tz = Europe::Berlin;
    assert_eq!(on(&f, "2026-01-13", tz), ["Planning 10:00-11:00", "Custom 12:00-13:00"]);
    assert_eq!(on(&f, "2026-01-14", tz), NONE);
    assert_eq!(on(&f, "2026-07-14", tz), ["Planning 10:00-11:00", "Custom 12:00-13:00"]);
    assert_eq!(on(&f, "2026-07-14", Tz::UTC), ["Planning 08:00-09:00", "Custom 10:00-11:00"]);
    let join = &f.on(date("2026-01-13"), &tz)[0].join;
    assert!(join.starts_with("https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context="), "{join}");
    assert!(join.ends_with("%7d"), "{join}");
    // All day stays on its own dates, also elsewhere.
    for tz in [tz, America::Los_Angeles, Asia::Tokyo] {
        let names = |d| on(&f, d, tz).into_iter().filter(|e| e.starts_with("Holiday")).collect::<Vec<_>>();
        assert_eq!(names("2026-03-08"), NONE);
        assert_eq!(names("2026-03-10"), ["Holiday 03-09-03-11"]);
        assert_eq!(names("2026-03-11"), NONE);
    }
}

#[test]
fn icloud_export() {
    let f = feed(
        "PRODID:-//Apple Inc.//macOS 15.0//EN
CALSCALE:GREGORIAN
BEGIN:VEVENT
CREATED:20250101T100000Z
DTEND;VALUE=DATE:20250502
DTSTART;VALUE=DATE:20250501
RRULE:FREQ=YEARLY
SUMMARY:Verjaardag 🎂
TRANSP:TRANSPARENT
UID:A1
X-APPLE-CREATOR-IDENTITY:com.apple.mobilecal
END:VEVENT
BEGIN:VEVENT
DTSTART;TZID=America/New_York:20260501T220000
DURATION:PT3H30M
SUMMARY:Night shift
UID:A2
END:VEVENT
BEGIN:VEVENT
DTSTART:20260501T080000
DTEND:20260501T083000
SUMMARY:Pills
UID:A3
END:VEVENT",
    );
    let tz = America::New_York;
    assert_eq!(on(&f, "2026-05-01", tz), ["Verjaardag 🎂 05-01-05-02", "Pills 08:00-08:30", "Night shift 22:00-01:30"]);
    assert_eq!(on(&f, "2026-05-02", tz), ["Night shift 22:00-01:30"]);
    // A time without a zone is the same clock time everywhere.
    assert_eq!(on(&f, "2026-05-01", Asia::Tokyo), ["Verjaardag 🎂 05-01-05-02", "Pills 08:00-08:30"]);
}

#[test]
fn clock_changes() {
    let tz = Europe::Amsterdam;
    let day = |d: &str| bounds(date(d), &tz).map(|(a, b)| (b - a) / 3_600_000).unwrap();
    assert_eq!((day("2026-03-28"), day("2026-03-29"), day("2026-10-25")), (24, 23, 25));

    let daily = event("DTSTART;TZID=Europe/Amsterdam:20260301T233000\nDTEND;TZID=Europe/Amsterdam:20260302T063000\nRRULE:FREQ=DAILY");
    assert_eq!(on(&daily, "2026-03-29", tz), ["Standup 23:30-06:30", "Standup 23:30-06:30"]);
    assert_eq!(on(&daily, "2026-10-25", tz), ["Standup 23:30-06:30", "Standup 23:30-06:30"]);

    // 02:30 does not exist on this day, and exists twice on the other.
    let night = event("DTSTART;TZID=Europe/Amsterdam:20260301T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY");
    assert_eq!(on(&night, "2026-03-29", tz), ["Standup 03:30-04:30"]);
    assert_eq!(on(&night, "2026-10-25", tz), ["Standup 02:30-02:30"]);

    // Places where the day itself starts an hour late.
    let holiday = event("DTSTART;VALUE=DATE:20230427\nDTEND;VALUE=DATE:20230429");
    assert_eq!(on(&holiday, "2023-04-28", Tz::Africa__Cairo), ["Standup 04-27-04-29"]);
    assert_eq!(on(&holiday, "2023-04-29", Tz::Africa__Cairo), NONE);
}

#[test]
fn midnight_and_long_events() {
    let tz = Europe::London;
    let late = event("DTSTART:20260110T230000Z\nDTEND:20260111T000000Z");
    assert_eq!(on(&late, "2026-01-10", tz), ["Standup 23:00-00:00"]);
    assert_eq!(on(&late, "2026-01-11", tz), NONE);
    // The same moment is another date further east.
    assert_eq!(on(&late, "2026-01-11", Asia::Tokyo), ["Standup 08:00-09:00"]);

    let reminder = event("DTSTART:20260110T000000Z");
    assert_eq!(days(&reminder, "2026-01-08", 5, tz), ["01-10"]);
    let leave = event("DTSTART;VALUE=DATE:20260101\nDTEND;VALUE=DATE:20260801");
    assert_eq!(days(&leave, "2026-07-30", 5, tz), ["07-30", "07-31"]);
    let one_day = event("DTSTART;VALUE=DATE:20260101\nDTEND;VALUE=DATE:20260101");
    assert_eq!(days(&one_day, "2025-12-30", 5, tz), ["01-01"]);
}

#[test]
fn repeating_rules() {
    let tz = Tz::UTC;
    let from = |rule: &str, day: &str, n| days(&event(&format!("DTSTART:20260105T090000Z\nDTEND:20260105T093000Z\nRRULE:{rule}")), day, n, tz);
    assert_eq!(from("FREQ=DAILY;COUNT=3", "2026-01-01", 30), ["01-05", "01-06", "01-07"]);
    assert_eq!(from("FREQ=DAILY;INTERVAL=10", "2026-01-01", 30), ["01-05", "01-15", "01-25"]);
    assert_eq!(from("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,SU;WKST=MO", "2026-01-01", 30), ["01-05", "01-11", "01-19", "01-25"]);
    assert_eq!(from("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,SU;WKST=SU", "2026-01-01", 30), ["01-05", "01-18", "01-19"]);
    assert_eq!(from("FREQ=MONTHLY;BYDAY=-1FR", "2026-01-06", 60), ["01-30", "02-27"]);
    assert_eq!(from("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "2026-01-06", 60), ["01-30", "02-27"]);
    assert_eq!(from("FREQ=MONTHLY;BYMONTHDAY=31", "2026-01-06", 90), ["01-31", "03-31"]);
    assert_eq!(from("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", "2030-11-01", 30), ["11-28"]);
    assert_eq!(from("FREQ=YEARLY;UNTIL=20270105", "2027-01-01", 10), ["01-05"]);
    assert_eq!(from("FREQ=YEARLY;UNTIL=20270105T085959Z", "2027-01-01", 10), NONE);
    // What can't be read is not repeated, but the first date is still true.
    for odd in ["FREQ=SECONDLY", "FREQ=DAILY;INTERVAL=0", "FREQ=WEEKLY;BYDAY=XX", "FREQ=WEEKLY;BYDAY=é", "nonsense", "FREQ=DAILY;COUNT=-1"] {
        assert_eq!(from(odd, "2026-01-01", 30), ["01-05"], "{odd}");
    }
    let extra = event("DTSTART:20260105T090000Z\nRDATE:20260107T090000Z,20260109T090000Z\nEXDATE:20260107T090000Z");
    assert_eq!(days(&extra, "2026-01-01", 30, tz), ["01-05", "01-09"]);
    // Some programs remove a date without saying the time.
    let plain = event("DTSTART:20260105T090000Z\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;VALUE=DATE:20260106");
    assert_eq!(days(&plain, "2026-01-01", 30, tz), ["01-05", "01-07"]);
}

#[test]
fn each_instance_has_its_own_lasting_id() {
    let series = "BEGIN:VEVENT\nUID:s\nDTSTART:20260105T090000Z\nRRULE:FREQ=DAILY\nEND:VEVENT\n";
    let moved = "BEGIN:VEVENT\nUID:s\nRECURRENCE-ID:20260106T090000Z\nDTSTART:20260106T150000Z\nEND:VEVENT";
    let id = |f: &Feed, d: &str| f.on(date(d), &Tz::UTC)[0].id.clone();
    let (before, after) = (feed(series), feed(&format!("{series}{moved}")));
    assert_eq!(id(&before, "2026-01-06"), id(&after, "2026-01-06"));
    assert_ne!(id(&before, "2026-01-05"), id(&before, "2026-01-06"));
    assert_eq!(after.on(date("2026-01-06"), &Tz::UTC).len(), 1);
    // The moved date still counts when the feed leaves out the series.
    assert_eq!(on(&feed(moved), "2026-01-06", Tz::UTC), ["Untitled event 15:00-15:00"]);
}

#[test]
fn broken_events_are_skipped() {
    let f = feed(
        "BEGIN:VEVENT\nSUMMARY:No start\nEND:VEVENT
BEGIN:VEVENT\nSUMMARY:Bad start\nDTSTART:20261399T990000Z\nEND:VEVENT
BEGIN:VEVENT\nSUMMARY:Bad end\nDTSTART:20260105T080000Z\nDTEND:soon\nEND:VEVENT
BEGIN:VEVENT\nSUMMARY:Too long\nDTSTART:20260105T080000Z\nDURATION:P99999999999999W\nEND:VEVENT
BEGIN:VEVENT\nSUMMARY:Never ends\nDTSTART:20260105T080000Z
BEGIN:VEVENT\nUID:1\nSUMMARY:Fine\nDTSTART;TZID=Nowhere/Real:20260105T090000\nDTEND;TZID=Nowhere/Real:20260105T100000\nno colon here\nATTENDEE;CN=\"open:x\nEND:VEVENT
BEGIN:VEVENT\nUID:2\nSUMMARY:Backwards\nDTSTART:20260105T110000Z\nDTEND:20260105T100000Z\nEND:VEVENT",
    );
    assert_eq!(on(&f, "2026-01-05", Tz::UTC), ["Fine 09:00-10:00", "Backwards 11:00-11:00"]);
    // The far ends of time don't panic.
    for d in ["0001-01-01", "9999-12-31"] {
        for body in ["DTSTART:00010101T000000Z\nRRULE:FREQ=DAILY", "DTSTART:99991231T235959Z\nRRULE:FREQ=YEARLY;COUNT=9", "DTSTART;VALUE=DATE:00000101\nDURATION:P36000D"] {
            event(body).on(date(d), &America::New_York);
        }
    }
}

#[test]
fn hostile_rules_end() {
    let started = std::time::Instant::now();
    let rules = [
        "FREQ=DAILY;COUNT=4294967295",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30;COUNT=5",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=DAILY;INTERVAL=4294967295;COUNT=4294967295",
        "FREQ=MONTHLY;INTERVAL=4294967295",
        "FREQ=SECONDLY;COUNT=4294967295",
    ];
    let events: String = (0..300)
        .flat_map(|i| rules.iter().map(move |r| format!("BEGIN:VEVENT\nUID:{i}{r}\nDTSTART:00010101T000000Z\nDTEND:99990101T000000Z\nRRULE:{r}\nEND:VEVENT\n")))
        .collect();
    let f = feed(events.trim_end());
    f.on(date("2026-01-05"), &Tz::UTC);
    assert!(parse(format!("BEGIN:VCALENDAR\n{}", "BEGIN:X\n".repeat(200_000)).as_bytes(), &[]).is_some());
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn only_calendars() {
    for bad in ["", "<!doctype html><html>BEGIN:VCALENDAR</html>", "{}", "BEGIN:VCARD\nEND:VCARD"] {
        assert!(parse(bad.as_bytes(), &[]).is_none(), "{bad}");
    }
    assert!(parse(b"\xef\xbb\xbf\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR", &[]).is_some());
}

#[test]
fn lines_fold_inside_characters() {
    // The two bytes of é are on different lines.
    let raw = b"BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Caf\xc3\n \xa9 a\\\\nb\nDTSTART:20260105T090000Z\nEND:VEVENT\nEND:VCALENDAR";
    let f = parse(raw, &[]).unwrap();
    assert_eq!(on(&f, "2026-01-05", Tz::UTC), ["Café a\\nb 09:00-09:00"]);
}

#[test]
fn video_links() {
    let join = |lines: &str| event(&format!("DTSTART:20260105T090000Z\n{lines}")).on(date("2026-01-05"), &Tz::UTC)[0].join.clone();
    assert_eq!(join("LOCATION:https://acme.zoom.us/j/123?pwd=a.1"), "https://acme.zoom.us/j/123?pwd=a.1");
    assert_eq!(join("DESCRIPTION:Help: https://support.zoom.us/hc/1\\nJoin https://us02web.zoom.us/j/9."), "https://us02web.zoom.us/j/9");
    assert_eq!(join("DESCRIPTION:<a href=\"https://meet.google.com/abc?a=1&amp;b=2\">Join</a>"), "https://meet.google.com/abc?a=1&b=2");
    assert_eq!(join("LOCATION:Webex https://acme.webex.com/acme/j.php?MTID=m1"), "https://acme.webex.com/acme/j.php?MTID=m1");
    assert_eq!(join("X-MICROSOFT-SKYPETEAMSMEETINGURL:https://teams.microsoft.com/meet/1?p=x"), "https://teams.microsoft.com/meet/1?p=x");
    for none in [
        "X-GOOGLE-CONFERENCE:javascript:alert(1)",
        "LOCATION:https://zoom.us.example.com/j/1",
        "LOCATION:https://notzoom.us/j/1",
        "LOCATION:file://zoom.us/j/1",
        "URL:https://example.com/agenda",
        "LOCATION:Room 1",
    ] {
        assert_eq!(join(none), "", "{none}");
    }
}

#[test]
fn zone_names() {
    for (name, tz) in [
        ("Europe/Berlin", Europe::Berlin),
        ("eastern standard time", America::New_York),
        ("/freeassociation.sourceforge.net/America/New_York", America::New_York),
        ("/example.org/20250101_1/America/Argentina/Buenos_Aires", Tz::America__Argentina__Buenos_Aires),
        ("UTC", Tz::UTC),
    ] {
        assert_eq!(zones::find(name), Some(tz), "{name}");
    }
    assert_eq!(zones::find("Customized Time Zone"), None);
    assert_eq!(zones::find("日本/時間"), None);
}

#[test]
fn flights_and_declined_events() {
    let flight = event("DTSTART;TZID=Europe/Amsterdam:20260105T100000\nDTEND;TZID=America/New_York:20260105T120000");
    assert_eq!(on(&flight, "2026-01-05", Europe::Amsterdam), ["Standup 10:00-18:00"]);
    let mine = |who: &str| event(&format!("DTSTART:20260105T090000Z\nATTENDEE;PARTSTAT=DECLINED:mailto:{who}"));
    assert_eq!(on(&mine("MAYA@example.com"), "2026-01-05", Tz::UTC), NONE);
    assert_eq!(on(&mine("sam@example.com"), "2026-01-05", Tz::UTC).len(), 1);
}
