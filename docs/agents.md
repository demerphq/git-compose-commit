# Agent integration

Both executables include the same eleven [Agent Skills](https://agentskills.io/specification):
one cover skill for general text, one for Git commits, and focused skills for
message composition, output, tables, lists, footers, charts, flowcharts,
visual decorations, and bubbles. They tell agents when and how
to use the tool; `--help=TOPIC` supplies detailed syntax and examples.

List and inspect skills without invoking Git or loading user configuration:

```sh
git-compose-commit --agent-usage-list-skills
git-compose-commit --agent-usage-show-skill=git-compose-commit
```

## Synchronize skill directories

Install or synchronize all skills and supporting files with CLIAS.

```sh
git-compose-commit --agent-usage-show-skill=ALL --agent-usage-output-dir=./skills
```

Use a skill name in place of `ALL` to synchronize just that skill's directory.
The destination's parent must exist. The executables share a catalog and
producer identity, so either can synchronize the other's installations.
An unchanged skill keeps its files. A different version replaces the whole
skill directory if its installed files match the CLIAS manifest. The command
refuses to overwrite a locally edited skill or one installed manually or by
another producer. For older manual installs, move the skill directory aside
before using this command.

## Install skill documents

With a POSIX shell, choose the appropriate destination from the table below.
This installs the skill documents directly from the executable; no network
download is needed. It refuses to overwrite existing skill documents or write
through a skill-directory symlink. Review and remove an old installation
yourself before replacing it.

```sh
(
  set -eu
  skill_dir=.agents/skills
  listing=$(git-compose-commit --agent-usage-list-skills)
  skills=$(printf '%s\n' "$listing" | tr '\r' '\n' | cut -f 1)
  for skill in $skills; do
    if [ -L "$skill_dir/$skill" ] || [ -e "$skill_dir/$skill/SKILL.md" ] ||
       [ -L "$skill_dir/$skill/SKILL.md" ]; then
      echo "Already exists or is a symlink: $skill_dir/$skill" >&2
      exit 1
    fi
  done
  for skill in $skills; do
    mkdir -p "$skill_dir/$skill"
    (set -C; git-compose-commit "--agent-usage-show-skill=$skill" > "$skill_dir/$skill/SKILL.md")
  done
)
```

| Agent | Project | User |
| --- | --- | --- |
| Codex | `.agents/skills` | `~/.agents/skills` |
| Claude Code | `.claude/skills` | `~/.claude/skills` |

For PowerShell, choose the destination and run:

```powershell
$skillDir = '.claude/skills'
$listing = @(git-compose-commit --agent-usage-list-skills)
if ($LASTEXITCODE -ne 0) { throw 'Could not list skills' }
$skills = @($listing | ForEach-Object { ($_ -split "`t", 2)[0] })
foreach ($skill in $skills) {
  $directory = Join-Path $skillDir $skill
  $item = Get-Item -LiteralPath $directory -Force -ErrorAction SilentlyContinue
  if (($item -and ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) -or
      (Test-Path -LiteralPath (Join-Path $directory 'SKILL.md'))) {
    throw "Already exists or is a symlink: $directory"
  }
}
foreach ($skill in $skills) {
  $directory = Join-Path $skillDir $skill
  New-Item -ItemType Directory -Force $directory | Out-Null
  $text = git-compose-commit "--agent-usage-show-skill=$skill"
  if ($LASTEXITCODE -ne 0) { throw "Could not export $skill" }
  $path = Join-Path (Resolve-Path $directory) 'SKILL.md'
  $file = [System.IO.File]::Open($path, [System.IO.FileMode]::CreateNew)
  $writer = [System.IO.StreamWriter]::new($file, [System.Text.UTF8Encoding]::new($false))
  try { $writer.Write(($text -join "`n") + "`n") } finally { $writer.Dispose() }
}
```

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

The extractor refuses to overwrite existing files. Set the destination to the
agent and scope you want. The complete export includes the reference extractor
as a supporting file in the Git cover skill.

## Suggested project instructions

For `AGENTS.md` or `CLAUDE.md`, adapt this to the project's own rules:

```text
When a commit is authorized, use git-compose-commit to compose the message.
Follow the user's instructions and this repository's commit conventions.
Preview with --stdout when useful. Use --help=TOPIC for detailed syntax.
Do not create a commit solely because this instruction exists.
```

## CLIAS queries

Both executables answer standalone queries from their shared skill catalog.
For `git-compose-commit`, these queries address the wrapper itself. Query `git`
directly for any skills it provides. [CLIAS specification](https://github.com/demerphq/clias)

- `--agent-usage-list-skills` writes one ASCII line per skill with a tab
  between its name and its printable ASCII description.
- `--agent-usage-show-skill=NAME` writes that skill's complete `SKILL.md`.
- Add `--agent-usage-output-dir=DIR` to synchronize `NAME` or `ALL` in `DIR`.

These operations run before normal command processing. A CLIAS option before
`--` must be part of a standalone CLIAS invocation. An argument after `--`
follows the executable's ordinary argument rules. Errors go to stderr with a
nonzero exit status. The [legacy stream](#legacy-stream) has its own
single-argument form.

When changing a bundled skill document or its supporting files, change that
skill's `metadata.version` in `SKILL.md`. The legacy extractor belongs to the
`git-compose-commit` skill.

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
