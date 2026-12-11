//! Lines that name a release or a date, as in a file of changes or a log.
use regex::{Captures, Regex};
use std::sync::OnceLock;

/// A release's line: "1.30  Fri May 23 2014", "Version 2.0:", "v1.2 - 2020-01-01",
/// "2012-02-18  Release 6.04" or "Foo-Bar-1.2 (2020)".
fn release_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        let date = r"(?:\d{4}[-/.]\d{1,2}[-/.]\d{1,2}|\d{1,2}[-/.]\d{1,2}[-/.]\d{2,4})";
        let word = r"(?:mon|tue|wed|thu|fri|sat|sun|jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*";
        let month = r"(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*";
        let lead = format!(
            r"(?:(?:{date})[\s,:-]+)?(?:(?:version|release|released|what's|changes(?:\s+(?:in|for|since))?|new(?:\s+in)?|in)\s+)*(?:version\s+|release\s+)?(?:[a-z][\w:]*(?:-[a-z][\w:]*)*[- ]\(?)?"
        );
        let version = r"v?(?P<version>\d+(?:\.[\d?]+)+(?:[-_]?(?:\d+|(?:rc|beta|alpha|trial|dev|pre)\.?\d*))*)";
        // After the version: nothing, a date, something in brackets, or a
        // word that says how the release stands.
        let rest = format!(
            r"(?:\]\S*)?(?:\s*[:,;]?\s*|\s*[-\x{{2013}}\x{{2014}}]+\s*|\s+)(?:$|{date}\b|{word}\b|\d{{1,2}}(?:st|nd|rd|th)?[\s-]+{month}\b|\d{{4}}\b|[(\[]|\)\s+\w+;|\*{{3}}|yyyy|date\b|x{{3,}}|not\s+released|unreleased|released?\b|trial\b|version\s+\d)"
        );
        Regex::new(&format!(r"(?i)^\[?{lead}\[?{version}{rest}")).expect("a valid pattern")
    })
}

/// The part of a line that is its release's number.
pub(crate) fn release(line: &str) -> Option<&str> {
    if line.len() > 120 {
        return None;
    }
    release_captures(line)?
        .name("version")
        .map(|found| found.as_str())
}

fn release_captures(line: &str) -> Option<Captures<'_>> {
    release_pattern().captures(line)
}

/// A line standing for a release still to come.
pub(crate) fn unreleased(line: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"(?i)^(?:\[?unreleased\]?|next(?:\s+(?:release|version))?|\{\{\$next\}\}|tbd|head)(?:\s*(?::|\([^)]{0,20}\)))?$")
                .expect("a valid pattern")
        })
        .is_match(line)
}

/// The date, YYYY-MM-DD, that a log entry starts with.
pub(crate) fn dated(line: &str) -> Option<&str> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"^\[?(\d{4}-[01]\d-[0-3]\d(?:[T ][0-2]\d:[0-5]\d(?::[0-5]\d)?)?)(?:\D|$)")
                .expect("a valid pattern")
        })
        .captures(line)
        .and_then(|found| found.get(1))
        .map(|found| found.as_str())
}

/// Where a line holds a date in figures, with any time after it.
pub(crate) fn numeric_date() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"\b\d{4}([-/])\d{1,2}[-/]\d{1,2}(?:[T ]\d{1,2}:\d{2}(?::\d{2})?(?:\s?(?:Z\b|[-+]\d{2}:?\d{2}))?(?:\s+(?:[A-Z]{3,4}\b|[A-Z][a-z]+/[A-Z]\w+))?)?")
            .expect("a valid pattern")
    })
}

/// The parts of a date in words: a weekday, a month with the day before or
/// after it, a year, and a time of day.
pub(crate) fn date_in_words() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        let month = r"(?P<month>(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\b)";
        Regex::new(&format!(
            r"(?ix) \b(?P<weekday>(?:mon|tue|tues|wed|wednes|thu|thur|thurs|fri|sat|satur|sun)(?:day)?)\b
            | \b(?:(?P<before>\d{{1,2}}(?:st|nd|rd|th)?)(?P<gap>[\x20-]+))?{month}
              (?:(?P<space>\x20+)(?P<after>\d{{1,2}}(?:st|nd|rd|th)?)\b)?
            | \b(?P<clock>\d{{1,2}}:\d{{2}}(?::\d{{2}})?)\b(?P<zone>\x20?[-+]\d{{4}}\b|\x20(?-i:[A-Z]{{3,4}})\b)?
            | \b(?P<year>(?:19|20)\d\d)\b"
        ))
        .expect("a valid pattern")
    })
}

/// Does a line give a time with AM or PM?
pub(crate) fn half_day(line: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r"(?i)\d\s?[ap]m\b").expect("a valid pattern"))
        .is_match(line)
}

/// Does a line name a month, as a date in words does?
pub(crate) fn worded_date(line: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"(?i)\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\b.*\d")
                .expect("a valid pattern")
        })
        .is_match(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_lines_are_told_from_prose() {
        for (line, version) in [
            ("2.20", "2.20"),
            ("1.30  Fri May 23 07:40:00 2014", "1.30"),
            ("1.11  Sun, 13 Mar 2016 18:45:00 -0400", "1.11"),
            ("2.59 Thurs March 23 2023", "2.59"),
            ("0.004 2014-05-07 06:58:25+0900", "0.004"),
            ("4.35 2023-02-22 (rurban)", "4.35"),
            ("2012-02-18  Release 6.04", "6.04"),
            ("New in 2.0:", "2.0"),
            ("1.00: Thu Nov 30 23:34:29 EST 2000 by x", "1.00"),
            ("2.103 11 April 2022", "2.103"),
            ("v1.2.3 - 2020-01-01", "1.2.3"),
            ("[1.2.0] - 2020-01-01", "1.2.0"),
            ("[1.2.0](https://example.com) - 2020-01-01", "1.2.0"),
            ("1.2_03 2020-01-01", "1.2_03"),
            ("1.05-TRIAL 2020-01-01", "1.05-TRIAL"),
            ("3.04 [2020-01-01]", "3.04"),
            ("0.6.1", "0.6.1"),
            ("Text-Foo 1.2", "1.2"),
            ("1.2 *** RELEASE DATE HERE ***", "1.2"),
            ("Version 1.2", "1.2"),
            ("What's new in version 1.06", "1.06"),
            ("version 1.40; 2016-03-10", "1.40"),
            ("libprang-perl (0.11.2) lucid; urgency=low", "0.11.2"),
            ("0.01    Date/time", "0.01"),
        ] {
            assert_eq!(release(line), Some(version), "{line}");
        }
        for line in [
            "1.2 Installing the tool",
            "5.38 was released in 2023 and is good",
            "perl 5.10 and later",
            "1. Introduction",
            "Requires 5.8.1 or newer.",
            "- 1.2 fixes",
            "2023 was a year",
        ] {
            assert_eq!(release(line), None, "{line}");
        }
        assert!(unreleased("Unreleased") && unreleased("NEXT") && unreleased("{{$NEXT}}"));
        assert!(!unreleased("Next, install it"));
        assert!(!unreleased("Next (after that) is more"));
        assert_eq!(dated("2026-12-11 10:20 UTC x"), Some("2026-12-11 10:20"));
        assert_eq!(dated("2026-12-11"), Some("2026-12-11"));
        assert_eq!(dated("2026-12 was"), None);
    }
}
