//! Side-effect-free discovery of embedded Agent Skills.
use std::ffi::OsString;
use std::io;

use crate::clias::{self, Skill, SupportingFile};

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
];

const EXTRACTOR: &[SupportingFile<'static>] = &[SupportingFile {
    path: "scripts/extract-agent-skills.py",
    contents: include_bytes!("../scripts/extract-agent-skills.py"),
}];

/// Return None when these are normal CLI arguments.
pub fn handle(args: &[OsString]) -> Option<Result<(), String>> {
    let is_agent_option = |arg: &OsString| {
        arg.to_str()
            .is_some_and(|s| s.starts_with(clias::OPTION_PREFIX))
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
        if args.len() != 1 {
            return Err("agent usage options must be used alone".to_owned());
        }
        let arg = args[0].to_str().ok_or("invalid agent usage option")?;
        let skills: Vec<_> = SKILLS
            .iter()
            .map(|&(name, document)| {
                let description = document
                    .lines()
                    .skip(1)
                    .take_while(|line| *line != "---")
                    .find_map(|line| line.strip_prefix("description: "))
                    .ok_or_else(|| format!("missing description for skill '{name}'"))?;
                Ok::<_, String>(Skill {
                    name,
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
        clias::write_response(arg, &skills, io::stdout().lock()).map_err(|error| error.to_string())
    })())
}
