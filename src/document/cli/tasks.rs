//! The claim, unclaim, done, add and note subcommands: short ways to change
//! a checklist or notes that several processes share.

use super::*;

const CLAIM: &str = "(claimed by ";

/// What one of these commands was given.
#[derive(Default)]
struct Request {
    file: String,
    /// The task, or the text to add.
    text: Option<String>,
    worker: Option<String>,
    at: Option<String>,
    common: Common,
}

fn parse(command: &str, args: &[OsString]) -> Result<Request, String> {
    let places = matches!(command, "add" | "note");
    let mut request = Request::default();
    let mut words = Vec::new();
    let mut positional_only = false;
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if positional_only || !arg.starts_with('-') {
            words.push(arg);
            continue;
        }
        if arg == "--" {
            positional_only = true;
            continue;
        }
        if request.common.take(&arg, &mut iter, true)? {
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        let slot = match name {
            "--as" if command != "add" => &mut request.worker,
            "--at" if places => &mut request.at,
            _ => {
                return Err(format!(
                    "unknown {command} option '{arg}'{}",
                    option_hint(&arg)
                ))
            }
        };
        *slot = Some(match inline {
            Some(value) => value,
            None => text(
                iter.next()
                    .ok_or_else(|| format!("{name} requires a value"))?,
                name,
            )?,
        });
    }
    if words.len() > 2 {
        return Err(format!("{command} takes one text; quote it"));
    }
    let mut words = words.into_iter();
    request.file = words
        .next()
        .ok_or_else(|| format!("{command} requires a FILE"))?;
    request.text = words.next();
    if request.text.is_none() && command != "claim" {
        let what = if places { "some text" } else { "a TASK" };
        return Err(format!("{command} requires {what}"));
    }
    if request.text.as_ref().is_some_and(|it| it.trim().is_empty()) {
        return Err(format!("{command} requires some text"));
    }
    match &request.worker {
        None if matches!(command, "claim" | "unclaim") => {
            return Err(format!("{command} requires --as NAME"))
        }
        Some(name) if name.trim().is_empty() || name.contains(['(', ')', '\n']) => {
            return Err("--as takes a name without brackets".into())
        }
        _ => {}
    }
    Ok(request)
}

impl Request {
    fn load(&self) -> Result<Loaded, String> {
        let loaded = Loaded::read_to_write(&self.file, self.common.format, true, &self.common)?;
        loaded.require_structure()?;
        Ok(loaded)
    }

    /// Say what was done, unless the result is being shown instead.
    fn say(&self, message: &str) {
        if self.common.output.is_none() {
            eprintln!("{}: {message}", self.file);
        }
    }
}

/// Who has claimed a task, and the rest of its text.
fn claimed(text: &str) -> (Option<&str>, &str) {
    match text
        .strip_prefix(CLAIM)
        .and_then(|rest| rest.split_once(')'))
    {
        Some((name, rest)) => (Some(name), rest.trim_start()),
        None => (None, text),
    }
}

/// The items with checkboxes, in order.
fn tasks(doc: &Doc) -> Vec<usize> {
    let mut found: Vec<usize> = doc
        .all_blocks()
        .into_iter()
        .filter(|&index| checkbox(doc, index).is_some())
        .collect();
    found.sort_by_key(|&index| doc.blocks[index].range.start);
    found
}

fn checkbox(doc: &Doc, index: usize) -> Option<bool> {
    doc.blocks[index].item.as_ref()?.checkbox
}

/// The one task `wanted` names: by its whole text, by whole words it starts
/// with, by how it starts, or by text in it, whichever first finds any.
fn find_task(doc: &Doc, wanted: &str) -> Result<usize, String> {
    let all = tasks(doc);
    let wanted = crate::document::normalize(wanted);
    let named = |test: &dyn Fn(&str) -> bool| -> Vec<usize> {
        all.iter()
            .copied()
            .filter(|&index| test(claimed(&doc.blocks[index].text).1))
            .collect()
    };
    let whole_words = |text: &str| {
        text.strip_prefix(wanted.as_str())
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    let mut found = named(&|text| text == wanted);
    for test in [
        &whole_words as &dyn Fn(&str) -> bool,
        &|text| text.starts_with(&wanted),
        &|text| text.contains(&wanted),
    ] {
        if found.is_empty() {
            found = named(test);
        }
    }
    let list = |tasks: &[usize]| -> String {
        let mut shown: String = tasks
            .iter()
            .take(12)
            .map(|&index| format!("\n{}", doc.describe(index)))
            .collect();
        if tasks.len() > 12 {
            shown.push_str(&format!("\n  ... and {} more", tasks.len() - 12));
        }
        shown
    };
    match found.as_slice() {
        [one] => Ok(*one),
        [] if all.is_empty() => Err(
            "there are no tasks here; a task is a list item with a checkbox, such as '- [ ] Text'"
                .into(),
        ),
        [] => Err(format!(
            "no task matches '{wanted}'; the tasks are:{}",
            list(&all)
        )),
        many => Err(format!(
            "'{wanted}' matches {} tasks; give more of its text:{}",
            many.len(),
            list(many)
        )),
    }
}

/// claim FILE [TASK] --as NAME: mark a task as NAME's, unless it is taken.
/// Without TASK, take the first that is free.
pub(super) fn claim(args: &[OsString]) -> Result<ExitCode, String> {
    let request = parse("claim", args)?;
    let name = request.worker.as_deref().unwrap_or_default().trim();
    let loaded = request.load()?;
    let doc = loaded.doc();
    let task = match &request.text {
        Some(wanted) => find_task(&doc, wanted)?,
        None => {
            let free = tasks(&doc).into_iter().find(|&index| {
                checkbox(&doc, index) == Some(false) && claimed(&doc.blocks[index].text).0.is_none()
            });
            match free {
                Some(index) => index,
                None => {
                    eprintln!("{}: no free tasks", request.file);
                    return Ok(ExitCode::from(1));
                }
            }
        }
    };
    let (owner, title) = claimed(&doc.blocks[task].text);
    if checkbox(&doc, task) == Some(true) {
        return Err(format!("'{title}' is already done"));
    }
    if let Some(owner) = owner.filter(|&owner| owner != name) {
        return Err(format!("'{title}' is already claimed by {owner}"));
    }
    let mut splices = Vec::new();
    if owner.is_none() {
        let at = doc.blocks[task].item.as_ref().expect("a task").text_offset;
        splices.push(insert(at, format!("{CLAIM}{name}) ")));
    }
    request.common.finish(&loaded, &splices)?;
    if request.common.output.is_none() {
        print(&format!("{title}\n"))?;
    }
    Ok(ExitCode::SUCCESS)
}

/// unclaim FILE TASK --as NAME: let another worker have a task.
pub(super) fn unclaim(args: &[OsString]) -> Result<ExitCode, String> {
    let request = parse("unclaim", args)?;
    let name = request.worker.as_deref().unwrap_or_default().trim();
    let loaded = request.load()?;
    let doc = loaded.doc();
    let task = find_task(&doc, request.text.as_deref().unwrap_or_default())?;
    let (owner, title) = claimed(&doc.blocks[task].text);
    match owner {
        Some(owner) if owner == name => {}
        Some(owner) => return Err(format!("'{title}' is claimed by {owner}")),
        None => return Err(format!("'{title}' is not claimed")),
    }
    let at = doc.blocks[task].item.as_ref().expect("a task").text_offset;
    let source = &doc.src[at..doc.blocks[task].own.end];
    let end = source
        .find(')')
        .ok_or_else(|| format!("could not find the claim on '{title}'"))?
        + 1;
    let end = end + source[end..].len() - source[end..].trim_start_matches(' ').len();
    let splice = Splice {
        range: at..at + end,
        text: String::new(),
    };
    request.common.finish(&loaded, &[splice])?;
    request.say(&format!("no longer claimed: {title}"));
    Ok(ExitCode::SUCCESS)
}

/// done FILE TASK [--as NAME]: tick a task off.
pub(super) fn done(args: &[OsString]) -> Result<ExitCode, String> {
    let request = parse("done", args)?;
    let loaded = request.load()?;
    let doc = loaded.doc();
    let task = find_task(&doc, request.text.as_deref().unwrap_or_default())?;
    let (owner, title) = claimed(&doc.blocks[task].text);
    if let (Some(owner), Some(name)) = (owner, &request.worker) {
        if owner != name.trim() {
            return Err(format!("'{title}' is claimed by {owner}"));
        }
    }
    if checkbox(&doc, task) == Some(true) {
        request.common.finish(&loaded, &[])?;
        request.say(&format!("already done: {title}"));
        return Ok(ExitCode::SUCCESS);
    }
    request.common.finish(&loaded, &[mark(&doc, task, true)?])?;
    request.say(&format!("done: {title}"));
    Ok(ExitCode::SUCCESS)
}

/// add FILE TASK [--at SELECTOR]: put a task at the end of the checklist.
pub(super) fn add(args: &[OsString]) -> Result<ExitCode, String> {
    put(parse("add", args)?, true)
}

/// note FILE TEXT [--at SELECTOR] [--as NAME]: put a note at the end.
pub(super) fn note_command(args: &[OsString]) -> Result<ExitCode, String> {
    put(parse("note", args)?, false)
}

fn put(request: Request, task: bool) -> Result<ExitCode, String> {
    let wanted = request.text.clone().unwrap_or_default();
    let wanted = match &request.worker {
        Some(name) => format!("{}: {wanted}", name.trim()),
        None => wanted,
    };
    let loaded = request.load()?;
    let doc = loaded.doc();
    let width = resolve_width(request.common.width, &loaded)?;
    let ctx = render_ctx(&doc, width, Charset::Ascii, load_user_config()?.bullet_char);
    let splices = put_splices(&doc, &wanted, request.at.as_deref(), task, &ctx)?;
    request.common.finish(&loaded, &splices)?;
    request.say(if task { "task added" } else { "note added" });
    Ok(ExitCode::SUCCESS)
}

fn put_splices(
    doc: &Doc,
    wanted: &str,
    at: Option<&str>,
    task: bool,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let item = || -> Result<Vec<Section>, String> {
        let args: &[&str] = if task {
            &["--checklist-item", wanted]
        } else {
            &["--bullets", "--list-item", wanted]
        };
        Ok(content(args.iter().map(OsString::from).collect())?.sections)
    };
    let is_list = |index: usize| doc.blocks[index].kind == Kind::List;
    let is_checklist = |index: usize| {
        is_list(index)
            && doc.blocks[index]
                .children
                .iter()
                .any(|&child| checkbox(doc, child).is_some())
    };
    let scope = at.map(|at| doc.resolve(at)).transpose()?;
    // The blocks the new one goes after, and where they end.
    let (beside, end) = match scope {
        Some(index) => match doc.blocks[index].kind {
            Kind::Item => return Ok(vec![append_child_items(doc, index, item()?, ctx)?]),
            Kind::List => return plan(doc, index, Action::Append, false, item()?, ctx),
            Kind::Heading(_) => {
                let blocks: Vec<usize> = doc.blocks[index]
                    .children
                    .iter()
                    .copied()
                    .take_while(|&child| !matches!(doc.blocks[child].kind, Kind::Heading(_)))
                    .collect();
                let end = blocks.last().map_or(doc.blocks[index].own.end, |&last| {
                    doc.blocks[last].range.end
                });
                (blocks, end)
            }
            _ => return Err("--at takes a heading, list or item here".into()),
        },
        None => {
            let mut blocks = doc.roots.clone();
            while let Some(&last) = blocks.last() {
                if !matches!(doc.blocks[last].kind, Kind::Heading(_)) {
                    break;
                }
                blocks = doc.blocks[last].children.clone();
            }
            (blocks, doc.src.len())
        }
    };
    let last = beside.last().copied();
    let list = if task {
        let all = match scope {
            Some(_) => beside,
            // Anywhere in the file, but not inside another item.
            None => doc
                .all_blocks()
                .into_iter()
                .filter(|&index| {
                    is_list(index)
                        && !parent_of(doc, index)
                            .is_some_and(|parent| doc.blocks[parent].kind == Kind::Item)
                })
                .collect(),
        };
        all.into_iter()
            .filter(|&index| is_checklist(index))
            .max_by_key(|&index| doc.blocks[index].range.start)
    } else {
        last.filter(|&index| is_list(index) && !is_checklist(index))
    };
    if let Some(list) = list {
        return plan(doc, list, Action::Append, false, item()?, ctx);
    }
    // A bullet after a checklist would join it, so a note there is a
    // paragraph.
    let sections = match last {
        Some(last) if !task && is_list(last) => vec![Section::Text(wanted.to_owned())],
        _ => item()?,
    };
    let mut rendered = render_blocks(sections, ctx, "")?;
    if !rendered.ends_with('\n') {
        rendered.push('\n');
    }
    let gap = if doc.src.trim().is_empty() || doc.src[..end].ends_with("\n\n") {
        ""
    } else {
        "\n"
    };
    Ok(vec![insert(end, format!("{gap}{rendered}"))])
}
