//! Markdown tables of contents and table rows: inserting, rebuilding and lining them up.

use super::*;

/// Empty table of contents markers placed as composed content would be;
/// the list is filled in when the change is written.
pub(super) fn toc_insert(
    doc: &Doc,
    target: &Target,
    action: Action,
    levels: (usize, usize),
) -> Result<Splice, String> {
    let markers = format!("{}\n{}\n", toc::marker(levels), toc::CLOSING);
    region_insert(doc, target, action, markers, "--toc")
}

/// A marked region, such as a table of contents or an include, placed as
/// composed content would be: `option` names the content for errors.
pub(super) fn region_insert(
    doc: &Doc,
    target: &Target,
    action: Action,
    markers: String,
    option: &str,
) -> Result<Splice, String> {
    let range = match target {
        Target::Block(index) => doc.blocks[*index].range.clone(),
        Target::Lines(spans) => spans[0].clone(),
    };
    Ok(match (target, action) {
        (_, Action::Replace) => Splice {
            range,
            text: markers,
        },
        (_, Action::Before) => insert(range.start, format!("{markers}\n")),
        // The start of the file, which --lines 0 names.
        (_, Action::After) if range.end == 0 && doc.src.is_empty() => insert(0, markers),
        (_, Action::After) if range.end == 0 => insert(0, format!("{markers}\n")),
        (_, Action::After) => insert(range.end, format!("\n{markers}")),
        (Target::Block(index), Action::Append)
            if matches!(doc.blocks[*index].kind, Kind::Heading(_)) =>
        {
            let block = &doc.blocks[*index];
            let end = block
                .children
                .iter()
                .copied()
                .take_while(|&child| !matches!(doc.blocks[child].kind, Kind::Heading(_)))
                .last()
                .map_or(block.own.end, |child| doc.blocks[child].range.end);
            insert(end, format!("\n{markers}"))
        }
        _ => return Err(format!("--append {option} takes a heading")),
    })
}

/// Each table of contents rebuilt from the headings after it, where it
/// has fallen out of date.
pub(super) fn toc_splices(doc: &Doc) -> Vec<Splice> {
    if doc.format != DocFormat::Markdown || doc.plain {
        return Vec::new();
    }
    let regions = toc::regions(&doc.src);
    if regions.is_empty() {
        return Vec::new();
    }
    let headings = headings(doc);
    let bullet = doc
        .all_blocks()
        .into_iter()
        .find_map(|index| match doc.blocks[index].item.as_ref()?.marker {
            Marker::Bullet(ch) => Some(ch),
            _ => None,
        })
        .unwrap_or('-');
    regions
        .iter()
        .filter_map(|region| {
            let (low, high) = region.levels;
            let entries: Vec<(usize, String, String)> = headings
                .iter()
                .filter(|(start, level, ..)| *start >= region.end && (low..=high).contains(level))
                .map(|(_, level, text, anchor)| (*level, text.clone(), anchor.clone()))
                .collect();
            let list = toc::list(&entries, bullet);
            let body = if list.is_empty() {
                "\n".to_owned()
            } else {
                format!("\n{list}\n")
            };
            (doc.src[region.body..region.end] != body).then_some(Splice {
                range: region.body..region.end,
                text: body,
            })
        })
        .collect()
}

/// The tables with a line on the given lines (1-based, inclusive).
pub(super) fn tables_touching(doc: &Doc, ranges: &[(usize, usize)]) -> Vec<usize> {
    if doc.format != DocFormat::Markdown {
        return Vec::new();
    }
    doc.all_blocks()
        .into_iter()
        .filter(|&index| {
            let block = &doc.blocks[index];
            let first = doc.line_of(block.range.start);
            let last = doc.line_of(block.range.end.saturating_sub(1).max(block.range.start));
            block.kind == Kind::Table && ranges.iter().any(|&(a, b)| first <= b && last >= a)
        })
        .collect()
}

/// The tables inside a block, or the table a row belongs to.
pub(super) fn tables_within(doc: &Doc, index: usize) -> Vec<usize> {
    if doc.blocks[index].kind == Kind::Row {
        return parent_of(doc, index).into_iter().collect();
    }
    let mut found = Vec::new();
    let mut stack = vec![index];
    while let Some(block) = stack.pop() {
        if doc.blocks[block].kind == Kind::Table {
            found.push(block);
        }
        stack.extend(doc.blocks[block].children.iter().copied());
    }
    found
}

/// Line up the pipes of each table. A table the renderer would read
/// differently once aligned is left alone and reported.
pub(super) fn table_aligns(doc: &Doc, tables: &[usize]) -> Vec<Splice> {
    // Text copied from another file keeps the layout it has there.
    let copies = crate::document::include::regions(&doc.src);
    let candidates: Vec<Splice> = tables
        .iter()
        .filter(|&&index| {
            let start = doc.blocks[index].range.start;
            !copies.iter().any(|copy| copy.body.contains(&start))
        })
        .filter_map(|&index| {
            let range = doc.blocks[index].range.clone();
            let text = tables::align(&doc.src[range.clone()])?;
            (text != doc.src[range.clone()]).then_some(Splice { range, text })
        })
        .collect();
    if candidates.is_empty() {
        return candidates;
    }
    // Check them all at once, and one by one only when that fails, so a
    // file of many tables is rendered twice rather than once per table.
    let before = markdown::normalized_html(&doc.src);
    if markdown::normalized_html(&apply(&doc.src, &candidates)) == before {
        return candidates;
    }
    let mut splices = Vec::new();
    for splice in candidates {
        if markdown::normalized_html(&apply(&doc.src, std::slice::from_ref(&splice))) == before {
            splices.push(splice);
        } else {
            eprintln!(
                "cli-compose-text: left the table at line {} alone: lining it up would change how it renders",
                doc.line_of(splice.range.start)
            );
        }
    }
    splices
}

/// A table row from --table-row or --table-rows, put before, after or in
/// place of a row, or at the end of a table.
pub(super) fn row_splice(
    doc: &Doc,
    index: usize,
    action: Action,
    compose_args: &[OsString],
) -> Result<Splice, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut args = compose_args.iter();
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (arg.into_owned(), None),
        };
        let mut value = || -> Result<String, String> {
            match &inline {
                Some(value) => Ok(value.clone()),
                None => args
                    .next()
                    .map(|value| value.to_string_lossy().into_owned())
                    .ok_or_else(|| format!("{name} requires CELLS")),
            }
        };
        match name.as_str() {
            "--table-row" | "--tr" | "--compose-table-row" | "--compose-tr" => {
                rows.push(crate::parse_table_cells(&value()?));
            }
            "--table-rows" | "--compose-table-rows" => {
                rows.extend(crate::parse_table_rows(&value()?));
            }
            _ => {
                return Err(format!(
                    "a table row is written with --table-row 'A,B,C' or --table-rows 'A,B;C,D', not {name}"
                ))
            }
        }
    }
    if rows.is_empty() {
        return Err("this action needs a row: --table-row 'A,B,C'".into());
    }
    let table = match doc.blocks[index].kind {
        Kind::Row => parent_of(doc, index).expect("a row is in a table"),
        _ => index,
    };
    let table_src = &doc.src[doc.blocks[table].range.clone()];
    let columns = tables::cells(table_src.lines().next().unwrap_or("")).len();
    if let Some(row) = rows.iter().find(|row| row.len() > columns) {
        return Err(format!(
            "the row has {} cells, but the table has {columns} columns",
            row.len()
        ));
    }
    let indent = tables::indent(table_src);
    let mut text: String = rows
        .iter()
        .map(|row| tables::row_line(indent, row, columns))
        .collect();
    let range = doc.blocks[index].range.clone();
    // A table at the very end of a file may lack its last newline.
    let needs_newline = !doc.src[..range.end].ends_with('\n');
    Ok(match action {
        Action::Replace => {
            if needs_newline {
                text.pop();
            }
            Splice { range, text }
        }
        Action::Before => insert(range.start, text),
        _ if needs_newline => {
            text.pop();
            insert(range.end, format!("\n{text}"))
        }
        _ => insert(range.end, text),
    })
}
