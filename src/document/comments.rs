//! Comments in source code, rewrapped as plain text.
//!
//! A run of comment lines, such as consecutive "# " lines in Perl or a
//! "/* ... */" block in C, is read as plain text once its prefixes are
//! stripped. Its paragraphs and lists are rewrapped to the margin less the
//! prefix, the prefixes are put back, and the code around it is never
//! touched. Paragraphs that look like commented-out code, drawings or
//! tagged lines such as "@param" are left as they are.
use std::ops::Range;

use super::cli::{overlong, reflow_candidates};
use super::{apply, plain, Doc, Kind, Splice};
use crate::{display_width, Format, RenderCtx};

/// How a language writes comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// "#" to the end of the line: Perl, shell, Python, Ruby, YAML.
    Hash,
    /// "//" to the end of the line, and "/* ... */" blocks: C, C++, XS,
    /// Rust, Go, Java, JavaScript.
    Slash,
    /// "> " quoting in plain text, as mail and news quote what they reply
    /// to. Each depth of quoting is a run of its own.
    Quote,
}

/// The comment style a file's extension implies, if it is source code.
pub(crate) fn style_for(extension: &str) -> Option<Style> {
    Some(match extension {
        "pl" | "pm" | "t" | "pmc" | "sh" | "bash" | "zsh" | "ksh" | "py" | "rb" | "yml"
        | "yaml" | "toml" | "mk" | "cmake" | "r" | "tcl" | "awk" | "sed" => Style::Hash,
        "c" | "h" | "xs" | "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" | "inc" | "y" | "rs"
        | "go" | "java" | "js" | "mjs" | "ts" | "swift" | "kt" | "scala" | "cs" | "m" => {
            Style::Slash
        }
        _ => return None,
    })
}

/// A comment, split into what is kept verbatim and the text inside.
struct Run {
    /// Whole lines, from the first comment line to the last.
    range: Range<usize>,
    /// A first line with no text of its own, such as "/*" or "/**".
    head: String,
    /// A last line with no text of its own, such as " */".
    tail: String,
    /// The prefix of the first text line, and of every other one.
    first_prefix: String,
    prefix: String,
    /// The prefix of an empty line inside the comment.
    blank_prefix: String,
    /// Text closing the comment on its last text line, such as " */".
    close: String,
    /// The text with the prefixes taken off, a line per comment line.
    inner: String,
    /// Where each line of `inner` is in the file.
    lines: Vec<Range<usize>>,
}

impl Run {
    fn rebuild(&self, inner: &str) -> String {
        let mut out = self.head.clone();
        let count = inner.lines().count();
        for (i, line) in inner.lines().enumerate() {
            if line.is_empty() {
                out.push_str(&self.blank_prefix);
            } else {
                out.push_str(if i == 0 && self.head.is_empty() {
                    &self.first_prefix
                } else {
                    &self.prefix
                });
                out.push_str(line);
            }
            if i + 1 == count {
                out.push_str(&self.close);
            }
            out.push('\n');
        }
        out.push_str(&self.tail);
        out
    }

    fn prefix_width(&self) -> usize {
        display_width(&self.first_prefix).max(display_width(&self.prefix))
    }
}

struct Line<'a> {
    start: usize,
    end: usize,
    /// The line without its newline.
    text: &'a str,
}

fn split_lines(src: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for piece in src.split_inclusive('\n') {
        lines.push(Line {
            start,
            end: start + piece.len(),
            text: piece.trim_end_matches('\n'),
        });
        start += piece.len();
    }
    lines
}

fn indent_of(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches([' ', '\t']).len()]
}

/// Lines whose comments must be left alone: Perl's POD, and everything
/// after __END__ or __DATA__.
fn perl_skipped(lines: &[Line]) -> Vec<bool> {
    let mut skipped = Vec::with_capacity(lines.len());
    let mut in_pod = false;
    let mut done = false;
    for line in lines {
        if line.text == "__END__" || line.text == "__DATA__" {
            done = true;
        }
        if line.text.starts_with('=') && line.text[1..].starts_with(|ch: char| ch.is_alphabetic()) {
            in_pod = !line.text.starts_with("=cut");
            skipped.push(true);
            continue;
        }
        skipped.push(done || in_pod);
    }
    skipped
}

/// The comment marker a line starts with, after its indent: "#", "##",
/// "//", "///" or "//!".
fn line_marker(style: Style, rest: &str) -> Option<&str> {
    match style {
        Style::Hash => {
            let hashes = rest.len() - rest.trim_start_matches('#').len();
            (hashes > 0).then(|| &rest[..hashes])
        }
        Style::Slash => {
            if !rest.starts_with("//") {
                return None;
            }
            let slashes = rest.len() - rest.trim_start_matches('/').len();
            let bang = usize::from(rest[slashes..].starts_with('!'));
            Some(&rest[..slashes + bang])
        }
        Style::Quote => {
            // ">", ">>" or "> >": the quote marks and the spaces between them.
            let mut end = 0;
            for (at, ch) in rest.char_indices() {
                match ch {
                    '>' => end = at + 1,
                    ' ' => {}
                    _ => break,
                }
            }
            (end > 0).then(|| &rest[..end])
        }
    }
}

/// Find the comment runs in a file of the given style. Comments holding
/// POD, as perl's own C sources do for its API documentation, are not
/// prose to rewrap as plain text, so they are left out.
fn runs(src: &str, style: Style, perl: bool) -> Vec<Run> {
    let mut found = all_runs(src, style, perl);
    found.retain(|run| {
        !run.inner.lines().any(|line| {
            line.strip_prefix('=')
                .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_alphabetic()))
        })
    });
    found
}

fn all_runs(src: &str, style: Style, perl: bool) -> Vec<Run> {
    let lines = split_lines(src);
    let skipped = if perl {
        perl_skipped(&lines)
    } else {
        vec![false; lines.len()]
    };
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if skipped[i] {
            i += 1;
            continue;
        }
        let text = lines[i].text;
        let indent = indent_of(text);
        let rest = &text[indent.len()..];
        if style == Style::Slash && rest.starts_with("/*") {
            match block_run(&lines, i) {
                Some((run, next)) => {
                    found.push(run);
                    i = next;
                }
                None => i += 1,
            }
            continue;
        }
        let Some(marker) = line_marker(style, rest) else {
            i += 1;
            continue;
        };
        // A shebang and Perl's "#line" directive are not comments.
        if (i == 0 && rest.starts_with("#!")) || rest.starts_with("#line ") {
            i += 1;
            continue;
        }
        let lead = format!("{indent}{marker}");
        let mut end = i;
        while end < lines.len()
            && !skipped[end]
            && lines[end].text.starts_with(&lead)
            && line_marker(style, &lines[end].text[indent.len()..]) == Some(marker)
        {
            end += 1;
        }
        found.push(line_run(&lines[i..end], &lead));
        i = end;
    }
    found
}

fn line_run(lines: &[Line], lead: &str) -> Run {
    let bodies: Vec<&str> = lines.iter().map(|line| &line.text[lead.len()..]).collect();
    // The space after the marker belongs to the prefix when every line with
    // text has one.
    let spaced = bodies
        .iter()
        .filter(|body| !body.trim().is_empty())
        .all(|body| body.starts_with(' '));
    let prefix = if spaced {
        format!("{lead} ")
    } else {
        lead.to_owned()
    };
    let mut inner = String::new();
    for body in &bodies {
        let body = if body.trim().is_empty() {
            ""
        } else if spaced {
            &body[1..]
        } else {
            body
        };
        inner.push_str(body.trim_end());
        inner.push('\n');
    }
    Run {
        range: lines[0].start..lines[lines.len() - 1].end,
        head: String::new(),
        tail: String::new(),
        first_prefix: prefix.clone(),
        prefix,
        blank_prefix: lead.to_owned(),
        close: String::new(),
        inner,
        lines: lines.iter().map(|line| line.start..line.end).collect(),
    }
}

/// A "/* ... */" comment starting on line `first`, if it spans several
/// lines and nothing but whitespace shares a line with it.
fn block_run(lines: &[Line], first: usize) -> Option<(Run, usize)> {
    let opening = lines[first].text;
    let indent = indent_of(opening);
    let rest = &opening[indent.len()..];
    if rest.contains("*/") {
        return None;
    }
    let last = (first + 1..lines.len()).find(|&j| lines[j].text.contains("*/"))?;
    let closing = lines[last].text.trim_end();
    if !closing.ends_with("*/") || closing.matches("*/").count() > 1 {
        return None;
    }
    // "/*", "/**" or "/*!", then the text, if any, after its spacing.
    let marker_len = 2 + usize::from(rest[2..].starts_with(['*', '!']));
    let after = &rest[marker_len..];
    let text_from = after.len() - after.trim_start().len();
    let opening_text = after.trim();
    let starred = (first + 1..=last).all(|j| {
        let body = lines[j].text.trim_start();
        body.starts_with('*') && !(j < last && body.starts_with("*/"))
    });
    let continuation = if starred {
        // The star's column from the next line, and the spacing after it
        // from the first line with text, a space when none has any.
        let sample = lines[first + 1].text;
        let star = sample.find('*').expect("a starred line has a star");
        let spacing = (first + 1..=last)
            .filter_map(|j| {
                let line = lines[j].text.trim_start();
                let body = line.strip_prefix('*')?.trim_end().trim_end_matches("*/");
                (!line.starts_with("*/") && !body.trim().is_empty())
                    .then(|| body.len() - body.trim_start_matches(' ').len())
            })
            .min()
            .unwrap_or(1);
        format!("{}*{}", &sample[..star], " ".repeat(spacing))
    } else if opening_text.is_empty() {
        indent_of(lines[first + 1].text).to_owned()
    } else {
        // Where the lines are, not where they might be lined up with the
        // opening text: they may sit at the margin, or hold a diagram.
        lines[first + 1..last]
            .iter()
            .filter(|line| !line.text.trim().is_empty())
            .map(|line| indent_of(line.text))
            .reduce(|common, lead| {
                let shared = common.bytes().zip(lead.bytes()).take_while(|(a, b)| a == b);
                &common[..shared.count()]
            })
            .map_or_else(
                || " ".repeat(display_width(indent) + marker_len + text_from.max(1)),
                str::to_owned,
            )
    };
    let blank_prefix = if starred {
        continuation.trim_end().to_owned()
    } else {
        String::new()
    };
    let spacing = continuation.len() - continuation.trim_end_matches(' ').len();
    let strip = |text: &str| -> String {
        if starred {
            let body = &text.trim_start()[1..];
            let spaces = body.len() - body.trim_start_matches(' ').len();
            body[spaces.min(spacing)..].trim_end().to_owned()
        } else {
            let lead = indent_of(text).len().min(continuation.len());
            text[lead..].trim_end().to_owned()
        }
    };
    let mut inner_lines: Vec<(String, Range<usize>)> = Vec::new();
    let mut head = String::new();
    let mut first_prefix = continuation.clone();
    if opening_text.is_empty() {
        head = format!("{opening}\n");
    } else {
        let spacing = if text_from == 0 {
            " "
        } else {
            &after[..text_from]
        };
        first_prefix = format!("{indent}{}{spacing}", &rest[..marker_len]);
        inner_lines.push((
            opening_text.to_owned(),
            lines[first].start..lines[first].end,
        ));
    }
    for line in &lines[first + 1..last] {
        inner_lines.push((strip(line.text), line.start..line.end));
    }
    let body = closing.trim_end_matches("*/").trim_end();
    let mut tail = String::new();
    let mut close = String::new();
    let closing_text = if starred {
        body.trim_start().trim_start_matches('*').trim()
    } else {
        body.trim()
    };
    if closing_text.is_empty() {
        tail = format!("{}\n", lines[last].text);
    } else {
        // Keep the spacing the comment had before its "*/".
        let gap = &closing[body.len()..closing.len() - 2];
        close = format!("{gap}*/");
        let text = if starred {
            strip(body)
        } else {
            strip(body).trim_end().to_owned()
        };
        inner_lines.push((text, lines[last].start..lines[last].end));
    }
    if inner_lines.is_empty() {
        return None;
    }
    let mut inner = String::new();
    for (text, _) in &inner_lines {
        inner.push_str(text);
        inner.push('\n');
    }
    Some((
        Run {
            range: lines[first].start..lines[last].end,
            head,
            tail,
            first_prefix,
            prefix: continuation,
            blank_prefix,
            close,
            inner,
            lines: inner_lines.into_iter().map(|(_, range)| range).collect(),
        },
        last + 1,
    ))
}

/// Whether a line reads as code rather than prose: it ends a statement or
/// opens or closes a block, and has code punctuation in it.
pub(crate) fn code_like(line: &str) -> bool {
    let line = line.trim();
    line.ends_with(['{', '}', ';']) && line.contains(['=', '(', ')', '{', '}', '$', '@', '[', ']'])
}

/// The blocks of a comment's text that are prose worth rewrapping: not
/// commented-out code, tagged lines such as "@param x", or text indented
/// as an example.
fn prose_targets(doc: &Doc) -> Vec<usize> {
    let lines: Vec<&str> = doc.src.lines().collect();
    // Blank-separated groups of lines, by their first and last line.
    let mut excluded = vec![false; lines.len()];
    let mut start = 0;
    while start < lines.len() {
        if lines[start].trim().is_empty() {
            start += 1;
            continue;
        }
        let end = (start..lines.len())
            .find(|&j| lines[j].trim().is_empty())
            .unwrap_or(lines.len());
        let group = &lines[start..end];
        let first = group[0];
        let indented =
            first.starts_with([' ', '\t']) && super::markdown::item_info(first, 0).is_none();
        let opaque = indented
            || group
                .iter()
                .any(|line| code_like(line) || line.trim_start().starts_with(['@', '\\']));
        if opaque {
            excluded[start..end].fill(true);
        }
        start = end;
    }
    doc.prose_blocks()
        .into_iter()
        .filter(|&index| {
            let block = &doc.blocks[index];
            let first = doc.line_of(block.own.start) - 1;
            let last = doc.line_of(block.own.end.saturating_sub(1).max(block.own.start)) - 1;
            !(first..=last).any(|line| excluded.get(line).copied().unwrap_or(true))
                && matches!(block.kind, Kind::Para | Kind::Item)
                && evenly_set(doc, index)
        })
        .collect()
}

/// Whether a block's lines are set as running prose: no line indented
/// past where the text runs, as a code sample or a nested example is, and
/// no run of three or more spaces lining words up in columns.
fn evenly_set(doc: &Doc, index: usize) -> bool {
    let block = &doc.blocks[index];
    let text = &doc.src[block.own.clone()];
    let column = match &block.item {
        Some(info) => {
            let line_start = doc.src[..block.own.start].rfind('\n').map_or(0, |i| i + 1);
            display_width(&doc.src[line_start..info.text_offset])
        }
        None => display_width(indent_of(text)),
    };
    text.lines().enumerate().all(|(i, line)| {
        let lead = indent_of(line);
        (i == 0 || display_width(lead) <= column) && !line[lead.len()..].contains("   ")
    })
}

/// Rewrap the comments in `src` whose lines touch `ranges` (1-based,
/// inclusive). With `ranges` None, every comment paragraph with a line past
/// the margin is rewrapped, and the rest keep their breaks.
pub(crate) fn reflow(
    src: &str,
    style: Style,
    perl: bool,
    ranges: Option<&[(usize, usize)]>,
    ctx: &RenderCtx,
) -> Vec<Splice> {
    let line_of = |offset: usize| src[..offset].matches('\n').count() + 1;
    let all = runs(src, style, perl);
    // Sentence spacing follows the file's comments, not its code.
    let text: String = all.iter().map(|run| run.inner.as_str()).collect();
    let ctx = &RenderCtx {
        double_space: crate::wrap::sentence_gaps(&text).unwrap_or(false),
        ..*ctx
    };
    let mut splices = Vec::new();
    for run in all {
        let first = line_of(run.range.start);
        let last = line_of(run.range.end - 1);
        if let Some(ranges) = ranges {
            if !ranges.iter().any(|&(a, b)| first <= b && last >= a) {
                continue;
            }
        }
        let Some(inner) = rewrap(&run, ctx, first, ranges.is_none()) else {
            continue;
        };
        let text = run.rebuild(&inner);
        if text != src[run.range.clone()] {
            splices.push(Splice {
                range: run.range.clone(),
                text,
            });
        }
    }
    splices
}

/// The rewrapped text of a comment, or None when nothing changes or the
/// rewrap would change what its text means.
fn rewrap(run: &Run, ctx: &RenderCtx, first_line: usize, only_long: bool) -> Option<String> {
    let width = ctx.width.saturating_sub(run.prefix_width()).max(20);
    let inner_ctx = RenderCtx {
        width,
        format: Format::Plain,
        ..*ctx
    };
    let doc = Doc::parse_plain(run.inner.clone());
    let mut targets = prose_targets(&doc);
    if only_long && !ctx.nowrap {
        targets.retain(|&index| overlong(&doc.src[doc.blocks[index].own.clone()], width));
    }
    let splices = reflow_candidates(&doc, &targets, &inner_ctx);
    if splices.is_empty() {
        return None;
    }
    let mut text = apply(&doc.src, &splices);
    // A closing "*/" shares the last line: make room for it.
    if !run.close.is_empty() {
        let last = text.lines().last().unwrap_or("");
        if display_width(last) + display_width(&run.close) > width {
            let edited = Doc::parse_plain(text.clone());
            let narrow = RenderCtx {
                width: width.saturating_sub(display_width(&run.close)).max(20),
                ..inner_ctx
            };
            let last_block = prose_targets(&edited)
                .into_iter()
                .max_by_key(|&index| edited.blocks[index].own.start);
            if let Some(index) = last_block {
                let fix = reflow_candidates(&edited, &[index], &narrow);
                text = apply(&edited.src, &fix);
            }
        }
    }
    if plain::semantics(&text) != plain::semantics(&run.inner) {
        eprintln!(
            "cli-compose-text: left the comment at line {first_line} alone: rewrapping it would change its structure"
        );
        return None;
    }
    Some(text)
}

/// The widths of a comment's wrapped lines, every line of a paragraph but
/// its last, for working out the file's margin.
pub(crate) fn wrapped_widths(src: &str, style: Style, perl: bool) -> Vec<usize> {
    let mut widths = Vec::new();
    for run in runs(src, style, perl) {
        let doc = Doc::parse_plain(run.inner.clone());
        for index in prose_targets(&doc) {
            let own = &doc.blocks[index].own;
            let first = doc.line_of(own.start) - 1;
            let last = doc.line_of(own.end.saturating_sub(1).max(own.start)) - 1;
            for line in first..last {
                if let Some(range) = run.lines.get(line) {
                    widths.push(display_width(src[range.clone()].trim_end()));
                }
            }
        }
    }
    widths
}

/// Comment lines of prose past the margin, as (line number, width).
pub(crate) fn long_lines(src: &str, style: Style, perl: bool, width: usize) -> Vec<(usize, usize)> {
    let line_of = |offset: usize| src[..offset].matches('\n').count() + 1;
    let mut found = Vec::new();
    for run in runs(src, style, perl) {
        let doc = Doc::parse_plain(run.inner.clone());
        for index in prose_targets(&doc) {
            let own = &doc.blocks[index].own;
            let first = doc.line_of(own.start) - 1;
            let last = doc.line_of(own.end.saturating_sub(1).max(own.start)) - 1;
            for line in first..=last {
                let Some(range) = run.lines.get(line) else {
                    continue;
                };
                let text = src[range.clone()].trim_end();
                let columns = display_width(text);
                if columns > width && text.split_whitespace().count() > 2 {
                    found.push((line_of(range.start), columns));
                }
            }
        }
    }
    found
}
