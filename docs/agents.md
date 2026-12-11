# Using with coding agents

The tools carry instructions for AI agents, called
[skills](https://agentskills.io/specification), that match the installed
version. There are three:

| Skill | For |
| --- | --- |
| `git-compose-commit` | Making a commit |
| `cli-compose-text` | Writing something new |
| `cli-edit-text` | Changing or checking an existing file |

Skills do not give an agent permission to commit.

## Synchronize skill directories

For Claude Code, run this once; it covers all your projects:

```sh
mkdir -p ~/.claude
cli-compose-text --agent-usage-show-skill=ALL --agent-usage-output-dir="$HOME/.claude/skills"
```

In Windows PowerShell:

```powershell
New-Item -ItemType Directory -Force ~/.claude | Out-Null
cli-compose-text --agent-usage-show-skill=ALL "--agent-usage-output-dir=$HOME/.claude/skills"
```

For another agent, or just one project, use its directory instead, and create
the parent directory first:

| Agent | Every project | One project |
| --- | --- | --- |
| Claude Code | `~/.claude/skills` | `.claude/skills` |
| Codex | `~/.agents/skills` | `.agents/skills` |

Put a skill's name in place of `ALL` to install only that one. Restart the agent
if it does not notice new skills.

## Upgrade

Run the same command after upgrading the tools. It replaces older copies,
**including any changes you made to them**, and leaves current ones alone. To
keep a changed copy, rename its directory.

A directory of the same name that came from elsewhere is a conflict, and nothing
is written. Move it out of the way and run the command again. If an upgrade is
interrupted, it may leave a `.clias-update` directory; earlier copies are in its
`previous/` directory.

## Remove retired skills

Version 0.6.0 replaced twelve skills with three. Upgrading does not delete the
old ones, and they compete with the new ones. Remove them once from each place
you installed them, changing the directory on the first line to match:

```sh
cd ~/.claude/skills &&
for name in bubbles charts documents flowcharts footers lists message output tables visuals; do
  if grep -qs '^github.com/demerphq/git-compose-commit ' "cli-compose-$name/.clias"; then
    rm -r "cli-compose-$name"
  fi
done
```

This deletes only skills these tools installed.

## Project instructions

To have agents use the tools in a project, add something like this to its
`AGENTS.md` or `CLAUDE.md`:

```text
When a commit is authorized, use git-compose-commit for the message.
Change existing prose, markdown and POD with cli-compose-text, not sed.
```

## Look at the skills

```sh
cli-compose-text --agent-usage-list-skills
cli-compose-text --agent-usage-show-skill=cli-edit-text
```

These options follow the [CLIAS](https://github.com/demerphq/clias) convention
and work in both programs. They run before anything else, so they need no
configuration and cannot be mixed with other options.
