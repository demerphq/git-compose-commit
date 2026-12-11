//! The release and log subcommands: dated entries in a file of changes or
//! a log that several processes share.

use super::tasks::parse;
use super::*;
use crate::document::{plain, versions as names};
use std::time::{SystemTime, UNIX_EPOCH};

/// The headings of a file that stand for releases, in order.
pub(super) fn versions(doc: &Doc) -> Vec<usize> {
    let mut found: Vec<usize> = headings(doc)
        .into_iter()
        .filter(|&index| {
            let text = &doc.blocks[index].text;
            names::release(text).is_some()
                || names::unreleased(text)
                || (doc.plain && names::dated(text).is_some())
        })
        .collect();
    // Those inside another, such as a part of a release's notes, are not.
    let level = |index: usize| match doc.blocks[index].kind {
        Kind::Heading(level) => level,
        _ => 0,
    };
    if let Some(top) = found.iter().map(|&index| level(index)).min() {
        found.retain(|&index| level(index) == top);
    }
    found
}

fn headings(doc: &Doc) -> Vec<usize> {
    let mut found: Vec<usize> = doc
        .all_blocks()
        .into_iter()
        .filter(|&index| matches!(doc.blocks[index].kind, Kind::Heading(_)))
        .collect();
    found.sort_by_key(|&index| doc.blocks[index].range.start);
    found
}

/// A moment, in UTC.
struct Moment {
    year: u64,
    month: usize,
    day: u64,
    /// Days since Sunday.
    weekday: usize,
    seconds: u64,
}

impl Moment {
    /// The time now, or SOURCE_DATE_EPOCH.
    fn now() -> Self {
        let seconds = std::env::var("SOURCE_DATE_EPOCH")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs())
            });
        // Days to a date, in years that start in March so that the leap day
        // comes last: Howard Hinnant's civil_from_days.
        let days = seconds / 86_400 + 719_468;
        let of_era = days % 146_097;
        let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let shifted = (5 * of_year + 2) / 153;
        let month = if shifted < 10 {
            shifted + 3
        } else {
            shifted - 9
        };
        Self {
            year: year + days / 146_097 * 400 + u64::from(month <= 2),
            month: month as usize,
            day: of_year - (153 * shifted + 2) / 5 + 1,
            weekday: ((seconds / 86_400 + 4) % 7) as usize,
            seconds: seconds % 86_400,
        }
    }

    fn date(&self, between: &str) -> String {
        format!(
            "{:04}{between}{:02}{between}{:02}",
            self.year, self.month, self.day
        )
    }

    /// The time of day, with seconds or without.
    fn time(&self, seconds: bool) -> String {
        let (hour, minute) = (self.seconds / 3_600, self.seconds / 60 % 60);
        if seconds {
            format!("{hour:02}:{minute:02}:{:02}", self.seconds % 60)
        } else {
            format!("{hour:02}:{minute:02}")
        }
    }

    /// This moment, written as the date in words in a title is. None when
    /// the title's date is in a form this does not know.
    fn in_words(&self, title: &str) -> Option<String> {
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
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        let name = |full: &str, like: &str| -> String {
            let name = if like.len() <= 4 { &full[..3] } else { full };
            if like.len() > 1 && like.chars().all(char::is_uppercase) {
                name.to_uppercase()
            } else {
                name.to_owned()
            }
        };
        let suffix = match (self.day / 10, self.day % 10) {
            (1, _) => "th",
            (_, 1) => "st",
            (_, 2) => "nd",
            (_, 3) => "rd",
            _ => "th",
        };
        let pattern = names::date_in_words();
        let mut seen_month = false;
        let mut seen_year = false;
        let mut seen_time = false;
        let mut unknown = false;
        let out = pattern.replace_all(title, |found: &regex::Captures| -> String {
            let whole = &found[0];
            if let Some(like) = found.name("weekday") {
                return name(DAYS[self.weekday], like.as_str());
            }
            if let Some(like) = found.name("month") {
                // Another month's name is a name, or a second date.
                unknown |= seen_month;
                seen_month = true;
                let month = name(MONTHS[self.month - 1], like.as_str());
                let day = |like: &str, padded: bool| -> String {
                    let digits = like.trim_end_matches(char::is_alphabetic);
                    let day = if digits.len() == 2 && digits.starts_with('0') {
                        format!("{:02}", self.day)
                    } else if padded {
                        format!("{:2}", self.day)
                    } else {
                        self.day.to_string()
                    };
                    let ordinal = if digits.len() < like.len() {
                        suffix
                    } else {
                        ""
                    };
                    format!("{day}{ordinal}")
                };
                if let (Some(like), Some(gap)) = (found.name("before"), found.name("gap")) {
                    return format!("{}{}{month}", day(like.as_str(), false), gap.as_str());
                }
                if let (Some(like), Some(gap)) = (found.name("after"), found.name("space")) {
                    // "Feb  7" keeps the days of a month lined up.
                    return if gap.as_str() == "  " && like.as_str().len() == 1 {
                        format!("{month} {}", day(like.as_str(), true))
                    } else {
                        format!("{month}{}{}", gap.as_str(), day(like.as_str(), false))
                    };
                }
                return month;
            }
            if let Some(clock) = found.name("clock") {
                seen_time = true;
                let seconds = clock.as_str().matches(':').count() == 2;
                let zone = match found.name("zone").map(|zone| zone.as_str().trim()) {
                    Some(zone) if zone.starts_with(['+', '-']) => " +0000",
                    Some(_) => " UTC",
                    None => "",
                };
                return format!("{}{zone}", self.time(seconds));
            }
            if found.name("year").is_some() {
                seen_year = true;
                return self.year.to_string();
            }
            // Half past what is left unsaid.
            unknown = true;
            whole.to_owned()
        });
        let out = out.into_owned();
        // A clock kept without its AM or PM would be wrong.
        unknown |= seen_time && names::half_day(title);
        (seen_month && seen_year && !unknown).then_some(out)
    }
}

/// release FILE VERSION: start a release in a file of changes, headed like
/// the one before it.
pub(super) fn release(args: &[OsString]) -> Result<ExitCode, String> {
    let request = parse("release", args)?;
    let wanted = request.text.clone().unwrap_or_default();
    let wanted = wanted.trim().to_owned();
    if wanted.contains('\n') {
        return Err("release takes one line".into());
    }
    let loaded = request.load()?;
    let doc = loaded.doc();
    let all = versions(&doc);
    let released = |index: usize| names::release(&doc.blocks[index].text);
    let number = wanted.strip_prefix('v').unwrap_or(&wanted);
    let wanted_release = names::release(&wanted).unwrap_or(number);
    if all
        .iter()
        .any(|&index| released(index) == Some(wanted_release))
    {
        return Err(format!("{} already has {wanted_release}", request.file));
    }
    let Some(&newest) = all.first() else {
        return Err(format!(
            "{} has no release headings to follow, such as '1.2 2026-01-31'",
            request.file
        ));
    };
    // Releases told apart by date alone give no heading to follow.
    if !wanted.contains(' ')
        && released(newest).is_none()
        && !names::unreleased(&doc.blocks[newest].text)
    {
        return Err(format!(
            "the last entry does not say its release as one line would, so give the whole heading, as in '{}'",
            title_of(&doc, newest)
        ));
    }
    // A title given in full is used as it is.
    let model = all.iter().copied().find(|&index| released(index).is_some());
    let title = match model {
        Some(model) if !wanted.contains(' ') => title_like(&title_of(&doc, model), number)?,
        _ => wanted.clone(),
    };
    let lines = match (doc.format, doc.blocks[newest].kind) {
        (DocFormat::Pod, Kind::Heading(level)) => format!("=head{level} {title}\n"),
        (_, Kind::Heading(_))
            if doc.plain
                && !doc.src[doc.blocks[newest].own.clone()]
                    .trim_start()
                    .starts_with('#') =>
        {
            plain_heading(&doc, model.unwrap_or(newest), &title)
        }
        (_, Kind::Heading(level)) => format!("{} {title}\n", "#".repeat(level)),
        _ => unreachable!("a release is a heading"),
    };
    let own = doc.blocks[newest].own.clone();
    let splice = if names::unreleased(&doc.blocks[newest].text) {
        // The changes waiting for a release are this one's.
        Splice {
            range: own,
            text: lines,
        }
    } else {
        // Set apart from the one before as that is from the one before it.
        let apart = |index: usize| {
            let before = &doc.src[..doc.blocks[index].own.start];
            before.len() - before.trim_end_matches('\n').len()
        };
        let above = all.get(1).map_or(2, |&second| apart(second)).clamp(1, 4);
        // A rule over the last two goes over every one.
        let over = |index: usize| {
            let before = &doc.src[..doc.blocks[index].own.start];
            before.lines().last().unwrap_or("")
        };
        let rule = over(newest);
        let rule = if doc.plain
            && plain::rule(rule.trim())
            && all.get(1).is_some_and(|&second| over(second) == rule)
        {
            format!("{rule}\n")
        } else {
            String::new()
        };
        let above = if rule.is_empty() { above } else { above.max(2) };
        insert(
            own.start,
            format!("{lines}{}{rule}", "\n".repeat(above - 1)),
        )
    };
    request.common.finish(&loaded, &[splice])?;
    request.say(&format!("started {title}"));
    Ok(ExitCode::SUCCESS)
}

/// A heading's title as it is written.
fn title_of(doc: &Doc, index: usize) -> String {
    let own = &doc.src[doc.blocks[index].own.clone()];
    let line = own
        .lines()
        .find(|line| !line.trim().is_empty() && !plain::rule(line.trim()))
        .unwrap_or("")
        .trim();
    match (doc.format, line.starts_with('#')) {
        (DocFormat::Pod, _) => doc.blocks[index].text.clone(),
        (_, true) => line.trim_matches('#').trim().to_owned(),
        _ => line.to_owned(),
    }
}

/// Another release's title with this one's number, and today's date.
fn title_like(title: &str, number: &str) -> Result<String, String> {
    let old = names::release(title).expect("a release's title").to_owned();
    let date = names::numeric_date();
    let now = Moment::now();
    if !date.is_match(title) && names::worded_date(title) {
        let at = title.find(&old).map_or(0, |at| at + old.len());
        let (before, after) = title.split_at(at);
        return match (now.in_words(before), now.in_words(after)) {
            (None, Some(after)) => Ok(before.replace(&old, number) + &after),
            (Some(before), None) => Ok(before.replace(&old, number) + after),
            _ => Err(format!(
                "cannot tell how to write the date, so give the whole heading, as in '{title}'"
            )),
        };
    }
    // The date goes first, as a number in it could be the version's.
    let mut out = String::new();
    let mut from = 0;
    for found in date.captures_iter(title) {
        let whole = found.get(0).expect("a match");
        out.push_str(&title[from..whole.start()].replace(&old, number));
        out.push_str(&now.date(&found[1]));
        from = whole.end();
    }
    out.push_str(&title[from..].replace(&old, number));
    Ok(out)
}

/// log FILE [TEXT] [--as NAME]: add a dated entry, or show the last ones.
pub(super) fn log(args: &[OsString]) -> Result<ExitCode, String> {
    let request = parse("log", args)?;
    let Some(wanted) = &request.text else {
        return show(&request);
    };
    if request.last.is_some() {
        return Err("--last shows entries, so it takes no text".into());
    }
    let loaded = request.load()?;
    let doc = loaded.doc();
    let width = resolve_width(request.common.width, &loaded)?;
    let ctx = render_ctx(&doc, width, Charset::Ascii, load_user_config()?.bullet_char);
    let now = Moment::now();
    let who = request.worker.as_deref().map(str::trim);
    let stamp = format!("{} {} UTC", now.date("-"), now.time(false));
    let entries = entries(&doc);
    let newest_first = matches!(entries.as_slice(), [first, .., last]
        if names::dated(&doc.blocks[*first].text) > names::dated(&doc.blocks[*last].text));
    let beside = if newest_first {
        entries.first()
    } else {
        entries.last()
    };
    let splice = match beside.map(|&index| (index, doc.blocks[index].kind)) {
        // As a section, where the others are.
        Some((index, Kind::Heading(level))) => {
            let title = match who {
                Some(who) => format!("{stamp} {who}"),
                None => stamp,
            };
            let heading = match doc.format {
                DocFormat::Pod => format!("=head{level} {title}\n"),
                _ if doc.plain && !doc.src[doc.blocks[index].own.clone()].starts_with('#') => {
                    plain_heading(&doc, index, &title)
                }
                _ => format!("{} {title}\n", "#".repeat(level)),
            };
            let body = render_blocks(vec![Section::Text(wanted.clone())], &ctx, "")?;
            let entry = format!("{heading}\n{}\n", body.trim_end_matches('\n'));
            if newest_first {
                insert(doc.blocks[index].range.start, format!("{entry}\n"))
            } else {
                let end = doc.blocks[index].range.end;
                let gap = if doc.src[..end].ends_with("\n\n") {
                    ""
                } else {
                    "\n"
                };
                let after = if doc.src[end..].starts_with('\n') || end == doc.src.len() {
                    ""
                } else {
                    "\n"
                };
                insert(end, format!("{gap}{entry}{after}"))
            }
        }
        // Otherwise as an item.
        _ => {
            let text = match who {
                Some(who) => format!("{stamp}, {who}: {wanted}"),
                None => format!("{stamp}: {wanted}"),
            };
            let args = ["--bullets", "--list-item", &text];
            let sections = content(args.iter().map(OsString::from).collect())?.sections;
            match beside {
                Some(&index) => {
                    let action = if newest_first {
                        Action::Before
                    } else {
                        Action::After
                    };
                    plan(&doc, index, action, false, sections, &ctx)?.remove(0)
                }
                None => put_splices(&doc, &text, None, false, &ctx)?.remove(0),
            }
        }
    };
    request.common.finish(&loaded, &[splice])?;
    request.say("entry added");
    Ok(ExitCode::SUCCESS)
}

/// A log's entries: its sections or else its items that start with a date.
fn entries(doc: &Doc) -> Vec<usize> {
    let dated = |index: &usize| names::dated(&doc.blocks[*index].text).is_some();
    let sections: Vec<usize> = headings(doc).into_iter().filter(dated).collect();
    if !sections.is_empty() {
        return sections;
    }
    let mut items: Vec<usize> = doc
        .all_blocks()
        .into_iter()
        .filter(|&index| doc.blocks[index].kind == Kind::Item)
        .filter(dated)
        .collect();
    items.sort_by_key(|&index| doc.blocks[index].range.start);
    items
}

/// Print the newest entries, oldest first unless the log is not.
fn show(request: &super::tasks::Request) -> Result<ExitCode, String> {
    let count = match &request.last {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| format!("--last takes a number, not '{value}'"))?,
        None => 10,
    };
    if request.common.output.is_some() {
        return Err("--diff and --stdout need an entry to add".into());
    }
    let loaded = Loaded::read(&request.file, request.common.format, true)?;
    loaded.require_structure()?;
    let doc = loaded.doc();
    let mut found = entries(&doc);
    if let Some(who) = request.worker.as_deref().map(str::trim) {
        found.retain(|&index| {
            let text = &doc.blocks[index].text;
            text.split([',', ':', ' ', '(', ')'])
                .any(|word| word == who)
        });
    }
    let newest_first = matches!(found.as_slice(), [first, .., last]
        if names::dated(&doc.blocks[*first].text) > names::dated(&doc.blocks[*last].text));
    let chosen = if newest_first {
        &found[..count.min(found.len())]
    } else {
        &found[found.len().saturating_sub(count)..]
    };
    let mut out = String::new();
    for &index in chosen {
        let text = doc.src[doc.blocks[index].range.clone()].trim_end();
        if !out.is_empty() && matches!(doc.blocks[index].kind, Kind::Heading(_)) {
            out.push('\n');
        }
        out.push_str(&format!("{text}\n"));
    }
    print(&loaded.restore(&out))?;
    Ok(ExitCode::SUCCESS)
}
