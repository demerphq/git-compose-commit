# Changelog

## Unreleased

- Three agent skills replace twelve: `git-compose-commit`, `cli-compose-text`
  and the new `cli-edit-text`. If you installed the old ones, see
  [removing retired skills](docs/agents.md#remove-retired-skills).
- The reference is now separate guides to editing, writing and installing.
- `check` reports code blocks that are never closed.
- `check` notes comments and unknown tags in markdown text, which do not show
  when it is rendered.
- `cli-compose-text --help` lists its help topics.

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
