//! Markdown pipe tables: cells, column alignment and new rows.
use crate::display_width;

/// How a column's cells line up, from the colons of its delimiter cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    None,
    Left,
    Right,
    Center,
}

/// The cells of one table line, trimmed, with escapes such as \| kept.
/// A pipe escaped with a backslash belongs to its cell.
pub(crate) fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut found = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if ch == '|' && !escaped {
            found.push(cell.trim().to_owned());
            cell.clear();
            continue;
        }
        escaped = ch == '\\' && !escaped;
        cell.push(ch);
    }
    // A closing pipe leaves nothing after it.
    if !cell.trim().is_empty() || found.is_empty() {
        found.push(cell.trim().to_owned());
    }
    found
}

/// The leading whitespace of a table's first line, kept on every line.
pub(crate) fn indent(table: &str) -> &str {
    let first = table.lines().next().unwrap_or("");
    &first[..first.len() - first.trim_start().len()]
}

/// One row of cells as a table line: | a | b |, with pipes in a cell
/// escaped. Missing cells are left empty.
pub(crate) fn row_line(indent: &str, cells: &[String], columns: usize) -> String {
    let mut cells: Vec<String> = cells.iter().map(|cell| escape_pipes(cell)).collect();
    while cells.len() < columns {
        cells.push(String::new());
    }
    format!("{indent}| {} |\n", cells.join(" | "))
}

fn escape_pipes(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut escaped = false;
    for ch in cell.chars() {
        if ch == '|' && !escaped {
            out.push('\\');
        }
        escaped = ch == '\\' && !escaped;
        out.push(ch);
    }
    out
}

/// The table with its pipes lined up: every cell padded to its column's
/// width, by its alignment, and rows short of cells filled out. Cells past
/// the header's, which a renderer drops, follow unpadded. None when the
/// text is not a table.
pub(crate) fn align(table: &str) -> Option<String> {
    let indent = indent(table);
    let lines: Vec<&str> = table.lines().collect();
    if lines.len() < 2 {
        return None;
    }
    let head = cells(lines[0]);
    let aligns: Vec<Align> = cells(lines[1])
        .iter()
        .map(
            |cell| match (cell.starts_with(':'), cell.ends_with(':') && cell.len() > 1) {
                (true, true) => Align::Center,
                (true, false) => Align::Left,
                (false, true) => Align::Right,
                (false, false) => Align::None,
            },
        )
        .collect();
    let columns = head.len();
    if aligns.len() != columns {
        return None;
    }
    let mut rows = vec![head];
    rows.extend(lines[2..].iter().map(|line| cells(line)));
    for row in &mut rows {
        while row.len() < columns {
            row.push(String::new());
        }
    }
    let mut widths = vec![3; columns];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(display_width(cell));
        }
    }
    let render = |row: &[String]| {
        let mut parts: Vec<String> = row
            .iter()
            .zip(&widths)
            .zip(&aligns)
            .map(|((cell, &width), &align)| {
                let room = width - display_width(cell).min(width);
                let (before, after) = match align {
                    Align::Right => (room, 0),
                    Align::Center => (room / 2, room - room / 2),
                    Align::None | Align::Left => (0, room),
                };
                format!("{}{cell}{}", " ".repeat(before), " ".repeat(after))
            })
            .collect();
        parts.extend(row[columns..].iter().cloned());
        format!("{indent}| {} |\n", parts.join(" | "))
    };
    let delimiter: Vec<String> = widths
        .iter()
        .zip(&aligns)
        .map(|(&width, &align)| match align {
            Align::None => "-".repeat(width + 2),
            Align::Left => format!(":{}", "-".repeat(width + 1)),
            Align::Right => format!("{}:", "-".repeat(width + 1)),
            Align::Center => format!(":{}:", "-".repeat(width)),
        })
        .collect();
    let mut out = render(&rows[0]);
    out.push_str(&format!("{indent}|{}|\n", delimiter.join("|")));
    for row in &rows[1..] {
        out.push_str(&render(row));
    }
    if !table.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_keep_escaped_pipes() {
        assert_eq!(cells("| a | b \\| c |"), ["a", "b \\| c"]);
        assert_eq!(cells("a|b"), ["a", "b"]);
        assert_eq!(cells("| a | |"), ["a", ""]);
    }

    #[test]
    fn align_pads_by_column_alignment() {
        let table = "|a|bb|c|\n|:-|-:|:-:|\n|xxxx|y|zzzzz|\n|1|\n";
        assert_eq!(
            align(table).unwrap(),
            "| a    |  bb |   c   |\n|:-----|----:|:-----:|\n| xxxx |   y | zzzzz |\n| 1    |     |       |\n"
        );
    }
}
