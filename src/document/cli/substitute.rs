//! The substitute and sub subcommands: find and replace in one file or many.

use super::*;

/// One parsed substitution.
#[derive(Clone)]
pub(super) struct SubstituteStep {
    pub(super) files: Vec<String>,
    /// Search the files git tracks, limited to `files` as pathspecs.
    pub(super) git: bool,
    /// Several files are searched: one without a match is not an error.
    pub(super) quiet_none: bool,
    pub(super) find: String,
    pub(super) with: String,
    pub(super) selector: Option<String>,
    pub(super) lines: Option<String>,
    pub(super) word: bool,
    pub(super) all: bool,
    pub(super) count: Option<usize>,
    pub(super) rewrap: bool,
    /// Fill in $1 and ${name} in `with` from each match.
    pub(super) expand: bool,
    pub(super) pattern: regex::Regex,
}

impl SubstituteStep {
    /// Plain text replacement works on any file; selectors and rewrapping
    /// need its format.
    pub(super) fn needs_format(&self) -> bool {
        self.selector
            .as_deref()
            .is_some_and(|selector| !names_a_line_only(selector))
            || self.rewrap
    }
}

pub(super) fn substitute(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let step = parse_substitute(args, &mut common)?;
    if step.git || step.files.len() > 1 {
        return substitute_many(step, &common);
    }
    let file = step
        .files
        .first()
        .cloned()
        .ok_or("substitute requires a FILE, several files, or --git")?;
    let loaded = Loaded::read_to_write(&file, common.format, step.needs_format(), &common)?;
    let (splices, matches) = run_substitute(step, &common, &loaded)?;
    common.finish(&loaded, &splices)?;
    if common.output.is_none() {
        eprintln!("{}: {matches} replaced", loaded.name);
    }
    Ok(ExitCode::SUCCESS)
}

/// `sub FIND WITH [PATH...]`: replace every match in the files git tracks
/// under PATH, or under the current directory.
pub(super) fn sub(args: &[OsString]) -> Result<ExitCode, String> {
    // Options may come anywhere; the first two other words are FIND and
    // WITH, and the rest are paths. After --, every word is positional.
    const VALUED: &[&str] = &["--count", "--format", "--wrap-width", "--at", "--lines"];
    let mut options: Vec<OsString> = Vec::new();
    let mut words: Vec<OsString> = Vec::new();
    let mut iter = args.iter();
    let mut positional_only = false;
    while let Some(arg) = iter.next() {
        let name = arg.to_str().unwrap_or("");
        if positional_only || !name.starts_with('-') || name == "-" {
            words.push(arg.clone());
        } else if name == "--" {
            positional_only = true;
        } else {
            options.push(arg.clone());
            if VALUED.contains(&name) {
                options.extend(iter.next().cloned());
            }
        }
    }
    if words.len() < 2 {
        return Err("sub requires FIND and WITH, then optional paths".into());
    }
    let mut expanded: Vec<OsString> = vec![
        "--find".into(),
        words[0].clone(),
        "--with".into(),
        words[1].clone(),
        "--git".into(),
    ];
    expanded.extend(options);
    expanded.extend(words[2..].iter().cloned());
    substitute(&expanded)
}

/// Replace every match across several files. Every file is searched and
/// its changes worked out before any file is written, so a bad pattern or
/// a failed --count changes nothing.
pub(super) fn substitute_many(step: SubstituteStep, common: &Common) -> Result<ExitCode, String> {
    if step.selector.is_some() || step.lines.is_some() {
        return Err("--at and --lines take a single file".into());
    }
    if common.output == Some(Output::Stdout) {
        return Err("--stdout takes a single file; use --diff to review changes to several".into());
    }
    let files = if step.git {
        git_files(&step.files)?
    } else {
        step.files.clone()
    };
    let mut changes = Vec::new();
    let mut skipped = Vec::new();
    for file in &files {
        let source = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(_) if step.git => continue,
            Err(error) => return Err(format!("could not read {file}: {error}")),
        };
        // Binary files are left alone, as git grep does by default.
        // Text in another encoding cannot be edited, but a match there must
        // not pass unseen.
        let source = match String::from_utf8(source) {
            Ok(source) => source,
            Err(error) => {
                let bytes = error.into_bytes();
                if !bytes.contains(&0) && step.pattern.is_match(&String::from_utf8_lossy(&bytes)) {
                    skipped.push(file);
                }
                continue;
            }
        };
        if source.contains('\0') || !step.pattern.is_match(&source) {
            continue;
        }
        let (_, _, matches) = substitute_in(&step, common, file, |format| {
            Loaded::read(file, common.format, format)
        })?;
        if matches > 0 {
            changes.push((file, matches));
        }
    }
    for file in skipped {
        eprintln!("cli-compose-text: skipped {file}, which has a match but is not UTF-8");
    }
    let total: usize = changes.iter().map(|(_, matches)| matches).sum();
    if total == 0 {
        return Err(format!(
            "no match for '{}' in {} files",
            step.find,
            files.len()
        ));
    }
    if let Some(wanted) = step.count {
        if wanted != total {
            let mut message = format!("'{}' matches {total} times, not {wanted}:", step.find);
            for (file, matches) in &changes {
                message.push_str(&format!("\n  {file}: {matches}"));
            }
            return Err(message);
        }
    }
    // Each file is locked and worked out afresh as its turn comes, in case
    // another command has changed it. One lock at a time cannot deadlock.
    for (file, _) in &changes {
        let (loaded, splices, matches) = substitute_in(&step, common, file, |format| {
            Loaded::read_to_write(file, common.format, format, common)
        })?;
        common.finish(&loaded, &splices)?;
        if common.output.is_none() && matches > 0 {
            eprintln!("{}: {matches} replaced", loaded.name);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Work out the changes to one of several files, read with `read`, which
/// is told whether the file's format is needed.
fn substitute_in(
    step: &SubstituteStep,
    common: &Common,
    file: &str,
    read: impl Fn(bool) -> Result<Loaded, String>,
) -> Result<(Loaded, Vec<Splice>, usize), String> {
    // Rewrap only files whose format is known; code is never reflowed.
    let (loaded, rewrap) = match read(true) {
        Ok(loaded) => (loaded, step.rewrap),
        Err(_) => (read(false)?, false),
    };
    let step = SubstituteStep {
        files: Vec::new(),
        git: false,
        quiet_none: true,
        all: true,
        count: None,
        rewrap,
        ..step.clone()
    };
    let (splices, matches) =
        run_substitute(step, common, &loaded).map_err(|error| format!("{file}: {error}"))?;
    Ok((loaded, splices, matches))
}

/// The pattern for whitespace at an end of a literal --find: blanks match
/// any run of blanks, and each line break a line break. Blanks after the
/// last line break match only when the text has some, so a --find ending
/// in a newline does not take in the next line's indent.
pub(super) fn edge_pattern(space: &str) -> String {
    let mut pattern = String::new();
    let mut pieces = space.split('\n').peekable();
    while let Some(piece) = pieces.next() {
        let last = pieces.peek().is_none();
        if !last || !piece.is_empty() {
            pattern.push_str(r"[ \t]*");
        }
        if !last {
            pattern.push_str(r"\n");
        }
    }
    pattern
}

/// Files git tracks under the pathspecs, or under the current directory.
/// A named file is used even when git does not track it. Symlinks and
/// submodules are skipped.
pub(super) fn git_files(pathspecs: &[String]) -> Result<Vec<String>, String> {
    let (mut files, specs): (Vec<String>, Vec<String>) = pathspecs
        .iter()
        .cloned()
        .partition(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()));
    if specs.is_empty() && !files.is_empty() {
        return Ok(files);
    }
    let output = std::process::Command::new("git")
        .args(["ls-files", "-z", "--"])
        .args(&specs)
        .output()
        .map_err(|error| format!("could not run git ls-files: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    for name in output.stdout.split(|byte| *byte == 0) {
        let Ok(name) = std::str::from_utf8(name) else {
            continue;
        };
        if !name.is_empty()
            && fs::symlink_metadata(name).is_ok_and(|meta| meta.is_file())
            && !files.iter().any(|file| file == name)
        {
            files.push(name.to_owned());
        }
    }
    Ok(files)
}

pub(super) fn parse_substitute(
    args: &[OsString],
    common: &mut Common,
) -> Result<SubstituteStep, String> {
    let mut files = Vec::new();
    let mut git = false;
    let (mut find, mut with) = (None, None);
    let (mut selector, mut lines) = (None, None);
    let (mut exact, mut word, mut all, mut rewrap) = (false, false, false, false);
    let (mut regex, mut ignore_case) = (false, false);
    let mut count = None;
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, true)? {
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name.to_owned(), Some(value.to_owned()))
            }
            _ => (arg.clone(), None),
        };
        let mut value = |what: &str| -> Result<String, String> {
            match inline.clone() {
                Some(value) => Ok(value),
                None => text(
                    iter.next()
                        .ok_or_else(|| format!("{name} requires {what}"))?,
                    &name,
                ),
            }
        };
        match name.as_str() {
            "--find" => find = Some(value("TEXT")?),
            "--with" => with = Some(value("TEXT")?),
            "--at" => selector = Some(value("a selector")?),
            "--lines" => lines = Some(value("A-B")?),
            "--count" => {
                let n = value("N")?;
                count = Some(
                    n.parse::<usize>()
                        .map_err(|_| format!("--count expects a number, not '{n}'"))?,
                );
            }
            "--exact" => exact = true,
            "--regex" => regex = true,
            "--ignore-case" => ignore_case = true,
            "--word" => word = true,
            "--all" => all = true,
            "--reflow" => rewrap = true,
            "--git" => git = true,
            _ if !arg.starts_with('-') => files.push(arg),
            _ => {
                return Err(format!(
                    "unknown substitute option '{arg}'{}",
                    if name == "--replace" {
                        "; use --with"
                    } else if width_hint(&arg).is_empty() {
                        option_hint(&arg)
                    } else {
                        width_hint(&arg)
                    }
                ))
            }
        }
    }
    let find = find.ok_or("substitute requires --find TEXT")?;
    let with = with.ok_or("substitute requires --with TEXT; use --with '' to delete")?;
    if find.trim().is_empty() {
        return Err("--find needs some text to look for".into());
    }
    if selector.is_some() && lines.is_some() {
        return Err("substitute takes --at or --lines, not both".into());
    }
    if regex && exact {
        return Err("--regex and --exact cannot be combined".into());
    }
    if let Some(at) = with.find('\\').filter(|_| regex) {
        if with[at + 1..].starts_with(|ch: char| ch.is_ascii_digit()) {
            let group = &with[at + 1..at + 2];
            return Err(format!(
                "--with uses ${{{group}}} for a group, not \\{group}"
            ));
        }
    }
    let pattern = if regex {
        find.clone()
    } else if exact {
        regex::escape(&find)
    } else {
        // Whitespace at either end of --find matches the indent or spacing
        // there, and each line break in it a line break, so the match spans
        // what --with will stand in for.
        let words = find
            .split_whitespace()
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(r"\s+");
        let words_start = find.len() - find.trim_start().len();
        let lead = edge_pattern(&find[..words_start]);
        let trail = edge_pattern(&find[find.trim_end().len()..]);
        format!("{lead}{words}{trail}")
    };
    let pattern = regex::RegexBuilder::new(&pattern)
        .multi_line(true)
        .case_insensitive(ignore_case)
        .build()
        .map_err(|error| format!("--find is not a valid pattern: {error}"))?;
    Ok(SubstituteStep {
        files,
        git,
        quiet_none: false,
        find,
        with,
        selector,
        lines,
        word,
        all,
        count,
        rewrap,
        expand: regex,
        pattern,
    })
}

/// The splices for one file, and how many matches they replace.
pub(super) fn run_substitute(
    step: SubstituteStep,
    common: &Common,
    loaded: &Loaded,
) -> Result<(Vec<Splice>, usize), String> {
    let SubstituteStep {
        quiet_none,
        find,
        with,
        selector,
        lines,
        word,
        all,
        count,
        rewrap,
        expand,
        pattern,
        ..
    } = step;
    let doc = loaded.doc();
    let scopes = match (&selector, &lines) {
        (Some(selector), _) => vec![match doc.resolve_target(selector)? {
            Selected::Block(index) => {
                loaded.require_structure()?;
                doc.blocks[index].range.clone()
            }
            Selected::Line(line) => line,
        }],
        (_, Some(lines)) => line_ranges(&doc.src, lines)?,
        _ => std::iter::once(0..doc.src.len()).collect(),
    };
    let found: Vec<Splice> = scopes
        .into_iter()
        .flat_map(|scope| find_matches(&doc.src, scope, &pattern, word, &with, expand))
        .collect();
    let wanted = match (count, all) {
        (Some(n), _) => Some(n),
        (None, true) => None,
        (None, false) => Some(1),
    };
    if found.is_empty() && quiet_none {
        return Ok((Vec::new(), 0));
    }
    let matches = found.len();
    if found.is_empty() || wanted.is_some_and(|n| n != found.len()) {
        let found: Vec<Range<usize>> = found.iter().map(|splice| splice.range.clone()).collect();
        let mut message = match found.len() {
            0 if !expand && regex_like(&find) => {
                format!("no match for '{find}'; add --regex to read it as a pattern")
            }
            0 => format!("no match for '{find}'"),
            n => format!(
                "'{find}' matches {n} times, not {}; pass --all, --count N, or narrow it with --at or --lines:",
                wanted.unwrap_or(1)
            ),
        };
        // One entry per line, with how many matches it holds when more
        // than one.
        let mut lines: Vec<(usize, usize, usize)> = Vec::new();
        for range in &found {
            let number = doc.line_of(range.start);
            match lines.last_mut() {
                Some((last, _, count)) if *last == number => *count += 1,
                _ => lines.push((number, range.start, 1)),
            }
        }
        for &(number, start, count) in lines.iter().take(12) {
            let line = whole_lines(&doc.src, start..start + 1);
            let times = if count > 1 {
                format!(" ({count} matches)")
            } else {
                String::new()
            };
            message.push_str(&format!(
                "\n  line {number}{times}: {}",
                doc.src[line].trim()
            ));
        }
        if lines.len() > 12 {
            message.push_str(&format!("\n  ... and {} more lines", lines.len() - 12));
        }
        return Err(message);
    }
    let mut splices = found;
    if rewrap {
        let width = resolve_width(common.width, loaded)?;
        let ctx = render_ctx(&doc, width, Charset::Ascii, load_user_config()?.bullet_char);
        splices = rewrap_replaced(loaded, splices, &ctx)?;
    }
    Ok((splices, matches))
}

/// Does a --find that matched nothing look like a regular expression?
fn regex_like(find: &str) -> bool {
    ["\\w", "\\d", "\\s", "\\b", ".*", ".+", "[^", "(?"]
        .iter()
        .any(|sign| find.contains(sign))
}

/// Non-overlapping matches of `pattern` inside `scope`, each with its
/// replacement: `with`, with $1 and ${name} filled in from the match when
/// `expand` is set. With `word`, a match must not continue a word on
/// either side, a test that also suits matches starting or ending in
/// punctuation, where a regex \b would not.
pub(super) fn find_matches(
    src: &str,
    scope: Range<usize>,
    pattern: &regex::Regex,
    word: bool,
    with: &str,
    expand: bool,
) -> Vec<Splice> {
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let haystack = &src[..scope.end];
    let mut found = Vec::new();
    let mut from = scope.start;
    while from <= scope.end {
        let Some(captures) = pattern.captures_at(haystack, from) else {
            break;
        };
        let whole = captures.get(0).expect("group 0 always matches");
        let (start, end) = (whole.start(), whole.end());
        let bounded = !word
            || (!src[..start].chars().next_back().is_some_and(is_word)
                && !src[end..].chars().next().is_some_and(is_word));
        // After the last newline there is no line for ^ and $ to match.
        let past_end = start == end && end == src.len() && src.ends_with('\n');
        if past_end {
            break;
        }
        if bounded {
            let text = if expand {
                let mut text = String::new();
                captures.expand(with, &mut text);
                text
            } else {
                with.to_owned()
            };
            found.push(Splice {
                range: start..end,
                text,
            });
        }
        // Step past an empty match, or past a rejected start, by one char.
        from = if bounded && end > start {
            end
        } else {
            start + src[start..].chars().next().map_or(1, char::len_utf8)
        };
    }
    found
}

/// Rewrap the prose blocks the replacements landed in. The rewrap is
/// worked out on the edited text, then each rewrapped block is mapped back
/// to a splice of the original, standing in for the replacements inside it.
pub(super) fn rewrap_replaced(
    loaded: &Loaded,
    splices: Vec<Splice>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    follow_up(loaded, splices, |edited, touched| {
        rewrap_lines(loaded, edited, Some(touched), ctx)
    })
}
