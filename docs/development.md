# Development

## Tests

Install Graphviz so its `dot` command is on `PATH`, then run the same checks
as CI:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --locked
```

The test suite includes:

- `src/tests/mod.rs` has unit tests for parsing and formatting.
- `src/document/tests.rs` tests the markdown and POD block model. It also
  rewraps the repository's own markdown at several widths and checks that the
  rendered HTML does not change.
- `tests/documents.rs` runs `edit`, `check` and `reflow` on temporary files.
- `tests/end_to_end.rs` runs the executable in temporary Git repositories
  and checks the resulting commits.
- `tests/fixtures/` has readable argument-and-output examples. Each line
  before the blank separator is passed as one argument; the rest of the file
  is the exact expected commit message. Fixture lines are not shell-parsed.
- `tests/fixtures/errors/` records invalid argument combinations and their
  exact stderr output.

When adding a fixture, list it in `tests/end_to_end.rs`.

## Documentation

The built-in help in `src/help/` is the source of truth for options. The
editing guide and the skill share one table of tasks, kept in
`skills/cli-edit-text/SKILL.md` and included in `docs/editing.md`; after
changing it, run:

```sh
cli-compose-text refresh docs/*.md
```

Tests run every command in the table, and `check` on these documents.

## Skills

Raise a skill's `metadata.version` in `SKILL.md`, for example from `1` to `2`,
whenever you change it. Installed copies are replaced only by a higher version.
Its line in `--agent-usage-list-skills` is in `src/agent_usage.rs` and is at
most 100 characters.

Upgrading never deletes an installed skill, so when one is retired or renamed,
add it to the cleanup command in [agents](agents.md#remove-retired-skills).

## The legacy skill stream

`--agent-usage-show-skill=ALL` as the only argument writes every skill to
standard output in the format that predates
[CLIAS](https://github.com/demerphq/clias). Scripts can pipe it to
[extract-agent-skills.py](../scripts/extract-agent-skills.py), which refuses to
overwrite files:

```sh
git-compose-commit --agent-usage-show-skill=ALL | \
  python3 scripts/extract-agent-skills.py .agents/skills
```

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
