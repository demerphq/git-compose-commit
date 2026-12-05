//! POD block model.
//!
//! POD is a sequence of paragraphs separated by blank lines. A paragraph
//! starting with `=` is a command, one starting with whitespace is verbatim,
//! and the rest are ordinary text. In Perl source, POD runs from a command
//! at the start of a line to the next `=cut`.
use super::{normalize, Block, ItemInfo, Kind, Marker};

/// A paragraph: its byte range over whole lines and its first line.
struct Paragraph {
    start: usize,
    end: usize,
}

fn paragraphs(src: &str, embedded: bool) -> Vec<Paragraph> {
    let mut found = Vec::new();
    let mut in_pod = !embedded;
    let mut current: Option<Paragraph> = None;
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let blank = line.trim().is_empty();
        if !in_pod {
            if line.starts_with('=') && line[1..].starts_with(|ch: char| ch.is_ascii_alphabetic()) {
                in_pod = true;
            } else {
                continue;
            }
        }
        if blank {
            if let Some(paragraph) = current.take() {
                found.push(paragraph);
            }
            continue;
        }
        match current.as_mut() {
            Some(paragraph) => paragraph.end = offset,
            None => {
                current = Some(Paragraph { start, end: offset });
            }
        }
        // =cut ends the POD region; in a .pod file the rest is still read.
        if embedded && current.as_ref().is_some_and(|p| p.start == start) && is_command(line, "cut")
        {
            found.push(current.take().expect("just set"));
            in_pod = false;
        }
    }
    if let Some(paragraph) = current {
        found.push(paragraph);
    }
    found
}

fn is_command(line: &str, name: &str) -> bool {
    line.strip_prefix('=')
        .and_then(|rest| rest.strip_prefix(name))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

fn command_name(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('=')?;
    let end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

fn command_text(text: &str) -> &str {
    let name_len = command_name(text).map_or(0, str::len) + 1;
    text[name_len.min(text.len())..].trim()
}

/// Split an =item label into its marker and any text after it.
fn item_marker(label: &str) -> (Marker, &str) {
    if label == "*" || label.starts_with("* ") {
        return (Marker::Bullet('*'), label[1..].trim());
    }
    let digits = label.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let rest = &label[digits..];
        let number = label[..digits].parse().unwrap_or(1);
        if rest.is_empty() {
            return (Marker::Number(number, ' '), "");
        }
        if let Some(text) = rest.strip_prefix('.') {
            if text.is_empty() || text.starts_with(' ') {
                return (Marker::Number(number, '.'), text.trim());
            }
        }
    }
    (Marker::Definition, label)
}

pub(crate) fn parse(src: &str, embedded: bool) -> (Vec<Block>, Vec<usize>) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut flat = Vec::new();
    // Open lists and items, innermost last.
    let mut open: Vec<usize> = Vec::new();
    // Indent of each open =over, for podcheck's verbatim width rule.
    let mut over_indents: Vec<usize> = Vec::new();
    let mut in_begin: Option<(String, usize)> = None;
    let attach = |blocks: &mut Vec<Block>, flat: &mut Vec<usize>, open: &[usize], block: Block| {
        let index = blocks.len();
        blocks.push(block);
        match open.last() {
            Some(&parent) => blocks[parent].children.push(index),
            None => flat.push(index),
        }
        index
    };
    // Extend every open block to cover a paragraph that ends at `end`.
    let extend = |blocks: &mut Vec<Block>, open: &[usize], end: usize| {
        for &index in open {
            blocks[index].range.end = blocks[index].range.end.max(end);
        }
    };
    for paragraph in paragraphs(src, embedded) {
        let range = paragraph.start..paragraph.end;
        let text = &src[range.clone()];
        if let Some((name, start)) = &in_begin {
            if is_command(text, "end") && command_text(text).split_whitespace().next() == Some(name)
            {
                let block = Block::new(Kind::Other, *start..range.end);
                attach(&mut blocks, &mut flat, &open, block);
                extend(&mut blocks, &open, range.end);
                in_begin = None;
            }
            continue;
        }
        match command_name(text) {
            Some("head1" | "head2" | "head3" | "head4" | "head5" | "head6") => {
                // A heading closes any list left open.
                open.clear();
                over_indents.clear();
                let level = text.as_bytes()[5] as usize - b'0' as usize;
                let mut block = Block::new(Kind::Heading(level), range);
                block.text = normalize(command_text(text));
                attach(&mut blocks, &mut flat, &open, block);
            }
            Some("over") => {
                // An =over directly in a list belongs to its last item.
                let indent = command_text(text).parse::<usize>().unwrap_or(4);
                let block = Block::new(Kind::List, range.clone());
                let index = attach(&mut blocks, &mut flat, &open, block);
                extend(&mut blocks, &open, range.end);
                open.push(index);
                over_indents.push(indent);
            }
            Some("item") => {
                if open
                    .last()
                    .is_some_and(|&top| blocks[top].kind == Kind::Item)
                {
                    open.pop();
                }
                if !open
                    .last()
                    .is_some_and(|&top| blocks[top].kind == Kind::List)
                {
                    // An =item outside =over: treat it as ordinary text.
                    let mut block = Block::new(Kind::Other, range);
                    block.text = normalize(text);
                    attach(&mut blocks, &mut flat, &open, block);
                    continue;
                }
                let label = command_text(text);
                let (marker, inline) = item_marker(label);
                let mut block = Block::new(Kind::Item, range.clone());
                block.text = normalize(inline);
                block.item = Some(ItemInfo {
                    marker,
                    indent: 0,
                    marker_width: 0,
                    checkbox: None,
                    inline_text: !inline.is_empty(),
                    marker_offset: range.start,
                    text_offset: range.start,
                });
                let index = attach(&mut blocks, &mut flat, &open, block);
                extend(&mut blocks, &open, range.end);
                open.push(index);
            }
            Some("back") => {
                if open
                    .last()
                    .is_some_and(|&top| blocks[top].kind == Kind::Item)
                {
                    open.pop();
                }
                extend(&mut blocks, &open, range.end);
                if open
                    .last()
                    .is_some_and(|&top| blocks[top].kind == Kind::List)
                {
                    open.pop();
                    over_indents.pop();
                }
            }
            Some("begin") => {
                let name = command_text(text)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_owned();
                in_begin = Some((name, range.start));
            }
            Some(_) => {
                // =pod, =cut, =encoding, =for and unknown commands.
                if !(is_command(text, "pod")
                    || is_command(text, "cut")
                    || is_command(text, "encoding"))
                {
                    attach(
                        &mut blocks,
                        &mut flat,
                        &open,
                        Block::new(Kind::Other, range.clone()),
                    );
                }
                extend(&mut blocks, &open, range.end);
            }
            None if text.starts_with([' ', '\t']) => {
                let mut block = Block::new(Kind::Other, range.clone());
                block.verbatim = true;
                block.over_indent = over_indents.iter().sum();
                attach(&mut blocks, &mut flat, &open, block);
                extend(&mut blocks, &open, range.end);
            }
            None => {
                let mut block = Block::new(Kind::Para, range.clone());
                block.text = normalize(text);
                let index = attach(&mut blocks, &mut flat, &open, block);
                extend(&mut blocks, &open, range.end);
                // The first paragraph of an item without inline text holds
                // the item's text.
                if let Some(&top) = open.last() {
                    let item = &blocks[top];
                    if item.kind == Kind::Item
                        && item.children.len() == 1
                        && !item.item.as_ref().is_some_and(|info| info.inline_text)
                    {
                        let own = blocks[index].range.clone();
                        let own_text = blocks[index].text.clone();
                        blocks[top].own = own;
                        blocks[top].text = own_text;
                    }
                }
            }
        }
    }
    for index in 0..blocks.len() {
        if blocks[index].kind == Kind::List {
            blocks[index].loose = true;
            blocks[index].text = blocks[index]
                .children
                .first()
                .map(|&child| blocks[child].text.clone())
                .unwrap_or_default();
        }
        // An item with neither inline text nor a paragraph has no own text.
        if blocks[index].kind == Kind::Item
            && blocks[index].text.is_empty()
            && !blocks[index]
                .item
                .as_ref()
                .is_some_and(|info| info.inline_text)
        {
            let start = blocks[index].range.start;
            blocks[index].own = start..start;
        }
    }
    (blocks, flat)
}
