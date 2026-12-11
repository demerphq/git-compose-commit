# git-compose-commit

Two command-line tools for text, made for people and AI coding agents:

- **`cli-compose-text`** writes formatted text, and safely edits files you
  already have.
- **`git-compose-commit`** makes a commit with a well-formatted message.

They run on your machine and use no AI service.

## Change a file without breaking it

Say what you want to change by name. Everything else in the file stays exactly
as it was, and if the name is missing or matches twice, nothing is written.

```sh
cli-compose-text edit TODO.md --at 'item:Book the venue' --done
cli-compose-text edit TODO.md --at 'item:Book the venue' --after --list-item 'Order cake'
cli-compose-text substitute notes.md --find 'old phrase' --with 'new phrase' --reflow
cli-compose-text sub OldName NewName --word
```

Those tick a checkbox, add a list item, replace a phrase even if it wraps across
lines, and rename something in every file Git tracks. It can also:

- keep tables lined up, lists numbered and contents lists current
- copy examples from your tests into your docs, and tell you when they go stale
- find broken links and overlong lines
- rewrap prose and code comments

See [editing files](docs/editing.md).

## Write a good commit message

```sh
git-compose-commit --subject 'Refresh cache after writes' \
  --text 'Keep readers on the previous generation until the new value passes validation.' \
  --bullets --list-item 'Validate the new value' \
  --list-item 'Publish the new generation' --list-end \
  --line 'Fixes: #123'
```

commits with this message:

```text
Refresh cache after writes

Keep readers on the previous generation until the new value passes
validation.

* Validate the new value
* Publish the new generation

Fixes: #123
```

Add `--stdout` to see the message without committing. The same options in
`cli-compose-text` write release notes, markdown and POD, with tables, charts,
flowcharts and, should the occasion demand it, a talking cow. See
[writing text](docs/writing.md).

## Install

```sh
brew install demerphq/tap/git-compose-commit
```

or, with Rust:

```sh
cargo install git-compose-commit --locked
```

See [install](docs/install.md) for Windows and other ways.

## Teach your AI agent to use it

The tools carry their own instructions for agents. For Claude Code:

```sh
mkdir -p ~/.claude
cli-compose-text --agent-usage-show-skill=ALL --agent-usage-output-dir="$HOME/.claude/skills"
```

See [coding agents](docs/agents.md) for Codex and for upgrading.

## Documentation

- [Editing files](docs/editing.md)
- [Writing text and commit messages](docs/writing.md)
- [Install](docs/install.md)
- [Using with coding agents](docs/agents.md)
- [Development](docs/development.md) and [releasing](docs/releasing.md)

Or ask the tools: `cli-compose-text --help` and `git-compose-commit --help`.

