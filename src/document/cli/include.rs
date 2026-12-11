//! Include regions: inserting them, refreshing them and the refresh command.

use super::*;
use crate::document::include;

/// Each include region in a markdown document, by the line of its opening
/// marker: the change that brings it up to date, None when it is, or why
/// its file or region cannot be read.
pub(super) fn include_updates(
    doc: &Doc,
    path: &std::path::Path,
) -> Vec<(usize, Result<Option<Splice>, String>)> {
    if doc.format != DocFormat::Markdown || doc.plain {
        return Vec::new();
    }
    include::regions(&doc.src)
        .into_iter()
        .map(|region| {
            let update = include::body(path, &region.spec).map(|body| {
                let body = region.indented(&body);
                (doc.src[region.body.clone()] != body).then(|| Splice {
                    range: region.body.clone(),
                    text: body,
                })
            });
            (doc.line_of(region.opening.start), update)
        })
        .collect()
}

/// An include region, filled in, placed as --toc places its markers.
pub(super) fn include_insert(
    loaded: &Loaded,
    doc: &Doc,
    target: &Target,
    action: Action,
    spec: &str,
) -> Result<Splice, String> {
    let body = include::body(&loaded.path, spec)?;
    let markers = format!("{}\n{body}{}\n", include::marker(spec), include::CLOSING);
    region_insert(doc, target, action, markers, "--include")
}

/// The refresh subcommand: bring every include region and table of
/// contents in the files up to date, reading every file before writing
/// any.
pub(super) fn refresh(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut files = Vec::new();
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, true)? {
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Err(format!("unknown refresh option '{arg}'"));
        }
        files.push(arg);
    }
    if files.is_empty() {
        return Err("refresh requires at least one FILE".into());
    }
    if files.len() > 1 && common.output == Some(Output::Stdout) {
        return Err("--stdout takes a single file".into());
    }
    // Every file is tried before any is written, so one that fails changes
    // nothing. Each is then locked and worked out afresh as its turn comes,
    // in case another command has changed it.
    for file in &files {
        refresh_splices(&Loaded::read(file, common.format, true)?)?;
    }
    for file in &files {
        let loaded = Loaded::read_to_write(file, common.format, true, &common)?;
        let splices = refresh_splices(&loaded)?;
        // --stdout prints the file even when nothing changed.
        if splices.is_empty() && common.output != Some(Output::Stdout) {
            continue;
        }
        common.finish(&loaded, &splices)?;
        let count = splices.len();
        if count == 0 || common.output.is_some() {
            continue;
        }
        let regions = if count == 1 { "region" } else { "regions" };
        eprintln!("{}: {count} {regions} refreshed", loaded.name);
    }
    Ok(ExitCode::SUCCESS)
}

/// What brings a file's copies and tables of contents up to date.
fn refresh_splices(loaded: &Loaded) -> Result<Vec<Splice>, String> {
    let file = &loaded.name;
    if !has_tables(loaded) {
        return Err(format!(
            "refresh works on markdown, and {file} is not markdown"
        ));
    }
    let doc = loaded.doc();
    for start in include::unpaired(&doc.src) {
        note(&format!(
            "cli-compose-text: {file}:{}: ignored an include marker with no partner",
            doc.line_of(start)
        ));
    }
    let mut splices = toc_splices(&doc);
    for (line, update) in include_updates(&doc, &loaded.path) {
        if let Some(splice) = update.map_err(|error| format!("{file}:{line}: {error}"))? {
            splices.push(splice);
        }
    }
    splices.sort_by_key(|splice| splice.range.start);
    Ok(splices)
}
