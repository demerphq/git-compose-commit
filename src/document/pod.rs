//! POD block model.
//!
//! POD is a sequence of paragraphs separated by blank lines. A paragraph
//! starting with `=` is a command, one starting with whitespace is verbatim,
//! and the rest are ordinary text. As in Pod::Simple and perl itself, POD
//! runs from a command at the start of a line to the next line starting with
//! `=cut`, in .pod files as well as Perl source.
use super::{normalize, Block, ItemInfo, Kind, Marker};

/// A paragraph: its byte range over whole lines and its first line.
struct Paragraph {
    start: usize,
    end: usize,
}

fn paragraphs(src: &str) -> Vec<Paragraph> {
    let mut found = Vec::new();
    let mut in_pod = false;
    let mut current: Option<Paragraph> = None;
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let blank = line.trim().is_empty();
        if !in_pod {
            if starts_command(line) {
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
        // A =cut line ends POD even inside a paragraph, so it is a
        // paragraph of its own and what follows it is not POD.
        let cut = line.starts_with("=cut");
        if cut {
            found.extend(current.take());
        }
        match current.as_mut() {
            Some(paragraph) => paragraph.end = offset,
            None => {
                current = Some(Paragraph { start, end: offset });
            }
        }
        if cut {
            found.extend(current.take());
            in_pod = false;
        }
    }
    if let Some(paragraph) = current {
        found.push(paragraph);
    }
    found
}

/// What a POD formatter sees in `src`, read independently of the block
/// model so reflow can check its own result. Following Pod::Simple, a
/// command starts only after a blank line, and a line starting with `=cut`
/// leaves POD anywhere, in any file. Outside POD every line counts exactly;
/// inside, ordinary paragraphs and commands compare with whitespace
/// collapsed, and verbatim paragraphs exactly.
/// Does `line` start a command paragraph or a POD region? Pod::Simple
/// wants a letter, then letters or digits, then whitespace or the line end.
fn starts_command(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('=') else {
        return false;
    };
    if !rest.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
        return false;
    }
    let name_end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    rest[name_end..].is_empty() || rest[name_end..].starts_with(char::is_whitespace)
}

/// What a POD formatter sees in `src`, read independently of the block
/// model so reflow can check its own result. It follows Pod::Simple: POD
/// starts at a command, a command starts only after a blank line, and a line
/// starting with `=cut` leaves POD anywhere. `=end` closes a `=begin` only
/// when it is innermost, as Pod::Simple's stack does, so in broken POD a
/// region can run on. Code, commands, verbatim text and data must match
/// exactly; ordinary text compares with whitespace collapsed.
pub(crate) fn semantics(src: &str) -> Vec<String> {
    enum Open {
        Over,
        Begin(String),
    }
    let mut tokens = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut in_pod = false;
    let flush = |paragraph: &mut Vec<&str>, stack: &mut Vec<Open>| -> Option<String> {
        let first = *paragraph.first()?;
        let text = paragraph.concat();
        let token = if first.starts_with('=') {
            match command_name(first).unwrap_or("") {
                "over" => stack.push(Open::Over),
                "back" => {
                    if matches!(stack.last(), Some(Open::Over)) {
                        stack.pop();
                    }
                }
                "begin" => stack.push(Open::Begin(region(&text))),
                "end" => {
                    if matches!(stack.last(), Some(Open::Begin(name)) if *name == region(&text)) {
                        stack.pop();
                    }
                }
                _ => {}
            }
            format!("command {text}")
        } else if first.starts_with([' ', '\t']) {
            format!("verbatim {text}")
        } else if stack
            .iter()
            .any(|open| matches!(open, Open::Begin(name) if !name.starts_with(':')))
        {
            format!("data {text}")
        } else {
            format!("text {}", normalize(&text))
        };
        paragraph.clear();
        Some(token)
    };
    for line in src.split_inclusive('\n') {
        if !in_pod {
            if !starts_command(line) {
                tokens.push(format!("code {line}"));
                continue;
            }
            in_pod = true;
        }
        if line.trim().is_empty() {
            tokens.extend(flush(&mut paragraph, &mut stack));
            continue;
        }
        if line.starts_with("=cut") {
            tokens.extend(flush(&mut paragraph, &mut stack));
            tokens.push(format!("cut {line}"));
            in_pod = false;
            continue;
        }
        paragraph.push(line);
    }
    tokens.extend(flush(&mut paragraph, &mut stack));
    tokens
}

/// The format name of a =begin or =end command.
fn region(text: &str) -> String {
    command_text(text)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned()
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

pub(crate) fn parse(src: &str) -> (Vec<Block>, Vec<usize>) {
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
    for paragraph in paragraphs(src) {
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
                block.text = normalize(text);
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
