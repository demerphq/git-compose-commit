//! Serve embedded Agent Skills before normal command processing.
use std::ffi::OsString;
use std::io::{self, Write};

use crate::clias::{self, Catalog, Skill, SupportingFile};

const PRODUCER: &str = "github.com/demerphq/git-compose-commit";

/// Each skill's name, its line in the listing, and its document. The
/// listing is for choosing a skill to read, so it is kept to about 100
/// characters; the longer description in the document's front matter tells
/// an agent that has the skill installed when to use it.
const SKILLS: &[(&str, &str, &str)] = &[
    (
        "git-compose-commit",
        "Write a structured Git commit message and make the commit.",
        include_str!("../skills/git-compose-commit/SKILL.md"),
    ),
    (
        "cli-compose-text",
        "Write something new: text, markdown or POD, with lists, tables, charts and diagrams.",
        include_str!("../skills/cli-compose-text/SKILL.md"),
    ),
    (
        "cli-edit-text",
        "Change or check an existing file: edit, find and replace, rewrap, tidy, check links.",
        include_str!("../skills/cli-edit-text/SKILL.md"),
    ),
];

const EXTRACTOR: &[SupportingFile<'static>] = &[SupportingFile {
    path: "scripts/extract-agent-skills.py",
    contents: include_bytes!("../scripts/extract-agent-skills.py"),
}];

/// Return None when these are normal CLI arguments.
pub fn handle(args: &[OsString]) -> Option<Result<(), String>> {
    let is_agent_option = |arg: &OsString| {
        arg.as_encoded_bytes()
            .starts_with(clias::OPTION_PREFIX.as_bytes())
    };
    let mut index = 0;
    let mut found = false;
    while index < args.len() && args[index] != "--" {
        let arg = &args[index];
        if is_agent_option(arg) {
            found = true;
            break;
        }
        if super::git_option_takes_value(arg)
            || super::COMPOSE_VALUE_OPTIONS.iter().any(|name| arg == *name)
            || super::is_dynamic_footer_option(arg)
            || arg == "--output"
            || arg == "--compose-output"
            || arg == "--rand-seed"
            || arg == "--compose-rand-seed"
        {
            index += 1;
        }
        index += 1;
    }
    if !found {
        return None;
    }
    Some((|| {
        let skills: Vec<_> = SKILLS
            .iter()
            .map(|&(name, description, document)| {
                let front_matter = document.lines().skip(1).take_while(|line| *line != "---");
                let version = front_matter
                    .skip_while(|line| *line != "metadata:")
                    .skip(1)
                    .take_while(|line| line.starts_with("  "))
                    .find_map(|line| line.strip_prefix("  version: \"")?.strip_suffix('"'))
                    .ok_or_else(|| format!("missing version for skill '{name}'"))?;
                Ok::<_, String>(Skill {
                    name,
                    version,
                    description,
                    document: document.as_bytes(),
                    files: if name == "git-compose-commit" {
                        EXTRACTOR
                    } else {
                        &[]
                    },
                })
            })
            .collect::<Result<_, _>>()?;
        let out = io::stdout().lock();
        let result = if args.len() == 1 && args[0] == "--agent-usage-show-skill=ALL" {
            write_legacy_export(&skills, out)
        } else {
            let catalog = Catalog {
                producer: PRODUCER,
                skills: &skills,
            };
            clias::write_response(args, &catalog, out)
        };
        result.map_err(|error| error.to_string())
    })())
}

fn write_legacy_export(skills: &[Skill<'_>], mut out: impl Write) -> io::Result<()> {
    out.write_all(b"AGENT-USAGE/1\n")?;
    for skill in skills {
        write_record(&mut out, skill.name, "SKILL.md", skill.document)?;
    }
    for skill in skills {
        for file in skill.files {
            write_record(&mut out, skill.name, file.path, file.contents)?;
        }
    }
    out.write_all(b"0 0\n")
}

fn write_record(out: &mut impl Write, skill: &str, path: &str, contents: &[u8]) -> io::Result<()> {
    let path_len = skill.len() + 1 + path.len();
    writeln!(out, "{path_len} {}", contents.len())?;
    write!(out, "{skill}/{path}")?;
    out.write_all(contents)
}
