# Changelog

## Unreleased

- `add` adds to a file of changes such as `Changes` or `CHANGELOG.md`, and
  `release` starts a new release in it.
- `log` adds dated entries to a log, and shows the last ones.
- Plain text has headings: underlined, in capitals or numbered, and the lines of
  releases and dates.
- `reflow` no longer runs together the lines of a `Makefile`, script or other
  code without an extension.
- `add` puts a bullet before a task in a plain-text file, so that `claim` and
  `done` can find it.
- A selector such as `heading:1.1` finds 1.1 even beside 1.10.

## 0.6.1

- New commands for sharing a checklist or notes: `claim`, `unclaim`, `done`,
  `add` and `note`.
- Man pages such as `tool.1` are no longer taken for plain text, which `reflow`
  would scramble.

## 0.6.0

- Commands editing the same file take turns, so several processes can safely
  share a file such as a checklist. A change another program makes during an
  edit is noticed rather than overwritten.
- Three agent skills replace twelve: `git-compose-commit`, `cli-compose-text`
  and the new `cli-edit-text`. If you installed the old ones, see
  [removing retired skills](docs/agents.md#remove-retired-skills).
- The reference is now separate guides to editing, writing and installing.
- `check` reports code blocks that are never closed.
- `check` notes comments and unknown tags in markdown text, which do not show
  when it is rendered.
- `cli-compose-text --help` lists its help topics.
- `batch` no longer loses text inserted next to a deletion.
- `sub` and `substitute` name the files they skip because they are not UTF-8.
- `reflow` and `check` handle block quotes in markdown, and text added inside a
  quote stays in it.
- `reflow` keeps the spaces in inline code, keeps lines broken on purpose in
  plain text, leaves comment indents alone, and settles in one run.
- An item moved to another list takes that list's indent and marker.
- Deleting text beside a table leaves the table alone, and `--renumber` starts
  from the right number beside another list.
- `--code` replaces an indented code block with one that shows as code.
- Edits that would leave half of an include region are refused.
- Files with a byte order mark work, and `--diff` of a file with CRLF line
  endings works with `patch`.
- `check` accepts email links.
- With `--regex`, `^` and `$` no longer match after the last line.
- Unknown options are named, often with what to use, and `batch` takes `--diff`
  after its last step.

## 0.5.1

- Replacing a heading with `--toc` or `--include` no longer deletes its section
  without `--subtree`.
- Markers shown as examples in indented code are left alone.
- Included text keeps its place in a list item, and is not rewrapped.
- Included files are found when the document is opened through a symlink.

## 0.5.0

- `edit --include` and `refresh` copy code from your files into markdown and
  keep it current.
- `extract` prints the code in markdown and POD files.
