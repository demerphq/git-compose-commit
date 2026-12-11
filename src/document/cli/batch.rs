//! The batch subcommand: several edit and substitute steps written as one change.

use super::*;

pub(super) enum Step {
    Edit(EditStep),
    Substitute(SubstituteStep),
}

impl Step {
    pub(super) fn needs_format(&self) -> bool {
        match self {
            Step::Edit(step) => step.needs_format(),
            Step::Substitute(step) => step.needs_format(),
        }
    }
}

/// Run several edit and substitute steps against one file. Every step
/// selects from the original text, so line numbers and selectors never go
/// stale, and the file is written once, or not at all if any step fails or
/// two steps change the same text.
pub(super) fn batch(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut file = None;
    let mut script = None;
    let mut iter = args.iter();
    let mut rest: Vec<OsString> = Vec::new();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, true)? {
            continue;
        }
        if arg == "--script" || arg.starts_with("--script=") {
            script = Some(match arg.strip_prefix("--script=") {
                Some(value) => value.to_owned(),
                None => text(
                    iter.next().ok_or("--script requires PATH or -")?,
                    "--script",
                )?,
            });
        } else if matches!(arg.as_str(), "edit" | "substitute") && file.is_some() {
            rest.push(raw.clone());
            rest.extend(iter.by_ref().cloned());
        } else if !arg.starts_with('-') && file.is_none() {
            file = Some(arg);
        } else {
            return Err(format!(
                "unknown batch option '{arg}'; steps start with edit or substitute"
            ));
        }
    }
    let file = file.ok_or("batch requires a FILE")?;
    let mut segments: Vec<Vec<OsString>> = Vec::new();
    if !rest.is_empty() {
        segments.push(Vec::new());
        for arg in rest {
            if arg == "--then" {
                segments.push(Vec::new());
            } else {
                segments.last_mut().expect("one segment").push(arg);
            }
        }
    }
    if let Some(script) = script {
        let source = if script == "-" {
            let mut source = String::new();
            io::Read::read_to_string(&mut io::stdin(), &mut source).map_err(|error| {
                format!("could not read the script from standard input: {error}")
            })?;
            source
        } else {
            fs::read_to_string(&script)
                .map_err(|error| format!("could not read {script}: {error}"))?
        };
        for (number, line) in source.lines().enumerate() {
            let words = shell_words(line)
                .map_err(|error| format!("{script} line {}: {error}", number + 1))?;
            if !words.is_empty() {
                segments.push(words.into_iter().map(OsString::from).collect());
            }
        }
    }
    if segments.is_empty() {
        return Err("batch needs at least one step: edit ... or substitute ...".into());
    }
    let mut steps = Vec::new();
    for (number, segment) in segments.iter().enumerate() {
        let context = |error: String| format!("step {}: {error}", number + 1);
        let (verb, args) = segment
            .split_first()
            .ok_or_else(|| context("empty step".into()))?;
        let mut own = Common::default();
        let step = match verb.to_str() {
            Some("edit") => Step::Edit(parse_edit(args, &mut own).map_err(context)?),
            Some("substitute") => {
                Step::Substitute(parse_substitute(args, &mut own).map_err(context)?)
            }
            _ => {
                return Err(context(format!(
                    "a step starts with edit or substitute, not '{}'",
                    verb.to_string_lossy()
                )))
            }
        };
        // Everywhere else --diff may come last, so here it may too.
        let last = number + 1 == segments.len();
        if let Some(output) = own.output.filter(|_| last && common.output.is_none()) {
            common.output = Some(output);
            own.output = None;
        }
        if own.format.is_some() || own.width.is_some() || own.output.is_some() {
            return Err(context(
                "give --format and --wrap-width before the first step, and --stdout or --diff there or after the last".into(),
            ));
        }
        let named = match &step {
            Step::Edit(step) => step.file.is_some(),
            Step::Substitute(step) => !step.files.is_empty() || step.git,
        };
        if named {
            return Err(context(
                "steps take no FILE; it is given once, after batch".into(),
            ));
        }
        if matches!(&step, Step::Edit(step) if step.action == Action::Show) {
            return Err(context("--show cannot be part of a batch".into()));
        }
        steps.push(step);
    }
    let needs_format = steps.iter().any(Step::needs_format);
    let loaded = Loaded::read_to_write(&file, common.format, needs_format, &common)?;
    let mut tagged: Vec<(usize, Splice)> = Vec::new();
    for (number, step) in steps.into_iter().enumerate() {
        let context = |error: String| format!("step {}: {error}", number + 1);
        let splices = match step {
            Step::Edit(step) => match run_edit(step, &common, &loaded).map_err(context)? {
                Outcome::Splices(splices) => splices,
                Outcome::Show(_) => unreachable!("--show was refused"),
            },
            Step::Substitute(step) => run_substitute(step, &common, &loaded).map_err(context)?.0,
        };
        tagged.extend(splices.into_iter().map(|splice| (number + 1, splice)));
    }
    // Insertions sort before a change starting at the same place, so text
    // put before a block does not collide with that block being replaced.
    tagged.sort_by_key(|(_, splice)| (splice.range.start, !splice.range.is_empty()));
    let doc = loaded.doc();
    for pair in tagged.windows(2) {
        let ((first_step, first), (second_step, second)) = (&pair[0], &pair[1]);
        if second.range.start < first.range.end {
            return Err(format!(
                "steps {first_step} and {second_step} both change line {}; combine them or pick lines that do not overlap",
                doc.line_of(second.range.start)
            ));
        }
    }
    let splices: Vec<Splice> = tagged.into_iter().map(|(_, splice)| splice).collect();
    common.finish(&loaded, &splices)?;
    Ok(ExitCode::SUCCESS)
}

/// Split a script line into words as a POSIX shell would for simple
/// commands: single quotes are literal, double quotes allow \" \\ \$ and
/// \`, and a backslash outside quotes escapes the next character. A word
/// starting with # begins a comment.
pub(super) fn shell_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.peek().is_some_and(|ch| ch.is_whitespace()) {
            chars.next();
        }
        match chars.peek() {
            None | Some('#') => return Ok(words),
            _ => {}
        }
        let mut word = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() {
                break;
            }
            chars.next();
            match ch {
                '\'' => loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => word.push(ch),
                        None => return Err("unterminated single quote".into()),
                    }
                },
                '"' => loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(next @ ('"' | '\\' | '$' | '`')) => word.push(next),
                            Some(next) => {
                                word.push('\\');
                                word.push(next);
                            }
                            None => return Err("unterminated double quote".into()),
                        },
                        Some(ch) => word.push(ch),
                        None => return Err("unterminated double quote".into()),
                    }
                },
                '\\' => match chars.next() {
                    Some(next) => word.push(next),
                    None => return Err("a line may not end with a backslash".into()),
                },
                ch => word.push(ch),
            }
        }
        words.push(word);
    }
}
