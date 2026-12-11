//! Markdown block model from pulldown-cmark source offsets.
use pulldown_cmark::{Event, Options, Parser, Tag};

use super::{normalize, tables, toc, whole_lines, Block, ItemInfo, Kind, Marker};

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        // Front matter, as in SKILL.md files, stays opaque.
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// Block quotes, code, tables, HTML and footnote definitions are opaque:
/// the editor neither selects nor rewraps anything inside them.
fn is_opaque(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::BlockQuote(_)
            | Tag::CodeBlock(_)
            | Tag::Table(_)
            | Tag::HtmlBlock
            | Tag::FootnoteDefinition(_)
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
    )
}

pub(crate) fn parse(src: &str) -> (Vec<Block>, Vec<usize>) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut flat = Vec::new();
    // One entry per open tag: the block it created, if any.
    let mut stack: Vec<Option<usize>> = Vec::new();
    let mut opaque_depth = 0usize;
    let attach = |blocks: &mut Vec<Block>,
                  flat: &mut Vec<usize>,
                  stack: &[Option<usize>],
                  block: Block|
     -> usize {
        let index = blocks.len();
        blocks.push(block);
        match stack.iter().rev().find_map(|entry| *entry) {
            Some(parent) => blocks[parent].children.push(index),
            None => flat.push(index),
        }
        index
    };
    for (event, range) in Parser::new_ext(src, options()).into_offset_iter() {
        if opaque_depth > 0 {
            match event {
                Event::Start(_) => opaque_depth += 1,
                Event::End(_) => opaque_depth -= 1,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(tag) => {
                let lines = whole_lines(src, range.clone());
                let kind = if is_opaque(&tag) {
                    opaque_depth = 1;
                    Some(Kind::Other)
                } else {
                    match tag {
                        Tag::Heading { level, .. } => Some(Kind::Heading(level as usize)),
                        Tag::List(_) => Some(Kind::List),
                        Tag::Item => Some(Kind::Item),
                        Tag::Paragraph => Some(Kind::Para),
                        _ => None,
                    }
                };
                match kind {
                    Some(Kind::Other) => {
                        let mut block = Block::new(Kind::Other, lines.clone());
                        if let Tag::CodeBlock(kind) = &tag {
                            block.code = true;
                            block.text = normalize(code_body(&src[lines.clone()], kind));
                        }
                        let table = matches!(tag, Tag::Table(_));
                        if table {
                            block.kind = Kind::Table;
                            let head = src[lines.clone()].lines().next().unwrap_or("");
                            block.text = normalize(&tables::cells(head).join(" | "));
                        }
                        let index = attach(&mut blocks, &mut flat, &stack, block);
                        if table {
                            // Each line after the header and delimiter is a row.
                            let mut offset = lines.start;
                            for (position, line) in
                                src[lines.clone()].split_inclusive('\n').enumerate()
                            {
                                let start = offset;
                                offset += line.len();
                                if position < 2 {
                                    continue;
                                }
                                let mut row = Block::new(Kind::Row, start..offset);
                                row.text = normalize(&tables::cells(line).join(" | "));
                                blocks.push(row);
                                let row = blocks.len() - 1;
                                blocks[index].children.push(row);
                            }
                        }
                    }
                    Some(Kind::Item) if item_info(src, range.start).is_none() => {
                        opaque_depth = 1;
                        attach(
                            &mut blocks,
                            &mut flat,
                            &stack,
                            Block::new(Kind::Other, lines),
                        );
                    }
                    Some(kind) => {
                        let mut block = Block::new(kind, lines);
                        if kind == Kind::Item {
                            block.item = item_info(src, range.start);
                        }
                        let index = attach(&mut blocks, &mut flat, &stack, block);
                        stack.push(Some(index));
                    }
                    None => stack.push(None),
                }
            }
            Event::End(_) => {
                stack.pop();
            }
            Event::TaskListMarker(done) => {
                if let Some(index) = stack.iter().rev().find_map(|entry| *entry) {
                    if let Some(item) = blocks[index].item.as_mut() {
                        item.checkbox = Some(done);
                    }
                }
            }
            Event::Rule => {
                let lines = whole_lines(src, range);
                attach(
                    &mut blocks,
                    &mut flat,
                    &stack,
                    Block::new(Kind::Other, lines),
                );
            }
            _ => {}
        }
    }
    finish(src, &mut blocks);
    // A table of contents is written by the tool, not by hand: its list is
    // neither selected nor rewrapped.
    for region in toc::regions(src) {
        for block in &mut blocks {
            if block.kind == Kind::List
                && block.range.start >= region.body
                && block.range.end <= region.end
            {
                block.kind = Kind::Other;
                block.children.clear();
            }
        }
    }
    (blocks, flat)
}

/// The text inline markdown shows: code spans and link text kept, markup
/// and link targets dropped.
pub(crate) fn inline_text(text: &str) -> String {
    let mut out = String::new();
    for event in Parser::new_ext(text, options()) {
        match event {
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            _ => {}
        }
    }
    normalize(&out)
}

/// Fill in own ranges and matching text once all children are known.
fn finish(src: &str, blocks: &mut [Block]) {
    for index in 0..blocks.len() {
        let block = blocks[index].clone();
        match block.kind {
            Kind::Item => {
                let first_line_end = src[block.range.start..]
                    .find('\n')
                    .map_or(src.len(), |i| block.range.start + i + 1);
                // A loose item's first paragraph is the item's own text. Its
                // whole-line range includes the marker, so it must not also
                // be selected or rewrapped as a paragraph of its own.
                let first = block.children.first().copied();
                let own = match first.map(|child| (child, &blocks[child])) {
                    Some((child, para))
                        if para.kind == Kind::Para && para.range.start < first_line_end =>
                    {
                        let own = para.range.clone();
                        blocks[child].kind = Kind::Other;
                        blocks[index].loose = true;
                        own
                    }
                    Some((_, child)) => whole_lines(src, block.range.start..child.range.start),
                    None => block.range.clone(),
                };
                let text_start = item_text_start(src, block.range.start);
                let text = if text_start < own.end {
                    normalize(&src[text_start..own.end])
                } else {
                    String::new()
                };
                blocks[index].own = own;
                blocks[index].text = text;
            }
            Kind::Para => blocks[index].text = normalize(&src[block.range.clone()]),
            Kind::Heading(_) => blocks[index].text = heading_text(&src[block.range.clone()]),
            _ => {}
        }
    }
    for index in 0..blocks.len() {
        if blocks[index].kind == Kind::List {
            let children = blocks[index].children.clone();
            blocks[index].text = children
                .first()
                .map(|&child| blocks[child].text.clone())
                .unwrap_or_default();
            blocks[index].loose = children.iter().any(|&child| {
                blocks[child].loose
                    || blocks[child]
                        .children
                        .iter()
                        .any(|&grandchild| blocks[grandchild].kind == Kind::Para)
            });
        }
    }
}

pub(crate) fn heading_text(source: &str) -> String {
    let first = source.lines().next().unwrap_or("").trim();
    if first.starts_with('#') {
        let text = first.trim_start_matches('#');
        let text = text.trim_end();
        let without_closing = text.trim_end_matches('#');
        let text = if without_closing.ends_with(' ') || without_closing.is_empty() {
            without_closing
        } else {
            text
        };
        normalize(text)
    } else {
        // Setext: every line but the underline.
        let lines: Vec<&str> = source.lines().collect();
        normalize(&lines[..lines.len().saturating_sub(1)].join(" "))
    }
}

/// Parse the list marker of the item pulldown-cmark reports at `offset`.
/// The offset may point at indentation before the marker, so skip it.
/// None when there is no marker there, which happens with some
/// tab-indented lists; the caller then leaves the item alone.
pub(crate) fn item_info(src: &str, offset: usize) -> Option<ItemInfo> {
    let line_start = src[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line_end = src[offset..].find('\n').map_or(src.len(), |i| offset + i);
    let marker_offset = offset
        + src[offset..line_end]
            .find(|ch: char| ch != ' ' && ch != '\t')
            .unwrap_or(line_end - offset);
    let rest = &src[marker_offset..line_end];
    let (marker, marker_len) = match rest.chars().next() {
        Some(ch @ ('-' | '*' | '+')) => (Marker::Bullet(ch), 1),
        Some(ch) if ch.is_ascii_digit() => {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            let delimiter = rest[digits..].chars().next()?;
            if !matches!(delimiter, '.' | ')') || digits > 9 {
                return None;
            }
            (
                Marker::Number(rest[..digits].parse().ok()?, delimiter),
                digits + 1,
            )
        }
        _ => return None,
    };
    let after = &rest[marker_len..];
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let spaces = after.chars().take_while(|ch| *ch == ' ').count();
    // Five or more spaces start indented code, so the text is one space in.
    let spaces = if after.trim().is_empty() || spaces > 4 || spaces == 0 {
        1.min(after.len())
    } else {
        spaces
    };
    let content = &after[spaces..];
    let checkbox = ["[ ]", "[x]", "[X]"]
        .iter()
        .position(|box_text| {
            content.starts_with(box_text) && content[3..].chars().next().is_none_or(|ch| ch == ' ')
        })
        .map(|position| position > 0);
    let mut text_offset = marker_offset + marker_len + spaces;
    if checkbox.is_some() {
        text_offset += 3;
        text_offset += src[text_offset..line_end].len()
            - src[text_offset..line_end].trim_start_matches(' ').len();
    }
    Some(ItemInfo {
        marker,
        indent: columns(&src[line_start..marker_offset]),
        marker_width: marker_len + spaces,
        checkbox,
        inline_text: true,
        marker_offset,
        text_offset,
    })
}

/// Display columns of leading whitespace, with tab stops every 4.
pub(crate) fn columns(text: &str) -> usize {
    text.chars().fold(0, |column, ch| match ch {
        '\t' => column + 4 - column % 4,
        _ => column + 1,
    })
}

/// The byte offset where an item's text starts, after its marker and box.
pub(crate) fn item_text_start(src: &str, item_start: usize) -> usize {
    item_info(src, item_start).map_or(item_start, |info| info.text_offset)
}

/// Render markdown to HTML with whitespace collapsed, for comparing a file
/// before and after rewrapping.
pub(crate) fn normalized_html(src: &str) -> String {
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, Parser::new_ext(src, options()));
    normalize(&html)
}

/// The lines of each outermost block quote.
pub(crate) fn quote_ranges(src: &str) -> Vec<std::ops::Range<usize>> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for (event, range) in Parser::new_ext(src, options()).into_offset_iter() {
        if matches!(event, Event::Start(Tag::BlockQuote(_)))
            && found.last().is_none_or(|last| range.start >= last.end)
        {
            found.push(whole_lines(src, range));
        }
    }
    found
}

/// What a quoted line starts with, its "> " and any indent included, or
/// None when the line at `at` is not quoted.
pub(crate) fn quote_prefix(src: &str, at: usize) -> Option<&str> {
    let start = src[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = src[start..].split('\n').next().unwrap_or("");
    let prefix = &line[..line.len() - line.trim_start_matches([' ', '\t', '>']).len()];
    (prefix.contains('>') && quote_ranges(src).iter().any(|quote| quote.contains(&start)))
        .then_some(prefix)
}

/// The text of a code block without its fences or, for an indented block,
/// with its indent left in.
pub(crate) fn code_body<'a>(block: &'a str, kind: &pulldown_cmark::CodeBlockKind) -> &'a str {
    if matches!(kind, pulldown_cmark::CodeBlockKind::Indented) {
        return block;
    }
    let body = block.split_once('\n').map_or("", |(_, rest)| rest);
    let trimmed = body.trim_end_matches('\n');
    match trimmed.rfind('\n') {
        Some(at) if is_fence(&trimmed[at + 1..]) => &body[..at + 1],
        None if is_fence(trimmed) => "",
        _ => body,
    }
}

/// Is `line` a closing code fence?
pub(crate) fn is_fence(line: &str) -> bool {
    let line = line.trim();
    line.len() >= 3 && (line.chars().all(|ch| ch == '`') || line.chars().all(|ch| ch == '~'))
}

/// Each line that is nothing but an HTML comment: the line's byte range and
/// the comment's text, trimmed. Tables of contents and include regions are
/// marked by such lines. The parser says which lines are HTML, so a comment
/// shown as an example, in fenced or indented code, is not a marker.
pub(crate) fn marker_comments(src: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    let mut found = Vec::new();
    if !src.contains("<!--") {
        return found;
    }
    let mut seen = 0;
    for (event, range) in Parser::new_ext(src, options()).into_offset_iter() {
        if !matches!(event, Event::Start(Tag::HtmlBlock)) {
            continue;
        }
        let lines = whole_lines(src, range);
        let mut offset = lines.start.max(seen);
        for line in src[offset..lines.end.max(offset)].split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let comment = line
                .trim()
                .strip_prefix("<!--")
                .and_then(|rest| rest.strip_suffix("-->"))
                .map(str::trim);
            if let Some(text) = comment {
                found.push((start..offset, text));
            }
        }
        seen = offset;
    }
    found
}
