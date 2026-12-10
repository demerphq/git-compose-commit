//! The reflow subcommand and the rewrapping that edit and substitute share.

use super::*;

impl Doc {
    /// Prose blocks inside `target`, including the target itself.
    pub(super) fn prose_within(&self, target: usize) -> Vec<usize> {
        let range = self.blocks[target].range.clone();
        self.prose_blocks()
            .into_iter()
            .filter(|&index| {
                let own = &self.blocks[index].own;
                own.start >= range.start && own.end <= range.end
            })
            .collect()
    }
}

/// Does a markdown line end with a hard line break?
pub(super) fn hard_break(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.ends_with("  ") || line.ends_with('\\')
}

/// Rewrap prose blocks. Markdown changes that would render differently
/// are dropped and reported.
pub(in crate::document) fn reflow_splices(
    doc: &Doc,
    targets: &[usize],
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let splices = reflow_candidates(doc, targets, ctx);
    if splices.is_empty() {
        return Ok(splices);
    }
    // Rewrapping must not change what a formatter makes of the file.
    let meaning = |src: &str| match doc.format {
        DocFormat::Markdown if doc.plain => crate::document::plain::semantics(src),
        DocFormat::Markdown => vec![markdown::normalized_html(src)],
        DocFormat::Pod => crate::document::pod::semantics(src),
    };
    let before = meaning(&doc.src);
    if meaning(&apply(&doc.src, &splices)) == before {
        return Ok(splices);
    }
    // Something would render differently: find which rewraps are at fault.
    let mut kept = Vec::new();
    for splice in splices {
        if meaning(&apply(&doc.src, std::slice::from_ref(&splice))) == before {
            kept.push(splice);
        } else {
            eprintln!(
                "cli-compose-text: left line {} alone: rewrapping it would change how it renders",
                doc.line_of(splice.range.start)
            );
        }
    }
    Ok(kept)
}

/// Rewrap prose blocks without checking the result.
pub(in crate::document) fn reflow_candidates(
    doc: &Doc,
    targets: &[usize],
    ctx: &RenderCtx,
) -> Vec<Splice> {
    let mut splices = Vec::new();
    for &index in targets {
        let block = &doc.blocks[index];
        let own = block.own.clone();
        let source = &doc.src[own.clone()];
        let lines: Vec<&str> = source.split_inclusive('\n').collect();
        if doc.format == DocFormat::Markdown
            && lines[..lines.len().saturating_sub(1)]
                .iter()
                .any(|line| hard_break(line))
        {
            continue;
        }
        let rendered = match (doc.format, block.kind) {
            (DocFormat::Markdown, Kind::Item) => {
                let text_start = match &block.item {
                    Some(info) if doc.plain => info.text_offset,
                    _ => markdown::item_text_start(&doc.src, block.range.start),
                };
                let prefix = &doc.src[own.start..text_start];
                if prefix.contains('\n') {
                    continue;
                }
                let continuation = continuation_indent(doc, index);
                format!(
                    "{}\n",
                    hang_wrap(ctx, prefix, continuation, &doc.src[text_start..own.end])
                )
            }
            // Plain text keeps a paragraph's first-line and continuation
            // indents apart, as fmt does: a hanging or indented first line
            // stays so.
            (DocFormat::Markdown, Kind::Para) if doc.plain && lines.len() > 1 => {
                let indent = leading_whitespace(doc, index);
                let second = lines[1];
                let continuation =
                    display_width(&second[..second.len() - second.trim_start().len()]);
                format!(
                    "{}\n",
                    hang_wrap(ctx, &indent, continuation, source.trim_start())
                )
            }
            (DocFormat::Markdown, _) => {
                let indent = leading_whitespace(doc, index);
                let wrapped = ctx.wrap(source, ctx.width.saturating_sub(display_width(&indent)));
                wrapped
                    .lines()
                    .map(|line| format!("{indent}{line}\n"))
                    .collect()
            }
            (DocFormat::Pod, _) => format!("{}\n", ctx.wrap(source, ctx.width)),
        };
        // pulldown-cmark's offsets can overlap around unusual indentation;
        // never rewrite the same bytes twice.
        if splices
            .last()
            .is_some_and(|last: &Splice| last.range.end > own.start)
        {
            continue;
        }
        if rendered != source {
            splices.push(Splice {
                range: own,
                text: rendered,
            });
        }
    }
    splices
}

pub(super) fn reflow(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut file = None;
    let mut selector = None;
    let mut lines: Option<String> = None;
    let mut all = false;
    let mut renumber = false;
    let mut all_tables = false;
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, true)? {
            continue;
        }
        if arg == "--renumber" {
            renumber = true;
        } else if arg == "--tables" {
            all_tables = true;
        } else if arg == "--all" {
            all = true;
        } else if arg == "--at" || arg.starts_with("--at=") {
            selector = Some(match arg.strip_prefix("--at=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--at requires a selector")?, "--at")?,
            });
        } else if arg == "--lines" || arg.starts_with("--lines=") {
            lines = Some(match arg.strip_prefix("--lines=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--lines requires A-B")?, "--lines")?,
            });
        } else if !arg.starts_with('-') && file.is_none() {
            file = Some(arg);
        } else {
            return Err(format!("unknown reflow option '{arg}'{}", width_hint(&arg)));
        }
    }
    let file = file.ok_or("reflow requires a FILE")?;
    let chosen = usize::from(all) + usize::from(selector.is_some()) + usize::from(lines.is_some());
    // A bare FILE means --all, which only touches lines past the margin.
    if chosen > 1 {
        return Err("reflow takes one of --all, --lines A-B or --at SELECTOR".into());
    }
    let loaded = Loaded::read(&file, common.format, true)?;
    let doc = loaded.doc();
    let width = resolve_width(common.width, &loaded)?;
    let ctx = render_ctx(&doc, width, Charset::Ascii, load_user_config()?.bullet_char);
    let mut block = None;
    let spans = match (&selector, &lines) {
        (Some(selector), _) => match doc.resolve_target(selector)? {
            Selected::Block(index) => {
                loaded.require_structure()?;
                block = Some(index);
                None
            }
            Selected::Line(line) => Some(vec![line]),
        },
        (None, Some(lines)) => Some(line_ranges(&doc.src, lines)?),
        (None, None) => None,
    };
    let ranges: Option<Vec<(usize, usize)>> = spans.map(|spans| {
        spans
            .iter()
            .map(|span| (doc.line_of(span.start), doc.line_of(span.end - 1)))
            .collect()
    });
    if all_tables && !has_tables(&loaded) {
        return Err("--tables works on markdown".into());
    }
    // Tables are lined up where the command is aimed at them, or
    // everywhere with --tables.
    let rewrap = |doc: &Doc| -> Result<Vec<Splice>, String> {
        let (mut splices, tables) = match (block, &ranges) {
            (Some(index), _) => (
                reflow_splices(doc, &doc.prose_within(index), &ctx)?,
                tables_within(doc, index),
            ),
            (None, Some(ranges)) => (
                rewrap_lines(&loaded, doc, Some(ranges), &ctx)?,
                tables_touching(doc, ranges),
            ),
            (None, None) => {
                let mut splices = rewrap_lines(&loaded, doc, None, &ctx)?;
                splices.extend(toc_splices(doc));
                (splices, Vec::new())
            }
        };
        let tables = if all_tables {
            tables_touching(doc, &[(1, usize::MAX)])
        } else {
            tables
        };
        splices.extend(table_aligns(doc, &tables));
        splices.sort_by_key(|splice| splice.range.start);
        Ok(splices)
    };
    let splices = if renumber {
        if loaded.code {
            return Err("--renumber works on lists in markdown, POD and plain text".into());
        }
        let lists = match (block, &ranges) {
            (Some(index), _) => lists_within(&doc, index),
            (None, Some(ranges)) => lists_touching(&doc, ranges),
            (None, None) => doc
                .all_blocks()
                .into_iter()
                .filter(|&index| doc.blocks[index].kind == Kind::List)
                .collect(),
        };
        let numbers = renumber_splices(&doc, &lists);
        let renumbered = loaded.parse(apply(&doc.src, &numbers));
        let rewraps = rewrap(&renumbered)?;
        after_renumbering(&doc, &renumbered, rewraps, numbers)
    } else {
        rewrap(&doc)?
    };
    common.finish(&loaded, &splices)?;
    Ok(ExitCode::SUCCESS)
}
