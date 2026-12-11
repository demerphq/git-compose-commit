//! The check subcommand: line widths, and for markdown, links, anchors, references and tables of contents.

use super::*;

pub(super) fn check(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut files = Vec::new();
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, false)? {
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Err(format!("unknown check option '{arg}'{}", width_hint(&arg)));
        }
        files.push(arg);
    }
    if files.is_empty() {
        return Err("check requires at least one FILE".into());
    }
    let mut failed = false;
    for file in files {
        let loaded = Loaded::read(&file, common.format, true)?;
        let doc = loaded.doc();
        let width = resolve_width(common.width, &loaded)?;
        let mut problems = if loaded.code {
            Vec::new()
        } else {
            check_doc(&doc, width)
        };
        if has_tables(&loaded) {
            problems.extend(markdown_problems(&doc, &loaded.path));
        }
        if let Some(width) = width.filter(|_| has_tables(&loaded)) {
            for (line, columns) in long_quoted_lines(&doc, width) {
                problems.push(format!(
                    "{line}: quoted line is {columns} columns, past the {width}-column margin"
                ));
            }
        }
        if let (Some(style), Some(width)) = (loaded.comments, width) {
            for (line, columns) in comments::long_lines(&doc.src, style, loaded.perl, width) {
                let what = if style == comments::Style::Quote {
                    "quoted"
                } else {
                    "comment"
                };
                problems.push(format!(
                    "{line}: {what} line is {columns} columns, past the {width}-column margin"
                ));
            }
        }
        problems.sort_by_key(|problem| {
            problem
                .split(':')
                .next()
                .and_then(|line| line.parse::<usize>().ok())
                .unwrap_or(0)
        });
        for problem in problems {
            print(&format!("{file}:{problem}\n"))?;
            failed |= !problem.contains(": note: ");
        }
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Report what in a markdown file has fallen out of step with the rest of
/// it, or with the files it links to: a stale table of contents, a link to
/// an anchor no heading or id gives, a reference with no definition, and a
/// relative link to a missing file. Unused reference definitions and
/// headings that skip a level are notes.
pub(super) fn markdown_problems(doc: &Doc, path: &std::path::Path) -> Vec<String> {
    use pulldown_cmark::{Event, LinkType, Parser, Tag};
    use std::cell::RefCell;
    let mut problems: Vec<String> = toc_splices(doc)
        .iter()
        .map(|splice| {
            format!(
                "{}: the table of contents is out of date; cli-compose-text refresh rebuilds it",
                doc.line_of(splice.range.start) - 1
            )
        })
        .collect();
    for (line, update) in include_updates(doc, path) {
        match update {
            Ok(None) => {}
            Ok(Some(_)) => problems.push(format!(
                "{line}: the include is out of date; cli-compose-text refresh updates it"
            )),
            Err(error) => problems.push(format!("{line}: include: {error}")),
        }
    }
    for start in crate::document::include::unpaired(&doc.src) {
        problems.push(format!(
            "{}: note: an include marker with no partner is ignored",
            doc.line_of(start)
        ));
    }
    problems.extend(hidden_text(doc));
    problems.extend(unclosed_fences(doc));
    let label = |text: &str| normalize_label(text);
    let broken = RefCell::new(Vec::new());
    let callback = |link: pulldown_cmark::BrokenLink<'_>| {
        if matches!(link.link_type, LinkType::Reference | LinkType::Collapsed) {
            broken
                .borrow_mut()
                .push((link.span.start, link.reference.to_string()));
        }
        None
    };
    let mut parser =
        Parser::new_with_broken_link_callback(&doc.src, markdown::options(), Some(callback))
            .into_offset_iter();
    let mut links: Vec<(usize, String)> = Vec::new();
    let mut used = std::collections::HashSet::new();
    for (event, range) in parser.by_ref() {
        if let Event::Start(
            Tag::Link {
                link_type,
                dest_url,
                id,
                ..
            }
            | Tag::Image {
                link_type,
                dest_url,
                id,
                ..
            },
        ) = event
        {
            if matches!(
                link_type,
                LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
            ) {
                used.insert(label(&id));
            }
            if link_type != LinkType::Email {
                links.push((range.start, dest_url.to_string()));
            }
        }
    }
    let definitions: Vec<(String, usize)> = parser
        .reference_definitions()
        .iter()
        .map(|(name, definition)| (name.to_owned(), definition.span.start))
        .collect();
    drop(parser);
    for (offset, reference) in broken.into_inner() {
        problems.push(format!(
            "{}: [{reference}] is not defined; add a [{reference}]: definition",
            doc.line_of(offset)
        ));
    }
    for (name, offset) in definitions {
        if !used.contains(&label(&name)) {
            problems.push(format!(
                "{}: note: the reference [{name}] is never used",
                doc.line_of(offset)
            ));
        }
    }
    let own = anchor_set(doc);
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let mut others: std::collections::HashMap<PathBuf, Option<std::collections::HashSet<String>>> =
        Default::default();
    for (offset, dest) in links {
        let line = doc.line_of(offset);
        let (target, fragment) = match dest.split_once('#') {
            Some((target, fragment)) => (target, Some(percent_decode(fragment))),
            None => (dest.as_str(), None),
        };
        let target = target.split('?').next().unwrap_or("");
        let external = target.contains("://")
            || target.starts_with("mailto:")
            || target.starts_with('/')
            || target.starts_with("//");
        if external {
            continue;
        }
        if target.is_empty() {
            if let Some(fragment) = fragment {
                problems.extend(anchor_problem(&own, &fragment, line, "this file"));
            }
            continue;
        }
        let file = dir.join(percent_decode(target));
        if !file.exists() {
            problems.push(format!("{line}: {target} does not exist"));
            continue;
        }
        let Some(fragment) = fragment else {
            continue;
        };
        let markdown_file = file
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("md" | "markdown")));
        if !markdown_file {
            continue;
        }
        let anchors = others.entry(file.clone()).or_insert_with(|| {
            let loaded = Loaded::read(&file.to_string_lossy(), None, true).ok()?;
            Some(anchor_set(&loaded.doc()))
        });
        if let Some(anchors) = anchors {
            problems.extend(anchor_problem(anchors, &fragment, line, target));
        }
    }
    let mut previous: Option<usize> = None;
    for (start, level, ..) in headings(doc) {
        if let Some(before) = previous {
            if level > before + 1 {
                problems.push(format!(
                    "{}: note: the heading skips from level {before} to {level}",
                    doc.line_of(start)
                ));
            }
        }
        previous = Some(level);
    }
    problems
}

/// A link label as references match it: case and runs of whitespace
/// ignored.
pub(super) fn normalize_label(text: &str) -> String {
    crate::document::normalize(text).to_lowercase()
}

/// Decode %XX escapes; anything else is kept as it is.
pub(super) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The headings of a markdown file in order: where each starts, its
/// level, its text as shown, and its anchor.
pub(super) fn headings(doc: &Doc) -> Vec<(usize, usize, String, String)> {
    let mut found: Vec<(usize, usize, String)> = doc
        .all_blocks()
        .into_iter()
        .filter_map(|index| match doc.blocks[index].kind {
            Kind::Heading(level) => Some((
                doc.blocks[index].own.start,
                level,
                markdown::inline_text(&doc.blocks[index].text),
            )),
            _ => None,
        })
        .collect();
    found.sort_by_key(|heading| heading.0);
    let anchors = toc::anchors(found.iter().map(|heading| heading.2.as_str()));
    found
        .into_iter()
        .zip(anchors)
        .map(|((start, level, text), anchor)| (start, level, text, anchor))
        .collect()
}

/// Every anchor a link can reach in a markdown file: its headings', their
/// explicit {#id}s, and the id and name attributes of its HTML, in lower
/// case.
/// What is wrong with a link to `#fragment` among `anchors`, if anything.
/// Browsers match a fragment to an id exactly, so a link that differs from
/// an anchor only in case is noted: it may work only where a page script
/// forgives the case.
pub(super) fn anchor_problem(
    anchors: &std::collections::HashSet<String>,
    fragment: &str,
    line: usize,
    place: &str,
) -> Option<String> {
    if anchors.contains(fragment) {
        return None;
    }
    let lower = fragment.to_lowercase();
    match anchors.iter().find(|anchor| anchor.to_lowercase() == lower) {
        Some(anchor) => Some(format!(
            "{line}: note: #{fragment} differs in case from #{anchor} in {place}"
        )),
        None => Some(format!(
            "{line}: #{fragment} matches no heading or id in {place}"
        )),
    }
}

/// The ids a link can reach in a document: its headings' anchors, HTML id
/// and name attributes, and explicit {#id} heading ids, as written.
pub(super) fn anchor_set(doc: &Doc) -> std::collections::HashSet<String> {
    let mut found: std::collections::HashSet<String> = headings(doc)
        .into_iter()
        .map(|(.., anchor)| anchor)
        .collect();
    let attribute =
        regex::Regex::new(r#"\b(?:id|name)\s*=\s*["']([^"']+)["']"#).expect("a valid pattern");
    for found_id in attribute.captures_iter(&doc.src) {
        found.insert(found_id[1].to_owned());
    }
    // An explicit heading id, as Jekyll and Pandoc read: ## Name {#id}.
    let explicit =
        regex::Regex::new(r"(?m)^#.*\{:?\s*#([^\s}]+)[^}]*\}\s*$").expect("a valid pattern");
    for found_id in explicit.captures_iter(&doc.src) {
        found.insert(found_id[1].to_owned());
    }
    found
}

/// Report prose lines past the margin and, for POD, verbatim lines past
/// podcheck's limit. Unfixable lines are reported as notes.
pub(in crate::document) fn check_doc(doc: &Doc, width: Option<usize>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut report = |offset: usize, message: String| {
        problems.push((doc.line_of(offset), message));
    };
    for index in doc.all_blocks() {
        let block = &doc.blocks[index];
        if block.verbatim {
            let limit = POD_VERBATIM_LIMIT
                - POD_BASE_INDENT
                - block.over_indent.min(POD_VERBATIM_LIMIT - POD_BASE_INDENT);
            let mut offset = block.range.start;
            for line in doc.src[block.range.clone()].split_inclusive('\n') {
                let shown = expand_tabs(line.trim_end());
                let length = shown.chars().count();
                if length > limit {
                    report(
                        offset,
                        format!(
                            " verbatim line is {length} columns; podcheck allows {limit} here ({POD_VERBATIM_LIMIT} less {POD_BASE_INDENT} base indent and {} from =over)",
                            block.over_indent
                        ),
                    );
                }
                offset += line.len();
            }
        }
        let Some(width) = width else { continue };
        if let Kind::Heading(_) = block.kind {
            let line = doc.src[block.own.clone()].lines().next().unwrap_or("");
            if display_width(line) > width {
                report(
                    block.own.start,
                    format!(" note: heading is {} columns, past the {width}-column margin; headings cannot be wrapped", display_width(line)),
                );
            }
        }
    }
    if let Some(width) = width {
        for index in doc.prose_blocks() {
            let block = &doc.blocks[index];
            let mut offset = block.own.start;
            let text_start = match (doc.format, block.kind) {
                (DocFormat::Markdown, Kind::Item) => match &block.item {
                    Some(info) if doc.plain => info.text_offset,
                    _ => markdown::item_text_start(&doc.src, block.range.start),
                },
                _ => block.own.start,
            };
            for line in doc.src[block.own.clone()].split_inclusive('\n') {
                let content = line.trim_end();
                let columns = display_width(content);
                if columns > width {
                    let words_from = if offset <= text_start && text_start < offset + line.len() {
                        text_start - offset
                    } else {
                        0
                    };
                    let hazards = match doc.format {
                        DocFormat::Markdown => crate::wrap::Hazards::Markdown,
                        DocFormat::Pod => crate::wrap::Hazards::Pod,
                    };
                    let words =
                        crate::wrap::pieces(&content[words_from.min(content.len())..], hazards);
                    if words > 1 {
                        report(
                            offset,
                            format!(" line is {columns} columns, past the {width}-column margin"),
                        );
                    } else {
                        report(offset, format!(" note: one word runs to column {columns}, past the {width}-column margin"));
                    }
                }
                offset += line.len();
            }
        }
    }
    problems.sort_by_key(|(line, _)| *line);
    problems
        .into_iter()
        .map(|(line, message)| format!("{line}:{message}"))
        .collect()
}

pub(super) fn expand_tabs(line: &str) -> String {
    let mut output = String::new();
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = 8 - output.chars().count() % 8;
            output.push_str(&" ".repeat(spaces));
        } else {
            output.push(ch);
        }
    }
    output
}

/// Text a reader will not see: a comment, or something in angle brackets
/// that is no HTML tag, such as a <name> placeholder, in a paragraph. Both
/// are usually meant to be shown, and need backticks.
fn hidden_text(doc: &Doc) -> Vec<String> {
    use pulldown_cmark::{Event, Parser};
    Parser::new_ext(&doc.src, markdown::options())
        .into_offset_iter()
        .filter_map(|(event, range)| {
            let Event::InlineHtml(html) = event else {
                return None;
            };
            let what = if html.starts_with("<!--") {
                "an HTML comment"
            } else {
                let name: String = html
                    .trim_start_matches(['<', '/'])
                    .chars()
                    .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                    .collect::<String>()
                    .to_ascii_lowercase();
                if name.is_empty() || name.contains('-') || INLINE_TAGS.contains(&name.as_str()) {
                    return None;
                }
                "a tag that is not HTML"
            };
            Some(format!(
                "{}: note: {what} does not show; put it in backticks to show it",
                doc.line_of(range.start)
            ))
        })
        .collect()
}

/// HTML tags found inside text. A name with a hyphen is a custom element.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "acronym", "area", "audio", "b", "bdi", "bdo", "big", "br", "button", "center",
    "cite", "code", "data", "datalist", "del", "details", "dfn", "div", "em", "embed", "font", "g",
    "i", "iframe", "img", "input", "ins", "kbd", "label", "map", "mark", "math", "meter",
    "noscript", "object", "output", "p", "path", "picture", "progress", "q", "rp", "rt", "ruby",
    "s", "samp", "script", "select", "slot", "small", "source", "span", "strike", "strong",
    "style", "sub", "summary", "sup", "svg", "template", "textarea", "time", "track", "tt", "u",
    "var", "video", "wbr",
];

/// Code blocks whose closing fence is missing, which show everything up to
/// the end of the file, or of the list item or quote around them, as code.
fn unclosed_fences(doc: &Doc) -> Vec<String> {
    use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};
    Parser::new_ext(&doc.src, markdown::options())
        .into_offset_iter()
        .filter_map(|(event, range)| {
            let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) = event else {
                return None;
            };
            let block = doc.src[range.clone()].trim_end();
            let mark = block.chars().next()?;
            let width = block.chars().take_while(|&ch| ch == mark).count();
            let last = block
                .lines()
                .skip(1)
                .last()
                .unwrap_or("")
                .trim_matches(|ch: char| ch.is_whitespace() || ch == '>');
            let closed = last.chars().count() >= width && last.chars().all(|ch| ch == mark);
            (!closed).then(|| {
                format!(
                    "{}: the code block starting here is never closed",
                    doc.line_of(range.start)
                )
            })
        })
        .collect()
}

/// Lines of block quotes past `width` that rewrapping could shorten, with
/// their columns.
fn long_quoted_lines(doc: &Doc, width: usize) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for quote in quotes(doc) {
        let room = width.saturating_sub(quote.width);
        let long = quote.doc.prose_blocks().into_iter().flat_map(|index| {
            let own = quote.doc.blocks[index].own.clone();
            let first = quote.doc.line_of(own.start);
            quote.doc.src[own]
                .lines()
                .enumerate()
                .filter(|(_, line)| {
                    display_width(line.trim_end()) > room
                        && crate::wrap::pieces(
                            line.trim_start_matches(['-', '*', '+', ' ']),
                            crate::wrap::Hazards::Markdown,
                        ) > 1
                })
                .map(|(at, line)| (first + at, display_width(line.trim_end())))
                .collect::<Vec<_>>()
        });
        found.extend(
            long.chain(long_quoted_lines(&quote.doc, room))
                .map(|(line, columns)| (line + quote.before, columns + quote.width)),
        );
    }
    found
}
