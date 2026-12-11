//! Plain text block model: paragraphs and lists, read line by line.
//!
//! Plain files such as Perl's Changes put list markers at any indent, with
//! continuation lines under the item text. Markdown reads four spaces of
//! indent as code or as part of the paragraph above, so plain text gets its
//! own reader. It keeps the composer's markdown-like output editable too:
//! "#" headings, fenced code and markers at the margin mean the same thing.
use std::ops::Range;

use super::markdown::{columns, heading_text, item_info};
use super::{normalize, versions, Block, ItemInfo, Kind, Marker};

struct Line {
    start: usize,
    end: usize,
    indent: usize,
    blank: bool,
}

/// An open list item: its list, the item, and the column of its marker.
struct Frame {
    list: usize,
    item: usize,
    marker_col: usize,
}

struct Builder {
    blocks: Vec<Block>,
    flat: Vec<usize>,
    frames: Vec<Frame>,
}

impl Builder {
    fn attach(&mut self, block: Block, under_item: bool) -> usize {
        let index = self.blocks.len();
        self.blocks.push(block);
        match self.frames.last().filter(|_| under_item) {
            Some(frame) => self.blocks[frame.item].children.push(index),
            None => self.flat.push(index),
        }
        index
    }

    /// Close the items a line at `indent` cannot belong to: those whose
    /// marker is at or right of it.
    fn close_to(&mut self, indent: usize) {
        while self
            .frames
            .last()
            .is_some_and(|frame| indent <= frame.marker_col)
        {
            self.frames.pop();
        }
    }
}

pub(crate) fn parse(src: &str) -> (Vec<Block>, Vec<usize>) {
    let lines = lines(src);
    let mut b = Builder {
        blocks: Vec::new(),
        flat: Vec::new(),
        frames: Vec::new(),
    };
    // The text block the next unindented line would continue.
    let mut running: Option<usize> = None;
    let mut after_blank = true;
    // The kinds of heading, in the order they first come: a new kind is one
    // level below those before it.
    let mut kinds: Vec<HeadingKind> = Vec::new();
    let sectioned = sectioned(src, &lines);
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let text = &src[line.start..line.end];
        let trimmed = text.trim();
        if line.blank {
            running = None;
            after_blank = true;
            i += 1;
            continue;
        }
        if let Some(fence) = fence(trimmed) {
            let mut end = i + 1;
            while end < lines.len() {
                let closing = src[lines[end].start..lines[end].end].trim();
                end += 1;
                if closing.starts_with(fence) && closing.trim_start_matches(&fence[..1]).is_empty()
                {
                    break;
                }
            }
            opaque(&mut b, &lines, i..end);
            running = None;
            after_blank = false;
            i = end;
            continue;
        }
        // Quoted mail text: rewrapped inside its "> " prefix as a whole, never
        // joined to the prose around it.
        if trimmed.starts_with('>') {
            let end = (i..lines.len())
                .find(|&j| !src[lines[j].start..lines[j].end].trim().starts_with('>'))
                .unwrap_or(lines.len());
            opaque(&mut b, &lines, i..end);
            running = None;
            after_blank = false;
            i = end;
            continue;
        }
        // A mail signature runs to the end of the file; a bare "--" line
        // without the trailing space only to the next blank line.
        if text.trim_end_matches('\n') == "-- " || (after_blank && trimmed == "--") {
            let end = if trimmed.len() < text.trim_end_matches('\n').len() {
                lines.len()
            } else {
                (i..lines.len())
                    .find(|&j| lines[j].blank)
                    .unwrap_or(lines.len())
            };
            opaque(&mut b, &lines, i..end);
            running = None;
            after_blank = false;
            i = end;
            continue;
        }
        // A release may follow straight on from an item of the one before.
        let fresh = after_blank
            || running.is_none_or(|index| b.blocks[index].kind == Kind::Item && line.indent == 0);
        if let Some((kind, title, end)) = heading_at(src, &lines, i, fresh, after_blank, &sectioned)
        {
            let level = match kinds.iter().position(|&known| known == kind) {
                Some(at) => at + 1,
                None => {
                    kinds.push(kind);
                    kinds.len()
                }
            };
            b.frames.clear();
            let mut block = Block::new(Kind::Heading(level.min(6)), line.start..lines[end - 1].end);
            block.text = normalize(&src[lines[title].start..lines[title].end]);
            b.attach(block, false);
            running = None;
            after_blank = false;
            i = end;
            continue;
        }
        if after_blank || running.is_none() {
            // A release may follow a rule.
            let group_end = (i..lines.len())
                .find(|&j| {
                    lines[j].blank
                        || (j > i
                            && lines[j].indent == 0
                            && rule(src[lines[j - 1].start..lines[j - 1].end].trim())
                            && is_release(src[lines[j].start..lines[j].end].trim_end()))
                })
                .unwrap_or(lines.len());
            let group: Vec<&str> = (i..group_end)
                .map(|j| &src[lines[j].start..lines[j].end])
                .collect();
            if group.iter().any(|line| drawn(line.trim())) || aligned(&group) {
                opaque(&mut b, &lines, i..group_end);
                running = None;
                after_blank = false;
                i = group_end;
                continue;
            }
        }
        if line.indent <= 3 && heading_line(trimmed) {
            b.frames.clear();
            let block = Block::new(Kind::Heading(heading_level(trimmed)), line.start..line.end);
            b.attach(block, false);
            running = None;
            after_blank = false;
            i += 1;
            continue;
        }
        // A line set out in columns, such as a Changes entry's version and
        // date, whose text column the lines below take as their indent: a
        // heading of its own, not the start of a paragraph.
        if lines
            .get(i + 1)
            .is_some_and(|next| !next.blank && next.indent > 0 && gaps(text).contains(&next.indent))
        {
            opaque(&mut b, &lines, i..i + 1);
            running = None;
            after_blank = false;
            i += 1;
            continue;
        }
        let info = item_info(src, line.start)
            .or_else(|| label_item(src, line.start))
            .filter(|info| {
                // An ordered marker only interrupts prose when it starts a
                // list at 1, a or i, or continues an open one, as in markdown.
                let in_prose = running.is_some_and(|index| b.blocks[index].kind == Kind::Para);
                let first = match info.marker {
                    Marker::Number(number, _) => number == 1,
                    Marker::Label => {
                        let label = src[info.marker_offset..info.text_offset]
                            .trim()
                            .trim_matches(['(', ')', '.']);
                        matches!(label, "a" | "A" | "i" | "I" | "1")
                    }
                    _ => true,
                };
                first || !in_prose || !b.frames.is_empty()
            });
        if let Some(info) = info {
            let marker_col = info.indent;
            // Close items whose marker is right of this one; a marker at an
            // open item's own column starts its next sibling.
            while b
                .frames
                .last()
                .is_some_and(|frame| line.indent < frame.marker_col)
            {
                b.frames.pop();
            }
            let sibling = b
                .frames
                .last()
                .filter(|frame| frame.marker_col == line.indent)
                .map(|frame| frame.list);
            let list = match sibling {
                Some(list) => {
                    b.frames.pop();
                    if after_blank {
                        b.blocks[list].loose = true;
                    }
                    list
                }
                None => {
                    let under = !b.frames.is_empty();
                    b.attach(Block::new(Kind::List, line.start..line.end), under)
                }
            };
            let item = b.blocks.len();
            let mut block = Block::new(Kind::Item, line.start..line.end);
            block.item = Some(info);
            b.blocks.push(block);
            b.blocks[list].children.push(item);
            b.frames.push(Frame {
                list,
                item,
                marker_col,
            });
            running = Some(item);
            after_blank = false;
            i += 1;
            continue;
        }
        // Prose. Without a blank line it continues the running text when
        // indented past the item marker it belongs to.
        if let Some(index) = running {
            let belongs = b
                .frames
                .last()
                .is_none_or(|frame| line.indent > frame.marker_col);
            if belongs {
                b.blocks[index].own.end = line.end;
                i += 1;
                continue;
            }
        }
        b.close_to(line.indent);
        let under = !b.frames.is_empty();
        if let Some(frame) = b.frames.last() {
            b.blocks[frame.list].loose = true;
        }
        running = Some(b.attach(Block::new(Kind::Para, line.start..line.end), under));
        after_blank = false;
        i += 1;
    }
    finish(src, &mut b.blocks, &b.flat);
    (b.blocks, b.flat)
}

/// Attach lines the editor must leave alone, inside the open item when
/// they are indented under it.
fn opaque(b: &mut Builder, lines: &[Line], span: Range<usize>) {
    b.close_to(lines[span.start].indent);
    let under = !b.frames.is_empty();
    let range = lines[span.start].start..lines[span.end - 1].end;
    b.attach(Block::new(Kind::Other, range), under);
}

fn lines(src: &str) -> Vec<Line> {
    let mut found = Vec::new();
    let mut start = 0;
    for piece in src.split_inclusive('\n') {
        let end = start + piece.len();
        let body = piece.trim_end_matches('\n');
        let lead = body.len() - body.trim_start_matches([' ', '\t']).len();
        found.push(Line {
            start,
            end,
            indent: columns(&body[..lead]),
            blank: body.trim().is_empty(),
        });
        start = end;
    }
    found
}

/// A plain-text item marker markdown does not know: a letter or roman
/// numeral as in "a)" or "(iv)", or a number in parentheses as in "(2)".
/// A capital letter followed by a full stop is too often an initial.
fn label_item(src: &str, offset: usize) -> Option<ItemInfo> {
    let line_end = src[offset..].find('\n').map_or(src.len(), |i| offset + i);
    let body = &src[offset..line_end];
    let rest = body.trim_start_matches([' ', '\t']);
    let marker_offset = offset + body.len() - rest.len();
    let (label, marker_len) = if let Some(inner) = rest.strip_prefix('(') {
        let close = inner.find(')')?;
        (&inner[..close], close + 2)
    } else {
        let close = rest.find([')', '.'])?;
        let label = &rest[..close];
        if rest[close..].starts_with('.') && !label.chars().all(|ch| ch.is_ascii_lowercase()) {
            return None;
        }
        (label, close + 1)
    };
    let letter = label.len() == 1 && label.chars().all(|ch| ch.is_ascii_alphabetic());
    let roman = (1..=4).contains(&label.len()) && label.chars().all(|ch| "ivx".contains(ch));
    let number = rest.starts_with('(')
        && (1..=3).contains(&label.len())
        && label.chars().all(|ch| ch.is_ascii_digit());
    if !(letter || roman || number) {
        return None;
    }
    let after = &rest[marker_len..];
    let spaces = after.chars().take_while(|ch| *ch == ' ').count();
    if spaces == 0 || after.trim().is_empty() {
        return None;
    }
    let spaces = if spaces > 4 { 1 } else { spaces };
    Some(ItemInfo {
        marker: Marker::Label,
        indent: columns(&src[offset..marker_offset]),
        marker_width: marker_len + spaces,
        checkbox: None,
        inline_text: true,
        marker_offset,
        text_offset: marker_offset + marker_len + spaces,
    })
}

/// Whether a group of lines sets words in columns, as a table or a list
/// of names and values does: two lines whose text resumes at the same
/// column after a run of spaces. Two spaces after a full stop are a
/// sentence gap, not a column.
fn aligned(group: &[&str]) -> bool {
    let mut seen: Vec<usize> = Vec::new();
    for line in group {
        let here = gaps(line);
        if here.iter().any(|column| seen.contains(column)) {
            return true;
        }
        seen.extend(here);
    }
    false
}

/// The columns where a line's text resumes after a run of two or more
/// spaces inside it, leaving out two-space gaps after sentences.
fn gaps(line: &str) -> Vec<usize> {
    let line = line.trim_end();
    let text = line.trim_start();
    let lead = columns(&line[..line.len() - text.len()]);
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut j = 0;
    while j < chars.len() {
        if chars[j] != ' ' {
            j += 1;
            continue;
        }
        let start = j;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let run = j - start;
        let sentence = run == 2 && start > 0 && ".?!".contains(chars[start - 1]);
        if run >= 2 && !sentence && j < chars.len() {
            found.push(lead + j);
        }
    }
    found
}

fn fence(trimmed: &str) -> Option<&'static str> {
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

/// Lines that make their paragraph a drawing rather than prose: rules and
/// box edges, tables, and box-drawing or block characters.
fn drawn(trimmed: &str) -> bool {
    let mut chars = trimmed.chars().filter(|ch| *ch != ' ');
    let rule = match chars.next() {
        Some(first) if "*-=_~+#".contains(first) => {
            trimmed.chars().filter(|ch| *ch != ' ').count() >= 3 && chars.all(|ch| ch == first)
        }
        _ => false,
    };
    rule || trimmed.starts_with('|')
        || trimmed.starts_with("+-")
        || trimmed
            .chars()
            .any(|ch| ('\u{2500}'..='\u{259F}').contains(&ch))
}

/// A heading that plain text marks by how it is set out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeadingKind {
    /// A line with a rule of this character under it, and over it or not.
    Ruled(char, bool),
    Capitals,
    /// "1.2 Title", by how many numbers it has.
    Numbered(usize),
    /// A release or date, as in a file of changes.
    Release,
}

/// The heading at line `i`, if there is one: its kind, the line with its
/// title, and the line after it. `fresh` is whether a paragraph or section
/// could start here, and `after_blank` whether a blank line comes before.
fn heading_at(
    src: &str,
    lines: &[Line],
    i: usize,
    fresh: bool,
    after_blank: bool,
    sectioned: &[String],
) -> Option<(HeadingKind, usize, usize)> {
    let text = |j: usize| -> &str {
        lines
            .get(j)
            .map_or("", |line| src[line.start..line.end].trim_end())
    };
    let line = &lines[i];
    if !fresh || line.indent > 3 {
        return None;
    }
    let whole = text(i);
    if (line.indent == 0 || after_blank)
        && is_release(whole.trim_start())
        && !indented_text_follows_column(whole, lines, i)
    {
        let end = if underlines(text(i + 1), whole) {
            i + 2
        } else {
            i + 1
        };
        return Some((HeadingKind::Release, i, end));
    }
    if !after_blank {
        return None;
    }
    let titled = |title: &str| {
        let title = title.trim();
        !title.is_empty()
            && title.len() <= 100
            && title.contains(char::is_alphanumeric)
            && !title.contains('|')
            && !title.starts_with(['#', '>'])
            && gaps(title).is_empty()
            && item_info(title, 0).is_none_or(|info| matches!(info.marker, Marker::Number(..)))
    };
    // A rule over the title, and the same one under it.
    if rule(whole.trim()) && titled(text(i + 1)) && text(i + 2) == whole {
        let ch = whole.trim().chars().next()?;
        return Some((HeadingKind::Ruled(ch, true), i + 1, i + 3));
    }
    if !titled(whole) {
        return None;
    }
    if underlines(text(i + 1), whole) {
        let ch = text(i + 1).trim().chars().next()?;
        return Some((HeadingKind::Ruled(ch, false), i, i + 2));
    }
    let next = lines.get(i + 1).filter(|next| !next.blank);
    let alone = next.is_none();
    if line.indent > 0 {
        return None;
    }
    if (alone || next.is_some_and(|next| next.indent > 0)) && capitals(whole) {
        return Some((HeadingKind::Capitals, i, i + 1));
    }
    if alone {
        if let Some(number) = section_number(whole) {
            let parts = number.split('.').count();
            if parts > 1 || !sectioned.is_empty() {
                return Some((HeadingKind::Numbered(parts), i, i + 1));
            }
        }
    }
    None
}

/// Is this a release's line whose text runs on below it in a column of its
/// own, so that the line is the first of the entry and not its heading?
fn indented_text_follows_column(line: &str, lines: &[Line], i: usize) -> bool {
    let rest = gaps(line);
    lines
        .get(i + 1)
        .is_some_and(|next| !next.blank && next.indent >= 12 && rest.contains(&next.indent))
        && !versions::worded_date(line)
        && !versions::numeric_date().is_match(line)
}

pub(crate) fn is_release(line: &str) -> bool {
    versions::release(line).is_some() || versions::unreleased(line) || date_heading(line)
}

/// "2016-02-06  Gavin Smith  <x@example.com>", or a date alone or with a
/// few words: a log's heading, and not a sentence.
fn date_heading(line: &str) -> bool {
    versions::dated(line).is_some()
        && line.chars().count() <= 80
        && !line.ends_with(['.', ',', ';', '!', '?'])
}

/// The numbers of the sections with parts, such as "1" when there is a "1.1".
fn sectioned(src: &str, lines: &[Line]) -> Vec<String> {
    let mut found = Vec::new();
    for (j, line) in lines.iter().enumerate() {
        let blank = |j: usize| lines.get(j).is_none_or(|line| line.blank);
        if line.indent > 0 || !(j == 0 || blank(j - 1)) || !blank(j + 1) {
            continue;
        }
        let text = src[line.start..line.end].trim_end();
        if is_release(text) {
            continue;
        }
        if let Some((first, _)) = section_number(text).and_then(|number| number.split_once('.')) {
            found.push(first.to_owned());
        }
    }
    found
}

/// The number of a line such as "1.2. Title".
fn section_number(line: &str) -> Option<&str> {
    let (number, title) = line.split_once([' ', '\t'])?;
    let number = number.trim_end_matches('.');
    let title = title.trim();
    (number
        .split('.')
        .all(|part| (1..=2).contains(&part.len()) && part.chars().all(|ch| ch.is_ascii_digit()))
        && title.starts_with(|ch: char| ch.is_uppercase())
        && title.len() <= 70
        && !title.ends_with(['.', ',', ';', ':', '!', '?']))
    .then_some(number)
}

/// A heading in capitals, such as "SEE ALSO".
fn capitals(line: &str) -> bool {
    let letters = line.chars().filter(|ch| ch.is_alphabetic()).count();
    letters >= 3
        && line.chars().count() <= 60
        && line.starts_with(|ch: char| ch.is_uppercase())
        && !line.chars().any(char::is_lowercase)
        && !line.contains(['_', '=', '$', ';', '{', '<', '\\', '%', '@'])
        && !line.ends_with(['.', '!', '?', ',', '-'])
        // A lone word that is all capitals and digits may be a code.
        && !line.chars().any(|ch| ch.is_ascii_digit())
}

/// Is `under` a rule for the title above it?
fn underlines(under: &str, title: &str) -> bool {
    let under = under.trim();
    if !rule(under) || under.contains(' ') || title.trim().is_empty() {
        return false;
    }
    let (rule, title) = (under.chars().count(), title.trim().chars().count());
    rule.abs_diff(title) <= 2 || (under.starts_with('=') && rule > title)
}

/// A line of three or more of one punctuation mark.
pub(crate) fn rule(trimmed: &str) -> bool {
    let mut chars = trimmed.chars().filter(|ch| *ch != ' ');
    chars.next().is_some_and(|first| {
        "*-=_~+#^".contains(first)
            && trimmed.chars().filter(|ch| *ch != ' ').count() >= 3
            && chars.all(|ch| ch == first)
    })
}

fn heading_line(trimmed: &str) -> bool {
    let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
    (1..=6).contains(&hashes)
        && trimmed[hashes..]
            .chars()
            .next()
            .is_none_or(|ch| ch == ' ' || ch == '\t')
}

fn heading_level(trimmed: &str) -> usize {
    trimmed.chars().take_while(|ch| *ch == '#').count()
}

/// Fill in ranges and matching text once the tree is known.
fn finish(src: &str, blocks: &mut [Block], roots: &[usize]) {
    fn close(src: &str, blocks: &mut [Block], index: usize) -> usize {
        let children = blocks[index].children.clone();
        let mut end = blocks[index].own.end;
        for child in children {
            end = end.max(close(src, blocks, child));
        }
        blocks[index].range.end = end;
        match blocks[index].kind {
            Kind::Item => {
                let start = blocks[index]
                    .item
                    .as_ref()
                    .map_or(0, |info| info.text_offset);
                let own = blocks[index].own.clone();
                blocks[index].text = if start < own.end {
                    normalize(&src[start..own.end])
                } else {
                    String::new()
                };
            }
            Kind::Para => blocks[index].text = normalize(&src[blocks[index].own.clone()]),
            Kind::Heading(_) if blocks[index].text.is_empty() => {
                blocks[index].text = heading_text(&src[blocks[index].own.clone()]);
            }
            _ => {}
        }
        end
    }
    for &root in roots {
        close(src, blocks, root);
    }
    for index in 0..blocks.len() {
        if blocks[index].kind == Kind::List {
            // A list has no text of its own; it matches by its first item.
            blocks[index].own = blocks[index].range.start..blocks[index].range.start;
            blocks[index].text = blocks[index]
                .children
                .first()
                .map(|&child| blocks[child].text.clone())
                .unwrap_or_default();
        }
    }
}

/// What a reader takes from the file: its block structure and the words
/// of each block, for checking that a rewrap changed only line breaks.
pub(crate) fn semantics(src: &str) -> Vec<String> {
    let (blocks, roots) = parse(src);
    let mut found = Vec::new();
    let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|&root| (root, 0)).collect();
    while let Some((index, depth)) = stack.pop() {
        let block = &blocks[index];
        let detail = match block.kind {
            Kind::Other => src[block.range.clone()].to_owned(),
            Kind::Item => format!(
                "{:?} {:?} {}",
                block.item.as_ref().map(|info| info.marker),
                block.item.as_ref().and_then(|info| info.checkbox),
                block.text
            ),
            _ => block.text.clone(),
        };
        found.push(format!("{depth} {} {detail}", block.kind.name()));
        stack.extend(block.children.iter().rev().map(|&child| (child, depth + 1)));
    }
    found
}
