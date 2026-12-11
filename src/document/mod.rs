//! A lossless block model of markdown and POD files.
//!
//! The editor never reprints a document from a syntax tree. It finds the
//! byte range of each heading, list, item and paragraph, and replaces only
//! the lines it was asked to change; every other byte is copied through.
use std::ops::Range;

pub(crate) mod cli;
mod comments;
mod editorconfig;
mod include;
pub(crate) mod labels;
mod markdown;
mod plain;
mod pod;
pub(crate) mod tables;
pub(crate) mod toc;
mod versions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocFormat {
    Markdown,
    Pod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Heading(usize),
    List,
    Item,
    Para,
    /// A markdown table, whose children are its body rows.
    Table,
    Row,
    /// Code, verbatim, HTML and other blocks the editor leaves alone.
    Other,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Heading(_) => "heading",
            Kind::List => "list",
            Kind::Item => "item",
            Kind::Para => "para",
            Kind::Table => "table",
            Kind::Row => "row",
            Kind::Other => "block",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marker {
    Bullet(char),
    Number(usize, char),
    /// A POD =item with a label instead of a bullet or number.
    Definition,
    /// A plain-text marker such as "a)" or "(iv)", kept as the file has it.
    Label,
}

#[derive(Clone, Debug)]
pub(crate) struct ItemInfo {
    pub(crate) marker: Marker,
    /// Markdown: the column of the marker.
    pub(crate) indent: usize,
    /// Markdown: the width of the marker and the spaces after it.
    pub(crate) marker_width: usize,
    pub(crate) checkbox: Option<bool>,
    /// POD: the item text is on the =item line itself.
    pub(crate) inline_text: bool,
    /// Markdown: byte offsets of the marker and of the item's text.
    pub(crate) marker_offset: usize,
    pub(crate) text_offset: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub(crate) kind: Kind,
    /// Whole lines, from the start of the first to after the last newline.
    pub(crate) range: Range<usize>,
    /// The lines holding the block's own text: an item's first paragraph,
    /// a heading's line. Empty for blocks without text.
    pub(crate) own: Range<usize>,
    /// Whitespace-normalized text for selector matching.
    pub(crate) text: String,
    pub(crate) children: Vec<usize>,
    pub(crate) item: Option<ItemInfo>,
    /// Lists whose items are separated by blank lines.
    pub(crate) loose: bool,
    /// POD verbatim paragraph.
    pub(crate) verbatim: bool,
    /// Markdown code block, fenced or indented.
    pub(crate) code: bool,
    /// POD verbatim blocks: total indent of the enclosing =over blocks.
    pub(crate) over_indent: usize,
}

impl Block {
    fn new(kind: Kind, range: Range<usize>) -> Self {
        Self {
            kind,
            own: range.clone(),
            range,
            text: String::new(),
            children: Vec::new(),
            item: None,
            loose: false,
            verbatim: false,
            code: false,
            over_indent: 0,
        }
    }
}

pub(crate) struct Doc {
    pub(crate) format: DocFormat,
    pub(crate) src: String,
    pub(crate) blocks: Vec<Block>,
    /// Top-level blocks, with headings already nesting their sections.
    pub(crate) roots: Vec<usize>,
    /// Plain text: read line by line, with markdown's block kinds, and new
    /// text written plain.
    pub(crate) plain: bool,
    /// Where each line starts, so a byte offset finds its line without
    /// counting through the file.
    line_starts: Vec<usize>,
}

fn line_starts(src: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(src.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

impl Doc {
    pub(crate) fn parse(format: DocFormat, src: String) -> Self {
        let (blocks, flat) = match format {
            DocFormat::Markdown => markdown::parse(&src),
            DocFormat::Pod => pod::parse(&src),
        };
        let mut doc = Doc {
            format,
            line_starts: line_starts(&src),
            src,
            blocks,
            roots: Vec::new(),
            plain: false,
        };
        doc.roots = doc.nest_sections(flat);
        doc
    }

    pub(crate) fn parse_plain(src: String) -> Self {
        let (blocks, flat) = plain::parse(&src);
        let mut doc = Doc {
            format: DocFormat::Markdown,
            line_starts: line_starts(&src),
            src,
            blocks,
            roots: Vec::new(),
            plain: true,
        };
        doc.roots = doc.nest_sections(flat);
        doc
    }

    /// Give each heading the following blocks up to the next heading of the
    /// same or a higher level, and extend its range to cover them.
    fn nest_sections(&mut self, flat: Vec<usize>) -> Vec<usize> {
        let mut roots = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        for index in flat {
            if let Kind::Heading(level) = self.blocks[index].kind {
                while let Some(&top) = open.last() {
                    match self.blocks[top].kind {
                        Kind::Heading(other) if other >= level => {
                            open.pop();
                        }
                        _ => break,
                    }
                }
                match open.last() {
                    Some(&parent) => self.blocks[parent].children.push(index),
                    None => roots.push(index),
                }
                open.push(index);
            } else {
                match open.last() {
                    Some(&parent) => self.blocks[parent].children.push(index),
                    None => roots.push(index),
                }
            }
        }
        for &root in &roots {
            self.extend_section(root);
        }
        roots
    }

    fn extend_section(&mut self, index: usize) -> usize {
        let children = self.blocks[index].children.clone();
        let mut end = self.blocks[index].range.end;
        for child in children {
            end = end.max(self.extend_section(child));
        }
        self.blocks[index].range.end = end;
        end
    }

    /// The 1-based line holding byte `offset`.
    pub(crate) fn line_of(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= offset)
    }

    fn describe(&self, index: usize) -> String {
        let block = &self.blocks[index];
        let mut text: String = block.text.chars().take(60).collect();
        if block.text.chars().count() > 60 {
            text.push_str("...");
        }
        format!(
            "  line {}: {} {text}",
            self.line_of(block.range.start),
            if block.verbatim || block.code {
                "code"
            } else {
                block.kind.name()
            }
        )
    }

    /// All blocks below `scope` (the whole document when None).
    fn descendants(&self, scope: Option<usize>, nearest_of: Option<StepKind>) -> Vec<usize> {
        let mut found = Vec::new();
        let start = match scope {
            Some(index) => self.blocks[index].children.clone(),
            None => self.roots.clone(),
        };
        let mut stack: Vec<usize> = start.into_iter().rev().collect();
        while let Some(index) = stack.pop() {
            found.push(index);
            if nearest_of.is_some_and(|kind| kind.matches(&self.blocks[index])) {
                continue;
            }
            stack.extend(self.blocks[index].children.iter().rev());
        }
        found
    }

    /// The block a selector names; a selector ending in a line step is
    /// refused, since a line is not a block.
    pub(crate) fn resolve(&self, selector: &str) -> Result<usize, String> {
        match self.resolve_target(selector)? {
            Selected::Block(index) => Ok(index),
            Selected::Line(_) => Err(format!(
                "'{selector}' names a line, and this needs a block: use a heading, list, item or para step"
            )),
        }
    }

    /// The block or the line a selector names.
    pub(crate) fn resolve_target(&self, selector: &str) -> Result<Selected, String> {
        let steps = parse_selector(selector)?;
        let mut scope = None;
        for (position, step) in steps.iter().enumerate() {
            if step.kind == StepKind::Line {
                if position + 1 != steps.len() {
                    return Err(format!("'{}' must be the last selector step", step.raw));
                }
                return self.resolve_line(scope, step).map(Selected::Line);
            }
            let candidates: Vec<usize> = match &step.spec {
                Spec::Ordinal(_) => self.descendants(scope, Some(step.kind)),
                Spec::Prefix(_) => self.descendants(scope, None),
            }
            .into_iter()
            .filter(|&index| step.kind.matches(&self.blocks[index]))
            .collect();
            let matches: Vec<usize> = match &step.spec {
                Spec::Ordinal(n) => candidates.get(n - 1).copied().into_iter().collect(),
                // A block whose whole text is the text wins; then text
                // matches from the start of a block, so "Section 5" finds
                // "Section 5" even beside "Section 50"; when nothing starts
                // with it, blocks containing it, so "Block model" finds "3.
                // Block model". Either way exactly one must match.
                Spec::Prefix(prefix) => {
                    let prefix = normalize(prefix);
                    let exact: Vec<usize> = candidates
                        .iter()
                        .copied()
                        .filter(|&index| self.blocks[index].text == prefix)
                        .collect();
                    let starting: Vec<usize> = candidates
                        .iter()
                        .copied()
                        .filter(|&index| self.blocks[index].text.starts_with(&prefix))
                        .collect();
                    // A word or a version ends where the text does: "1.1"
                    // is 1.1 of 1.1, 1.1.2 and 1.10.
                    let ending: Vec<usize> = starting
                        .iter()
                        .copied()
                        .filter(|&index| {
                            let mut rest = self.blocks[index].text[prefix.len()..].chars();
                            match rest.next() {
                                Some('.' | '_') => {
                                    rest.next().is_none_or(|ch| !ch.is_alphanumeric())
                                }
                                Some(ch) => !ch.is_alphanumeric(),
                                None => true,
                            }
                        })
                        .collect();
                    if !exact.is_empty() {
                        exact
                    } else if !ending.is_empty() {
                        ending
                    } else if starting.is_empty() {
                        candidates
                            .iter()
                            .copied()
                            .filter(|&index| self.blocks[index].text.contains(&prefix))
                            .collect()
                    } else {
                        starting
                    }
                }
            };
            match matches.as_slice() {
                [one] => scope = Some(*one),
                [] => {
                    let mut message = format!("no {} matches '{}'", step.kind.name(), step.raw);
                    if candidates.is_empty() {
                        message.push_str(&format!("; there are no {} here", step.kind.plural()));
                    } else {
                        message.push_str("; candidates:");
                        for &index in candidates.iter().take(12) {
                            message.push('\n');
                            message.push_str(&self.describe(index));
                        }
                        if candidates.len() > 12 {
                            message
                                .push_str(&format!("\n  ... and {} more", candidates.len() - 12));
                        }
                    }
                    return Err(message);
                }
                many => {
                    let mut message = format!(
                        "'{}' matches {} {}; add text or a parent step to choose one:",
                        step.raw,
                        many.len(),
                        step.kind.plural()
                    );
                    for &index in many.iter().take(12) {
                        message.push('\n');
                        message.push_str(&self.describe(index));
                    }
                    return Err(message);
                }
            }
        }
        scope
            .map(Selected::Block)
            .ok_or_else(|| "empty selector".to_owned())
    }

    /// The one line inside `scope` whose text, without its indent and with
    /// whitespace collapsed, starts with the step's text; failing that, the
    /// one line containing it. Text written /RE/ is a regex instead, matched
    /// against each line as it stands.
    fn resolve_line(&self, scope: Option<usize>, step: &Step) -> Result<Range<usize>, String> {
        let Spec::Prefix(text) = &step.spec else {
            unreachable!("a line step's text is never a number")
        };
        // line:/RE/ matches a regex against each line as it stands.
        let pattern = match text
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'))
        {
            Some(pattern) if !pattern.is_empty() => Some(
                regex::Regex::new(pattern)
                    .map_err(|error| format!("'{}' is not a valid pattern: {error}", step.raw))?,
            ),
            _ => None,
        };
        let text = normalize(text);
        let within = scope.map_or(0..self.src.len(), |index| self.blocks[index].range.clone());
        let mut lines = Vec::new();
        let mut start = within.start;
        for piece in self.src[within.clone()].split_inclusive('\n') {
            lines.push((start..start + piece.len(), normalize(piece)));
            start += piece.len();
        }
        let pick = |test: &dyn Fn(&str) -> bool| -> Vec<&(Range<usize>, String)> {
            lines.iter().filter(|(_, line)| test(line)).collect()
        };
        let mut matches = match &pattern {
            Some(pattern) => lines
                .iter()
                .filter(|(range, _)| {
                    pattern.is_match(self.src[range.clone()].trim_end_matches(['\n', '\r']))
                })
                .collect(),
            None => pick(&|line| line.starts_with(&text)),
        };
        if matches.is_empty() && pattern.is_none() {
            matches = pick(&|line| line.contains(&text));
        }
        let show = |(range, line): &(Range<usize>, String)| {
            let mut shown: String = line.chars().take(60).collect();
            if line.chars().count() > 60 {
                shown.push_str("...");
            }
            format!("\n  line {}: {shown}", self.line_of(range.start))
        };
        match matches.as_slice() {
            [(range, _)] => Ok(range.clone()),
            [] => Err(format!("no line matches '{}'", step.raw)),
            many => {
                let mut message = format!(
                    "'{}' matches {} lines; add text or a parent step to choose one:",
                    step.raw,
                    many.len()
                );
                for found in many.iter().take(12) {
                    message.push_str(&show(found));
                }
                Err(message)
            }
        }
    }

    /// Blocks whose own text is prose the reflow and check commands handle.
    pub(crate) fn prose_blocks(&self) -> Vec<usize> {
        let mut found = Vec::new();
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(index) = stack.pop() {
            let block = &self.blocks[index];
            let prose = match self.format {
                DocFormat::Markdown => matches!(block.kind, Kind::Para | Kind::Item),
                // POD item text is either on the =item command, which is
                // never rewrapped, or in its first paragraph.
                DocFormat::Pod => block.kind == Kind::Para,
            };
            if prose && !block.own.is_empty() {
                found.push(index);
            }
            stack.extend(block.children.iter().rev());
        }
        found.sort_by_key(|&index| self.blocks[index].own.start);
        found.dedup_by_key(|index| self.blocks[*index].own.clone());
        // Text copied from another file is wrapped as it is there.
        if self.format == DocFormat::Markdown && !self.plain {
            let copies = include::regions(&self.src);
            found.retain(|&index| {
                let start = self.blocks[index].own.start;
                !copies.iter().any(|copy| copy.body.contains(&start))
            });
        }
        found
    }

    /// Every block, depth first.
    pub(crate) fn all_blocks(&self) -> Vec<usize> {
        let mut found = Vec::new();
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(index) = stack.pop() {
            found.push(index);
            stack.extend(self.blocks[index].children.iter().rev());
        }
        found
    }
}

pub(crate) fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extend a byte range to whole lines and drop trailing blank lines.
pub(crate) fn whole_lines(src: &str, range: Range<usize>) -> Range<usize> {
    let start = src[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let mut end = range.end.max(start);
    if end > start && src.as_bytes()[end - 1] != b'\n' {
        end = src[end..].find('\n').map_or(src.len(), |i| end + i + 1);
    }
    // Drop blank lines at the end.
    while end > start {
        let body = &src[start..end];
        let body = body.strip_suffix('\n').unwrap_or(body);
        let last = body.rfind('\n').map_or(0, |i| i + 1);
        if !body[last..].trim().is_empty() {
            break;
        }
        end = start + last;
    }
    start..end
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepKind {
    Heading(Option<usize>),
    List,
    Item,
    Para,
    /// A markdown code block or a POD verbatim paragraph.
    Code,
    Table,
    Row,
    Line,
}

/// What a selector names: a block, or one line.
pub(crate) enum Selected {
    Block(usize),
    Line(Range<usize>),
}

impl StepKind {
    fn matches(self, block: &Block) -> bool {
        if self == StepKind::Code {
            return block.verbatim || block.code;
        }
        match (self, block.kind) {
            (StepKind::Heading(None), Kind::Heading(_)) => true,
            (StepKind::Heading(Some(want)), Kind::Heading(level)) => want == level,
            (StepKind::List, Kind::List)
            | (StepKind::Item, Kind::Item)
            | (StepKind::Para, Kind::Para)
            | (StepKind::Table, Kind::Table)
            | (StepKind::Row, Kind::Row) => true,
            _ => false,
        }
    }

    fn plural(self) -> String {
        match self {
            StepKind::Code => "code blocks".to_owned(),
            other => format!("{}s", other.name()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            StepKind::Heading(_) => "heading",
            StepKind::List => "list",
            StepKind::Item => "item",
            StepKind::Para => "para",
            StepKind::Code => "code",
            StepKind::Table => "table",
            StepKind::Row => "row",
            StepKind::Line => "line",
        }
    }
}

#[derive(Debug)]
enum Spec {
    Prefix(String),
    Ordinal(usize),
}

#[derive(Debug)]
struct Step {
    kind: StepKind,
    spec: Spec,
    raw: String,
}

fn step_kind(name: &str) -> Option<StepKind> {
    Some(match name {
        "heading" => StepKind::Heading(None),
        "list" => StepKind::List,
        "item" => StepKind::Item,
        "para" => StepKind::Para,
        "code" | "verbatim" => StepKind::Code,
        "table" => StepKind::Table,
        "row" => StepKind::Row,
        "line" => StepKind::Line,
        _ => {
            let level = name.strip_prefix("head")?.parse::<usize>().ok()?;
            if !(1..=6).contains(&level) {
                return None;
            }
            StepKind::Heading(Some(level))
        }
    })
}

/// Whether a selector is a single line step, which needs no block
/// structure and so works on a file of any format.
pub(crate) fn names_a_line_only(selector: &str) -> bool {
    parse_selector(selector)
        .is_ok_and(|steps| matches!(steps.as_slice(), [step] if step.kind == StepKind::Line))
}

/// Parse `kind:spec/kind:spec`. A step boundary is a '/' followed by a
/// known kind and ':', so prefixes may themselves contain slashes.
fn parse_selector(selector: &str) -> Result<Vec<Step>, String> {
    let mut boundaries = vec![0];
    for (index, _) in selector.match_indices('/') {
        let rest = &selector[index + 1..];
        if let Some((name, _)) = rest.split_once(':') {
            if step_kind(name).is_some() {
                boundaries.push(index + 1);
            }
        }
    }
    let mut steps = Vec::new();
    for (i, &start) in boundaries.iter().enumerate() {
        let end = boundaries
            .get(i + 1)
            .map_or(selector.len(), |next| next - 1);
        let raw = &selector[start..end];
        let (name, spec) = raw
            .split_once(':')
            .ok_or_else(|| format!("selector step '{raw}' must be KIND:TEXT or KIND:NUMBER"))?;
        let kind = step_kind(name).ok_or_else(|| {
            format!(
                "unknown selector kind '{name}'; use heading, head1 to head6, list, item, para, code, table, row or line"
            )
        })?;
        let spec = spec.trim();
        if spec.is_empty() {
            return Err(format!("selector step '{raw}' needs text or a number"));
        }
        // A line is found by its text alone; --lines takes line numbers.
        // Text in double quotes is text, so item:"2024" finds an item
        // starting with 2024 rather than the 2024th item.
        let quoted = spec
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|text| !text.is_empty());
        let spec = if let Some(text) = quoted {
            Spec::Prefix(text.to_owned())
        } else if kind != StepKind::Line && spec.chars().all(|ch| ch.is_ascii_digit()) {
            let n = spec
                .parse::<usize>()
                .map_err(|_| format!("bad number in '{raw}'"))?;
            if n == 0 {
                return Err(format!("selector numbers start at 1 in '{raw}'"));
            }
            Spec::Ordinal(n)
        } else {
            Spec::Prefix(spec.to_owned())
        };
        steps.push(Step {
            kind,
            spec,
            raw: raw.to_owned(),
        });
    }
    Ok(steps)
}

/// A replacement of whole lines.
#[derive(Clone, Debug)]
pub(crate) struct Splice {
    pub(crate) range: Range<usize>,
    pub(crate) text: String,
}

pub(crate) fn apply(src: &str, splices: &[Splice]) -> String {
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|splice| splice.range.start);
    let mut output = String::with_capacity(src.len());
    let mut copied = 0;
    for splice in sorted {
        output.push_str(&src[copied..splice.range.start]);
        output.push_str(&splice.text);
        copied = splice.range.end;
    }
    output.push_str(&src[copied..]);
    output
}

/// Widen splices to whole lines, merging those that share a line, so a
/// change inside a line shows as that line replaced.
fn whole_line_splices(src: &str, splices: &[Splice]) -> Vec<Splice> {
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|splice| splice.range.start);
    let mut merged: Vec<(Range<usize>, Vec<&Splice>)> = Vec::new();
    for splice in sorted {
        let start = src[..splice.range.start].rfind('\n').map_or(0, |i| i + 1);
        let end = if splice.range.end > start && src.as_bytes()[splice.range.end - 1] == b'\n' {
            splice.range.end
        } else {
            src[splice.range.end..]
                .find('\n')
                .map_or(src.len(), |i| splice.range.end + i + 1)
        };
        match merged.last_mut() {
            Some((range, group)) if start < range.end => {
                range.end = range.end.max(end);
                group.push(splice);
            }
            _ => merged.push((start..end, vec![splice])),
        }
    }
    merged
        .into_iter()
        .map(|(range, group)| {
            let mut text = String::new();
            let mut copied = range.start;
            for splice in group {
                text.push_str(&src[copied..splice.range.start]);
                text.push_str(&splice.text);
                copied = splice.range.end;
            }
            text.push_str(&src[copied..range.end]);
            Splice { range, text }
        })
        .collect()
}

/// Shrink a splice to the lines it actually changes, or None if it changes
/// nothing.
fn minimize(src: &str, splice: &Splice) -> Option<Splice> {
    let old: Vec<&str> = src[splice.range.clone()].split_inclusive('\n').collect();
    let new: Vec<&str> = splice.text.split_inclusive('\n').collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if head + tail == old.len() && head + tail == new.len() {
        return None;
    }
    let start = splice.range.start + old[..head].iter().map(|line| line.len()).sum::<usize>();
    let end = splice.range.end
        - old[old.len() - tail..]
            .iter()
            .map(|line| line.len())
            .sum::<usize>();
    Some(Splice {
        range: start..end,
        text: new[head..new.len() - tail].concat(),
    })
}

/// Split a whole-line splice into the runs of lines it changes, leaving
/// out lines it keeps, so a rewrapped comment's diff shows only the lines
/// that moved. Large splices are only trimmed at their ends.
fn split_unchanged(src: &str, splice: &Splice) -> Vec<Splice> {
    let Some(splice) = minimize(src, splice) else {
        return Vec::new();
    };
    let old: Vec<&str> = src[splice.range.clone()].split_inclusive('\n').collect();
    let new: Vec<&str> = splice.text.split_inclusive('\n').collect();
    if old.len() * new.len() > 1_000_000 || old.is_empty() || new.is_empty() {
        return vec![splice];
    }
    // Longest common subsequence of lines, from the end.
    let mut table = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut found = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut offset = splice.range.start;
    let mut pending: Option<(usize, usize, String)> = None;
    let flush = |pending: &mut Option<(usize, usize, String)>, found: &mut Vec<Splice>| {
        if let Some((start, end, text)) = pending.take() {
            found.push(Splice {
                range: start..end,
                text,
            });
        }
    };
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            flush(&mut pending, &mut found);
            offset += old[i].len();
            i += 1;
            j += 1;
        } else if j < new.len() && (i == old.len() || table[i][j + 1] >= table[i + 1][j]) {
            pending
                .get_or_insert((offset, offset, String::new()))
                .2
                .push_str(new[j]);
            j += 1;
        } else {
            let entry = pending.get_or_insert((offset, offset, String::new()));
            offset += old[i].len();
            entry.1 = offset;
            i += 1;
        }
    }
    flush(&mut pending, &mut found);
    found
}

/// A unified diff of line-aligned splices.
pub(crate) fn unified_diff(name: &str, src: &str, splices: &[Splice]) -> String {
    const CONTEXT: usize = 3;
    let splices: Vec<Splice> = whole_line_splices(src, splices)
        .iter()
        .flat_map(|splice| split_unchanged(src, splice))
        .collect();
    if splices.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut offset = 0;
    for line in &lines {
        starts.push(offset);
        offset += line.len();
    }
    starts.push(offset);
    let line_at = |offset: usize| starts.partition_point(|&start| start < offset);
    let mut edits: Vec<(usize, usize, Vec<&str>)> = splices
        .iter()
        .map(|splice| {
            (
                line_at(splice.range.start),
                line_at(splice.range.end),
                splice.text.split_inclusive('\n').collect(),
            )
        })
        .collect();
    edits.sort_by_key(|edit| edit.0);
    // An absolute path gives "a/home/...", as git writes it, not "a//home".
    let shown = name.trim_start_matches('/');
    let mut output = format!("--- a/{shown}\n+++ b/{shown}\n");
    let mut i = 0;
    let mut shift: isize = 0;
    while i < edits.len() {
        let mut j = i;
        while j + 1 < edits.len() && edits[j + 1].0 <= edits[j].1 + 2 * CONTEXT {
            j += 1;
        }
        let old_start = edits[i].0.saturating_sub(CONTEXT);
        let old_end = (edits[j].1 + CONTEXT).min(lines.len());
        let mut body = String::new();
        let mut cursor = old_start;
        let mut new_count = 0;
        for edit in &edits[i..=j] {
            for line in &lines[cursor..edit.0] {
                push_diff_line(&mut body, ' ', line);
                new_count += 1;
            }
            for line in &lines[edit.0..edit.1] {
                push_diff_line(&mut body, '-', line);
            }
            for line in &edit.2 {
                push_diff_line(&mut body, '+', line);
                new_count += 1;
            }
            cursor = edit.1;
        }
        for line in &lines[cursor..old_end] {
            push_diff_line(&mut body, ' ', line);
            new_count += 1;
        }
        let old_count = old_end - old_start;
        let new_start = (old_start as isize + shift) as usize;
        output.push_str(&format!(
            "@@ -{} +{} @@\n",
            hunk_range(old_start, old_count),
            hunk_range(new_start, new_count)
        ));
        output.push_str(&body);
        for edit in &edits[i..=j] {
            shift += edit.2.len() as isize - (edit.1 - edit.0) as isize;
        }
        i = j + 1;
    }
    output
}

fn hunk_range(start: usize, count: usize) -> String {
    match count {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{count}", start + 1),
    }
}

fn push_diff_line(body: &mut String, mark: char, line: &str) {
    body.push(mark);
    body.push_str(line);
    if !line.ends_with('\n') {
        body.push_str("\n\\ No newline at end of file\n");
    }
}

#[cfg(test)]
mod tests;
