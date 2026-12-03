//! Write CLIAS responses from a catalog supplied by the calling CLI.

use std::collections::HashSet;
use std::io::{self, Write};

pub const OPTION_PREFIX: &str = "--agent-usage-";

/// A skill and its supporting files. `document` holds the original `SKILL.md`
/// bytes. Its frontmatter name matches `name`.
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

/// Write a response to a standalone query. The CLI handles argument routing
/// before calling this function. List and export records follow catalog order.
pub fn write_response(query: &str, skills: &[Skill<'_>], mut out: impl Write) -> io::Result<()> {
    validate_catalog(skills)?;
    match query.strip_prefix(OPTION_PREFIX) {
        Some("list-skills") => {
            for skill in skills {
                writeln!(out, "{}\t{}", skill.name, skill.description)?;
            }
        }
        Some("show-skill=ALL") => {
            out.write_all(b"AGENT-USAGE/1\n")?;
            for skill in skills {
                write_file(&mut out, skill.name, "SKILL.md", skill.document)?;
                for file in skill.files {
                    write_file(&mut out, skill.name, file.path, file.contents)?;
                }
            }
            out.write_all(b"0 0\n")?;
        }
        Some(option) if option.starts_with("show-skill=") => {
            let name = &option["show-skill=".len()..];
            let skill = skills
                .iter()
                .find(|skill| skill.name == name)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, format!("unknown skill '{name}'"))
                })?;
            out.write_all(skill.document)?;
        }
        _ => return Err(invalid(format!("unknown agent usage option '{query}'"))),
    }
    Ok(())
}

fn validate_catalog(skills: &[Skill<'_>]) -> io::Result<()> {
    let mut names = HashSet::new();
    for skill in skills {
        let name = skill.name;
        if name.len() > 64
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
        if skill.description.trim().is_empty() || skill.description.contains(['\t', '\r', '\n']) {
            return Err(invalid(format!("invalid description for skill '{name}'")));
        }
        let mut paths = HashSet::from(["SKILL.md"]);
        for file in skill.files {
            if !file.path.split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
            }) || !paths.insert(file.path)
            {
                return Err(invalid(format!(
                    "invalid or repeated path '{name}/{}'",
                    file.path
                )));
            }
        }
        for path in &paths {
            for (separator, _) in path.match_indices('/') {
                if paths.contains(&path[..separator]) {
                    return Err(invalid(format!(
                        "file used as a directory in '{name}/{path}'"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn write_file(out: &mut impl Write, name: &str, path: &str, contents: &[u8]) -> io::Result<()> {
    let path_len = name.len() + 1 + path.len();
    writeln!(out, "{path_len} {}", contents.len())?;
    write!(out, "{name}/{path}")?;
    out.write_all(contents)
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
