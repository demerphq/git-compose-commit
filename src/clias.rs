//! Serve CLIAS queries from a catalog supplied by the calling CLI.

use std::cmp::Ordering;
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

pub const OPTION_PREFIX: &str = "--agent-usage-";

/// The marker file that records which producer and version wrote a skill
/// directory.
pub const MARKER: &str = ".clias";

/// A producer's stable identity and its skills in listing order.
pub struct Catalog<'a> {
    pub producer: &'a str,
    pub skills: &'a [Skill<'a>],
}

/// A skill and its supporting files. `document` holds the original `SKILL.md`
/// bytes. `version` is dot-separated decimal integers, such as `1` or
/// `0.3.1`, and should match the document's `metadata.version`.
/// `description` is the one-line text for the listing; prefer printable ASCII.
pub struct Skill<'a> {
    pub name: &'a str,
    pub version: &'a str,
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
/// Report returned errors on stderr and exit nonzero.
pub fn write_response(
    args: &[impl AsRef<OsStr>],
    catalog: &Catalog<'_>,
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
    validate_catalog(catalog)?;
    let skills = catalog.skills;
    if query == "--agent-usage-list-skills" && destination.is_none() {
        for skill in skills {
            writeln!(out, "{}\t{}", skill.name, skill.description)?;
        }
        return Ok(());
    }
    let name = query
        .strip_prefix("--agent-usage-show-skill=")
        .ok_or_else(|| invalid(format!("invalid agent usage query '{query}'")))?;
    let Some(path) = destination else {
        return out.write_all(find_skill(skills, name)?.document);
    };
    if path.as_os_str().is_empty() {
        return Err(invalid("agent usage output directory is empty".into()));
    }
    let selected = if name == "ALL" {
        skills
    } else {
        std::slice::from_ref(find_skill(skills, name)?)
    };
    write_directory(path, catalog.producer, selected)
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

/// Stage all replacements before moving any installed skill.
fn write_directory(destination: &Path, producer: &str, skills: &[Skill<'_>]) -> io::Result<()> {
    match fs::create_dir(destination) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && destination.is_dir() => {}
        result => result.map_err(|error| context(error, destination))?,
    }
    if skills.is_empty() {
        return Ok(());
    }
    let workspace = destination.join(".clias-update");
    fs::create_dir(&workspace).map_err(|error| context(error, &workspace))?;
    let staged = workspace.join("new");
    let backups = workspace.join("previous");
    let mut keep_backups = false;
    let result = (|| {
        let mut pending = Vec::new();
        for skill in skills {
            let root = destination.join(skill.name);
            let installed = match installed_version(&root, producer)? {
                None => false,
                Some(version) if compare_versions(&version, skill.version) == Ordering::Less => {
                    true
                }
                Some(_) => continue,
            };
            pending.push((skill, root, installed));
        }
        if pending.is_empty() {
            return Ok(());
        }
        fs::create_dir(&staged)?;
        fs::create_dir(&backups)?;
        for (skill, root, _) in &pending {
            write_skill(&staged.join(skill.name), producer, skill)
                .map_err(|error| context(error, root))?;
        }
        for (skill, root, installed) in pending {
            let backup = backups.join(skill.name);
            if installed {
                fs::rename(&root, &backup).map_err(|error| context(error, &root))?;
            }
            if let Err(error) = fs::rename(staged.join(skill.name), &root) {
                if installed {
                    if let Err(restore) = fs::rename(&backup, &root) {
                        keep_backups = true;
                        return Err(io::Error::new(error.kind(), format!(
                            "{root:?}: {error}. Restore failed: {restore}. Previous skill remains at {backup:?}"
                        )));
                    }
                }
                return Err(context(error, &root));
            }
        }
        Ok(())
    })();

    if !keep_backups {
        if let Err(error) = fs::remove_dir_all(&workspace) {
            return match result {
                Err(original) => Err(io::Error::new(
                    original.kind(),
                    format!("{original}. Could not remove {workspace:?}: {error}"),
                )),
                Ok(()) => Err(context(error, &workspace)),
            };
        }
    }
    result
}

/// Return the version this producer installed at `root`, or None when the
/// directory is absent. Anything else at `root` is a conflict.
fn installed_version(root: &Path, producer: &str) -> io::Result<Option<String>> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(context(error, root)),
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(conflict(root, "is not a directory")),
    }
    let marker = fs::read(root.join(MARKER)).map_err(|_| conflict(root, "has no CLIAS marker"))?;
    let marker = String::from_utf8_lossy(&marker);
    let line = marker.trim_end_matches(['\r', '\n']);
    match line.split_once(' ') {
        Some((owner, version)) if owner == producer && valid_version(version) => {
            Ok(Some(version.into()))
        }
        Some((owner, _)) if owner != producer => Err(conflict(root, "belongs to another producer")),
        _ => Err(conflict(root, "has an invalid CLIAS marker")),
    }
}

fn write_skill(root: &Path, producer: &str, skill: &Skill<'_>) -> io::Result<()> {
    fs::create_dir(root)?;
    let files = std::iter::once(("SKILL.md", skill.document))
        .chain(skill.files.iter().map(|file| (file.path, file.contents)));
    for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("skill file has a parent"))?;
        File::create_new(path)?.write_all(contents)?;
    }
    // Write the marker last, so an interrupted write is never mistaken for a
    // complete installation.
    let marker = format!("{producer} {}\n", skill.version);
    File::create_new(root.join(MARKER))?.write_all(marker.as_bytes())
}

/// Compare dot-separated decimal versions numerically. Missing components
/// count as zero, so `1` equals `1.0`.
fn compare_versions(left: &str, right: &str) -> Ordering {
    let (mut left, mut right) = (left.split('.'), right.split('.'));
    loop {
        let (a, b) = match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (a, b) => (a.unwrap_or("0"), b.unwrap_or("0")),
        };
        let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
        let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
        if order != Ordering::Equal {
            return order;
        }
    }
}

fn valid_version(version: &str) -> bool {
    version
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn validate_catalog(catalog: &Catalog<'_>) -> io::Result<()> {
    let producer = catalog.producer;
    if producer.is_empty() || !producer.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(invalid(format!("invalid producer identity '{producer}'")));
    }
    let mut names = HashSet::new();
    for skill in catalog.skills {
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
        if !valid_version(skill.version) {
            return Err(invalid(format!(
                "invalid version '{}' for skill '{name}'",
                skill.version
            )));
        }
        // ASCII is recommended, not required. A record must stay on one line
        // with a single TAB separator.
        if skill.description.chars().any(char::is_control) || skill.description.trim().is_empty() {
            return Err(invalid(format!("invalid description for skill '{name}'")));
        }
        validate_paths(name, skill.files.iter().map(|file| file.path))?;
    }
    Ok(())
}

/// Reject paths that are unsafe or that would collide on a case-insensitive
/// file system, including clashes with `SKILL.md` and the marker.
fn validate_paths<'a>(name: &str, paths: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    let mut entries = HashMap::new();
    for path in ["SKILL.md", MARKER].into_iter().chain(paths) {
        if !path.split('/').all(valid_component) {
            return Err(invalid(format!("invalid path '{name}/{path}'")));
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
                    return Err(invalid(format!("conflicting path '{name}/{prefix}'")));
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

fn conflict(root: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("{root:?} {reason}; move it aside to install this skill"),
    )
}

fn context(error: io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{path:?}: {error}"))
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::compare_versions;
    use std::cmp::Ordering::*;

    #[test]
    fn versions_compare_numerically() {
        for (left, right, order) in [
            ("1", "1", Equal),
            ("1", "1.0", Equal),
            ("01", "1", Equal),
            ("1", "2", Less),
            ("1.9", "1.10", Less),
            ("2", "1.99", Greater),
            ("0.3", "0.3.1", Less),
            ("123456789012345678901234567890", "9", Greater),
        ] {
            assert_eq!(compare_versions(left, right), order, "{left} vs {right}");
        }
    }
}
