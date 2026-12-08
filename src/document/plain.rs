//! Plain text block model: paragraphs and lists, read line by line.
//!
//! Plain files such as Perl's Changes put list markers at any indent, with
//! continuation lines under the item text. Markdown reads four spaces of
//! indent as code or as part of the paragraph above, so plain text gets its
//! own reader. It keeps the composer's markdown-like output editable too:
//! "#" headings, fenced code and markers at the margin mean the same thing.
use std::ops::Range;

use super::markdown::{columns, heading_text, item_info};
use super::{normalize, Block, Kind, Marker};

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
        if after_blank || running.is_none() {
            let group_end = (i..lines.len())
                .find(|&j| lines[j].blank)
                .unwrap_or(lines.len());
            if (i..group_end).any(|j| drawn(src[lines[j].start..lines[j].end].trim())) {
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
        let info = item_info(src, line.start).filter(|info| {
            // An ordered marker only interrupts prose when it starts a list
            // at 1 or continues an open one, as in markdown.
            let in_prose = running.is_some_and(|index| b.blocks[index].kind == Kind::Para);
            !matches!(info.marker, Marker::Number(number, _) if in_prose && number != 1 && b.frames.is_empty())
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
            Kind::Heading(_) => blocks[index].text = heading_text(&src[blocks[index].own.clone()]),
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
