//! --as: paragraphs to code and back, and lists to bullets or numbers.

use super::*;

/// Turn paragraphs into code, or code into paragraphs wrapped to fit. In
/// POD, code is a verbatim paragraph; in markdown, a fenced code block. A
/// block target must be of the kind being converted; lines take in every
/// such block they touch.
pub(super) fn convert_paragraphs(
    loaded: &Loaded,
    doc: &Doc,
    target: &Target,
    to_code: bool,
    lang: Option<&str>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let pod = doc.format == DocFormat::Pod;
    if loaded.code || doc.plain {
        return Err("--as code and --as para work on markdown and POD".into());
    }
    if pod && lang.is_some() {
        return Err("POD verbatim text has no language; drop --code-lang".into());
    }
    let wanted = |index: usize| {
        let block = &doc.blocks[index];
        if to_code {
            block.kind == Kind::Para
        } else {
            block.verbatim || block.code
        }
    };
    let what = if to_code { "paragraph" } else { "code" };
    let blocks = blocks_to_convert(doc, target, wanted, what)?;
    let mut splices = Vec::new();
    for index in blocks {
        let range = doc.blocks[index].range.clone();
        let source = &doc.src[range.clone()];
        let line = doc.line_of(range.start);
        let text = match (pod, to_code) {
            (true, true) => {
                let shown =
                    pod_shown_text(source).map_err(|error| format!("line {line}: {error}"))?;
                let indent = verbatim_indent(doc);
                shown
                    .lines()
                    .map(|text| match text.trim() {
                        "" => "\n".to_owned(),
                        text => format!("{indent}{text}\n"),
                    })
                    .collect()
            }
            (true, false) => {
                let mut text: String = source
                    .lines()
                    .map(|text| format!("{}\n", escape_pod_codes(text.trim())))
                    .collect();
                // A line starting with = would be read as a command.
                if text.starts_with('=') {
                    text.insert_str(0, "Z<>");
                }
                text
            }
            (false, true) => {
                let indent = &source[..source.len() - source.trim_start().len()];
                let joined: Vec<&str> = source.lines().map(str::trim).collect();
                let shown = markdown_shown_text(&joined.join("\n"))
                    .map_err(|error| format!("line {line}: {error}"))?;
                let longest = shown.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                let mut text = format!("{indent}{fence}{}\n", lang.unwrap_or(""));
                for code in shown.lines() {
                    match code.trim_end() {
                        "" => text.push('\n'),
                        code => text.push_str(&format!("{indent}{code}\n")),
                    }
                }
                text.push_str(&format!("{indent}{fence}\n"));
                text
            }
            (false, false) => markdown_code_to_text(source)
                .ok_or_else(|| format!("line {line}: the code block is empty"))?,
        };
        splices.push(Splice { range, text });
    }
    if to_code {
        return Ok(splices);
    }
    follow_up(loaded, splices, |edited, touched| {
        reflow_splices(edited, &prose_touching(edited, touched), ctx)
    })
}

/// A markdown code block's lines as paragraph text, escaped so it shows as
/// written, one paragraph for each run of lines between blank ones. None
/// when the block holds no text.
pub(super) fn markdown_code_to_text(source: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let first = *lines.first()?;
    let fenced = first.trim_start().starts_with(['`', '~']);
    let (indent, body): (String, &[&str]) = if fenced {
        let end = if lines.len() > 1 && markdown::is_fence(lines[lines.len() - 1]) {
            lines.len() - 1
        } else {
            lines.len()
        };
        (
            first[..first.len() - first.trim_start().len()].to_owned(),
            &lines[1..end],
        )
    } else {
        // Indented code sits four columns in from the text around it.
        let least = lines
            .iter()
            .filter(|text| !text.trim().is_empty())
            .map(|text| display_width(&text[..text.len() - text.trim_start().len()]))
            .min()
            .unwrap_or(4);
        (" ".repeat(least.saturating_sub(4)), &lines[..])
    };
    let mut text = String::new();
    let mut gap = false;
    for code in body {
        let code = code.trim();
        if code.is_empty() {
            gap = !text.is_empty();
            continue;
        }
        if gap {
            text.push('\n');
            gap = false;
        }
        text.push_str(&format!("{indent}{}\n", escape_markdown(code)));
    }
    (!text.is_empty()).then_some(text)
}

/// The blocks a conversion works on: the target block, which must pass
/// `wanted`, or every block passing it that the lines touch.
pub(super) fn blocks_to_convert(
    doc: &Doc,
    target: &Target,
    wanted: impl Fn(usize) -> bool,
    what: &str,
) -> Result<Vec<usize>, String> {
    match target {
        Target::Block(index) => {
            if !wanted(*index) {
                return Err(format!(
                    "line {}: this --as takes {}",
                    doc.line_of(doc.blocks[*index].range.start),
                    if what == "code" {
                        "code"
                    } else {
                        "a paragraph"
                    }
                ));
            }
            Ok(vec![*index])
        }
        Target::Lines(spans) => {
            let mut found: Vec<usize> = doc
                .all_blocks()
                .into_iter()
                .filter(|&index| {
                    let range = &doc.blocks[index].range;
                    wanted(index)
                        && spans
                            .iter()
                            .any(|span| span.start < range.end && range.start < span.end)
                })
                .collect();
            found.sort_by_key(|&index| doc.blocks[index].range.start);
            found.dedup();
            if found.is_empty() {
                return Err(format!("the selected lines hold no {what}"));
            }
            Ok(found)
        }
    }
}

/// Turn lists into bulleted or numbered ones, in the bullet or number
/// style the file uses elsewhere.
pub(super) fn convert_lists(
    loaded: &Loaded,
    doc: &Doc,
    target: &Target,
    numbers: bool,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    if loaded.code {
        return Err("--as bullets and --as numbers work on markdown, POD and plain text".into());
    }
    let lists = match target {
        Target::Block(index) => match doc.blocks[*index].kind {
            Kind::List => vec![*index],
            Kind::Item => parent_of(doc, *index).into_iter().collect(),
            _ => {
                return Err(format!(
                    "line {}: --as {} takes a list or an item",
                    doc.line_of(doc.blocks[*index].range.start),
                    if numbers { "numbers" } else { "bullets" }
                ))
            }
        },
        Target::Lines(spans) => {
            let lines: Vec<(usize, usize)> = spans
                .iter()
                .map(|span| (doc.line_of(span.start), doc.line_of(span.end - 1)))
                .collect();
            lists_touching(doc, &lines)
        }
    };
    if lists.is_empty() {
        return Err("the selected lines hold no list".into());
    }
    let markers: Vec<Marker> = doc
        .all_blocks()
        .into_iter()
        .filter_map(|index| doc.blocks[index].item.as_ref().map(|info| info.marker))
        .collect();
    let mode = if numbers {
        Markers::Numbers(
            markers
                .iter()
                .find_map(|marker| match marker {
                    Marker::Number(_, delimiter @ ('.' | ')')) => Some(*delimiter),
                    _ => None,
                })
                .unwrap_or('.'),
        )
    } else {
        Markers::Bullets(
            markers
                .iter()
                .find_map(|marker| match marker {
                    Marker::Bullet(ch) => Some(*ch),
                    _ => None,
                })
                .or(ctx.bullet)
                .unwrap_or('-'),
        )
    };
    let mode = avoid_merging(doc, &lists, mode)?;
    marker_splices(doc, &lists, mode, None)
}

/// Markdown runs two neighbouring lists together when their markers are
/// the same kind, a bullet character or a number delimiter. Pick another
/// marker when the converted lists would join a neighbour that way.
pub(super) fn avoid_merging(doc: &Doc, lists: &[usize], mode: Markers) -> Result<Markers, String> {
    if doc.format != DocFormat::Markdown || doc.plain {
        return Ok(mode);
    }
    let first_marker = |list: usize| {
        doc.blocks[list]
            .children
            .iter()
            .find_map(|&child| doc.blocks[child].item.as_ref().map(|info| info.marker))
    };
    let mut taken: Vec<Marker> = Vec::new();
    for &list in lists {
        let siblings = match parent_of(doc, list) {
            Some(parent) => doc.blocks[parent].children.clone(),
            None => doc.roots.clone(),
        };
        let Some(at) = siblings.iter().position(|&index| index == list) else {
            continue;
        };
        let around = [at.checked_sub(1), Some(at + 1)];
        for neighbour in around.into_iter().flatten().filter_map(|i| siblings.get(i)) {
            if doc.blocks[*neighbour].kind == Kind::List && !lists.contains(neighbour) {
                taken.extend(first_marker(*neighbour));
            }
        }
    }
    let clashes = |mode: Markers| {
        taken.iter().any(|marker| match (mode, marker) {
            (Markers::Numbers(mine), Marker::Number(_, theirs)) => mine == *theirs,
            (Markers::Bullets(mine), Marker::Bullet(theirs)) => mine == *theirs,
            _ => false,
        })
    };
    let choices: Vec<Markers> = match mode {
        Markers::Numbers(delimiter) => [delimiter, '.', ')'].map(Markers::Numbers).to_vec(),
        Markers::Bullets(bullet) => [bullet, '-', '*', '+'].map(Markers::Bullets).to_vec(),
        Markers::Renumber => vec![mode],
    };
    choices
        .into_iter()
        .find(|&choice| !clashes(choice))
        .ok_or_else(|| {
            "the list's neighbours use every marker of that kind, so it would run into them; put text between them first".into()
        })
}

/// The text a markdown paragraph shows, for code: emphasis and code spans
/// give way to their text, and escapes to what they escape. A link or an
/// image has no plain form, so it is refused.
pub(super) fn markdown_shown_text(text: &str) -> Result<String, String> {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut out = String::new();
    for event in Parser::new_ext(text, markdown::options()) {
        match event {
            Event::Text(text) | Event::Code(text) | Event::InlineHtml(text) | Event::Html(text) => {
                out.push_str(&text)
            }
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                return Err(format!(
                    "the link to {dest_url} has no form in code; rewrite it first"
                ))
            }
            Event::Start(Tag::Paragraph | Tag::Emphasis | Tag::Strong | Tag::Strikethrough)
            | Event::End(_) => {}
            Event::FootnoteReference(name) => out.push_str(&format!("[^{name}]")),
            _ => return Err("this does not read as one paragraph".into()),
        }
    }
    Ok(out)
}

/// Escape what markdown would read as markup, so text from code shows as
/// it is in a paragraph. An underscore inside a word starts no emphasis,
/// so it is left alone; a marker such as -, # or 1. is escaped only where
/// a rewrap could leave it starting a line.
pub(super) fn escape_markdown(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let ends_word = |i: usize| chars.get(i).is_none_or(|ch| ch.is_whitespace());
    for (at, &ch) in chars.iter().enumerate() {
        let before = at.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(at + 1).copied();
        let starts_word = before.is_none_or(char::is_whitespace);
        let escape = match ch {
            '\\' | '`' | '*' | '[' | ']' | '<' | '&' | '~' | '|' => true,
            '_' => {
                !(before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric))
            }
            '#' => {
                starts_word && {
                    let run = chars[at..].iter().take_while(|&&ch| ch == '#').count();
                    ends_word(at + run)
                }
            }
            '-' | '+' | '>' => starts_word && ends_word(at + 1),
            '.' | ')' => {
                let digits = chars[..at]
                    .iter()
                    .rev()
                    .take_while(|ch| ch.is_ascii_digit())
                    .count();
                digits > 0
                    && chars[..at - digits]
                        .last()
                        .is_none_or(|ch| ch.is_whitespace())
                    && ends_word(at + 1)
            }
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// The indent of the file's first verbatim paragraph, so new ones match
/// it; four spaces when there is none.
pub(super) fn verbatim_indent(doc: &Doc) -> String {
    doc.all_blocks()
        .into_iter()
        .filter(|&index| doc.blocks[index].verbatim)
        .min_by_key(|&index| doc.blocks[index].range.start)
        .and_then(|index| {
            doc.src[doc.blocks[index].range.clone()]
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| &line[..line.len() - line.trim_start().len()])
                .min_by_key(|indent| display_width(indent))
        })
        .unwrap_or("    ")
        .to_owned()
}

/// Escape what POD would read as a formatting code, as in C<, so verbatim
/// text keeps its look as an ordinary paragraph.
pub(super) fn escape_pod_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if ch.is_ascii_uppercase() && chars.peek() == Some(&'<') {
            chars.next();
            out.push_str("E<lt>");
        }
    }
    out
}

/// The text a POD formatter shows for an ordinary paragraph: formatting
/// codes give way to their contents, E<...> to its character, and X<> and
/// Z<> to nothing. A link has no plain form, so it is refused.
pub(super) fn pod_shown_text(src: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut pos = 0;
    shown_until(src, &mut pos, None, &mut out)?;
    Ok(out)
}

/// Copy the text of `src` from `pos` to `out` up to the end of the code
/// being read: `close` is how many > end it, None at the top level.
pub(super) fn shown_until(
    src: &str,
    pos: &mut usize,
    close: Option<usize>,
    out: &mut String,
) -> Result<(), String> {
    let bytes = src.as_bytes();
    while *pos < src.len() {
        let rest = &src[*pos..];
        match close {
            Some(1) if rest.starts_with('>') => {
                *pos += 1;
                return Ok(());
            }
            Some(n) if n > 1 && rest.starts_with(char::is_whitespace) => {
                let after = rest.trim_start();
                if after.starts_with(&">".repeat(n)) {
                    *pos += rest.len() - after.len() + n;
                    return Ok(());
                }
            }
            _ => {}
        }
        if bytes[*pos].is_ascii_uppercase() && bytes.get(*pos + 1) == Some(&b'<') {
            let code = bytes[*pos] as char;
            let angles = rest[1..].len() - rest[1..].trim_start_matches('<').len();
            let after = &rest[1 + angles..];
            let inner_close = if angles > 1 && after.starts_with(char::is_whitespace) {
                *pos += 1 + angles + after.len() - after.trim_start().len();
                angles
            } else {
                *pos += 2;
                1
            };
            let mut inner = String::new();
            shown_until(src, pos, Some(inner_close), &mut inner)?;
            match code {
                'B' | 'I' | 'C' | 'F' | 'S' => out.push_str(&inner),
                'X' | 'Z' => {}
                'E' => out.push(pod_entity(&inner)?),
                'L' => {
                    return Err(format!(
                        "L<{inner}> is a link, which verbatim text cannot hold; rewrite it first"
                    ))
                }
                other => return Err(format!("{other}<{inner}> is not a POD formatting code")),
            }
            continue;
        }
        let ch = rest.chars().next().expect("not at the end");
        out.push(ch);
        *pos += ch.len_utf8();
    }
    match close {
        Some(_) => Err("a formatting code is not closed".into()),
        None => Ok(()),
    }
}

/// The character an E<...> escape stands for.
pub(super) fn pod_entity(name: &str) -> Result<char, String> {
    let number = if let Some(hex) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else if name.len() > 1 && name.starts_with('0') {
        u32::from_str_radix(&name[1..], 8).ok()
    } else {
        name.parse::<u32>().ok()
    };
    if let Some(number) = number {
        return char::from_u32(number).ok_or_else(|| format!("E<{name}> is not a character"));
    }
    Ok(match name {
        "lt" => '<',
        "gt" => '>',
        "verbar" => '|',
        "sol" => '/',
        "quot" => '"',
        "amp" => '&',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            return Err(format!(
                "E<{name}> has no plain form here; replace it first"
            ))
        }
    })
}
