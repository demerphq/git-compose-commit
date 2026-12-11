//! The extract subcommand: print a document's code blocks, so a test suite
//! can run its examples.

use super::*;
use crate::document::include::dedent;

/// A code block's contents and where they came from.
struct Code {
    file: String,
    /// The line of the first line of code, so a line of it can be traced
    /// back to the document.
    line: usize,
    /// The info string's first word, such as perl in "perl,ignore".
    lang: Option<String>,
    /// The whole info string, for flags such as rustdoc's ignore.
    info: String,
    text: String,
}

pub(super) fn extract(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut files = Vec::new();
    let mut selector = None;
    let mut lang = None;
    let mut json = false;
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, false)? {
            continue;
        }
        let mut value = |name: &str| -> Result<Option<String>, String> {
            if arg == name {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("{name} requires a value"))?;
                return Ok(Some(text(value, name)?));
            }
            Ok(arg
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('='))
                .map(str::to_owned))
        };
        if let Some(value) = value("--at")? {
            if selector.replace(value).is_some() {
                return Err("--at may only be given once".into());
            }
        } else if let Some(value) = value("--lang")? {
            if lang.replace(value).is_some() {
                return Err("--lang may only be given once".into());
            }
        } else if arg == "--json" {
            json = true;
        } else if arg.starts_with('-') && arg != "-" {
            return Err(format!("unknown extract option '{arg}'"));
        } else {
            files.push(arg);
        }
    }
    if files.is_empty() {
        return Err("extract requires at least one FILE".into());
    }
    if selector.is_some() && files.len() > 1 {
        return Err("--at takes a single file".into());
    }
    let mut found = Vec::new();
    for file in &files {
        let loaded = Loaded::read(file, common.format, true)?;
        if loaded.code || loaded.plain {
            return Err(format!(
                "extract works on markdown and POD, and {file} is neither"
            ));
        }
        let doc = loaded.doc();
        let scope = match &selector {
            Some(selector) => {
                let index = doc.resolve(selector)?;
                doc.blocks[index].range.clone()
            }
            None => 0..doc.src.len(),
        };
        let blocks = match doc.format {
            DocFormat::Markdown => markdown_code(&doc, file),
            // POD code has no language, so --lang passes over it.
            DocFormat::Pod => pod_code(&doc, file),
        };
        found.extend(
            blocks
                .into_iter()
                .filter(|(start, _)| scope.contains(start))
                .map(|(_, code)| code)
                .filter(|code| {
                    lang.as_deref().is_none_or(|lang| {
                        code.lang
                            .as_deref()
                            .is_some_and(|have| have.eq_ignore_ascii_case(lang))
                    })
                }),
        );
    }
    let output = if json {
        let objects: Vec<String> = found.iter().map(json_object).collect();
        if objects.is_empty() {
            "[]\n".to_owned()
        } else {
            format!("[\n  {}\n]\n", objects.join(",\n  "))
        }
    } else {
        found
            .iter()
            .map(|code| code.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    print(&output)?;
    if found.is_empty() {
        eprintln!("cli-compose-text: no code blocks found");
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// Markdown code blocks, fenced or indented, by where each starts. The
/// parser gives the text without the indent of a list item or the > of a
/// quote around it.
fn markdown_code(doc: &Doc, file: &str) -> Vec<(usize, Code)> {
    use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
    let mut found = Vec::new();
    let mut open: Option<(usize, Code)> = None;
    for (event, range) in Parser::new_ext(&doc.src, markdown::options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let (info, first) = match &kind {
                    CodeBlockKind::Fenced(info) => (info.trim().to_owned(), 1),
                    CodeBlockKind::Indented => (String::new(), 0),
                };
                // Pandoc writes a language as {.perl}.
                let lang = info
                    .trim_start_matches(['{', '.'])
                    .split(|ch: char| matches!(ch, ',' | '}') || ch.is_whitespace())
                    .next()
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned);
                open = Some((
                    range.start,
                    Code {
                        file: file.to_owned(),
                        line: doc.line_of(range.start) + first,
                        lang,
                        info,
                        text: String::new(),
                    },
                ));
            }
            Event::Text(text) => {
                if let Some((_, code)) = &mut open {
                    code.text.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => found.extend(open.take()),
            _ => {}
        }
    }
    found
}

/// POD verbatim text, by where each block starts. Verbatim paragraphs with
/// only blank lines between them are one example, as a reader sees it, and
/// the indent they share is removed.
fn pod_code(doc: &Doc, file: &str) -> Vec<(usize, Code)> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for index in doc.all_blocks() {
        let block = &doc.blocks[index];
        if !block.verbatim {
            continue;
        }
        match runs.last_mut() {
            Some(run) if doc.src[run.end..block.range.start].trim().is_empty() => {
                run.end = block.range.end;
            }
            _ => runs.push(block.range.clone()),
        }
    }
    runs.into_iter()
        .map(|run| {
            let lines = doc.src[run.clone()].lines().map(str::to_owned).collect();
            let skipped = doc.src[run.clone()]
                .lines()
                .take_while(|line| line.trim().is_empty())
                .count();
            (
                run.start,
                Code {
                    file: file.to_owned(),
                    line: doc.line_of(run.start) + skipped,
                    lang: None,
                    info: String::new(),
                    text: dedent(lines),
                },
            )
        })
        .collect()
}

fn json_object(code: &Code) -> String {
    format!(
        "{{\"file\": {}, \"line\": {}, \"lang\": {}, \"info\": {}, \"text\": {}}}",
        json_string(&code.file),
        code.line,
        code.lang.as_deref().map_or("null".to_owned(), json_string),
        json_string(&code.info),
        json_string(&code.text)
    )
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_strings_escape_controls() {
        assert_eq!(
            json_string("a\"b\\c\nd\t\u{1}é"),
            "\"a\\\"b\\\\c\\nd\\t\\u0001é\""
        );
    }
}
