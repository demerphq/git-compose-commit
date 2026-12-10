# git-compose-commit

A CLI for composing well-formatted Git commit messages, designed for humans
and AI coding agents.

`git commit -m` is handy until a message needs several paragraphs, lists, or
other structure. `cli-compose-text` builds formatted text from command-line
arguments; `git-compose-commit` uses the same composer and passes the result
to Git. There is no AI service
involved: an agent writes the content; this tool formats it. Bubble choices
can be random; set them explicitly or use a seed for repeatable output.

## Example

Preview a message before committing:

```sh
cli-compose-text --subject 'Refresh cache after writes' \
  --text 'Keep readers on the previous generation until the new value passes validation.' \
  --bullets --list-item 'Validate the new value' \
  --list-item 'Publish the new generation' \
  --line 'Fixes: #123'
```

Output:

```text
Refresh cache after writes

Keep readers on the previous generation until the new value passes
validation.

* Validate the new value
* Publish the new generation

Fixes: #123
```

`cli-compose-text compose` writes to stdout by default; use `--output FILE` to
write a file. `compose` is the default command, so the word may be left out when
the first argument is an option, as in the example above. It never invokes Git.
To create an authorized commit, use the same message options with
`git-compose-commit`, adding any Git options you need. The wrapper also retains
its `--stdout` and `--output` preview modes.

`cli-compose-text` can also write markdown or POD with `--format`, and its
`edit`, `substitute`, `sub`, `batch`, `check` and `reflow` commands change one
heading, list item, paragraph, range of lines or phrase in an existing text,
markdown or POD file, or a comment in source code, without touching the rest:

```sh
cli-compose-text edit TODO.md --at 'heading:Release/item:Recheck' \
  --replace --checklist-item 'done:Recheck the published assets.'
```

## Installation

On macOS or Linux with Homebrew:

```sh
brew install demerphq/tap/git-compose-commit
```

With a Rust toolchain:

```sh
cargo install git-compose-commit --locked
```

You can also install from a checkout:

```sh
cargo install --path .
```

For Windows and other binary installation options, see the
[releases](https://github.com/demerphq/git-compose-commit/releases) and
[installation instructions](docs/releasing.md#installation-after-publication).
Git is required for `git-compose-commit`. Graphviz's `dot` is optional and
only needed for branching flowcharts.

## What it can do

- Compose wrapped paragraphs, literal details, fields, and callouts.
- Arrange lists, tables, and numbered footers.
- Draw bar charts, sparklines, progress bars, and linear or branching
  flowcharts.
- Add checklists, banners, badges, and stamps when they help the message.
- Add a speech or thought bubble, complete with a talking animal. The cat
  cannot review the patch, sadly.
- Forward Git options and pathspecs to `git commit`.
- Edit existing files by heading, list item, paragraph, table row or line,
  instead of sed or perl -i, changing nothing else: replace, insert, delete or
  move a block, renumber a list, promote or demote a section, or turn a
  paragraph into code and bullets into numbers.
- Find and replace a phrase even where it wraps, in one file or every file git
  tracks.
- Keep markdown tidy: line up table pipes, keep a table of contents current, and
  check for broken links, anchors and references.
- Rewrap prose in plain text, markdown and POD, and the comments in source code.

## Using with coding agents

Skills help an agent choose the right options without loading the full
reference into its context:

```sh
git-compose-commit --agent-usage-list-skills
git-compose-commit --agent-usage-show-skill=git-compose-commit
git-compose-commit --agent-usage-show-skill=ALL --agent-usage-output-dir=./skills
git-compose-commit --help=tables
```

See [agent integration](docs/agents.md) for Codex and Claude Code skill
installation, example project instructions, and the export format. Skills
respect project conventions and do not authorize commits by themselves.

## Documentation

- [Complete usage reference and examples](docs/reference.md)
- [Common editing tasks](docs/reference.md#editing-existing-files), also at the
  top of `cli-compose-text edit --help`
- [Agent integration and skill export convention](docs/agents.md)
- [Release preparation](docs/releasing.md)
- `cli-compose-text --help` for its commands, and
  `cli-compose-text COMMAND --help` for each one.
- `git-compose-commit -h` for a quick synopsis; `--help` or `--man` for the
  full guide; `--help=TOPIC` for a focused guide such as `--help=flowcharts`.

Configuration is optional: `~/.compose-commit.toml` can set wrapping and
bubble defaults. See the reference for the available settings.

## Development

Install Graphviz for branching flowchart tests, then run:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --locked
```
