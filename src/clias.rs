//! Serve CLIAS queries from a catalog supplied by the calling CLI.

use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

pub const OPTION_PREFIX: &str = "--agent-usage-";

/// A skill and its supporting files. `document` holds the original `SKILL.md`
/// bytes. The caller supplies a valid document with a front matter name that
/// matches `name`. `description` is the printable ASCII text for the listing.
pub struct Skill<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub document: &'a [u8],
    pub files: &'a [SupportingFile<'a>],
}

/// A file whose path is relative to the skill's directory and uses `/`.
pub struct SupportingFile<'a> {
    pub path: &'a str,
    pub contents: &'a [u8],
}

/// Serve a standalone query. Pass the CLIAS arguments without the executable
/// name. The catalog order determines the order of the skill listing.
/// Report returned errors on stderr and exit nonzero. For directory writes,
/// use a trusted destination parent and keep the new tree free of concurrent
/// modifications until the operation finishes.
pub fn write_response(
    args: &[impl AsRef<OsStr>],
    skills: &[Skill<'_>],
    mut out: impl Write,
) -> io::Result<()> {
    let (query, destination) = match args {
        [arg] => (arg.as_ref(), None),
        [first, second] => {
            let (first, second) = (first.as_ref(), second.as_ref());
            if let Some(path) = output_directory(second) {
                (first, Some(path))
            } else if let Some(path) = output_directory(first) {
                (second, Some(path))
            } else {
                return Err(invalid("agent usage options must be used alone".into()));
            }
        }
        _ => return Err(invalid("expected a standalone agent usage query".into())),
    };
    let query = query
        .to_str()
        .ok_or_else(|| invalid("invalid agent usage option".into()))?;
    validate_catalog(skills)?;
    if query == "--agent-usage-list-skills" && destination.is_none() {
        for skill in skills {
            writeln!(out, "{}\t{}", skill.name, skill.description)?;
        }
        return Ok(());
    }
    let name = query
        .strip_prefix("--agent-usage-show-skill=")
        .ok_or_else(|| invalid(format!("invalid agent usage query '{query}'")))?;
    if let Some(path) = destination {
        if path.as_os_str().is_empty() {
            return Err(invalid("agent usage output directory is empty".into()));
        }
        let selected = if name == "ALL" {
            skills
        } else {
            std::slice::from_ref(find_skill(skills, name)?)
        };
        return write_directory(path, selected);
    }
    out.write_all(find_skill(skills, name)?.document)
}

fn output_directory(arg: &OsStr) -> Option<&Path> {
    let bytes = arg
        .as_encoded_bytes()
        .strip_prefix(b"--agent-usage-output-dir=")?;
    // SAFETY: The suffix follows an ASCII prefix in the original OS string.
    Some(Path::new(unsafe {
        OsStr::from_encoded_bytes_unchecked(bytes)
    }))
}

fn find_skill<'a, 'b>(skills: &'a [Skill<'b>], name: &str) -> io::Result<&'a Skill<'b>> {
    skills
        .iter()
        .find(|skill| skill.name == name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("unknown skill '{name}'")))
}

fn validate_catalog(skills: &[Skill<'_>]) -> io::Result<()> {
    let mut names = HashSet::new();
    for skill in skills {
        let name = skill.name;
        if name.len() > 64
            || !valid_component(name)
            || !name.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
        {
            return Err(invalid(format!("invalid skill name '{name}'")));
        }
        if !names.insert(name) {
            return Err(invalid(format!("duplicate skill name '{name}'")));
        }
        if !skill
            .description
            .bytes()
            .all(|byte| matches!(byte, b' '..=b'~'))
            || skill.description.bytes().all(|byte| byte == b' ')
        {
            return Err(invalid(format!("invalid description for skill '{name}'")));
        }
        validate_paths(skill)?;
    }
    Ok(())
}

fn validate_paths(skill: &Skill<'_>) -> io::Result<()> {
    let mut entries = HashMap::new();
    for path in std::iter::once("SKILL.md").chain(skill.files.iter().map(|file| file.path)) {
        if !path.split('/').all(valid_component) {
            return Err(invalid(format!("invalid path '{}/{path}'", skill.name)));
        }
        let boundaries = path.match_indices('/').map(|(index, _)| index);
        for end in boundaries.chain(std::iter::once(path.len())) {
            let prefix = &path[..end];
            let is_file = end == path.len();
            match entries.entry(prefix.to_ascii_lowercase()) {
                Entry::Vacant(slot) => {
                    slot.insert((prefix, is_file));
                }
                Entry::Occupied(slot) if !is_file && *slot.get() == (prefix, false) => {}
                Entry::Occupied(_) => {
                    return Err(invalid(format!(
                        "conflicting path '{}/{prefix}'",
                        skill.name
                    )));
                }
            }
        }
    }
    Ok(())
}

fn valid_component(component: &str) -> bool {
    if component.is_empty()
        || component.ends_with('.')
        || !component
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    {
        return false;
    }
    let base = component.split('.').next().unwrap_or_default();
    !matches!(
        base.to_ascii_uppercase().as_bytes(),
        b"CON"
            | b"PRN"
            | b"AUX"
            | b"NUL"
            | [b'C', b'O', b'M', b'1'..=b'9']
            | [b'L', b'P', b'T', b'1'..=b'9']
    )
}

fn write_directory(destination: &Path, skills: &[Skill<'_>]) -> io::Result<()> {
    fs::create_dir(destination).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("could not create {destination:?}: {error}"),
        )
    })?;
    let result: io::Result<()> = (|| {
        for skill in skills {
            let root = destination.join(skill.name);
            fs::create_dir(&root)?;
            File::create_new(root.join("SKILL.md"))?.write_all(skill.document)?;
            for file in skill.files {
                let path = root.join(file.path);
                fs::create_dir_all(path.parent().expect("supporting file has a parent"))?;
                File::create_new(path)?.write_all(file.contents)?;
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        let message = match fs::remove_dir_all(destination) {
            Ok(()) => format!("could not write skills to {destination:?}: {error}"),
            Err(cleanup) => format!(
                "could not write skills to {destination:?}: {error}. Cleanup failed: {cleanup}"
            ),
        };
        return Err(io::Error::new(error.kind(), message));
    }
    Ok(())
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
