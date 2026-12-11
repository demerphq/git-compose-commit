//! Include regions in markdown: text copied from another file between
//! marker comments, so a document's examples are the code its tests run.
//!
//! ````text
//! <!-- include t/basic.t#synopsis -->
//!
//! ```perl
//! my $doc = Doc->new;
//! ```
//!
//! <!-- /include -->
//! ````
//!
//! The opening marker names the file, relative to the document, and
//! optionally a region of it marked as mdBook marks one, by lines holding
//! `ANCHOR: synopsis` and `ANCHOR_END: synopsis`, usually in comments.
//! Code is fenced in the language its extension suggests; markdown is
//! copied in as it is. The copy is refreshed only on request, never by an
//! unrelated edit, since refreshing reads other files.
use std::ops::Range;
use std::path::{Path, PathBuf};

pub(crate) const CLOSING: &str = "<!-- /include -->";

/// What an opening marker asks for: `PATH[#ANCHOR] [raw | lang=LANG]`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    pub(crate) path: String,
    pub(crate) anchor: Option<String>,
    /// The fence's language; None means the extension's, or none.
    lang: Option<String>,
    /// Copy the text in as it is, without a fence.
    raw: bool,
}

impl Spec {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        if text.contains("-->") {
            return Err("an include cannot hold -->, which would end its marker".into());
        }
        let mut words = text.split_whitespace();
        let target = words
            .next()
            .ok_or("an include names a file, such as t/basic.t#synopsis")?;
        let (path, anchor) = match target.split_once('#') {
            Some((path, anchor)) if !anchor.is_empty() && is_anchor_name(anchor) => {
                (path, Some(anchor.to_owned()))
            }
            Some(_) => {
                return Err(format!(
                    "'{target}' needs an anchor name of letters, digits, _ and - after #"
                ))
            }
            None => (target, None),
        };
        if path.is_empty() {
            return Err("an include names a file before #".into());
        }
        let mut spec = Spec {
            path: path.to_owned(),
            anchor,
            lang: None,
            raw: false,
        };
        for word in words {
            if word == "raw" && !spec.raw {
                spec.raw = true;
            } else if let Some(lang) = word.strip_prefix("lang=") {
                if lang.is_empty() || spec.lang.is_some() {
                    return Err(format!("'{word}' needs one language, such as lang=perl"));
                }
                spec.lang = Some(lang.to_owned());
            } else {
                return Err(format!(
                    "unknown include option '{word}'; give raw or lang=LANG after the file"
                ));
            }
        }
        if spec.raw && spec.lang.is_some() {
            return Err("an include is raw or has a language, not both".into());
        }
        if !spec.raw && spec.lang.is_none() && is_markdown(&spec.path) {
            spec.raw = true;
        }
        Ok(spec)
    }

    /// The language to fence the text in, if any.
    fn fence_lang(&self) -> Option<&str> {
        self.lang.as_deref().or_else(|| language_for(&self.path))
    }
}

/// The opening marker for a spec as written.
pub(crate) fn marker(spec: &str) -> String {
    format!("<!-- include {} -->", spec.trim())
}

fn is_anchor_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn is_markdown(path: &str) -> bool {
    matches!(
        extension(path).as_str(),
        "md" | "markdown" | "mdown" | "mkd"
    )
}

/// The fence language GitHub highlights for a file's extension.
fn language_for(path: &str) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "pl" | "pm" | "t" | "pmc" | "psgi" => "perl",
        "pod" => "pod",
        "rs" => "rust",
        "py" => "python",
        "rb" => "ruby",
        "sh" | "bash" => "sh",
        "c" | "h" | "xs" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "go" => "go",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" => "typescript",
        "java" => "java",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sql" => "sql",
        "html" | "htm" => "html",
        "css" => "css",
        "diff" | "patch" => "diff",
        "mk" => "make",
        _ => return None,
    })
}

/// An include region in a document.
pub(crate) struct Region {
    /// The opening marker's line.
    pub(crate) opening: Range<usize>,
    /// Between the markers: where the copied text goes.
    pub(crate) body: Range<usize>,
    /// The marker's text after "include", as written.
    pub(crate) spec: String,
    /// The opening marker's indent, such as that of a list item around it.
    pub(crate) indent: String,
}

impl Region {
    /// `body` indented as the marker is, so a copy inside a list item stays
    /// inside it.
    pub(crate) fn indented(&self, body: &str) -> String {
        body.split_inclusive('\n')
            .map(|line| {
                if line.trim().is_empty() {
                    line.to_owned()
                } else {
                    format!("{}{line}", self.indent)
                }
            })
            .collect()
    }
}

/// The include regions in `src`, skipping markers inside code. An opening
/// marker without a closing one is not a region.
pub(crate) fn regions(src: &str) -> Vec<Region> {
    scan(src).0
}

/// Where each include marker without a partner starts.
pub(crate) fn unpaired(src: &str) -> Vec<usize> {
    scan(src).1
}

fn scan(src: &str) -> (Vec<Region>, Vec<usize>) {
    let mut found = Vec::new();
    let mut unpaired = Vec::new();
    let mut open: Option<(Range<usize>, String)> = None;
    for (line, text) in super::markdown::marker_comments(src) {
        if text == "/include" {
            if let Some((opening, spec)) = open.take() {
                let marker = &src[opening.clone()];
                found.push(Region {
                    body: opening.end..line.start,
                    indent: marker[..marker.len() - marker.trim_start().len()].to_owned(),
                    opening,
                    spec,
                });
            } else {
                unpaired.push(line.start);
            }
        } else if let Some(rest) = text.strip_prefix("include") {
            if rest.starts_with(char::is_whitespace) {
                if let Some((opening, _)) = open.replace((line, rest.trim().to_owned())) {
                    unpaired.push(opening.start);
                }
            }
        }
    }
    unpaired.extend(open.map(|(opening, _)| opening.start));
    (found, unpaired)
}

/// Does `src` hold an include marker of either kind?
pub(crate) fn has_markers(src: &str) -> bool {
    super::markdown::marker_comments(src)
        .iter()
        .any(|(_, text)| *text == "/include" || text.starts_with("include "))
}

/// The directory that bounds what a document may include: the work tree
/// of the repository holding it, or its own directory outside one.
fn boundary(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

/// Read the file a spec names, relative to the document at `document`.
/// It must lie inside the document's repository, so a document from
/// elsewhere cannot copy private files into itself.
fn read(document: &Path, spec: &Spec) -> Result<String, String> {
    if Path::new(&spec.path).is_absolute() {
        return Err(format!(
            "{} is an absolute path; an include is relative to the document",
            spec.path
        ));
    }
    // A document reached through a symlink is still where it is stored.
    let dir = document
        .canonicalize()
        .map_err(|error| format!("could not resolve {}: {error}", document.display()))?;
    let dir = dir.parent().unwrap_or(&dir).to_path_buf();
    let target = dir
        .join(&spec.path)
        .canonicalize()
        .map_err(|error| format!("could not read {}: {error}", spec.path))?;
    if !target.starts_with(boundary(&dir)) {
        return Err(format!(
            "{} is outside the document's repository",
            spec.path
        ));
    }
    let bytes =
        std::fs::read(&target).map_err(|error| format!("could not read {}: {error}", spec.path))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8", spec.path))?;
    Ok(text.replace("\r\n", "\n"))
}

/// An `ANCHOR: name` or `ANCHOR_END: name` line: whether it ends a region,
/// and the name.
fn anchor_line(line: &str) -> Option<(bool, &str)> {
    let (end, rest) = if let Some(at) = line.find("ANCHOR_END:") {
        (true, &line[at + "ANCHOR_END:".len()..])
    } else {
        let at = line.find("ANCHOR:")?;
        (false, &line[at + "ANCHOR:".len()..])
    };
    let name: &str = rest
        .trim_start()
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '-'))
        .next()
        .unwrap_or("");
    (!name.is_empty()).then_some((end, name))
}

/// The lines of `text` a spec asks for: all of them, or those between its
/// anchor lines. Lines marking any anchor are dropped, as mdBook drops
/// them, so regions may nest and overlap.
fn select(text: &str, spec: &Spec) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let mut inside = spec.anchor.is_none();
    let mut seen = false;
    for line in text.lines() {
        if let Some((end, name)) = anchor_line(line) {
            if Some(name) == spec.anchor.as_deref() {
                if end && inside {
                    return Ok(lines);
                }
                if !end && !seen {
                    inside = true;
                    seen = true;
                }
            }
            continue;
        }
        if inside {
            lines.push(line.to_owned());
        }
    }
    match (&spec.anchor, seen) {
        (None, _) => Ok(lines),
        (Some(anchor), false) => Err(format!("{} has no ANCHOR: {anchor} line", spec.path)),
        (Some(anchor), true) => Err(format!(
            "{} has no ANCHOR_END: {anchor} line after its ANCHOR: line",
            spec.path
        )),
    }
}

/// Remove the indent every non-blank line shares, and the blank lines at
/// either end.
pub(crate) fn dedent(mut lines: Vec<String>) -> String {
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let first = lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(lines.len());
    let lines = &lines[first..];
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start().len()])
        .reduce(|common, indent| {
            let shared = common
                .bytes()
                .zip(indent.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            &common[..shared]
        })
        .unwrap_or("")
        .len();
    let mut out = String::new();
    for line in lines {
        out.push_str(line.get(indent..).unwrap_or("").trim_end());
        out.push('\n');
    }
    out
}

/// The text between the markers for a spec: a blank line, the copied
/// text, fenced unless raw, and a blank line.
pub(crate) fn body(document: &Path, spec: &str) -> Result<String, String> {
    let spec = Spec::parse(spec)?;
    let text = dedent(select(&read(document, &spec)?, &spec)?);
    if text.is_empty() {
        return Ok("\n".to_owned());
    }
    if spec.raw {
        // Markers inside the copy would end the region early.
        if has_markers(&text) || !super::toc::regions(&text).is_empty() {
            return Err(format!(
                "{} holds include or table of contents markers of its own, which cannot be copied raw",
                spec.path
            ));
        }
        return Ok(format!("\n{text}\n"));
    }
    // A fence longer than any run of backticks starting a line in the text.
    let longest = text
        .lines()
        .map(|line| {
            line.trim_start()
                .chars()
                .take_while(|&ch| ch == '`')
                .count()
        })
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    Ok(format!(
        "\n{fence}{}\n{text}{fence}\n\n",
        spec.fence_lang().unwrap_or("")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_parse_and_default_by_extension() {
        let spec = Spec::parse("t/basic.t#synopsis").unwrap();
        assert_eq!(spec.path, "t/basic.t");
        assert_eq!(spec.anchor.as_deref(), Some("synopsis"));
        assert_eq!(spec.fence_lang(), Some("perl"));
        assert!(!spec.raw);
        assert!(Spec::parse("docs/part.md").unwrap().raw);
        assert!(!Spec::parse("docs/part.md lang=markdown").unwrap().raw);
        assert_eq!(Spec::parse("x.unknown").unwrap().fence_lang(), None);
        assert_eq!(Spec::parse("x.c lang=xs").unwrap().fence_lang(), Some("xs"));
        for bad in [
            "",
            "#a",
            "x#",
            "x#a b",
            "x raw lang=c",
            "x lang=",
            "x raw raw",
        ] {
            assert!(Spec::parse(bad).is_err(), "{bad:?} parsed");
        }
    }

    #[test]
    fn regions_need_both_markers_outside_code() {
        let src = "<!-- include a.pl -->\nx\n<!-- /include -->\n```\n<!-- include b.pl -->\n<!-- /include -->\n```\n<!-- included -->\n<!-- /include -->\n<!-- include c.pl -->\n";
        let found = regions(src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].spec, "a.pl");
        assert_eq!(&src[found[0].body.clone()], "x\n");
        assert_eq!(&src[found[0].opening.clone()], "<!-- include a.pl -->\n");
    }

    #[test]
    fn anchors_select_and_drop_marker_lines() {
        let text = "a\n  # ANCHOR: all\n  # ANCHOR: inner\n  b\n    c\n  # ANCHOR_END: inner\n  d\n  # ANCHOR_END: all\n";
        let spec = |anchor: &str| Spec::parse(&format!("x.pl#{anchor}")).unwrap();
        assert_eq!(dedent(select(text, &spec("all")).unwrap()), "b\n  c\nd\n");
        assert_eq!(dedent(select(text, &spec("inner")).unwrap()), "b\n  c\n");
        assert!(select(text, &spec("missing"))
            .unwrap_err()
            .contains("no ANCHOR: missing"));
        assert!(select("# ANCHOR: open\nx\n", &spec("open"))
            .unwrap_err()
            .contains("no ANCHOR_END: open"));
        // A name that only starts the same is another anchor.
        assert!(select("# ANCHOR: alls\nx\n# ANCHOR_END: alls\n", &spec("all")).is_err());
    }
}
