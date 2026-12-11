//! Word wrapping that keeps markup intact.
//!
//! Plain greedy wrapping can move a word to the start of a line where the
//! target markup gives it block meaning: Git strips a commit line starting
//! with `#`, markdown turns `- x` into a list item and POD turns `=x` into a
//! command. The wrapper avoids those breaks, and for markdown and POD keeps
//! code spans, links and formatting codes on one line.
use std::sync::OnceLock;
use unicode_width::UnicodeWidthStr;

/// The prefix Git strips from commit message lines. git-compose-commit
/// sets it from core.commentString or core.commentChar; it defaults to #.
static COMMENT_PREFIX: OnceLock<String> = OnceLock::new();

pub(crate) fn set_comment_prefix(prefix: String) {
    let _ = COMMENT_PREFIX.set(prefix);
}

fn comment_prefix() -> &'static str {
    COMMENT_PREFIX.get().map_or("#", String::as_str)
}

/// Which line starts the wrapped text must avoid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hazards {
    /// Commit messages: Git may strip lines starting with `#`.
    Commit,
    /// Markdown and plain text that may end up in a markdown file.
    Markdown,
    /// POD: a line starting with `=` is a command.
    Pod,
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// Wrap `text` at `width` columns, or join it into one line when `width` is
/// `None`. Whitespace is normalized to single spaces, except that text
/// which puts two spaces after its sentences keeps them, at the ends of
/// sentences that move off a line end too.
pub(crate) fn wrap(
    text: &str,
    width: Option<usize>,
    hazards: Hazards,
    double_space: bool,
) -> String {
    let words = group_words(text, hazards);
    let double = sentence_gaps(text).unwrap_or(double_space);
    let gap = |words: &[String], i: usize| -> &'static str {
        if double && ends_sentence(&words[i]) {
            "  "
        } else {
            " "
        }
    };
    let join = |line: &[String]| -> String {
        let mut out = String::new();
        for (i, word) in line.iter().enumerate() {
            if i > 0 {
                out.push_str(gap(line, i - 1));
            }
            out.push_str(word);
        }
        out
    };
    let Some(width) = width else {
        return join(&words);
    };
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut current_width = 0;
    for word in words {
        let separator = if current.is_empty() {
            0
        } else {
            gap(&current, current.len() - 1).len()
        };
        let extra = display_width(&word) + separator;
        if current.is_empty() || current_width + extra <= width {
            current_width += extra;
            current.push(word);
            continue;
        }
        let mut next = vec![word];
        // Pull words down from the end of the full line until the new line
        // starts safely. A line keeps at least one word, so an unsafe word
        // with nowhere to go stays where it is, past the margin if need be.
        while is_hazard(&next[0], hazards) && current.len() > 1 {
            next.insert(0, current.pop().expect("current has a word"));
        }
        if is_hazard(&next[0], hazards) {
            current.append(&mut next);
            current_width = display_width(&join(&current));
            continue;
        }
        lines.push(std::mem::take(&mut current));
        current = next;
        current_width = display_width(&join(&current));
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
        .iter()
        .map(|line| join(line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether a word ends a sentence: it ends in a full stop, question or
/// exclamation mark, perhaps inside closing quotes or brackets.
fn ends_sentence(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', ')', ']'])
        .ends_with(['.', '!', '?'])
}

/// Whether text puts two spaces after its sentences: inside its lines,
/// sentence ends are followed by two spaces at least as often as by one.
/// None when no sentence ends inside a line.
pub(crate) fn sentence_gaps(text: &str) -> Option<bool> {
    let (mut double, mut single) = (0, 0);
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let mut i = 0;
        while i + 1 < words.len() {
            if words[i].is_empty() || !ends_sentence(words[i]) {
                i += 1;
                continue;
            }
            let blanks = words[i + 1..]
                .iter()
                .take_while(|word| word.is_empty())
                .count();
            match blanks {
                0 => single += 1,
                1 => double += 1,
                _ => {}
            }
            i += 1 + blanks;
        }
    }
    (double + single > 0).then_some(double >= single)
}

/// Does a line starting with `word` acquire a meaning the text did not have?
pub(crate) fn is_hazard(word: &str, hazards: Hazards) -> bool {
    match hazards {
        Hazards::Commit => word.starts_with('#') || word.starts_with(comment_prefix()),
        Hazards::Pod => word.starts_with('='),
        Hazards::Markdown => {
            word.starts_with(['#', '>', '|', '<'])
                || word.starts_with("```")
                || word.starts_with("~~~")
                || matches!(word, "-" | "+" | "*")
                || word.chars().all(|ch| matches!(ch, '-' | '=' | '_' | '*'))
                || is_ordered_marker(word)
                || (word.starts_with('[') && word.contains("]:"))
        }
    }
}

fn is_ordered_marker(word: &str) -> bool {
    let digits = word.trim_end_matches(['.', ')']);
    word.len() == digits.len() + 1
        && (1..=9).contains(&digits.len())
        && digits.chars().all(|ch| ch.is_ascii_digit())
}

/// How many pieces a line break may fall between.
pub(crate) fn pieces(text: &str, hazards: Hazards) -> usize {
    group_words(text, hazards).len()
}

/// Split on whitespace, then rejoin the pieces of a code span, link or POD
/// formatting code so a line break never falls inside one. An unclosed
/// construct is left as separate words.
fn group_words(text: &str, hazards: Hazards) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let scanner: fn(&[&str]) -> Option<usize> = match hazards {
        Hazards::Commit => return words.into_iter().map(str::to_owned).collect(),
        Hazards::Markdown => markdown_span,
        Hazards::Pod => pod_span,
    };
    let mut grouped = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let end = scanner(&words[i..]).map_or(i, |offset| i + offset);
        // Spaces inside a construct are part of it, as in `a  b`; a line
        // break there is one space.
        let offset = |word: &str| word.as_ptr() as usize - text.as_ptr() as usize;
        let whole = &text[offset(words[i])..offset(words[end]) + words[end].len()];
        let pieces: Vec<&str> = whole.lines().map(str::trim).collect();
        grouped.push(pieces.join(" "));
        i = end + 1;
    }
    grouped
}

/// Return the index of the word that closes a markdown construct opened in
/// `words[0]`, or None when the first word is self-contained or never closed.
fn markdown_span(words: &[&str]) -> Option<usize> {
    let mut ticks = 0usize; // length of the open backtick run
    let mut brackets = 0usize;
    let mut url_parens = 0usize;
    let mut after_bracket = false;
    for (index, word) in words.iter().enumerate() {
        let chars: Vec<char> = word.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '`' {
                let start = i;
                while i < chars.len() && chars[i] == '`' {
                    i += 1;
                }
                let run = i - start;
                if ticks == 0 {
                    ticks = run;
                } else if run == ticks {
                    ticks = 0;
                }
                after_bracket = false;
                continue;
            }
            if ticks == 0 {
                if ch == '\\' {
                    i += 2;
                    after_bracket = false;
                    continue;
                }
                if after_bracket && ch == '(' {
                    url_parens = 1;
                } else if url_parens > 0 {
                    match ch {
                        '(' => url_parens += 1,
                        ')' => url_parens -= 1,
                        _ => {}
                    }
                } else if ch == '[' {
                    brackets += 1;
                } else if ch == ']' && brackets > 0 {
                    brackets -= 1;
                    after_bracket = brackets == 0;
                    i += 1;
                    continue;
                }
            }
            after_bracket = false;
            i += 1;
        }
        let open = ticks > 0 || brackets > 0 || url_parens > 0;
        if !open {
            return (index > 0).then_some(index);
        }
        // A link's text may end a word right before its "(" only if the
        // next word starts with it, which split_whitespace never produces.
        after_bracket = false;
    }
    None
}

/// Return the index of the word that closes a POD formatting code such as
/// C<...> or C<< ... >> opened in `words[0]`.
fn pod_span(words: &[&str]) -> Option<usize> {
    // Each open code records the length of its angle-bracket run.
    let mut open: Vec<usize> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let chars: Vec<char> = word.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_ascii_uppercase() && chars.get(i + 1) == Some(&'<') {
                let start = i + 1;
                let mut end = start;
                while end < chars.len() && chars[end] == '<' {
                    end += 1;
                }
                open.push(end - start);
                i = end;
                continue;
            }
            if ch == '>' {
                if let Some(&run) = open.last() {
                    if run == 1 {
                        open.pop();
                        i += 1;
                        continue;
                    }
                    // A multi-angle code closes with whitespace and the same
                    // number of '>' characters; a word start counts as space.
                    let mut end = i;
                    while end < chars.len() && chars[end] == '>' {
                        end += 1;
                    }
                    if i == 0 && end - i >= run {
                        open.pop();
                        i += run;
                        continue;
                    }
                    i = end;
                    continue;
                }
            }
            i += 1;
        }
        if open.is_empty() {
            return (index > 0).then_some(index);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_markdown_code_spans_and_links_together() {
        let text = "see `foo bar baz` and [the long link text](http://x.example/a) now";
        let wrapped = wrap(text, Some(12), Hazards::Markdown, false);
        assert!(wrapped.lines().any(|line| line == "`foo bar baz`"));
        assert!(wrapped
            .lines()
            .any(|line| line == "[the long link text](http://x.example/a)"));
    }

    #[test]
    fn unclosed_code_span_falls_back_to_words() {
        assert_eq!(
            wrap("a `b c d", Some(3), Hazards::Markdown, false),
            "a\n`b\nc d"
        );
    }

    #[test]
    fn avoids_markdown_block_starts() {
        for word in [
            "-", "+", "*", "#", "##", ">", "1.", "12)", "---", "|x", "[a]:",
        ] {
            let text = format!("aaaa bbbb {word} cccc");
            let wrapped = wrap(&text, Some(10), Hazards::Markdown, false);
            for line in wrapped.lines() {
                assert!(
                    !is_hazard(line.split(' ').next().unwrap(), Hazards::Markdown),
                    "{word}: {wrapped:?}"
                );
            }
        }
    }

    #[test]
    fn commit_rule_only_moves_hash_words() {
        assert_eq!(
            wrap("fixes the bug #123", Some(13), Hazards::Commit, false),
            "fixes the\nbug #123"
        );
        assert_eq!(
            wrap("one two - three", Some(9), Hazards::Commit, false),
            "one two -\nthree"
        );
    }

    #[test]
    fn single_unsafe_word_stays_past_the_margin() {
        assert_eq!(
            wrap("aaaaaaaa #1", Some(8), Hazards::Commit, false),
            "aaaaaaaa #1"
        );
    }

    #[test]
    fn pod_codes_stay_together() {
        let wrapped = wrap(
            "use C<< $x->{a b} >> and B<bold text> here",
            Some(10),
            Hazards::Pod,
            false,
        );
        assert!(
            wrapped.lines().any(|line| line == "C<< $x->{a b} >>"),
            "{wrapped:?}"
        );
        assert!(
            wrapped.lines().any(|line| line == "B<bold text>"),
            "{wrapped:?}"
        );
        assert!(!wrap("a b =head1 c", Some(4), Hazards::Pod, false)
            .lines()
            .any(|line| line.starts_with('=')));
    }

    #[test]
    fn no_width_joins_one_line() {
        assert_eq!(wrap("a\n b   c", None, Hazards::Markdown, false), "a b c");
    }
}
