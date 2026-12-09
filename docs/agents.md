# Agent integration

Both executables include the same twelve
[Agent Skills](https://agentskills.io/specification): one cover skill for
general text, one for Git commits, and focused skills for message composition,
output, tables, lists, footers, charts, flowcharts, visual decorations, bubbles,
and editing existing files, prose or source. They tell agents when and how to
use the tool; `--help=TOPIC` supplies detailed syntax and examples.

List and inspect skills without invoking Git or loading user configuration:

```sh
git-compose-commit --agent-usage-list-skills
git-compose-commit --agent-usage-show-skill=git-compose-commit
```

## Synchronize skill directories

Choose your agent's skill directory and use CLIAS to install or update the
bundled skills. For a Codex project from a POSIX shell, run:

```sh
mkdir -p .agents
git-compose-commit --agent-usage-show-skill=ALL --agent-usage-output-dir=.agents/skills
```

For a Claude Code project from PowerShell, run:

```powershell
New-Item -ItemType Directory -Force .claude | Out-Null
git-compose-commit --agent-usage-show-skill=ALL --agent-usage-output-dir=.claude/skills
```

| Agent | Project | User |
| --- | --- | --- |
| Codex | `.agents/skills` | `~/.agents/skills` |
| Claude Code | `.claude/skills` | `~/.claude/skills` |

Use a skill name in place of `ALL` to synchronize just that skill. Create the
destination's parent first. Both executables share a catalog and producer
identity. Rerun the same command after upgrading either executable.

Each installed skill has a one-line `.clias` marker naming the producer and
the skill's version. A skill at the same or a newer version is left alone.
The command stages new files before moving an older skill aside. A successful
upgrade replaces the whole skill directory, including local edits. A directory
without the marker, or with another producer's, is a conflict and nothing is
written. To downgrade, delete the skill directory and rerun the command.

After a failure or interruption, a remaining `.clias-update` directory may
hold previous copies under `previous/`. Wait for any active synchronization
to finish, back up the destination, and check those copies before restoring
a missing skill. Move the workspace aside after recovery before retrying.

### Migrate a manual or legacy installation

Copies made with `--agent-usage-show-skill=NAME`, the legacy extractor, or
version 0.3.0 have no marker. Move the relevant skill directories to a backup
outside the agent's skill search paths, then run the synchronization command
for those skills. Keep the backup if it contains local edits you want to refer
to.

Restart or reload your agent if it does not discover newly installed skills.

## Legacy stream

Both executables recognize the legacy `ALL` stream only when
`--agent-usage-show-skill=ALL` is the sole argument. This tool-specific
extension writes the `AGENT-USAGE/1` stream to stdout. The standard CLIAS `ALL`
invocation pairs that flag with `--agent-usage-output-dir=DIR` to write the
skill files directly. Scripts that use the original stream can still pipe it
to the extractor. From a checkout, run the following command.

```sh
git-compose-commit --agent-usage-show-skill=ALL | \
  python3 scripts/extract-agent-skills.py .agents/skills
```

The extractor creates unmanaged skill directories and refuses to overwrite
existing files. Use the direct CLIAS commands above for managed installation
and updates. The complete legacy export includes the extractor as a
supporting file in the Git cover skill.

## Suggested project instructions

For `AGENTS.md` or `CLAUDE.md`, adapt this to the project's own rules:

```text
When a commit is authorized, use git-compose-commit to compose the message.
Follow the user's instructions and this repository's commit conventions.
Preview with --stdout when useful. Use --help=TOPIC for detailed syntax.
Do not create a commit solely because this instruction exists.
```

## CLIAS queries

Both executables answer standalone queries from their shared skill catalog. For
`git-compose-commit`, these queries address the wrapper itself. Query `git`
directly for any skills it provides.
[CLIAS specification](https://github.com/demerphq/clias)

- `--agent-usage-list-skills` writes one ASCII line per skill with a tab
  between its name and its printable ASCII description.
- `--agent-usage-show-skill=NAME` writes that skill's complete `SKILL.md`.
- Add `--agent-usage-output-dir=DIR` to synchronize `NAME` or `ALL` in `DIR`.

These operations run before normal command processing. A CLIAS option before
`--` must be part of a standalone CLIAS invocation. An argument after `--`
follows the executable's ordinary argument rules. Errors go to stderr with a
nonzero exit status. The [legacy stream](#legacy-stream) has its own
single-argument form.

When changing a bundled skill document or its supporting files, raise that
skill's numeric `metadata.version` in `SKILL.md`, for example from `1` to `2`.
Installed copies are replaced only by a higher version. The legacy extractor
belongs to the `git-compose-commit` skill.

### Legacy ALL stream, version 1

The first line is `AGENT-USAGE/1`. Each file then has an ASCII header line
`PATH_BYTES CONTENT_BYTES`, followed immediately by exactly
`PATH_BYTES` UTF-8 path bytes and `CONTENT_BYTES` content bytes. Paths are
relative to the skills directory, use `/`, and include the skill directory.
There is no separator after either byte sequence. A `0 0` header ends the
stream. The producer uses LF in headers. The extractor accepts LF, CRLF, and
CR, and reads paths and contents by byte count without changing them. Records
have a deterministic order. A zero path length is reserved for the terminator.
Consumers must reject absolute paths, traversal, duplicate paths, truncated
input, and unwanted overwrites.

For interoperability with the reference extractor, use path components made
of ASCII letters, digits, underscores, dots, or hyphens; `.` and `..` are not
allowed as components.

[extract-agent-skills.py](../scripts/extract-agent-skills.py) is a simple
reference implementation. Other tools can use this framing and list their own
skill directories and supporting files.
