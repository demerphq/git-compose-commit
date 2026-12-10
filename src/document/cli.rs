//! The edit, check and reflow subcommands of cli-compose-text.
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::process::ExitCode;

use super::{
    apply, comments, editorconfig, labels, markdown, names_a_line_only, unified_diff, whole_lines,
    Doc, DocFormat, Kind, Marker, Selected, Splice,
};
use super::{tables, toc};
use crate::Charset;
use crate::{
    display_width, format_list_at, format_message, format_pod_list, hang_wrap,
    is_dynamic_footer_option, load_user_config, parse_args, parse_format, Format, ListEntry,
    ListKind, ListLayout, RenderCtx, Section, Tool, COMPOSE_VALUE_OPTIONS, WRAP_WIDTH,
};

/// podcheck's limit for verbatim lines, including the indent from =over.
const POD_VERBATIM_LIMIT: usize = 78;
/// podcheck's base indent for verbatim text.
const POD_BASE_INDENT: usize = 4;

pub(crate) const SUBCOMMANDS: &[&str] = &["edit", "check", "reflow", "substitute", "sub", "batch"];

pub(crate) fn run(command: &str, args: &[OsString]) -> Result<ExitCode, String> {
    if args.len() == 1 && matches!(args[0].to_str(), Some("-h" | "--help")) {
        println!("{}", subcommand_help(command));
        return Ok(ExitCode::SUCCESS);
    }
    match command {
        "edit" => edit(args),
        "check" => check(args),
        "reflow" => reflow(args),
        "substitute" => substitute(args),
        "batch" => batch(args),
        "sub" => sub(args),
        _ => unreachable!(),
    }
}

/// The help for one command: edit's is the whole guide, since its
/// selectors and content options serve every command; the others get the
/// opening, their own sections and the shared options, with a pointer to
/// the rest.
fn subcommand_help(command: &str) -> String {
    let guide = include_str!("../help/documents.txt").trim_end();
    let wanted: &[&str] = match command {
        "substitute" => &["SUBSTITUTE"],
        "sub" => &["SUB", "SUBSTITUTE"],
        "batch" => &["BATCH"],
        "check" => &["CHECK"],
        "reflow" => &["REFLOW", "SELECTORS"],
        _ => return guide.to_owned(),
    };
    let mut opening = String::new();
    let mut sections: Vec<(&str, String)> = Vec::new();
    for line in guide.lines() {
        let title = !line.is_empty() && line.chars().all(|ch| ch.is_ascii_uppercase() || ch == ' ');
        if title {
            sections.push((line, String::new()));
        }
        let text = match sections.last_mut() {
            Some((_, text)) => text,
            None => &mut opening,
        };
        text.push_str(line);
        text.push('\n');
    }
    let mut help = opening;
    for name in wanted.iter().chain(&["OPTIONS"]) {
        if let Some((_, text)) = sections.iter().find(|(title, _)| title == name) {
            help.push_str(text);
        }
    }
    help.push_str(&format!(
        "\nThis is the part of the guide for {command}. Selectors, content options and\ncommon tasks are in the whole guide: cli-compose-text edit --help."
    ));
    help
}

fn known_extension(extension: &str) -> bool {
    matches!(
        extension,
        "md" | "markdown" | "mdown" | "mkd" | "txt" | "pod" | ""
    )
}

/// A file read for editing, with line endings normalized to "\n".
struct Loaded {
    path: PathBuf,
    name: String,
    src: String,
    crlf: bool,
    added_newline: bool,
    format: DocFormat,
    plain: bool,
    /// How comments are written, for source code.
    comments: Option<comments::Style>,
    /// Perl source, whose comments stop at POD and __END__.
    perl: bool,
    /// Source code with no prose format: only its comments are prose.
    code: bool,
}

impl Loaded {
    /// Without --format the extension decides. A file with no extension,
    /// such as Changes or README, is plain text. Any other extension is
    /// refused when `needs_format` is set; otherwise it is read as plain
    /// text too, since the caller only edits whole lines or literal text.
    fn read(name: &str, format: Option<Format>, needs_format: bool) -> Result<Self, String> {
        let path = PathBuf::from(name);
        let bytes = fs::read(&path).map_err(|error| format!("could not read {name}: {error}"))?;
        let mut src = String::from_utf8(bytes).map_err(|_| format!("{name} is not valid UTF-8"))?;
        let crlf = src.contains("\r\n");
        if crlf {
            if src.matches('\n').count() != src.matches("\r\n").count() {
                return Err(format!("{name} mixes CRLF and LF line endings"));
            }
            src = src.replace("\r\n", "\n");
        }
        let added_newline = !src.is_empty() && !src.ends_with('\n');
        if added_newline {
            src.push('\n');
        }
        let extension = path
            .extension()
            .and_then(OsStr::to_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let perl_source = matches!(extension.as_str(), "pm" | "pl" | "t" | "pmc");
        // An explicit --format reads the whole file as that format, so only
        // Perl, whose POD format is its own, keeps its comments then.
        let comment_style = if format.is_none() || perl_source {
            comments::style_for(&extension)
        } else {
            None
        };
        let code = format.is_none() && comment_style.is_some() && !perl_source;
        let plain = match format {
            Some(requested) => requested == Format::Plain,
            None => {
                matches!(extension.as_str(), "txt" | "")
                    || !(known_extension(&extension) || perl_source)
            }
        };
        // Plain text quotes mail as a comment marks its lines.
        let comment_style = match comment_style {
            None if plain => Some(comments::Style::Quote),
            style => style,
        };
        let format = match format {
            Some(Format::Markdown) => DocFormat::Markdown,
            Some(Format::Pod) => DocFormat::Pod,
            // The composer's plain output is close to markdown: paragraphs
            // separated by blank lines, and lists with markdown markers.
            Some(Format::Plain) => DocFormat::Markdown,
            None => match extension.as_str() {
                "md" | "markdown" | "mdown" | "mkd" | "txt" | "" => DocFormat::Markdown,
                "pod" => DocFormat::Pod,
                _ if perl_source => DocFormat::Pod,
                _ if !needs_format || code => DocFormat::Markdown,
                _ => {
                    return Err(format!(
                        "cannot tell the format of {name}; pass --format markdown, pod or plain"
                    ))
                }
            },
        };
        Ok(Self {
            path,
            name: name.to_owned(),
            src,
            crlf,
            added_newline,
            format,
            plain,
            comments: comment_style,
            perl: perl_source,
            code,
        })
    }

    /// Refuse what needs a prose format, such as a block selector or
    /// composed content, in source code.
    fn require_structure(&self) -> Result<(), String> {
        if self.code {
            return Err(format!(
                "cannot tell the format of {}; pass --format markdown, pod or plain, or select lines",
                self.name
            ));
        }
        Ok(())
    }

    fn doc(&self) -> Doc {
        self.parse(self.src.clone())
    }

    /// Parse other text, such as an edited copy, as this file is parsed.
    fn parse(&self, src: String) -> Doc {
        if self.plain {
            return Doc::parse_plain(src);
        }
        Doc::parse(self.format, src)
    }

    /// Restore the file's own line endings and final newline.
    fn restore(&self, text: &str) -> String {
        let mut text = text.to_owned();
        if self.added_newline && text.ends_with('\n') {
            text.pop();
        }
        if self.crlf {
            text = text.replace('\n', "\r\n");
        }
        text
    }

    /// Write through symlinks via a temporary file renamed into place.
    fn write(&self, text: &str) -> Result<(), String> {
        let target = fs::canonicalize(&self.path)
            .map_err(|error| format!("could not resolve {}: {error}", self.name))?;
        let permissions = fs::metadata(&target)
            .map_err(|error| format!("could not stat {}: {error}", self.name))?
            .permissions();
        let file_name = target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let contents = self.restore(text);
        for attempt in 0..100 {
            let temp =
                target.with_file_name(format!(".{file_name}.{}-{attempt}.tmp", std::process::id()));
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = match options.open(&temp) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("could not write {}: {error}", self.name)),
            };
            let written = file
                .write_all(contents.as_bytes())
                .and_then(|()| file.set_permissions(permissions));
            drop(file);
            if let Err(error) = written.and_then(|()| fs::rename(&temp, &target)) {
                let _ = fs::remove_file(&temp);
                return Err(format!("could not write {}: {error}", self.name));
            }
            return Ok(());
        }
        Err(format!(
            "could not allocate a temporary file for {}",
            self.name
        ))
    }
}

/// The margin for a file: --wrap-width, then .editorconfig, then the user
/// configuration or the default, widened to the file's own margin when its
/// prose is wrapped wider. None means wrapping is off.
fn resolve_width(explicit: Option<usize>, loaded: &Loaded) -> Result<Option<usize>, String> {
    if let Some(width) = explicit {
        return Ok((width != 0).then_some(width));
    }
    if let Some(setting) = editorconfig::max_line_length(&loaded.path) {
        return Ok(setting);
    }
    let width = load_user_config()?.wrap_width.unwrap_or(WRAP_WIDTH);
    Ok(Some(
        file_margin(loaded).map_or(width, |margin| margin.max(width)),
    ))
}

/// The margin a file's prose is wrapped at, judged from its wrapped
/// lines: every line of a paragraph or item but its last. A few lines well
/// past the rest are strays, not the margin, and a file with only a few
/// wrapped lines has no margin worth following. The caller
/// only ever widens its margin to this, so a file wrapped a little short of
/// it is never rewrapped narrower.
fn file_margin(loaded: &Loaded) -> Option<usize> {
    let doc = loaded.doc();
    let prose = if loaded.code {
        Vec::new()
    } else {
        doc.prose_blocks()
    };
    let mut widths: Vec<usize> = prose
        .into_iter()
        .flat_map(|index| {
            let lines: Vec<&str> = doc.src[doc.blocks[index].own.clone()].lines().collect();
            let wrapped = lines.len().saturating_sub(1);
            lines
                .into_iter()
                .take(wrapped)
                .map(|line| display_width(line.trim_end()))
                .collect::<Vec<_>>()
        })
        .collect();
    if let Some(style) = loaded.comments {
        widths.extend(comments::wrapped_widths(&doc.src, style, loaded.perl));
    }
    if widths.len() < 4 {
        return None;
    }
    widths.sort_unstable_by(|a, b| b.cmp(a));
    // The widest width that enough wrapped lines come within two columns
    // of: a margin is reached again and again, a stray only now and then.
    let needed = (widths.len() / 50).max(3);
    let margin = widths.iter().enumerate().find_map(|(i, &width)| {
        let near = widths[i..]
            .iter()
            .take_while(|&&other| other + 2 >= width)
            .count();
        (near >= needed).then_some(width)
    })?;
    Some(margin).filter(|width| (20..=256).contains(width))
}

/// A pointer to --wrap-width for the names people guess for it.
fn width_hint(arg: &str) -> &'static str {
    let name = arg.split('=').next().unwrap_or(arg);
    if matches!(name, "--width" | "--wrap" | "--margin" | "--columns") {
        "; the margin is set with --wrap-width N"
    } else {
        ""
    }
}

fn parse_width(value: &str) -> Result<usize, String> {
    let width = value
        .parse::<usize>()
        .map_err(|_| "--wrap-width must be 0 or an integer from 20 to 256".to_owned())?;
    if width != 0 && !(20..=256).contains(&width) {
        return Err("--wrap-width must be 0 or an integer from 20 to 256".into());
    }
    Ok(width)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Show,
    Replace,
    Before,
    After,
    Append,
    Delete,
    Reflow,
    Done,
    Todo,
    MoveBefore,
    MoveAfter,
    /// Raise or lower a heading's level, with every heading in its section.
    Promote,
    Demote,
    /// Change a block's kind: a paragraph to code or back, a list to
    /// bullets or numbers.
    Convert(AsKind),
}

/// What --as turns a block into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AsKind {
    Code,
    Para,
    Bullets,
    Numbers,
}

impl AsKind {
    fn parse(value: &str) -> Result<Self, String> {
        Ok(match value {
            "code" | "verbatim" => AsKind::Code,
            "para" | "paragraph" => AsKind::Para,
            "bullets" => AsKind::Bullets,
            "numbers" => AsKind::Numbers,
            _ => {
                return Err(format!(
                    "--as takes code, para, bullets or numbers, not '{value}'"
                ))
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Output {
    InPlace,
    Stdout,
    Diff,
}

/// Options shared by the three subcommands.
#[derive(Default)]
struct Common {
    format: Option<Format>,
    width: Option<usize>,
    output: Option<Output>,
}

impl Common {
    /// Consume `arg` if it is a shared option, reading its value from
    /// `args` when needed.
    fn take(
        &mut self,
        arg: &str,
        args: &mut std::slice::Iter<'_, OsString>,
        allow_output: bool,
    ) -> Result<bool, String> {
        let mut value = |name: &str| -> Result<Option<String>, String> {
            if arg == name {
                let value = args
                    .next()
                    .ok_or_else(|| format!("{name} requires a value"))?;
                return Ok(Some(text(value, name)?));
            }
            Ok(arg
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('='))
                .map(str::to_owned))
        };
        if let Some(format) = value("--format")? {
            if self.format.is_some() {
                return Err("--format may only be specified once".into());
            }
            self.format = Some(parse_format(&format).ok_or("--format must be markdown or pod")?);
            return Ok(true);
        }
        if let Some(width) = value("--wrap-width")? {
            if self.width.is_some() {
                return Err("--wrap-width may only be specified once".into());
            }
            self.width = Some(parse_width(&width)?);
            return Ok(true);
        }
        let output = match arg {
            "--stdout" => Output::Stdout,
            "--diff" => Output::Diff,
            _ => return Ok(false),
        };
        if !allow_output {
            return Err(format!("{arg} is not used by this command"));
        }
        if self.output.replace(output).is_some() {
            return Err("--stdout and --diff may only be specified once".into());
        }
        Ok(true)
    }

    /// Write, print or diff the result of a set of splices.
    fn finish(&self, loaded: &Loaded, splices: &[Splice]) -> Result<(), String> {
        // A change to the headings would leave a table of contents behind,
        // so every change brings each one up to date, and says so when it
        // rebuilds one that was already there.
        let refreshed;
        let splices = if !splices.is_empty() && has_tables(loaded) {
            let existing = toc::regions(&loaded.src).len();
            refreshed = follow_up(loaded, splices.to_vec(), |edited, _| {
                let rebuilt = toc_splices(edited);
                if existing > 0 {
                    for splice in &rebuilt {
                        eprintln!(
                            "cli-compose-text: rebuilt the table of contents at line {}",
                            edited.line_of(splice.range.start) - 1
                        );
                    }
                }
                Ok(rebuilt)
            })?;
            &refreshed[..]
        } else {
            splices
        };
        let output = self.output.unwrap_or(Output::InPlace);
        match output {
            Output::Diff => {
                if !splices.is_empty() {
                    let diff = if loaded.added_newline {
                        let source = loaded.restore(&loaded.src);
                        let replacement = Splice {
                            range: 0..source.len(),
                            text: loaded.restore(&apply(&loaded.src, splices)),
                        };
                        unified_diff(&loaded.name, &source, &[replacement])
                    } else {
                        loaded.restore(&unified_diff(&loaded.name, &loaded.src, splices))
                    };
                    print(&diff)?;
                }
            }
            Output::Stdout => print(&loaded.restore(&apply(&loaded.src, splices)))?,
            Output::InPlace => {
                if !splices.is_empty() {
                    loaded.write(&apply(&loaded.src, splices))?;
                }
            }
        }
        Ok(())
    }
}

fn text(value: &OsString, name: &str) -> Result<String, String> {
    value
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{name} value must be valid UTF-8"))
}

fn print(text: &str) -> Result<(), String> {
    io::stdout()
        .write_all(text.as_bytes())
        .map_err(|error| format!("could not write standard output: {error}"))
}

fn takes_compose_value(arg: &OsStr) -> bool {
    COMPOSE_VALUE_OPTIONS
        .iter()
        .any(|name| arg == OsStr::new(name))
        || is_dynamic_footer_option(arg)
        || arg == OsStr::new("--rand-seed")
        || arg == OsStr::new("--compose-rand-seed")
}

/// One parsed edit: what to select, what to do, and its content.
struct EditStep {
    file: Option<String>,
    selector: Option<String>,
    lines: Option<String>,
    expect: Option<String>,
    /// Raw content, each piece ending in a newline.
    raw: Vec<String>,
    destination: Option<String>,
    action: Action,
    subtree: bool,
    compose_args: Vec<OsString>,
    takes_content: bool,
    /// Renumber the lists the edit touched.
    renumber: bool,
    /// The language of the code --as code makes.
    lang: Option<String>,
    /// Insert a table of contents listing these heading levels.
    toc: Option<(usize, usize)>,
}

impl EditStep {
    /// Selectors, composed content and rewrapping need to know the file's
    /// format. Line edits with raw content, deletes and moves to a line do
    /// not, so they work on any file.
    fn needs_format(&self) -> bool {
        self.selector
            .as_deref()
            .is_some_and(|selector| !names_a_line_only(selector))
            || self.action == Action::Reflow
            || (self.takes_content && self.raw.is_empty())
            || self.destination.as_deref().is_some_and(|destination| {
                !is_line_number(destination) && !names_a_line_only(destination)
            })
    }
}

/// What a step produced: text to print, or changes to make.
enum Outcome {
    Show(String),
    Splices(Vec<Splice>),
}

fn is_line_number(value: &str) -> bool {
    value == "$" || (!value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit()))
}

fn edit(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let step = parse_edit(args, &mut common)?;
    let file = step.file.clone().ok_or("edit requires a FILE")?;
    if step.action == Action::Show && common.output.is_some() {
        return Err("--show always prints to standard output".into());
    }
    let loaded = Loaded::read(&file, common.format, step.needs_format())?;
    match run_edit(step, &common, &loaded)? {
        Outcome::Show(text) => print(&text)?,
        Outcome::Splices(splices) => common.finish(&loaded, &splices)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn parse_edit(args: &[OsString], common: &mut Common) -> Result<EditStep, String> {
    let mut file = None;
    let mut selector = None;
    let mut lines = None;
    let mut expect = None;
    let mut raw_content: Vec<String> = Vec::new();
    let mut destination = None;
    let mut action = None;
    let mut subtree = false;
    let mut renumber = false;
    let mut toc = false;
    let mut toc_levels = None;
    let mut compose_args = Vec::new();
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        // --format and --wrap-width describe the file, so they are read
        // here before the compose options that share their names.
        if common.take(&arg, &mut iter, true)? {
            continue;
        }
        if takes_compose_value(raw) {
            compose_args.push(raw.clone());
            if let Some(value) = iter.next() {
                compose_args.push(value.clone());
            }
            continue;
        }
        let chosen = match arg.as_str() {
            "--show" => Some(Action::Show),
            "--replace" => Some(Action::Replace),
            "--before" => Some(Action::Before),
            "--after" => Some(Action::After),
            "--append" => Some(Action::Append),
            "--delete" => Some(Action::Delete),
            "--reflow" => Some(Action::Reflow),
            "--done" => Some(Action::Done),
            "--todo" => Some(Action::Todo),
            "--promote" => Some(Action::Promote),
            "--demote" => Some(Action::Demote),
            _ => None,
        };
        if let Some(chosen) = chosen {
            if action.replace(chosen).is_some() {
                return Err(ACTION_CHOICES.into());
            }
            continue;
        }
        let moving = [
            ("--move-before", Action::MoveBefore),
            ("--move-after", Action::MoveAfter),
        ]
        .into_iter()
        .find(|(name, _)| arg == *name || arg.starts_with(&format!("{name}=")));
        if let Some((name, chosen)) = moving {
            if action.replace(chosen).is_some() {
                return Err(ACTION_CHOICES.into());
            }
            destination = Some(match arg.split_once('=') {
                Some((_, value)) => value.to_owned(),
                None => text(
                    iter.next()
                        .ok_or_else(|| format!("{name} requires a line or selector"))?,
                    name,
                )?,
            });
            continue;
        }
        if arg == "--as" || arg.starts_with("--as=") {
            let value = match arg.strip_prefix("--as=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--as requires a kind")?, "--as")?,
            };
            if action
                .replace(Action::Convert(AsKind::parse(&value)?))
                .is_some()
            {
                return Err(ACTION_CHOICES.into());
            }
        } else if arg == "--renumber" {
            renumber = true;
        } else if arg == "--toc" {
            toc = true;
        } else if arg == "--toc-levels" || arg.starts_with("--toc-levels=") {
            let value = match arg.strip_prefix("--toc-levels=") {
                Some(value) => value.to_owned(),
                None => text(
                    iter.next().ok_or("--toc-levels requires A-B")?,
                    "--toc-levels",
                )?,
            };
            toc_levels = Some(
                toc::parse_levels(&value)
                    .ok_or("--toc-levels takes heading levels A-B from 1 to 6, such as 2-3")?,
            );
        } else if arg == "--subtree" {
            subtree = true;
        } else if arg == "--at" {
            let value = iter.next().ok_or("--at requires a selector")?;
            selector = Some(text(value, "--at")?);
        } else if let Some(value) = arg.strip_prefix("--at=") {
            selector = Some(value.to_owned());
        } else if arg == "--lines" || arg.starts_with("--lines=") {
            lines = Some(match arg.strip_prefix("--lines=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--lines requires A-B")?, "--lines")?,
            });
        } else if arg == "--raw" || arg.starts_with("--raw=") {
            let line = match arg.strip_prefix("--raw=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--raw requires TEXT")?, "--raw")?,
            };
            raw_content.push(format!("{line}\n"));
        } else if arg == "--raw-file" || arg.starts_with("--raw-file=") {
            let path = match arg.strip_prefix("--raw-file=") {
                Some(value) => value.to_owned(),
                None => text(
                    iter.next().ok_or("--raw-file requires PATH or -")?,
                    "--raw-file",
                )?,
            };
            raw_content.push(read_raw(&path)?);
        } else if arg == "--expect" || arg.starts_with("--expect=") {
            expect = Some(match arg.strip_prefix("--expect=") {
                Some(value) => value.to_owned(),
                None => text(iter.next().ok_or("--expect requires TEXT")?, "--expect")?,
            });
        } else if !arg.starts_with('-') && file.is_none() {
            file = Some(arg);
        } else if !width_hint(&arg).is_empty() {
            return Err(format!("unknown edit option '{arg}'{}", width_hint(&arg)));
        } else {
            compose_args.push(raw.clone());
        }
    }
    if selector.is_some() == lines.is_some() {
        return Err("edit requires exactly one of --at SELECTOR or --lines A-B".into());
    }
    let Some(action) = action else {
        let mut message = format!(
            "edit requires an action: {}",
            &ACTION_CHOICES["choose one of ".len()..]
        );
        // Content alone could mean replace or insert; say so rather than
        // guess, since a wrong guess would overwrite text.
        if !compose_args.is_empty() || !raw_content.is_empty() {
            message.push_str(
                "\nto put the content in place of the target add --replace; to insert it, --before, --after or --append",
            );
        }
        return Err(message);
    };
    let takes_content = matches!(
        action,
        Action::Replace | Action::Before | Action::After | Action::Append
    );
    // --code-lang names the language of the code --as code makes.
    let mut lang = None;
    if let Action::Convert(kind) = action {
        let mut rest = Vec::new();
        let mut args = std::mem::take(&mut compose_args).into_iter();
        while let Some(arg) = args.next() {
            let name = arg.to_string_lossy().into_owned();
            if name == "--code-lang" {
                let value = args.next().ok_or("--code-lang requires a language")?;
                lang = Some(text(&value, "--code-lang")?);
            } else if let Some(value) = name.strip_prefix("--code-lang=") {
                lang = Some(value.to_owned());
            } else {
                rest.push(arg);
            }
        }
        compose_args = rest;
        if lang.is_some() && kind != AsKind::Code {
            return Err("--code-lang goes with --as code".into());
        }
    }
    if !raw_content.is_empty() {
        if !matches!(action, Action::Replace | Action::Before | Action::After) {
            return Err(
                "--raw and --raw-file are content for --replace, --before or --after".into(),
            );
        }
        if let Some(arg) = compose_args.first() {
            return Err(format!(
                "--raw cannot be mixed with '{}'",
                arg.to_string_lossy()
            ));
        }
    }
    if toc_levels.is_some() && !toc {
        return Err("--toc-levels goes with --toc".into());
    }
    let toc = toc.then(|| toc_levels.unwrap_or(toc::DEFAULT_LEVELS));
    if toc.is_some() && (!takes_content || !compose_args.is_empty() || !raw_content.is_empty()) {
        return Err(
            "--toc is content on its own, for --before, --after, --append or --replace".into(),
        );
    }
    if takes_content && compose_args.is_empty() && raw_content.is_empty() && toc.is_none() {
        return Err("this action needs content, such as --text or --list-item".into());
    }
    if !takes_content && !compose_args.is_empty() {
        return Err(format!(
            "unexpected argument '{}' for this action{}",
            compose_args[0].to_string_lossy(),
            width_hint(&compose_args[0].to_string_lossy())
        ));
    }
    if subtree && !matches!(action, Action::Replace) {
        return Err("--subtree only applies to --replace".into());
    }
    if lines.is_some()
        && (subtree
            || matches!(
                action,
                Action::Append | Action::Done | Action::Todo | Action::Promote | Action::Demote
            ))
    {
        return Err(
            "--lines takes --show, --replace, --before, --after, --delete, --reflow, --as or a move".into(),
        );
    }
    Ok(EditStep {
        file,
        selector,
        lines,
        expect,
        raw: raw_content,
        destination,
        action,
        subtree,
        compose_args,
        takes_content,
        renumber,
        lang,
        toc,
    })
}

fn run_edit(step: EditStep, common: &Common, loaded: &Loaded) -> Result<Outcome, String> {
    match run_edit_renumbered(step, common, loaded)? {
        // A table the edit changed is lined up again.
        Outcome::Splices(splices) if !splices.is_empty() && has_tables(loaded) => Ok(
            Outcome::Splices(follow_up(loaded, splices, |edited, touched| {
                Ok(table_aligns(
                    edited,
                    &tables_touching(edited, &around(touched)),
                ))
            })?),
        ),
        outcome => Ok(outcome),
    }
}

/// Could the file hold a markdown table?
fn has_tables(loaded: &Loaded) -> bool {
    let doc = loaded.doc();
    doc.format == DocFormat::Markdown && !doc.plain && !loaded.code
}

/// Lines with the line on either side: a deleted item or row leaves no
/// line of its own.
fn around(touched: &[(usize, usize)]) -> Vec<(usize, usize)> {
    touched
        .iter()
        .map(|&(a, b)| (a.saturating_sub(1).max(1), b + 1))
        .collect()
}

fn run_edit_renumbered(
    step: EditStep,
    common: &Common,
    loaded: &Loaded,
) -> Result<Outcome, String> {
    let renumber = step.renumber;
    match run_edit_step(step, common, loaded)? {
        Outcome::Splices(splices) if renumber => {
            if loaded.code {
                return Err("--renumber works on lists in markdown, POD and plain text".into());
            }
            // Each list keeps the number it started at, so deleting or
            // moving its first item does not leave it starting at 2.
            let original = loaded.doc();
            let lines: Vec<(usize, usize)> = splices
                .iter()
                .map(|splice| {
                    let last = splice.range.end.max(splice.range.start + 1) - 1;
                    (
                        original.line_of(splice.range.start),
                        original.line_of(last.min(original.src.len().saturating_sub(1))),
                    )
                })
                .collect();
            let starts: Vec<Option<usize>> = lists_touching(&original, &around(&lines))
                .into_iter()
                .map(|list| list_start(&original, list))
                .collect();
            Ok(Outcome::Splices(follow_up(
                loaded,
                splices,
                |edited, touched| {
                    let lists = lists_touching(edited, &around(touched));
                    let starts = (lists.len() == starts.len()).then_some(&starts[..]);
                    marker_splices(edited, &lists, Markers::Renumber, starts)
                },
            )?))
        }
        Outcome::Splices(splices) if !loaded.code && splices.iter().any(|s| !s.text.is_empty()) => {
            // An item added or moved without --renumber leaves the numbers
            // that follow it as they were, repeated or out of order; say
            // so, since the file is otherwise as asked.
            let out_of_turn = std::cell::Cell::new(false);
            follow_up(loaded, splices.clone(), |edited, touched| {
                let lists = lists_touching(edited, &around(touched));
                let starts: Vec<Option<usize>> =
                    lists.iter().map(|&list| list_start(edited, list)).collect();
                if !marker_splices(edited, &lists, Markers::Renumber, Some(&starts))
                    .unwrap_or_default()
                    .is_empty()
                {
                    out_of_turn.set(true);
                }
                Ok(Vec::new())
            })?;
            if out_of_turn.get() {
                eprintln!(
                    "cli-compose-text: note: the list's numbers are no longer in turn; add --renumber to renumber it"
                );
            }
            Ok(Outcome::Splices(splices))
        }
        outcome => Ok(outcome),
    }
}

fn run_edit_step(step: EditStep, common: &Common, loaded: &Loaded) -> Result<Outcome, String> {
    let EditStep {
        selector,
        lines,
        expect,
        raw,
        destination,
        action,
        subtree,
        compose_args,
        takes_content,
        lang,
        toc,
        ..
    } = step;
    let doc = loaded.doc();
    let target = match (&selector, &lines) {
        (Some(selector), _) => match doc.resolve_target(selector)? {
            Selected::Block(index) => {
                loaded.require_structure()?;
                Target::Block(index)
            }
            Selected::Line(line) => Target::Lines(vec![line]),
        },
        // Line 0 is the start of the file, before line 1, as in ed's 0a: the
        // one place to add text to an empty file.
        (None, Some(lines)) if lines.trim() == "0" => {
            if action != Action::After {
                return Err(
                    "--lines 0 is the start of the file, before line 1, and takes only --after"
                        .into(),
                );
            }
            Target::Lines(std::iter::once(0..0).collect())
        }
        (None, Some(lines)) => Target::Lines(line_ranges(&doc.src, lines)?),
        _ => unreachable!("one target was checked above"),
    };
    let selected: String = match &target {
        Target::Block(index) => doc.src[doc.blocks[*index].range.clone()].to_owned(),
        Target::Lines(spans) => spans.iter().map(|span| &doc.src[span.clone()]).collect(),
    };
    if let Target::Lines(spans) = &target {
        let single = matches!(
            action,
            Action::Show | Action::Delete | Action::Reflow | Action::Convert(_)
        );
        if spans.len() > 1 && !single {
            return Err("several --lines ranges take --show, --delete, --reflow or --as".into());
        }
    }
    if let Some(expect) = expect {
        let expect = super::normalize(&expect);
        if !super::normalize(&selected).contains(&expect) {
            return Err(format!(
                "the selected lines do not contain '{expect}'; they are:\n{}",
                loaded.restore(&selected).trim_end_matches('\n')
            ));
        }
    }
    if let Some(destination) = destination {
        if !is_line_number(&destination) && !names_a_line_only(&destination) {
            loaded.require_structure()?;
        }
        let removed = match target {
            Target::Block(index) => delete(&doc, index).range,
            Target::Lines(ref spans) => spans[0].clone(),
        };
        return Ok(Outcome::Splices(move_splices(
            &doc,
            &target,
            removed,
            &destination,
            action == Action::MoveBefore,
        )?));
    }
    if let Some(levels) = toc {
        if doc.format != DocFormat::Markdown || doc.plain || loaded.code {
            return Err("--toc works on markdown".into());
        }
        return Ok(Outcome::Splices(vec![toc_insert(
            &doc, &target, action, levels,
        )?]));
    }
    if let Target::Block(index) = target {
        let kind = doc.blocks[index].kind;
        let rows = matches!(
            (kind, action),
            (Kind::Row, Action::Before | Action::After | Action::Replace)
                | (Kind::Table, Action::Append)
        );
        if rows && raw.is_empty() {
            return Ok(Outcome::Splices(vec![row_splice(
                &doc,
                index,
                action,
                &compose_args,
            )?]));
        }
        if kind == Kind::Row && action == Action::Append {
            return Err("a row holds nothing nested; use --after to add a row".into());
        }
    }
    let width = resolve_width(common.width, loaded)?;
    let parsed = if takes_content && raw.is_empty() {
        loaded.require_structure()?;
        Some(content(compose_args)?)
    } else {
        None
    };
    let bullet = match &parsed {
        Some(parsed) => parsed.bullet,
        None => load_user_config()?.bullet_char,
    };
    let charset = parsed
        .as_ref()
        .map_or(Charset::Ascii, |parsed| parsed.charset);
    let ctx = render_ctx(&doc, width, charset, bullet);
    if let Action::Convert(kind) = action {
        return Ok(Outcome::Splices(match kind {
            AsKind::Code | AsKind::Para => convert_paragraphs(
                loaded,
                &doc,
                &target,
                kind == AsKind::Code,
                lang.as_deref(),
                &ctx,
            )?,
            AsKind::Bullets | AsKind::Numbers => {
                convert_lists(loaded, &doc, &target, kind == AsKind::Numbers, &ctx)?
            }
        }));
    }
    if let (Target::Lines(spans), Action::Reflow) = (&target, action) {
        let lines: Vec<(usize, usize)> = spans
            .iter()
            .map(|span| (doc.line_of(span.start), doc.line_of(span.end - 1)))
            .collect();
        let mut splices = rewrap_lines(loaded, &doc, Some(&lines), &ctx)?;
        splices.extend(table_aligns(&doc, &tables_touching(&doc, &lines)));
        splices.sort_by_key(|splice| splice.range.start);
        return Ok(Outcome::Splices(splices));
    }
    let target = match target {
        Target::Block(index) => index,
        Target::Lines(_) if action == Action::Show => {
            return Ok(Outcome::Show(loaded.restore(&selected)));
        }
        Target::Lines(spans) if spans.len() > 1 => {
            return Ok(Outcome::Splices(match action {
                Action::Delete => spans
                    .into_iter()
                    .map(|range| Splice {
                        range,
                        text: String::new(),
                    })
                    .collect(),
                _ => {
                    let lines: Vec<(usize, usize)> = spans
                        .iter()
                        .map(|span| (doc.line_of(span.start), doc.line_of(span.end - 1)))
                        .collect();
                    reflow_splices(&doc, &prose_touching(&doc, &lines), &ctx)?
                }
            }));
        }
        Target::Lines(mut spans) => {
            let span = spans.remove(0);
            let content = match parsed {
                Some(parsed) => Some(LineContent::Composed(parsed.sections)),
                None if takes_content => Some(LineContent::Raw(raw)),
                None => None,
            };
            return Ok(Outcome::Splices(line_splices(
                &doc, span, action, content, &ctx,
            )?));
        }
    };
    if !raw.is_empty() {
        // Raw text goes in exactly as given, with no spacing added.
        let range = doc.blocks[target].range.clone();
        let text = raw.concat();
        return Ok(Outcome::Splices(vec![match action {
            Action::Replace => Splice { range, text },
            Action::Before => insert(range.start, text),
            _ => insert(range.end, text),
        }]));
    }
    let splices = match action {
        Action::Show => {
            let range = doc.blocks[target].range.clone();
            return Ok(Outcome::Show(loaded.restore(&doc.src[range])));
        }
        Action::Delete => vec![delete(&doc, target)],
        Action::Done | Action::Todo => vec![mark(&doc, target, action == Action::Done)?],
        Action::Promote | Action::Demote => {
            shift_headings(&doc, target, if action == Action::Promote { -1 } else { 1 })?
        }
        Action::Reflow => {
            let mut splices = reflow_splices(&doc, &doc.prose_within(target), &ctx)?;
            splices.extend(table_aligns(&doc, &tables_within(&doc, target)));
            splices.sort_by_key(|splice| splice.range.start);
            splices
        }
        _ => {
            let sections = parsed.expect("content was parsed").sections;
            plan(&doc, target, action, subtree, sections, &ctx)?
        }
    };
    Ok(Outcome::Splices(splices))
}

/// Move the selected block or lines next to a destination: a line number,
/// $ for the last line, or a selector. Lines move exactly as they are. A
/// block moved beside another block is spaced like its neighbours: no gap
/// in a tight list, otherwise a blank line, as --before and --after do.
fn move_splices(
    doc: &Doc,
    target: &Target,
    removed: Range<usize>,
    destination: &str,
    before: bool,
) -> Result<Vec<Splice>, String> {
    let src = &doc.src;
    let source = match target {
        Target::Block(index) => doc.blocks[*index].range.clone(),
        Target::Lines(spans) => spans[0].clone(),
    };
    let is_line = is_line_number(destination);
    let (place, dest_block) = if is_line {
        (line_ranges(src, destination)?.remove(0), None)
    } else {
        match doc.resolve_target(destination)? {
            Selected::Block(index) => (doc.blocks[index].range.clone(), Some(index)),
            Selected::Line(line) => (line, None),
        }
    };
    if place.start < source.end && source.start < place.end {
        return Err("the destination is inside what is being moved".into());
    }
    let at = if before { place.start } else { place.end };
    let moved = &src[source];
    let gap = match (target, dest_block) {
        (Target::Block(index), Some(dest)) => {
            let tight_items = doc.blocks[*index].kind == Kind::Item
                && doc.blocks[dest].kind == Kind::Item
                && !is_loose(doc, dest);
            let rows = doc.blocks[*index].kind == Kind::Row && doc.blocks[dest].kind == Kind::Row;
            if tight_items || rows {
                ""
            } else {
                "\n"
            }
        }
        _ => "",
    };
    let text = if before {
        format!("{moved}{gap}")
    } else {
        format!("{gap}{moved}")
    };
    // The insertion goes first: apply keeps the order of splices that start
    // at the same offset.
    Ok(vec![
        insert(at, text),
        Splice {
            range: removed,
            text: String::new(),
        },
    ])
}

/// Content for a line edit: composed and indented like its neighbour, or
/// raw text written exactly as given.
enum LineContent {
    Composed(Vec<Section>),
    Raw(Vec<String>),
}

enum Target {
    Block(usize),
    /// Whole lines, as sorted, separate byte ranges.
    Lines(Vec<Range<usize>>),
}

/// The byte ranges of a --lines value: 7, 10-20, 30-$ or a comma list of
/// these, counted from 1, with $ for the last line. Overlapping or touching
/// ranges are merged, so the result is sorted and separate.
fn line_ranges(src: &str, value: &str) -> Result<Vec<Range<usize>>, String> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(src.match_indices('\n').map(|(i, _)| i + 1))
        .filter(|&start| start < src.len())
        .collect();
    let count = starts.len();
    let number = |part: &str| match part.trim() {
        "$" => Ok(count),
        part => part.parse::<usize>().map_err(|_| ()),
    };
    let mut pairs = Vec::new();
    for part in value.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        match (number(a), number(b)) {
            (Ok(a), Ok(b)) if a >= 1 && a <= b => {
                if b > count {
                    return Err(format!(
                        "--lines {part} is past the end: the file has {count} lines{}",
                        if count == 0 {
                            "; add the first with --lines 0 --after"
                        } else {
                            ""
                        }
                    ));
                }
                pairs.push((a, b));
            }
            _ => {
                return Err(format!(
                    "--lines expects ranges such as 7, 10-20, 30-$ or 1-3,9, not '{part}'"
                ))
            }
        }
    }
    pairs.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in pairs {
        match merged.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    Ok(merged
        .into_iter()
        .map(|(a, b)| starts[a - 1]..starts.get(b).copied().unwrap_or(src.len()))
        .collect())
}

/// Raw content from a file, or standard input for -, ending in a newline.
fn read_raw(path: &str) -> Result<String, String> {
    let mut content = if path == "-" {
        let mut content = String::new();
        io::Read::read_to_string(&mut io::stdin(), &mut content)
            .map_err(|error| format!("could not read standard input: {error}"))?;
        content
    } else {
        fs::read_to_string(path).map_err(|error| format!("could not read {path}: {error}"))?
    };
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    Ok(content)
}

/// Edit whole lines, whatever blocks they cut through. New content is
/// indented like the line it replaces or sits beside.
fn line_splices(
    doc: &Doc,
    span: Range<usize>,
    action: Action,
    content: Option<LineContent>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let src = &doc.src;
    let mut content = content;
    let mut rendered = |at: usize| match content.take().expect("content was parsed") {
        LineContent::Composed(sections) => render_at_line(src, at, sections, ctx),
        LineContent::Raw(pieces) => Ok(pieces.concat()),
    };
    Ok(match action {
        Action::Delete => vec![Splice {
            range: span,
            text: String::new(),
        }],
        Action::Replace => vec![Splice {
            text: rendered(span.start)?,
            range: span,
        }],
        Action::Before => vec![insert(span.start, rendered(span.start)?)],
        Action::After if span.is_empty() => vec![insert(span.start, rendered(span.start)?)],
        Action::After => {
            let last = src[..span.end - 1].rfind('\n').map_or(0, |i| i + 1);
            vec![insert(span.end, rendered(last)?)]
        }
        Action::Reflow => {
            let first = doc.line_of(span.start);
            let last = doc.line_of(span.end - 1);
            reflow_splices(doc, &prose_touching(doc, &[(first, last)]), ctx)?
        }
        _ => unreachable!("other actions were refused for --lines"),
    })
}

/// Render content indented like the line holding `at`, wrapped so the
/// indented lines still fit the margin.
fn render_at_line(
    src: &str,
    at: usize,
    sections: Vec<Section>,
    ctx: &RenderCtx,
) -> Result<String, String> {
    let line_start = src[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = src[line_start..]
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect();
    let ctx = RenderCtx {
        width: ctx.width.saturating_sub(display_width(&indent)).max(1),
        ..*ctx
    };
    let mut text = render_blocks(sections, &ctx, &indent)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// Prose blocks with any of their own lines inside the ranges.
fn prose_touching(doc: &Doc, ranges: &[(usize, usize)]) -> Vec<usize> {
    doc.prose_blocks()
        .into_iter()
        .filter(|&index| {
            let own = &doc.blocks[index].own;
            let first = doc.line_of(own.start);
            let last = doc.line_of(own.end.saturating_sub(1).max(own.start));
            ranges.iter().any(|&(a, b)| first <= b && last >= a)
        })
        .collect()
}

/// Rewrap the prose and the comments on the given lines (1-based and
/// inclusive). With `ranges` None, as for reflow --all, only paragraphs
/// with a line past the margin are rewrapped, so that a file wrapped by
/// hand keeps the breaks it has wherever they already fit. `doc` is the
/// file or an edited copy of it.
fn rewrap_lines(
    loaded: &Loaded,
    doc: &Doc,
    ranges: Option<&[(usize, usize)]>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let mut splices = if loaded.code {
        Vec::new()
    } else {
        let targets = match ranges {
            Some(ranges) => prose_touching(doc, ranges),
            None => doc
                .prose_blocks()
                .into_iter()
                .filter(|&index| {
                    ctx.nowrap || overlong(&doc.src[doc.blocks[index].own.clone()], ctx.width)
                })
                .collect(),
        };
        // Plain text has no code markup: a paragraph or item holding a line
        // of code is left as it is.
        let targets: Vec<usize> = targets
            .into_iter()
            .filter(|&index| {
                !doc.plain
                    || !doc.src[doc.blocks[index].own.clone()]
                        .lines()
                        .any(comments::code_like)
            })
            .collect();
        reflow_splices(doc, &targets, ctx)?
    };
    if let Some(style) = loaded.comments {
        splices.extend(comments::reflow(&doc.src, style, loaded.perl, ranges, ctx));
    }
    splices.sort_by_key(|splice| splice.range.start);
    Ok(splices)
}

/// Whether text has a line past `width` that rewrapping could shorten: one
/// of more than a single word.
pub(super) fn overlong(text: &str, width: usize) -> bool {
    text.lines()
        .any(|line| display_width(line.trim_end()) > width && line.split_whitespace().count() > 1)
}

/// Render settings for content written into `doc`.
pub(super) fn render_ctx(
    doc: &Doc,
    width: Option<usize>,
    charset: Charset,
    bullet: Option<char>,
) -> RenderCtx {
    RenderCtx {
        width: width.unwrap_or(WRAP_WIDTH),
        nowrap: width.is_none(),
        charset,
        format: match doc.format {
            DocFormat::Markdown if doc.plain => Format::Plain,
            DocFormat::Markdown => Format::Markdown,
            DocFormat::Pod => Format::Pod,
        },
        tool: Tool::Text,
        bullet,
        double_space: crate::wrap::sentence_gaps(&doc.src).unwrap_or(false),
    }
}

/// Parse compose options into sections that may be spliced into a file.
fn content(compose_args: Vec<OsString>) -> Result<crate::ParsedArgs, String> {
    let config = load_user_config()?;
    let parsed = parse_args(compose_args, &config, Tool::Text)?;
    if let Some(arg) = parsed.git_args.first() {
        return Err(format!("unexpected argument '{}'", arg.to_string_lossy()));
    }
    if parsed.subject.is_some() {
        return Err(
            "--subject is not used when editing a document; use --heading or --text".into(),
        );
    }
    if !parsed.footers.is_empty() {
        return Err("footers are not supported when editing a document".into());
    }
    Ok(parsed)
}

fn render_blocks(sections: Vec<Section>, ctx: &RenderCtx, indent: &str) -> Result<String, String> {
    let rendered = format_message(None, sections, BTreeMap::new(), ctx)?;
    if indent.is_empty() {
        return Ok(rendered);
    }
    Ok(rendered
        .split_inclusive('\n')
        .map(|line| {
            if line.trim().is_empty() {
                line.to_owned()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect())
}

fn leading_whitespace(doc: &Doc, index: usize) -> String {
    let start = doc.blocks[index].range.start;
    doc.src[start..]
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect()
}

/// Turn content sections into list entries shaped like the target list.
fn item_entries(
    sections: Vec<Section>,
    marker: Marker,
    checkbox: Option<bool>,
) -> Result<Vec<ListEntry>, String> {
    let mut entries = Vec::new();
    for section in sections {
        match section {
            Section::Text(text) => entries.push(ListEntry {
                kind: ListKind::Bullets,
                depth: 0,
                text,
            }),
            Section::List(items) => entries.extend(items),
            _ => {
                return Err(
                    "list items take --text, --list-item or --checklist-item content".into(),
                )
            }
        }
    }
    if entries.first().is_none_or(|entry| entry.depth != 0) {
        return Err("list item content must start with a top-level item".into());
    }
    for entry in entries.iter_mut().filter(|entry| entry.depth == 0) {
        entry.kind = match entry.kind {
            ListKind::Check(done) => ListKind::Check(done),
            _ if checkbox.is_some() => ListKind::Check(false),
            _ => match marker {
                Marker::Number(..) | Marker::Label => ListKind::Numbered,
                _ => ListKind::Bullets,
            },
        };
    }
    Ok(entries)
}

/// Split entries into groups, each a top-level item and its nested items.
fn groups(entries: &[ListEntry]) -> Vec<&[ListEntry]> {
    let mut found = Vec::new();
    let mut start = 0;
    for index in 1..=entries.len() {
        if index == entries.len() || entries[index].depth == 0 {
            found.push(&entries[start..index]);
            start = index;
        }
    }
    found
}

/// Render new items as siblings of an existing item.
fn sibling_items(
    doc: &Doc,
    like: usize,
    entries: &[ListEntry],
    first_number: usize,
    ctx: &RenderCtx,
    loose: bool,
) -> String {
    let info = doc.blocks[like].item.clone().expect("an item");
    let mut rendered = Vec::new();
    for (offset, group) in groups(entries).into_iter().enumerate() {
        let number = first_number + offset;
        rendered.push(match doc.format {
            DocFormat::Markdown => {
                let layout = ListLayout {
                    indent: " ".repeat(info.indent),
                    bullet: match info.marker {
                        Marker::Bullet(ch) => Some(ch),
                        _ => None,
                    },
                    start: Some(number),
                    delimiter: match info.marker {
                        Marker::Number(_, delimiter) => Some(delimiter),
                        _ => None,
                    },
                    label: item_label(doc, like).map(|(style, _)| style),
                };
                format_list_at(group, ctx, &layout)
            }
            DocFormat::Pod => pod_item(info.marker, number, group, ctx),
        });
    }
    let separator = if loose || doc.format == DocFormat::Pod {
        "\n\n"
    } else {
        "\n"
    };
    rendered.join(separator)
}

fn pod_item(marker: Marker, number: usize, group: &[ListEntry], ctx: &RenderCtx) -> String {
    let entry = &group[0];
    let text = match entry.kind {
        ListKind::Check(done) => format!("[{}] {}", if done { "x" } else { " " }, entry.text),
        _ => entry.text.clone(),
    };
    let mut parts = match marker {
        Marker::Definition | Marker::Label => vec![format!("=item {}", super::normalize(&text))],
        Marker::Bullet(_) => vec!["=item *".to_owned(), ctx.wrap(&text, ctx.width)],
        Marker::Number(_, '.') => vec![format!("=item {number}."), ctx.wrap(&text, ctx.width)],
        Marker::Number(..) => vec![format!("=item {number}"), ctx.wrap(&text, ctx.width)],
    };
    if group.len() > 1 {
        let nested: Vec<ListEntry> = group[1..]
            .iter()
            .map(|entry| ListEntry {
                depth: entry.depth - 1,
                ..entry.clone()
            })
            .collect();
        parts.push(format_pod_list(&nested, ctx));
    }
    parts.join("\n\n")
}

/// The indent of an item's wrapped lines: what the file already uses, or
/// the item's content column.
fn continuation_indent(doc: &Doc, item: usize) -> usize {
    let block = &doc.blocks[item];
    if let Some(second) = doc.src[block.own.clone()].lines().nth(1) {
        let indent = display_width(&second[..second.len() - second.trim_start().len()]);
        if indent > 0 {
            return indent;
        }
    }
    let info = block.item.as_ref().expect("an item");
    if doc.plain {
        // Under the text as it shows, with a tab before the marker too.
        let line_start = doc.src[..block.own.start].rfind('\n').map_or(0, |i| i + 1);
        return display_width(&doc.src[line_start..info.text_offset]);
    }
    info.indent + info.marker_width
}

fn item_number(doc: &Doc, index: usize) -> usize {
    match doc.blocks[index].item.as_ref().map(|info| info.marker) {
        Some(Marker::Number(number, _)) => number,
        Some(Marker::Label) => item_label(doc, index).map_or(1, |(_, number)| number),
        _ => 1,
    }
}

/// The marker text of an item, such as "3." or "(iv)".
fn marker_text(doc: &Doc, index: usize) -> &str {
    let info = doc.blocks[index].item.as_ref().expect("an item");
    doc.src[info.marker_offset..info.text_offset].trim_end()
}

/// A plain-text label item's style and position in its list. Whether "i"
/// is a letter or a numeral depends on the list's other labels.
fn item_label(doc: &Doc, index: usize) -> Option<(labels::LabelStyle, usize)> {
    let info = doc.blocks[index].item.as_ref()?;
    if info.marker != Marker::Label {
        return None;
    }
    let siblings: Vec<&str> = parent_of(doc, index)
        .map(|list| {
            doc.blocks[list]
                .children
                .iter()
                .filter(|&&child| doc.blocks[child].kind == Kind::Item)
                .map(|&child| marker_text(doc, child))
                .collect()
        })
        .unwrap_or_default();
    labels::LabelStyle::parse(marker_text(doc, index), labels::roman_list(&siblings))
}

/// The list holding `item`, found by searching the block tree.
fn parent_of(doc: &Doc, child: usize) -> Option<usize> {
    doc.all_blocks()
        .into_iter()
        .find(|&index| doc.blocks[index].children.contains(&child))
}

fn is_loose(doc: &Doc, item: usize) -> bool {
    parent_of(doc, item).is_some_and(|list| doc.blocks[list].loose)
}

fn insert(at: usize, text: String) -> Splice {
    Splice {
        range: at..at,
        text,
    }
}

/// Insert blank-line-separated blocks before or after a block.
fn blocks_beside(doc: &Doc, target: usize, rendered: String, before: bool) -> Splice {
    let block = &doc.blocks[target];
    if before {
        insert(block.range.start, format!("{rendered}\n"))
    } else {
        insert(block.range.end, format!("\n{rendered}"))
    }
}

fn plan(
    doc: &Doc,
    target: usize,
    action: Action,
    subtree: bool,
    sections: Vec<Section>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let block = &doc.blocks[target];
    let indent = match doc.format {
        DocFormat::Markdown => leading_whitespace(doc, target),
        DocFormat::Pod => String::new(),
    };
    Ok(match (block.kind, action) {
        (Kind::Item, Action::Replace) if !subtree => {
            vec![replace_item_text(doc, target, sections, ctx)?]
        }
        (Kind::Item, Action::Replace) => {
            let info = block.item.clone().expect("an item");
            let entries = item_entries(sections, info.marker, info.checkbox)?;
            let rendered = sibling_items(
                doc,
                target,
                &entries,
                item_number(doc, target),
                ctx,
                is_loose(doc, target),
            );
            vec![Splice {
                range: block.range.clone(),
                text: format!("{rendered}\n"),
            }]
        }
        (Kind::Item, Action::Before | Action::After) => {
            let info = block.item.clone().expect("an item");
            let entries = item_entries(sections, info.marker, info.checkbox)?;
            let number = item_number(doc, target) + usize::from(action == Action::After);
            let loose = is_loose(doc, target);
            let rendered = sibling_items(doc, target, &entries, number, ctx, loose);
            let gap = if loose || doc.format == DocFormat::Pod {
                "\n"
            } else {
                ""
            };
            vec![if action == Action::Before {
                insert(block.range.start, format!("{rendered}\n{gap}"))
            } else {
                insert(block.range.end, format!("{gap}{rendered}\n"))
            }]
        }
        (Kind::Item, Action::Append) => vec![append_child_items(doc, target, sections, ctx)?],
        (Kind::List, Action::Append) => {
            let last = *block.children.last().ok_or("the list has no items")?;
            plan(doc, last, Action::After, false, sections, ctx)?
        }
        (Kind::List, Action::Replace) => {
            let first = *block.children.first().ok_or("the list has no items")?;
            let info = doc.blocks[first].item.clone().expect("an item");
            let entries = item_entries(sections, info.marker, info.checkbox)?;
            let rendered = sibling_items(
                doc,
                first,
                &entries,
                item_number(doc, first),
                ctx,
                block.loose,
            );
            let text = if doc.format == DocFormat::Pod {
                let opening = doc.src[block.own.clone()].trim_end_matches('\n');
                format!("{opening}\n\n{rendered}\n\n=back\n")
            } else {
                format!("{rendered}\n")
            };
            vec![Splice {
                range: block.range.clone(),
                text,
            }]
        }
        (Kind::Heading(level), Action::Replace) if !subtree => {
            let title = match sections.as_slice() {
                [Section::Heading(_, text)] | [Section::Text(text)] => text.clone(),
                _ => return Err("--replace on a heading takes one --heading or --text; use --subtree to replace the whole section".into()),
            };
            let level = match sections.first() {
                Some(Section::Heading(new_level, _)) => *new_level,
                _ => level,
            };
            let line = match doc.format {
                DocFormat::Markdown => {
                    format!("{} {}", "#".repeat(level), super::normalize(&title))
                }
                DocFormat::Pod => format!("=head{level} {}", super::normalize(&title)),
            };
            vec![Splice {
                range: block.own.clone(),
                text: format!("{line}\n"),
            }]
        }
        (Kind::Heading(_), Action::Append) => {
            let rendered = render_blocks(sections, ctx, "")?;
            let last_own = block
                .children
                .iter()
                .copied()
                .take_while(|&child| !matches!(doc.blocks[child].kind, Kind::Heading(_)))
                .last();
            let end = match last_own {
                Some(child) => doc.blocks[child].range.end,
                None => block.own.end,
            };
            vec![insert(end, format!("\n{rendered}"))]
        }
        (Kind::Para, Action::Append) => {
            return Err(
                "--append needs a heading, list or item; use --after to add a paragraph".into(),
            )
        }
        (_, Action::Replace) => {
            let rendered = render_blocks(sections, ctx, &indent)?;
            vec![Splice {
                range: block.range.clone(),
                text: rendered,
            }]
        }
        (_, Action::Before | Action::After) => {
            let rendered = render_blocks(sections, ctx, &indent)?;
            vec![blocks_beside(
                doc,
                target,
                rendered,
                action == Action::Before,
            )]
        }
        _ => {
            return Err(format!(
                "cannot apply this action to a {}",
                block.kind.name()
            ))
        }
    })
}

fn replace_item_text(
    doc: &Doc,
    target: usize,
    sections: Vec<Section>,
    ctx: &RenderCtx,
) -> Result<Splice, String> {
    let block = &doc.blocks[target];
    let info = block.item.clone().expect("an item");
    let entries = item_entries(sections, info.marker, None)?;
    if entries.len() != 1 {
        return Err("--replace changes one item's text; use --subtree to replace the item with nested items".into());
    }
    let (text, checkbox) = match entries[0].kind {
        ListKind::Check(done) => (entries[0].text.clone(), Some(done)),
        _ => (entries[0].text.clone(), info.checkbox),
    };
    match doc.format {
        DocFormat::Markdown => {
            let line_start = block.range.start;
            let marker_end = (info.marker_offset + info.marker_width).min(doc.src.len());
            let mut prefix = doc.src[line_start..marker_end].to_owned();
            if prefix.ends_with('\n') {
                prefix.pop();
            }
            if !prefix.ends_with(' ') {
                prefix.push(' ');
            }
            if let Some(done) = checkbox {
                prefix.push_str(if done { "[x] " } else { "[ ] " });
            }
            let continuation = continuation_indent(doc, target);
            Ok(Splice {
                range: block.own.clone(),
                text: format!("{}\n", hang_wrap(ctx, &prefix, continuation, &text)),
            })
        }
        DocFormat::Pod => {
            let text = match checkbox {
                Some(done) if matches!(entries[0].kind, ListKind::Check(_)) => {
                    format!("[{}] {text}", if done { "x" } else { " " })
                }
                _ => text,
            };
            if info.inline_text {
                let label = match info.marker {
                    Marker::Bullet(_) => "* ".to_owned(),
                    Marker::Number(number, '.') => format!("{number}. "),
                    Marker::Number(number, _) => format!("{number} "),
                    Marker::Definition | Marker::Label => String::new(),
                };
                return Ok(Splice {
                    range: block.own.clone(),
                    text: format!("=item {label}{}\n", super::normalize(&text)),
                });
            }
            let wrapped = ctx.wrap(&text, ctx.width);
            if block.own.is_empty() {
                // "=item *" with no paragraph yet: add one after the command.
                let command_end =
                    whole_lines(&doc.src, block.range.start..block.range.start + 1).end;
                return Ok(insert(command_end, format!("\n{wrapped}\n")));
            }
            Ok(Splice {
                range: block.own.clone(),
                text: format!("{wrapped}\n"),
            })
        }
    }
}

fn append_child_items(
    doc: &Doc,
    target: usize,
    sections: Vec<Section>,
    ctx: &RenderCtx,
) -> Result<Splice, String> {
    let block = &doc.blocks[target];
    if let Some(&list) = block
        .children
        .iter()
        .find(|&&child| doc.blocks[child].kind == Kind::List)
    {
        let last = *doc.blocks[list]
            .children
            .last()
            .ok_or("the nested list has no items")?;
        return Ok(plan(doc, last, Action::After, false, sections, ctx)?.remove(0));
    }
    let info = block.item.clone().expect("an item");
    let mut entries = Vec::new();
    for section in sections {
        match section {
            Section::Text(text) => entries.push(ListEntry {
                kind: ListKind::Bullets,
                depth: 0,
                text,
            }),
            Section::List(items) => entries.extend(items),
            _ => {
                return Err(
                    "nested items take --text, --list-item or --checklist-item content".into(),
                )
            }
        }
    }
    let loose = is_loose(doc, target);
    match doc.format {
        DocFormat::Markdown => {
            let layout = ListLayout {
                indent: " ".repeat(info.indent + info.marker_width),
                ..ListLayout::default()
            };
            let rendered = format_list_at(&entries, ctx, &layout);
            let gap = if loose { "\n" } else { "" };
            Ok(insert(block.range.end, format!("{gap}{rendered}\n")))
        }
        DocFormat::Pod => Ok(insert(
            block.range.end,
            format!("\n{}\n", format_pod_list(&entries, ctx)),
        )),
    }
}

const ACTION_CHOICES: &str = "choose one of --show, --replace, --before, --after, --append, --delete, --reflow, --done, --todo, --promote, --demote, --as, --move-before or --move-after";

/// Tick or clear an item's checkbox, adding one if it has none, without
/// touching the item's text.
fn mark(doc: &Doc, target: usize, done: bool) -> Result<Splice, String> {
    let block = &doc.blocks[target];
    if block.kind != Kind::Item || doc.format != DocFormat::Markdown {
        return Err("--done and --todo apply to markdown list items".into());
    }
    let info = block.item.as_ref().expect("an item");
    let line = whole_lines(&doc.src, block.range.start..block.range.start + 1);
    let box_at = (info.marker_offset + info.marker_width).min(line.end);
    let text = if done { "[x]" } else { "[ ]" };
    let (from, to, insert) = match info.checkbox {
        Some(_) => (box_at, box_at + 3, text.to_owned()),
        None => (box_at, box_at, format!("{text} ")),
    };
    let src = &doc.src;
    Ok(Splice {
        range: line.clone(),
        text: format!("{}{insert}{}", &src[line.start..from], &src[to..line.end]),
    })
}

fn delete(doc: &Doc, target: usize) -> Splice {
    let range = doc.blocks[target].range.clone();
    let src = &doc.src;
    let (mut start, mut end) = (range.start, range.end);
    // Remove one separating blank line so the gap does not double up.
    if src[end..].starts_with('\n') && (start == 0 || src[..start].ends_with("\n\n")) {
        end += 1;
    } else if end == src.len() && src[..start].ends_with("\n\n") {
        start -= 1;
    }
    Splice {
        range: start..end,
        text: String::new(),
    }
}

impl Doc {
    /// Prose blocks inside `target`, including the target itself.
    fn prose_within(&self, target: usize) -> Vec<usize> {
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
fn hard_break(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.ends_with("  ") || line.ends_with('\\')
}

/// Rewrap prose blocks. Markdown changes that would render differently
/// are dropped and reported.
pub(super) fn reflow_splices(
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
        DocFormat::Markdown if doc.plain => super::plain::semantics(src),
        DocFormat::Markdown => vec![markdown::normalized_html(src)],
        DocFormat::Pod => super::pod::semantics(src),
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
pub(super) fn reflow_candidates(doc: &Doc, targets: &[usize], ctx: &RenderCtx) -> Vec<Splice> {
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

fn reflow(args: &[OsString]) -> Result<ExitCode, String> {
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

fn check(args: &[OsString]) -> Result<ExitCode, String> {
    let mut common = Common::default();
    let mut files = Vec::new();
    let mut iter = args.iter();
    while let Some(raw) = iter.next() {
        let arg = text(raw, "argument")?;
        if common.take(&arg, &mut iter, false)? {
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Err(format!("unknown check option '{arg}'{}", width_hint(&arg)));
        }
        files.push(arg);
    }
    if files.is_empty() {
        return Err("check requires at least one FILE".into());
    }
    let mut failed = false;
    for file in files {
        let loaded = Loaded::read(&file, common.format, true)?;
        let doc = loaded.doc();
        let width = resolve_width(common.width, &loaded)?;
        let mut problems = if loaded.code {
            Vec::new()
        } else {
            check_doc(&doc, width)
        };
        if has_tables(&loaded) {
            problems.extend(markdown_problems(&doc, &loaded.path));
        }
        if let (Some(style), Some(width)) = (loaded.comments, width) {
            for (line, columns) in comments::long_lines(&doc.src, style, loaded.perl, width) {
                let what = if style == comments::Style::Quote {
                    "quoted"
                } else {
                    "comment"
                };
                problems.push(format!(
                    "{line}: {what} line is {columns} columns, past the {width}-column margin"
                ));
            }
        }
        problems.sort_by_key(|problem| {
            problem
                .split(':')
                .next()
                .and_then(|line| line.parse::<usize>().ok())
                .unwrap_or(0)
        });
        for problem in problems {
            println!("{file}:{problem}");
            failed |= !problem.contains(": note: ");
        }
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Report what in a markdown file has fallen out of step with the rest of
/// it, or with the files it links to: a stale table of contents, a link to
/// an anchor no heading or id gives, a reference with no definition, and a
/// relative link to a missing file. Unused reference definitions and
/// headings that skip a level are notes.
fn markdown_problems(doc: &Doc, path: &std::path::Path) -> Vec<String> {
    use pulldown_cmark::{Event, LinkType, Parser, Tag};
    use std::cell::RefCell;
    let mut problems: Vec<String> = toc_splices(doc)
        .iter()
        .map(|splice| {
            format!(
                "{}: the table of contents is out of date; cli-compose-text reflow rebuilds it",
                doc.line_of(splice.range.start) - 1
            )
        })
        .collect();
    let label = |text: &str| normalize_label(text);
    let broken = RefCell::new(Vec::new());
    let callback = |link: pulldown_cmark::BrokenLink<'_>| {
        if matches!(link.link_type, LinkType::Reference | LinkType::Collapsed) {
            broken
                .borrow_mut()
                .push((link.span.start, link.reference.to_string()));
        }
        None
    };
    let mut parser =
        Parser::new_with_broken_link_callback(&doc.src, markdown::options(), Some(callback))
            .into_offset_iter();
    let mut links: Vec<(usize, String)> = Vec::new();
    let mut used = std::collections::HashSet::new();
    for (event, range) in parser.by_ref() {
        if let Event::Start(
            Tag::Link {
                link_type,
                dest_url,
                id,
                ..
            }
            | Tag::Image {
                link_type,
                dest_url,
                id,
                ..
            },
        ) = event
        {
            if matches!(
                link_type,
                LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
            ) {
                used.insert(label(&id));
            }
            links.push((range.start, dest_url.to_string()));
        }
    }
    let definitions: Vec<(String, usize)> = parser
        .reference_definitions()
        .iter()
        .map(|(name, definition)| (name.to_owned(), definition.span.start))
        .collect();
    drop(parser);
    for (offset, reference) in broken.into_inner() {
        problems.push(format!(
            "{}: [{reference}] is not defined; add a [{reference}]: definition",
            doc.line_of(offset)
        ));
    }
    for (name, offset) in definitions {
        if !used.contains(&label(&name)) {
            problems.push(format!(
                "{}: note: the reference [{name}] is never used",
                doc.line_of(offset)
            ));
        }
    }
    let own = anchor_set(doc);
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let mut others: std::collections::HashMap<PathBuf, Option<std::collections::HashSet<String>>> =
        Default::default();
    for (offset, dest) in links {
        let line = doc.line_of(offset);
        let (target, fragment) = match dest.split_once('#') {
            Some((target, fragment)) => (target, Some(percent_decode(fragment))),
            None => (dest.as_str(), None),
        };
        let target = target.split('?').next().unwrap_or("");
        let external = target.contains("://")
            || target.starts_with("mailto:")
            || target.starts_with('/')
            || target.starts_with("//");
        if external {
            continue;
        }
        if target.is_empty() {
            if let Some(fragment) = fragment {
                problems.extend(anchor_problem(&own, &fragment, line, "this file"));
            }
            continue;
        }
        let file = dir.join(percent_decode(target));
        if !file.exists() {
            problems.push(format!("{line}: {target} does not exist"));
            continue;
        }
        let Some(fragment) = fragment else {
            continue;
        };
        let markdown_file = file
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("md" | "markdown")));
        if !markdown_file {
            continue;
        }
        let anchors = others.entry(file.clone()).or_insert_with(|| {
            let loaded = Loaded::read(&file.to_string_lossy(), None, true).ok()?;
            Some(anchor_set(&loaded.doc()))
        });
        if let Some(anchors) = anchors {
            problems.extend(anchor_problem(anchors, &fragment, line, target));
        }
    }
    let mut previous: Option<usize> = None;
    for (start, level, ..) in headings(doc) {
        if let Some(before) = previous {
            if level > before + 1 {
                problems.push(format!(
                    "{}: note: the heading skips from level {before} to {level}",
                    doc.line_of(start)
                ));
            }
        }
        previous = Some(level);
    }
    problems
}

/// A link label as references match it: case and runs of whitespace
/// ignored.
fn normalize_label(text: &str) -> String {
    super::normalize(text).to_lowercase()
}

/// Decode %XX escapes; anything else is kept as it is.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The headings of a markdown file in order: where each starts, its
/// level, its text as shown, and its anchor.
fn headings(doc: &Doc) -> Vec<(usize, usize, String, String)> {
    let mut found: Vec<(usize, usize, String)> = doc
        .all_blocks()
        .into_iter()
        .filter_map(|index| match doc.blocks[index].kind {
            Kind::Heading(level) => Some((
                doc.blocks[index].own.start,
                level,
                markdown::inline_text(&doc.blocks[index].text),
            )),
            _ => None,
        })
        .collect();
    found.sort_by_key(|heading| heading.0);
    let anchors = toc::anchors(found.iter().map(|heading| heading.2.as_str()));
    found
        .into_iter()
        .zip(anchors)
        .map(|((start, level, text), anchor)| (start, level, text, anchor))
        .collect()
}

/// Every anchor a link can reach in a markdown file: its headings', their
/// explicit {#id}s, and the id and name attributes of its HTML, in lower
/// case.
/// What is wrong with a link to `#fragment` among `anchors`, if anything.
/// Browsers match a fragment to an id exactly, so a link that differs from
/// an anchor only in case is noted: it may work only where a page script
/// forgives the case.
fn anchor_problem(
    anchors: &std::collections::HashSet<String>,
    fragment: &str,
    line: usize,
    place: &str,
) -> Option<String> {
    if anchors.contains(fragment) {
        return None;
    }
    let lower = fragment.to_lowercase();
    match anchors.iter().find(|anchor| anchor.to_lowercase() == lower) {
        Some(anchor) => Some(format!(
            "{line}: note: #{fragment} differs in case from #{anchor} in {place}"
        )),
        None => Some(format!(
            "{line}: #{fragment} matches no heading or id in {place}"
        )),
    }
}

/// The ids a link can reach in a document: its headings' anchors, HTML id
/// and name attributes, and explicit {#id} heading ids, as written.
fn anchor_set(doc: &Doc) -> std::collections::HashSet<String> {
    let mut found: std::collections::HashSet<String> = headings(doc)
        .into_iter()
        .map(|(.., anchor)| anchor)
        .collect();
    let attribute =
        regex::Regex::new(r#"\b(?:id|name)\s*=\s*["']([^"']+)["']"#).expect("a valid pattern");
    for found_id in attribute.captures_iter(&doc.src) {
        found.insert(found_id[1].to_owned());
    }
    // An explicit heading id, as Jekyll and Pandoc read: ## Name {#id}.
    let explicit =
        regex::Regex::new(r"(?m)^#.*\{:?\s*#([^\s}]+)[^}]*\}\s*$").expect("a valid pattern");
    for found_id in explicit.captures_iter(&doc.src) {
        found.insert(found_id[1].to_owned());
    }
    found
}

/// Report prose lines past the margin and, for POD, verbatim lines past
/// podcheck's limit. Unfixable lines are reported as notes.
pub(super) fn check_doc(doc: &Doc, width: Option<usize>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut report = |offset: usize, message: String| {
        problems.push((doc.line_of(offset), message));
    };
    for index in doc.all_blocks() {
        let block = &doc.blocks[index];
        if block.verbatim {
            let limit = POD_VERBATIM_LIMIT
                - POD_BASE_INDENT
                - block.over_indent.min(POD_VERBATIM_LIMIT - POD_BASE_INDENT);
            let mut offset = block.range.start;
            for line in doc.src[block.range.clone()].split_inclusive('\n') {
                let shown = expand_tabs(line.trim_end());
                let length = shown.chars().count();
                if length > limit {
                    report(
                        offset,
                        format!(
                            " verbatim line is {length} columns; podcheck allows {limit} here ({POD_VERBATIM_LIMIT} less {POD_BASE_INDENT} base indent and {} from =over)",
                            block.over_indent
                        ),
                    );
                }
                offset += line.len();
            }
        }
        let Some(width) = width else { continue };
        if let Kind::Heading(_) = block.kind {
            let line = doc.src[block.own.clone()].lines().next().unwrap_or("");
            if display_width(line) > width {
                report(
                    block.own.start,
                    format!(" note: heading is {} columns, past the {width}-column margin; headings cannot be wrapped", display_width(line)),
                );
            }
        }
    }
    if let Some(width) = width {
        for index in doc.prose_blocks() {
            let block = &doc.blocks[index];
            let mut offset = block.own.start;
            let text_start = match (doc.format, block.kind) {
                (DocFormat::Markdown, Kind::Item) => match &block.item {
                    Some(info) if doc.plain => info.text_offset,
                    _ => markdown::item_text_start(&doc.src, block.range.start),
                },
                _ => block.own.start,
            };
            for line in doc.src[block.own.clone()].split_inclusive('\n') {
                let content = line.trim_end();
                let columns = display_width(content);
                if columns > width {
                    let words_from = if offset <= text_start && text_start < offset + line.len() {
                        text_start - offset
                    } else {
                        0
                    };
                    let words = content[words_from.min(content.len())..]
                        .split_whitespace()
                        .count();
                    if words > 1 {
                        report(
                            offset,
                            format!(" line is {columns} columns, past the {width}-column margin"),
                        );
                    } else {
                        report(offset, format!(" note: one word runs to column {columns}, past the {width}-column margin"));
                    }
                }
                offset += line.len();
            }
        }
    }
    problems.sort_by_key(|(line, _)| *line);
    problems
        .into_iter()
        .map(|(line, message)| format!("{line}:{message}"))
        .collect()
}

fn expand_tabs(line: &str) -> String {
    let mut output = String::new();
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = 8 - output.chars().count() % 8;
            output.push_str(&" ".repeat(spaces));
        } else {
            output.push(ch);
        }
    }
    output
}

/// One parsed substitution.
#[derive(Clone)]
struct SubstituteStep {
    files: Vec<String>,
    /// Search the files git tracks, limited to `files` as pathspecs.
    git: bool,
    /// Several files are searched: one without a match is not an error.
    quiet_none: bool,
    find: String,
    with: String,
    selector: Option<String>,
    lines: Option<String>,
    word: bool,
    all: bool,
    count: Option<usize>,
    rewrap: bool,
    /// Fill in $1 and ${name} in `with` from each match.
    expand: bool,
    pattern: regex::Regex,
}

impl SubstituteStep {
    /// Plain text replacement works on any file; selectors and rewrapping
    /// need its format.
    fn needs_format(&self) -> bool {
        self.selector
            .as_deref()
            .is_some_and(|selector| !names_a_line_only(selector))
            || self.rewrap
    }
}

fn substitute(args: &[OsString]) -> Result<ExitCode, String> {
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
    let loaded = Loaded::read(&file, common.format, step.needs_format())?;
    let (splices, matches) = run_substitute(step, &common, &loaded)?;
    common.finish(&loaded, &splices)?;
    if common.output.is_none() {
        eprintln!("{}: {matches} replaced", loaded.name);
    }
    Ok(ExitCode::SUCCESS)
}

/// `sub FIND WITH [PATH...]`: replace every match in the files git tracks
/// under PATH, or under the current directory.
fn sub(args: &[OsString]) -> Result<ExitCode, String> {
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
fn substitute_many(step: SubstituteStep, common: &Common) -> Result<ExitCode, String> {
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
    for file in &files {
        let source = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(_) if step.git => continue,
            Err(error) => return Err(format!("could not read {file}: {error}")),
        };
        // Binary files are left alone, as git grep does by default.
        let Ok(source) = String::from_utf8(source) else {
            continue;
        };
        if source.contains('\0') || !step.pattern.is_match(&source) {
            continue;
        }
        // Rewrap only files whose format is known; code is never reflowed.
        let (loaded, rewrap) = match Loaded::read(file, common.format, true) {
            Ok(loaded) => (loaded, step.rewrap),
            Err(_) => (Loaded::read(file, common.format, false)?, false),
        };
        let per_file = SubstituteStep {
            files: Vec::new(),
            git: false,
            quiet_none: true,
            all: true,
            count: None,
            rewrap,
            ..step.clone()
        };
        let (splices, matches) = run_substitute(per_file, common, &loaded)
            .map_err(|error| format!("{file}: {error}"))?;
        if matches > 0 {
            changes.push((loaded, splices, matches));
        }
    }
    let total: usize = changes.iter().map(|(_, _, matches)| matches).sum();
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
            for (loaded, _, matches) in &changes {
                message.push_str(&format!("\n  {}: {matches}", loaded.name));
            }
            return Err(message);
        }
    }
    for (loaded, splices, _) in &changes {
        common.finish(loaded, splices)?;
    }
    if common.output.is_none() {
        for (loaded, _, matches) in &changes {
            eprintln!("{}: {matches} replaced", loaded.name);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The pattern for whitespace at an end of a literal --find: blanks match
/// any run of blanks, and each line break a line break. Blanks after the
/// last line break match only when the text has some, so a --find ending
/// in a newline does not take in the next line's indent.
fn edge_pattern(space: &str) -> String {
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
fn git_files(pathspecs: &[String]) -> Result<Vec<String>, String> {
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

fn parse_substitute(args: &[OsString], common: &mut Common) -> Result<SubstituteStep, String> {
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
                    width_hint(&arg)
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
fn run_substitute(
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

/// Non-overlapping matches of `pattern` inside `scope`, each with its
/// replacement: `with`, with $1 and ${name} filled in from the match when
/// `expand` is set. With `word`, a match must not continue a word on
/// either side, a test that also suits matches starting or ending in
/// punctuation, where a regex \b would not.
fn find_matches(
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
fn rewrap_replaced(
    loaded: &Loaded,
    splices: Vec<Splice>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    follow_up(loaded, splices, |edited, touched| {
        rewrap_lines(loaded, edited, Some(touched), ctx)
    })
}

/// Make `splices`, then the changes `more` finds in the edited text on
/// the lines they touched (1-based, inclusive), as one set of changes to
/// the original.
fn follow_up(
    loaded: &Loaded,
    mut splices: Vec<Splice>,
    more: impl Fn(&Doc, &[(usize, usize)]) -> Result<Vec<Splice>, String>,
) -> Result<Vec<Splice>, String> {
    splices.sort_by_key(|splice| splice.range.start);
    let edited = loaded.parse(apply(&loaded.src, &splices));
    // Where each replacement sits in the edited text.
    let mut placed = Vec::new();
    let mut delta: isize = 0;
    for splice in &splices {
        let start = (splice.range.start as isize + delta) as usize;
        placed.push(start..start + splice.text.len());
        delta += splice.text.len() as isize - splice.range.len() as isize;
    }
    let touched: Vec<(usize, usize)> = placed
        .iter()
        .map(|range| {
            let last = range.end.max(range.start + 1) - 1;
            (
                edited.line_of(range.start),
                edited.line_of(last.min(edited.src.len().saturating_sub(1))),
            )
        })
        .collect();
    let rewrapped = more(&edited, &touched)?;
    // Map an edited offset outside every replacement back to the original.
    let original = |offset: usize| -> Option<usize> {
        let mut delta: isize = 0;
        for (range, splice) in placed.iter().zip(&splices) {
            if offset <= range.start {
                break;
            }
            if offset < range.end {
                return None;
            }
            delta += splice.text.len() as isize - splice.range.len() as isize;
        }
        Some((offset as isize - delta) as usize)
    };
    // A rewrap that reaches into a replacement, as one of a paragraph the
    // replacement wrote does, widens to take the whole replacement in, so
    // both of its ends fall where the original has a place. One that only
    // touches a replacement is taken in too: a renumbered marker just after
    // an inserted item would otherwise map to the insertion point, and the
    // two changes there would overwrite each other.
    let mut regions: Vec<(Range<usize>, Vec<Splice>)> = Vec::new();
    for splice in rewrapped {
        let mut region = splice.range.clone();
        loop {
            let before = region.clone();
            for range in &placed {
                if range.start <= region.end && region.start <= range.end {
                    region = region.start.min(range.start)..region.end.max(range.end);
                }
            }
            if region == before {
                break;
            }
        }
        match regions.last_mut() {
            Some((last, inside)) if region.start < last.end => {
                *last = last.start.min(region.start)..last.end.max(region.end);
                inside.push(splice);
            }
            _ => regions.push((region, vec![splice])),
        }
    }
    let mut result: Vec<Splice> = Vec::new();
    for (region, inside) in regions {
        let (Some(start), Some(end)) = (original(region.start), original(region.end)) else {
            continue;
        };
        let local: Vec<Splice> = inside
            .into_iter()
            .map(|splice| Splice {
                range: splice.range.start - region.start..splice.range.end - region.start,
                text: splice.text,
            })
            .collect();
        result.push(Splice {
            range: start..end,
            text: apply(&edited.src[region], &local),
        });
    }
    for splice in splices {
        let covered = result.iter().any(|block| {
            block.range.start <= splice.range.start && splice.range.end <= block.range.end
        });
        if !covered {
            result.push(splice);
        }
    }
    result.sort_by_key(|splice| splice.range.start);
    Ok(result)
}

/// Move a heading and every heading in its section `by` levels, -1 to
/// promote and 1 to demote, so the section keeps its shape.
fn shift_headings(doc: &Doc, index: usize, by: isize) -> Result<Vec<Splice>, String> {
    let Kind::Heading(_) = doc.blocks[index].kind else {
        return Err("--promote and --demote take a heading".into());
    };
    let mut headings = Vec::new();
    let mut stack = vec![index];
    while let Some(block) = stack.pop() {
        if let Kind::Heading(level) = doc.blocks[block].kind {
            headings.push((block, level));
            stack.extend(doc.blocks[block].children.iter().copied());
        }
    }
    let mut splices = Vec::new();
    for (block, level) in headings {
        let wanted = level as isize + by;
        let line = doc.line_of(doc.blocks[block].own.start);
        if !(1..=6).contains(&wanted) {
            return Err(format!(
                "line {line}: a level-{level} heading cannot go {} a level",
                if by < 0 { "up" } else { "down" }
            ));
        }
        let wanted = wanted as usize;
        let own = doc.blocks[block].own.clone();
        let line_start = doc.src[..own.start].rfind('\n').map_or(0, |i| i + 1);
        let text = &doc.src[line_start..own.end];
        if doc.format == DocFormat::Pod {
            // "=headN": the digit is the sixth byte.
            let digit = line_start + text.find("=head").expect("a POD heading") + 5;
            splices.push(Splice {
                range: digit..digit + 1,
                text: wanted.to_string(),
            });
            continue;
        }
        let lead = text.len() - text.trim_start_matches(' ').len();
        let hashes = text[lead..].len() - text[lead..].trim_start_matches('#').len();
        if hashes > 0 {
            let start = line_start + lead;
            splices.push(Splice {
                range: start..start + hashes,
                text: "#".repeat(wanted),
            });
            continue;
        }
        // A setext heading: its underline sets level 1 or 2.
        let underline = text.trim_end().rsplit('\n').next().unwrap_or("");
        let at = line_start + text.trim_end().len() - underline.len();
        let rule = underline.trim();
        if wanted > 2 || !(rule.chars().all(|ch| ch == '=') || rule.chars().all(|ch| ch == '-')) {
            return Err(format!(
                "line {line}: an underlined heading can only be level 1 or 2; write it with # first"
            ));
        }
        let ch = if wanted == 1 { "=" } else { "-" };
        splices.push(Splice {
            range: at..at + underline.len(),
            text: underline.replace(['=', '-'], ch),
        });
    }
    splices.sort_by_key(|splice| splice.range.start);
    Ok(splices)
}

/// Turn paragraphs into code, or code into paragraphs wrapped to fit. In
/// POD, code is a verbatim paragraph; in markdown, a fenced code block. A
/// block target must be of the kind being converted; lines take in every
/// such block they touch.
fn convert_paragraphs(
    loaded: &Loaded,
    doc: &Doc,
    target: &Target,
    to_code: bool,
    lang: Option<&str>,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    let pod = doc.format == DocFormat::Pod;
    if loaded.code || doc.plain {
        return Err("--as code and --as para work on markdown and POD".into());
    }
    if pod && lang.is_some() {
        return Err("POD verbatim text has no language; drop --code-lang".into());
    }
    let wanted = |index: usize| {
        let block = &doc.blocks[index];
        if to_code {
            block.kind == Kind::Para
        } else {
            block.verbatim || block.code
        }
    };
    let what = if to_code { "paragraph" } else { "code" };
    let blocks = blocks_to_convert(doc, target, wanted, what)?;
    let mut splices = Vec::new();
    for index in blocks {
        let range = doc.blocks[index].range.clone();
        let source = &doc.src[range.clone()];
        let line = doc.line_of(range.start);
        let text = match (pod, to_code) {
            (true, true) => {
                let shown =
                    pod_shown_text(source).map_err(|error| format!("line {line}: {error}"))?;
                let indent = verbatim_indent(doc);
                shown
                    .lines()
                    .map(|text| match text.trim() {
                        "" => "\n".to_owned(),
                        text => format!("{indent}{text}\n"),
                    })
                    .collect()
            }
            (true, false) => {
                let mut text: String = source
                    .lines()
                    .map(|text| format!("{}\n", escape_pod_codes(text.trim())))
                    .collect();
                // A line starting with = would be read as a command.
                if text.starts_with('=') {
                    text.insert_str(0, "Z<>");
                }
                text
            }
            (false, true) => {
                let indent = &source[..source.len() - source.trim_start().len()];
                let joined: Vec<&str> = source.lines().map(str::trim).collect();
                let shown = markdown_shown_text(&joined.join("\n"))
                    .map_err(|error| format!("line {line}: {error}"))?;
                let longest = shown.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                let mut text = format!("{indent}{fence}{}\n", lang.unwrap_or(""));
                for code in shown.lines() {
                    match code.trim_end() {
                        "" => text.push('\n'),
                        code => text.push_str(&format!("{indent}{code}\n")),
                    }
                }
                text.push_str(&format!("{indent}{fence}\n"));
                text
            }
            (false, false) => markdown_code_to_text(source)
                .ok_or_else(|| format!("line {line}: the code block is empty"))?,
        };
        splices.push(Splice { range, text });
    }
    if to_code {
        return Ok(splices);
    }
    follow_up(loaded, splices, |edited, touched| {
        reflow_splices(edited, &prose_touching(edited, touched), ctx)
    })
}

/// A markdown code block's lines as paragraph text, escaped so it shows as
/// written, one paragraph for each run of lines between blank ones. None
/// when the block holds no text.
fn markdown_code_to_text(source: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let first = *lines.first()?;
    let fenced = first.trim_start().starts_with(['`', '~']);
    let (indent, body): (String, &[&str]) = if fenced {
        let end = if lines.len() > 1 && markdown::is_fence(lines[lines.len() - 1]) {
            lines.len() - 1
        } else {
            lines.len()
        };
        (
            first[..first.len() - first.trim_start().len()].to_owned(),
            &lines[1..end],
        )
    } else {
        // Indented code sits four columns in from the text around it.
        let least = lines
            .iter()
            .filter(|text| !text.trim().is_empty())
            .map(|text| display_width(&text[..text.len() - text.trim_start().len()]))
            .min()
            .unwrap_or(4);
        (" ".repeat(least.saturating_sub(4)), &lines[..])
    };
    let mut text = String::new();
    let mut gap = false;
    for code in body {
        let code = code.trim();
        if code.is_empty() {
            gap = !text.is_empty();
            continue;
        }
        if gap {
            text.push('\n');
            gap = false;
        }
        text.push_str(&format!("{indent}{}\n", escape_markdown(code)));
    }
    (!text.is_empty()).then_some(text)
}

/// The blocks a conversion works on: the target block, which must pass
/// `wanted`, or every block passing it that the lines touch.
fn blocks_to_convert(
    doc: &Doc,
    target: &Target,
    wanted: impl Fn(usize) -> bool,
    what: &str,
) -> Result<Vec<usize>, String> {
    match target {
        Target::Block(index) => {
            if !wanted(*index) {
                return Err(format!(
                    "line {}: this --as takes {}",
                    doc.line_of(doc.blocks[*index].range.start),
                    if what == "code" {
                        "code"
                    } else {
                        "a paragraph"
                    }
                ));
            }
            Ok(vec![*index])
        }
        Target::Lines(spans) => {
            let mut found: Vec<usize> = doc
                .all_blocks()
                .into_iter()
                .filter(|&index| {
                    let range = &doc.blocks[index].range;
                    wanted(index)
                        && spans
                            .iter()
                            .any(|span| span.start < range.end && range.start < span.end)
                })
                .collect();
            found.sort_by_key(|&index| doc.blocks[index].range.start);
            found.dedup();
            if found.is_empty() {
                return Err(format!("the selected lines hold no {what}"));
            }
            Ok(found)
        }
    }
}

/// Turn lists into bulleted or numbered ones, in the bullet or number
/// style the file uses elsewhere.
fn convert_lists(
    loaded: &Loaded,
    doc: &Doc,
    target: &Target,
    numbers: bool,
    ctx: &RenderCtx,
) -> Result<Vec<Splice>, String> {
    if loaded.code {
        return Err("--as bullets and --as numbers work on markdown, POD and plain text".into());
    }
    let lists = match target {
        Target::Block(index) => match doc.blocks[*index].kind {
            Kind::List => vec![*index],
            Kind::Item => parent_of(doc, *index).into_iter().collect(),
            _ => {
                return Err(format!(
                    "line {}: --as {} takes a list or an item",
                    doc.line_of(doc.blocks[*index].range.start),
                    if numbers { "numbers" } else { "bullets" }
                ))
            }
        },
        Target::Lines(spans) => {
            let lines: Vec<(usize, usize)> = spans
                .iter()
                .map(|span| (doc.line_of(span.start), doc.line_of(span.end - 1)))
                .collect();
            lists_touching(doc, &lines)
        }
    };
    if lists.is_empty() {
        return Err("the selected lines hold no list".into());
    }
    let markers: Vec<Marker> = doc
        .all_blocks()
        .into_iter()
        .filter_map(|index| doc.blocks[index].item.as_ref().map(|info| info.marker))
        .collect();
    let mode = if numbers {
        Markers::Numbers(
            markers
                .iter()
                .find_map(|marker| match marker {
                    Marker::Number(_, delimiter @ ('.' | ')')) => Some(*delimiter),
                    _ => None,
                })
                .unwrap_or('.'),
        )
    } else {
        Markers::Bullets(
            markers
                .iter()
                .find_map(|marker| match marker {
                    Marker::Bullet(ch) => Some(*ch),
                    _ => None,
                })
                .or(ctx.bullet)
                .unwrap_or('-'),
        )
    };
    let mode = avoid_merging(doc, &lists, mode)?;
    marker_splices(doc, &lists, mode, None)
}

/// Markdown runs two neighbouring lists together when their markers are
/// the same kind, a bullet character or a number delimiter. Pick another
/// marker when the converted lists would join a neighbour that way.
fn avoid_merging(doc: &Doc, lists: &[usize], mode: Markers) -> Result<Markers, String> {
    if doc.format != DocFormat::Markdown || doc.plain {
        return Ok(mode);
    }
    let first_marker = |list: usize| {
        doc.blocks[list]
            .children
            .iter()
            .find_map(|&child| doc.blocks[child].item.as_ref().map(|info| info.marker))
    };
    let mut taken: Vec<Marker> = Vec::new();
    for &list in lists {
        let siblings = match parent_of(doc, list) {
            Some(parent) => doc.blocks[parent].children.clone(),
            None => doc.roots.clone(),
        };
        let Some(at) = siblings.iter().position(|&index| index == list) else {
            continue;
        };
        let around = [at.checked_sub(1), Some(at + 1)];
        for neighbour in around.into_iter().flatten().filter_map(|i| siblings.get(i)) {
            if doc.blocks[*neighbour].kind == Kind::List && !lists.contains(neighbour) {
                taken.extend(first_marker(*neighbour));
            }
        }
    }
    let clashes = |mode: Markers| {
        taken.iter().any(|marker| match (mode, marker) {
            (Markers::Numbers(mine), Marker::Number(_, theirs)) => mine == *theirs,
            (Markers::Bullets(mine), Marker::Bullet(theirs)) => mine == *theirs,
            _ => false,
        })
    };
    let choices: Vec<Markers> = match mode {
        Markers::Numbers(delimiter) => [delimiter, '.', ')'].map(Markers::Numbers).to_vec(),
        Markers::Bullets(bullet) => [bullet, '-', '*', '+'].map(Markers::Bullets).to_vec(),
        Markers::Renumber => vec![mode],
    };
    choices
        .into_iter()
        .find(|&choice| !clashes(choice))
        .ok_or_else(|| {
            "the list's neighbours use every marker of that kind, so it would run into them; put text between them first".into()
        })
}

/// The text a markdown paragraph shows, for code: emphasis and code spans
/// give way to their text, and escapes to what they escape. A link or an
/// image has no plain form, so it is refused.
fn markdown_shown_text(text: &str) -> Result<String, String> {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut out = String::new();
    for event in Parser::new_ext(text, markdown::options()) {
        match event {
            Event::Text(text) | Event::Code(text) | Event::InlineHtml(text) | Event::Html(text) => {
                out.push_str(&text)
            }
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                return Err(format!(
                    "the link to {dest_url} has no form in code; rewrite it first"
                ))
            }
            Event::Start(Tag::Paragraph | Tag::Emphasis | Tag::Strong | Tag::Strikethrough)
            | Event::End(_) => {}
            Event::FootnoteReference(name) => out.push_str(&format!("[^{name}]")),
            _ => return Err("this does not read as one paragraph".into()),
        }
    }
    Ok(out)
}

/// Escape what markdown would read as markup, so text from code shows as
/// it is in a paragraph. An underscore inside a word starts no emphasis,
/// so it is left alone; a marker such as -, # or 1. is escaped only where
/// a rewrap could leave it starting a line.
fn escape_markdown(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let ends_word = |i: usize| chars.get(i).is_none_or(|ch| ch.is_whitespace());
    for (at, &ch) in chars.iter().enumerate() {
        let before = at.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(at + 1).copied();
        let starts_word = before.is_none_or(char::is_whitespace);
        let escape = match ch {
            '\\' | '`' | '*' | '[' | ']' | '<' | '&' | '~' | '|' => true,
            '_' => {
                !(before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric))
            }
            '#' => {
                starts_word && {
                    let run = chars[at..].iter().take_while(|&&ch| ch == '#').count();
                    ends_word(at + run)
                }
            }
            '-' | '+' | '>' => starts_word && ends_word(at + 1),
            '.' | ')' => {
                let digits = chars[..at]
                    .iter()
                    .rev()
                    .take_while(|ch| ch.is_ascii_digit())
                    .count();
                digits > 0
                    && chars[..at - digits]
                        .last()
                        .is_none_or(|ch| ch.is_whitespace())
                    && ends_word(at + 1)
            }
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// The indent of the file's first verbatim paragraph, so new ones match
/// it; four spaces when there is none.
fn verbatim_indent(doc: &Doc) -> String {
    doc.all_blocks()
        .into_iter()
        .filter(|&index| doc.blocks[index].verbatim)
        .min_by_key(|&index| doc.blocks[index].range.start)
        .and_then(|index| {
            doc.src[doc.blocks[index].range.clone()]
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| &line[..line.len() - line.trim_start().len()])
                .min_by_key(|indent| display_width(indent))
        })
        .unwrap_or("    ")
        .to_owned()
}

/// Escape what POD would read as a formatting code, as in C<, so verbatim
/// text keeps its look as an ordinary paragraph.
fn escape_pod_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if ch.is_ascii_uppercase() && chars.peek() == Some(&'<') {
            chars.next();
            out.push_str("E<lt>");
        }
    }
    out
}

/// The text a POD formatter shows for an ordinary paragraph: formatting
/// codes give way to their contents, E<...> to its character, and X<> and
/// Z<> to nothing. A link has no plain form, so it is refused.
fn pod_shown_text(src: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut pos = 0;
    shown_until(src, &mut pos, None, &mut out)?;
    Ok(out)
}

/// Copy the text of `src` from `pos` to `out` up to the end of the code
/// being read: `close` is how many > end it, None at the top level.
fn shown_until(
    src: &str,
    pos: &mut usize,
    close: Option<usize>,
    out: &mut String,
) -> Result<(), String> {
    let bytes = src.as_bytes();
    while *pos < src.len() {
        let rest = &src[*pos..];
        match close {
            Some(1) if rest.starts_with('>') => {
                *pos += 1;
                return Ok(());
            }
            Some(n) if n > 1 && rest.starts_with(char::is_whitespace) => {
                let after = rest.trim_start();
                if after.starts_with(&">".repeat(n)) {
                    *pos += rest.len() - after.len() + n;
                    return Ok(());
                }
            }
            _ => {}
        }
        if bytes[*pos].is_ascii_uppercase() && bytes.get(*pos + 1) == Some(&b'<') {
            let code = bytes[*pos] as char;
            let angles = rest[1..].len() - rest[1..].trim_start_matches('<').len();
            let after = &rest[1 + angles..];
            let inner_close = if angles > 1 && after.starts_with(char::is_whitespace) {
                *pos += 1 + angles + after.len() - after.trim_start().len();
                angles
            } else {
                *pos += 2;
                1
            };
            let mut inner = String::new();
            shown_until(src, pos, Some(inner_close), &mut inner)?;
            match code {
                'B' | 'I' | 'C' | 'F' | 'S' => out.push_str(&inner),
                'X' | 'Z' => {}
                'E' => out.push(pod_entity(&inner)?),
                'L' => {
                    return Err(format!(
                        "L<{inner}> is a link, which verbatim text cannot hold; rewrite it first"
                    ))
                }
                other => return Err(format!("{other}<{inner}> is not a POD formatting code")),
            }
            continue;
        }
        let ch = rest.chars().next().expect("not at the end");
        out.push(ch);
        *pos += ch.len_utf8();
    }
    match close {
        Some(_) => Err("a formatting code is not closed".into()),
        None => Ok(()),
    }
}

/// The character an E<...> escape stands for.
fn pod_entity(name: &str) -> Result<char, String> {
    let number = if let Some(hex) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else if name.len() > 1 && name.starts_with('0') {
        u32::from_str_radix(&name[1..], 8).ok()
    } else {
        name.parse::<u32>().ok()
    };
    if let Some(number) = number {
        return char::from_u32(number).ok_or_else(|| format!("E<{name}> is not a character"));
    }
    Ok(match name {
        "lt" => '<',
        "gt" => '>',
        "verbar" => '|',
        "sol" => '/',
        "quot" => '"',
        "amp" => '&',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            return Err(format!(
                "E<{name}> has no plain form here; replace it first"
            ))
        }
    })
}

/// Empty table of contents markers placed as composed content would be;
/// the list is filled in when the change is written.
fn toc_insert(
    doc: &Doc,
    target: &Target,
    action: Action,
    levels: (usize, usize),
) -> Result<Splice, String> {
    let markers = format!("{}\n{}\n", toc::marker(levels), toc::CLOSING);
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
        _ => return Err("--append --toc takes a heading".into()),
    })
}

/// Each table of contents rebuilt from the headings after it, where it
/// has fallen out of date.
fn toc_splices(doc: &Doc) -> Vec<Splice> {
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
fn tables_touching(doc: &Doc, ranges: &[(usize, usize)]) -> Vec<usize> {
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
fn tables_within(doc: &Doc, index: usize) -> Vec<usize> {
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
fn table_aligns(doc: &Doc, tables: &[usize]) -> Vec<Splice> {
    let candidates: Vec<Splice> = tables
        .iter()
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
fn row_splice(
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

/// The lists with an item on the given lines (1-based, inclusive).
fn lists_touching(doc: &Doc, ranges: &[(usize, usize)]) -> Vec<usize> {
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
fn lists_within(doc: &Doc, index: usize) -> Vec<usize> {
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
fn renumber_splices(doc: &Doc, lists: &[usize]) -> Vec<Splice> {
    // Renumbering skips what it cannot number rather than failing.
    marker_splices(doc, lists, Markers::Renumber, None).unwrap_or_default()
}

/// What to write for each item's marker.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Markers {
    /// Number in turn from the first item's number or label.
    Renumber,
    /// Bullets with this character.
    Bullets(char),
    /// Numbers from 1 with this delimiter.
    Numbers(char),
}

/// The number a list's items count from: its first item's number, or the
/// place of its first label, as 3 for c). None for a bulleted list.
fn list_start(doc: &Doc, list: usize) -> Option<usize> {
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
fn marker_splices(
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
fn after_renumbering(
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

enum Step {
    Edit(EditStep),
    Substitute(SubstituteStep),
}

impl Step {
    fn needs_format(&self) -> bool {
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
fn batch(args: &[OsString]) -> Result<ExitCode, String> {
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
        if own.format.is_some() || own.width.is_some() || own.output.is_some() {
            return Err(context(
                "give --format, --wrap-width, --stdout and --diff before the first step".into(),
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
    let loaded = Loaded::read(&file, common.format, needs_format)?;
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
fn shell_words(line: &str) -> Result<Vec<String>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_preserves_an_existing_temporary_file() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("cli-compose-text-temp-file-{pid}"));
        fs::create_dir(&dir).unwrap();
        let target = dir.join("doc.md");
        fs::write(&target, "Old text\n").unwrap();
        let occupied = dir.join(format!(".doc.md.{pid}-0.tmp"));
        fs::write(&occupied, "Other file\n").unwrap();

        let loaded = Loaded::read(target.to_str().unwrap(), None, true).unwrap();
        let result = loaded.write("New text\n");
        let updated = fs::read_to_string(target);
        let untouched = fs::read_to_string(occupied);
        let count = fs::read_dir(&dir).unwrap().count();
        fs::remove_dir_all(dir).unwrap();

        result.unwrap();
        assert_eq!(updated.unwrap(), "New text\n");
        assert_eq!(untouched.unwrap(), "Other file\n");
        assert_eq!(count, 2);
    }
}
