//! Renumbering lists and rewriting their markers.

use super::*;

/// The lists with an item on the given lines (1-based, inclusive).
pub(super) fn lists_touching(doc: &Doc, ranges: &[(usize, usize)]) -> Vec<usize> {
    doc.all_blocks()
        .into_iter()
        .filter(|&index| {
            let block = &doc.blocks[index];
            block.kind == Kind::List
                && block.children.iter().any(|&item| {
                    let own = &doc.blocks[item].own;
                    let first = doc.line_of(own.start);
                    let last = doc.line_of(own.end.saturating_sub(1).max(own.start));
                    ranges.iter().any(|&(a, b)| first <= b && last >= a)
                })
        })
        .collect()
}

/// The lists inside a block, or the list an item belongs to.
pub(super) fn lists_within(doc: &Doc, index: usize) -> Vec<usize> {
    if doc.blocks[index].kind == Kind::Item {
        return parent_of(doc, index).into_iter().collect();
    }
    let mut found = Vec::new();
    let mut stack = vec![index];
    while let Some(block) = stack.pop() {
        if doc.blocks[block].kind == Kind::List {
            found.push(block);
        }
        stack.extend(doc.blocks[block].children.iter().copied());
    }
    found
}

/// Number the items of each ordered list in turn from its first item's
/// number, or label for "a)" and "(iv)" lists. When a marker grows or
/// shrinks, as "9." to "10." does, the spaces after it make up the
/// difference if they can; otherwise the item's other lines move with its
/// text, nested lists included.
pub(super) fn renumber_splices(doc: &Doc, lists: &[usize]) -> Vec<Splice> {
    // Renumbering skips what it cannot number rather than failing.
    marker_splices(doc, lists, Markers::Renumber, None).unwrap_or_default()
}

/// What to write for each item's marker.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Markers {
    /// Number in turn from the first item's number or label.
    Renumber,
    /// Bullets with this character.
    Bullets(char),
    /// Numbers from 1 with this delimiter.
    Numbers(char),
}

/// The number a list's items count from: its first item's number, or the
/// place of its first label, as 3 for c). None for a bulleted list.
pub(super) fn list_start(doc: &Doc, list: usize) -> Option<usize> {
    let first = *doc.blocks[list]
        .children
        .iter()
        .find(|&&child| doc.blocks[child].kind == Kind::Item)?;
    match doc.blocks[first].item.as_ref()?.marker {
        Marker::Number(number, _) => Some(number),
        Marker::Label => item_label(doc, first).map(|(_, n)| n),
        _ => None,
    }
}

/// Rewrite the markers of each list's items. `starts`, one for each list,
/// overrides the number a renumbered list counts from.
pub(super) fn marker_splices(
    doc: &Doc,
    lists: &[usize],
    mode: Markers,
    starts: Option<&[Option<usize>]>,
) -> Result<Vec<Splice>, String> {
    let mut splices = Vec::new();
    // Column shifts, by the offset of the line they apply to.
    let mut shifts: std::collections::BTreeMap<usize, isize> = Default::default();
    for (list_number, &list) in lists.iter().enumerate() {
        let given = starts.and_then(|starts| starts[list_number]);
        let items: Vec<usize> = doc.blocks[list]
            .children
            .iter()
            .copied()
            .filter(|&child| doc.blocks[child].kind == Kind::Item)
            .collect();
        let Some(&first) = items.first() else {
            continue;
        };
        let label = item_label(doc, first);
        let (start, delimiter) = match (
            mode,
            doc.blocks[first].item.as_ref().map(|info| info.marker),
        ) {
            (Markers::Numbers(delimiter), _) => (1, delimiter),
            (Markers::Bullets(_), _) => (1, '.'),
            (_, Some(Marker::Number(number, delimiter))) => (number, delimiter),
            (_, Some(Marker::Label)) if label.is_some() => (label.map_or(1, |(_, n)| n), '.'),
            _ => continue,
        };
        let start = given.unwrap_or(start);
        for (position, &item) in items.iter().enumerate() {
            let info = doc.blocks[item].item.as_ref().expect("an item");
            if doc.format == DocFormat::Pod {
                // "=item 3.", "=item 3" or "=item *": only the marker changes.
                let after = info.marker_offset + "=item".len();
                let rest = &doc.src[after..];
                let at = after + rest.len() - rest.trim_start_matches([' ', '\t']).len();
                let token = match info.marker {
                    Marker::Bullet(_) => 1,
                    Marker::Number(..) => {
                        let digits = doc.src[at..]
                            .chars()
                            .take_while(char::is_ascii_digit)
                            .count();
                        let dot = usize::from(
                            mode != Markers::Renumber && doc.src[at + digits..].starts_with('.'),
                        );
                        digits + dot
                    }
                    // A labelled item among numbered ones is left as it is.
                    _ if mode == Markers::Renumber => continue,
                    _ => {
                        return Err(format!(
                            "line {}: =item {} is a label, not a bullet or a number",
                            doc.line_of(info.marker_offset),
                            doc.src[at..].lines().next().unwrap_or("").trim()
                        ))
                    }
                };
                let wanted = match mode {
                    Markers::Bullets(_) => "*".to_owned(),
                    Markers::Numbers(_) => format!("{}.", position + 1),
                    Markers::Renumber => (start + position).to_string(),
                };
                if token > 0 && doc.src[at..at + token] != wanted {
                    splices.push(Splice {
                        range: at..at + token,
                        text: wanted,
                    });
                }
                continue;
            }
            // The marker, then the spaces before the text or checkbox.
            let region = &doc.src[info.marker_offset..info.text_offset];
            let token = region.find([' ', '\t']).unwrap_or(region.len());
            let current = &region[..token];
            let wanted = match (mode, label) {
                (Markers::Bullets(ch), _) => ch.to_string(),
                (Markers::Renumber, Some((style, _))) => match style.render(start + position) {
                    Some(text) => text,
                    None => break,
                },
                _ => format!("{}{delimiter}", start + position),
            };
            if wanted == current {
                continue;
            }
            let spaces = region[token..].len() - region[token..].trim_start_matches(' ').len();
            let grow = wanted.len() as isize - current.len() as isize;
            let (kept, shift) = if grow > 0 && spaces as isize > grow {
                (spaces - grow as usize, 0)
            } else {
                (spaces, grow)
            };
            // A checkbox after the spaces stays as it is.
            splices.push(Splice {
                range: info.marker_offset..info.marker_offset + token + spaces,
                text: format!("{wanted}{}", " ".repeat(kept)),
            });
            if shift == 0 {
                continue;
            }
            let line_start = doc.src[..info.marker_offset]
                .rfind('\n')
                .map_or(0, |i| i + 1);
            let column = display_width(&doc.src[line_start..info.text_offset]);
            let indent_of = |offset: usize| {
                let line = &doc.src[offset..];
                display_width(&line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
            };
            // The item's own wrapped lines under its text, and each block
            // nested under its text, move as a whole; a block nested left
            // of the text stays where it is.
            let mut moved: Vec<Range<usize>> = Vec::new();
            let own = doc.blocks[item].own.clone();
            if let Some(next) = doc.src[own.clone()].find('\n') {
                moved.push(own.start + next + 1..own.end);
            }
            for &child in &doc.blocks[item].children {
                let range = doc.blocks[child].range.clone();
                let start = doc.src[..range.start].rfind('\n').map_or(0, |i| i + 1);
                if indent_of(start) >= column {
                    moved.push(start..range.end);
                }
            }
            for range in moved {
                let mut offset = range.start;
                while offset < range.end {
                    let end = doc.src[offset..]
                        .find('\n')
                        .map_or(doc.src.len(), |i| offset + i + 1);
                    if !doc.src[offset..end].trim().is_empty() {
                        *shifts.entry(offset).or_default() += shift;
                    }
                    offset = end;
                }
            }
        }
    }
    for (offset, shift) in shifts {
        let line = &doc.src[offset..];
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let width = display_width(&line[..lead]) as isize + shift;
        splices.push(Splice {
            range: offset..offset + lead,
            text: " ".repeat(width.max(0) as usize),
        });
    }
    splices.sort_by_key(|splice| splice.range.start);
    Ok(splices)
}

/// Rewrap with `splices` made first: the rewraps, found in the renumbered
/// text, are mapped back line for line, since renumbering moves no line.
pub(super) fn after_renumbering(
    doc: &Doc,
    renumbered: &Doc,
    rewraps: Vec<Splice>,
    mut splices: Vec<Splice>,
) -> Vec<Splice> {
    let starts = |src: &str| -> Vec<usize> {
        std::iter::once(0)
            .chain(src.match_indices('\n').map(|(i, _)| i + 1))
            .collect()
    };
    let old = starts(&doc.src);
    let new = starts(&renumbered.src);
    let mut mapped = Vec::new();
    for splice in rewraps {
        let first = renumbered.line_of(splice.range.start) - 1;
        let last =
            renumbered.line_of(splice.range.end.saturating_sub(1).max(splice.range.start)) - 1;
        let line_end = |starts: &[usize], src: &str, line: usize| {
            starts.get(line + 1).copied().unwrap_or(src.len())
        };
        let text = format!(
            "{}{}{}",
            &renumbered.src[new[first]..splice.range.start],
            splice.text,
            &renumbered.src[splice.range.end..line_end(&new, &renumbered.src, last)]
        );
        mapped.push((
            first,
            last,
            Splice {
                range: old[first]..line_end(&old, &doc.src, last),
                text,
            },
        ));
    }
    splices.retain(|splice| {
        let line = doc.line_of(splice.range.start) - 1;
        !mapped
            .iter()
            .any(|&(first, last, _)| first <= line && line <= last)
    });
    splices.extend(mapped.into_iter().map(|(_, _, splice)| splice));
    splices.sort_by_key(|splice| splice.range.start);
    splices
}
