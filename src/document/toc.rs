//! Tables of contents for markdown, kept between marker comments:
//!
//! ```text
//! <!-- toc 2-3 -->
//!
//! - [Install](#install)
//!   - [From source](#from-source)
//!
//! <!-- /toc -->
//! ```
//!
//! The opening marker records the heading levels listed, so the list can
//! be rebuilt without being told them again. Only markers in this form are
//! read: a list between other tools' markers, such as markdown-toc's
//! `<!-- toc -->` and `<!-- tocstop -->`, belongs to that tool and is left
//! alone.

/// The levels --toc lists unless told otherwise: the sections under a
/// document's title and their subsections.
pub(crate) const DEFAULT_LEVELS: (usize, usize) = (2, 3);

/// A table of contents in the source.
pub(crate) struct Region {
    /// Just after the opening marker's line: where the list starts.
    pub(crate) body: usize,
    /// Start of the closing marker's line: where the list ends.
    pub(crate) end: usize,
    pub(crate) levels: (usize, usize),
}

/// The opening marker for `levels`.
pub(crate) fn marker(levels: (usize, usize)) -> String {
    format!("<!-- toc {}-{} -->", levels.0, levels.1)
}

pub(crate) const CLOSING: &str = "<!-- /toc -->";

/// Parse "A-B", or "A" for one level, as heading levels 1 to 6.
pub(crate) fn parse_levels(text: &str) -> Option<(usize, usize)> {
    let (low, high) = text.split_once('-').unwrap_or((text, text));
    let low: usize = low.trim().parse().ok()?;
    let high: usize = high.trim().parse().ok()?;
    ((1..=6).contains(&low) && (low..=6).contains(&high)).then_some((low, high))
}

/// The comment text of a line that is nothing but an HTML comment.
fn comment(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("<!--")?
        .strip_suffix("-->")
        .map(str::trim)
}

/// The tables of contents in `src`, skipping markers inside fenced code.
pub(crate) fn regions(src: &str) -> Vec<Region> {
    let mut found = Vec::new();
    let mut open: Option<(usize, (usize, usize))> = None;
    let mut fence: Option<String> = None;
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let trimmed = line.trim_start();
        let run: String = trimmed
            .chars()
            .take_while(|&ch| ch == '`' || ch == '~')
            .collect();
        if let Some(open_fence) = &fence {
            if run.len() >= open_fence.len()
                && run.starts_with(&open_fence[..1])
                && trimmed[run.len()..].trim().is_empty()
            {
                fence = None;
            }
            continue;
        }
        if run.len() >= 3 && run.chars().all(|ch| ch == run.as_bytes()[0] as char) {
            fence = Some(run);
            continue;
        }
        let Some(text) = comment(line) else {
            continue;
        };
        if text == "/toc" {
            if let Some((body, levels)) = open.take() {
                found.push(Region {
                    body,
                    end: start,
                    levels,
                });
            }
        } else if let Some(rest) = text.strip_prefix("toc") {
            // A level range is what marks the list as this tool's.
            let rest = rest.trim();
            let levels = if rest.is_empty() {
                None
            } else {
                parse_levels(rest)
            };
            if let Some(levels) = levels {
                open = Some((offset, levels));
            }
        }
    }
    found
}

/// GitHub's anchor for a heading: lower case, with punctuation dropped
/// and each space made a hyphen.
pub(crate) fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|ch| match ch {
            ' ' => Some('-'),
            '-' | '_' => Some(ch),
            ch if ch.is_alphanumeric() => Some(ch),
            _ => None,
        })
        .collect()
}

/// The anchors of headings in order, numbered -1, -2 and so on where a
/// slug repeats, as GitHub numbers them.
pub(crate) fn anchors<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    // As github-slugger counts: each slug given out, and how often its
    // base has repeated.
    let mut occurrences = std::collections::HashMap::<String, usize>::new();
    texts
        .into_iter()
        .map(|text| {
            let base = slug(text);
            let mut anchor = base.clone();
            while occurrences.contains_key(&anchor) {
                let count = occurrences.entry(base.clone()).or_default();
                *count += 1;
                anchor = format!("{base}-{count}");
            }
            occurrences.insert(anchor.clone(), 0);
            anchor
        })
        .collect()
}

/// Escape what would end or format a link's text.
fn escape_link_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '[' | ']' | '`' | '*' | '<') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// The list for a table of contents: one entry per (level, text, anchor),
/// nested by level, each line ending in a newline.
pub(crate) fn list(entries: &[(usize, String, String)], bullet: char) -> String {
    // A level deeper than the one before it by more than one is nested only
    // one step further, so the list never skips an indent.
    let mut depths: Vec<usize> = Vec::new();
    let mut out = String::new();
    for (level, text, anchor) in entries {
        while depths.last().is_some_and(|&open| open >= *level) {
            depths.pop();
        }
        let depth = depths.len();
        depths.push(*level);
        out.push_str(&format!(
            "{}{bullet} [{}](#{anchor})\n",
            "  ".repeat(depth),
            escape_link_text(text)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_github() {
        assert_eq!(slug("Hello, World!"), "hello-world");
        assert_eq!(slug("--as KIND"), "--as-kind");
        assert_eq!(slug("Straße 2.0"), "straße-20");
        assert_eq!(
            anchors(["A", "A", "A-1", "A"]),
            ["a", "a-1", "a-1-1", "a-2"]
        );
    }

    #[test]
    fn regions_skip_code_and_other_tools_markers() {
        let src = "<!-- toc 1-2 -->\nx\n<!-- /toc -->\n```\n<!-- toc 2-3 -->\n<!-- /toc -->\n```\n<!-- toc -->\n<!-- tocstop -->\n<!-- toc 2-3 -->\n<!-- /toc -->\n";
        let found = regions(src);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].levels, (1, 2));
        assert_eq!(&src[found[0].body..found[0].end], "x\n");
        assert_eq!(found[1].levels, DEFAULT_LEVELS);
    }

    #[test]
    fn list_nests_without_skipping() {
        let entries = vec![
            (2, "One".to_owned(), "one".to_owned()),
            (4, "Deep".to_owned(), "deep".to_owned()),
            (2, "Two [x]".to_owned(), "two-x".to_owned()),
        ];
        assert_eq!(
            list(&entries, '-'),
            "- [One](#one)\n  - [Deep](#deep)\n- [Two \\[x\\]](#two-x)\n"
        );
    }
}
