//! Serve embedded Agent Skills before normal command processing.
use std::ffi::OsString;
use std::io::{self, Write};

use crate::clias::{self, Catalog, Skill, SupportingFile};

const PRODUCER: &str = "github.com/demerphq/git-compose-commit";

const SKILLS: &[(&str, &str)] = &[
    (
        "git-compose-commit",
        include_str!("../skills/git-compose-commit/SKILL.md"),
    ),
    (
        "cli-compose-text",
        include_str!("../skills/cli-compose-text/SKILL.md"),
    ),
    (
        "cli-compose-message",
        include_str!("../skills/cli-compose-message/SKILL.md"),
    ),
    (
        "cli-compose-output",
        include_str!("../skills/cli-compose-output/SKILL.md"),
    ),
    (
        "cli-compose-tables",
        include_str!("../skills/cli-compose-tables/SKILL.md"),
    ),
    (
        "cli-compose-lists",
        include_str!("../skills/cli-compose-lists/SKILL.md"),
    ),
    (
        "cli-compose-footers",
        include_str!("../skills/cli-compose-footers/SKILL.md"),
    ),
    (
        "cli-compose-charts",
        include_str!("../skills/cli-compose-charts/SKILL.md"),
    ),
    (
        "cli-compose-flowcharts",
        include_str!("../skills/cli-compose-flowcharts/SKILL.md"),
    ),
    (
        "cli-compose-visuals",
        include_str!("../skills/cli-compose-visuals/SKILL.md"),
    ),
    (
        "cli-compose-bubbles",
        include_str!("../skills/cli-compose-bubbles/SKILL.md"),
    ),
    (
        "cli-compose-documents",
        include_str!("../skills/cli-compose-documents/SKILL.md"),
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
            .map(|&(name, document)| {
                let front_matter = document.lines().skip(1).take_while(|line| *line != "---");
                let description = front_matter
                    .clone()
                    .find_map(|line| line.strip_prefix("description: "))
                    .ok_or_else(|| format!("missing description for skill '{name}'"))?;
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
