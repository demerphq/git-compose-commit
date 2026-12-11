---
name: cli-edit-text
description: Change or check existing files with cli-compose-text instead of sed, perl -i, scripts or hand edits. Use to tick a checkbox, share a task list or log with other agents, add to a changelog, edit a section, list item, table or line, find and replace in one file or a whole repository, rewrap prose or code comments, fix list numbering, check links, or keep a table of contents and code examples current. Works on markdown, POD, plain text and source.
metadata:
  version: "1"
---

# Edit an existing file

cli-compose-text changes only what you select and copies every other byte
through. If the target is missing or matches more than once, it writes nothing
and lists the candidates with line numbers. Add `--diff` to see a change without
making it.

Find the task below, then run `cli-compose-text` followed by the command shown.
For more, `cli-compose-text COMMAND --help` covers one command and `edit --help`
the whole guide; both match the installed version.

<!-- ANCHOR: tasks -->
| To                                               | Run                                                                                          |
|--------------------------------------------------|----------------------------------------------------------------------------------------------|
| Look at a block or lines before changing them    | `edit FILE --at 'heading:Install' --show`, or `--lines 10-20 --show`                         |
| Change a list item's text                        | `edit TODO.md --at 'heading:Release/item:Recheck' --replace --text 'Text'`                   |
| Tick or clear a checkbox                         | `edit TODO.md --at 'item:Recheck' --done`, or `--todo`                                       |
| Add an item, paragraph or section beside another | `edit TODO.md --at 'item:Recheck' --after --list-item 'Upload'`                              |
| Delete a block with everything in it             | `edit FILE --at 'heading:Old' --delete`                                                      |
| Move a block                                     | `edit FILE --at 'item:Tag' --move-before 'item:Recheck'`                                     |
| Replace exact lines, failing if they moved       | `edit FILE --lines 7 --expect 'make test' --replace --raw 'New line.'`                       |
| Replace a phrase, wrapped or not, and rewrap     | `substitute FILE --find 'old phrase' --with 'new phrase' --reflow`                           |
| Rename something in every tracked file           | `sub OldName NewName`, after a look with `--diff`                                            |
| Make several changes as one, all or nothing      | `batch FILE edit --at 'item:Tag' --done --then substitute --find A --with B`                 |
| Move a section up or down a heading level        | `edit FILE --at 'heading:Options' --promote`, or `--demote`                                  |
| Number a list in turn after inserts or deletes   | `reflow FILE --renumber`, or `--renumber` on the edit                                        |
| Turn bullets into numbers or back                | `edit FILE --at 'list:First item' --as numbers`, or `--as bullets`                           |
| Turn a paragraph into code or back               | `edit README.md --at 'para:Run make' --as code --code-lang sh`; `--at 'code:make' --as para` |
| Add a markdown table row                         | `edit README.md --at 'table:Option/row:--all' --after --table-row 'a,b,c'`                   |
| Delete or move a table row                       | `edit README.md --at 'table:Option/row:--old' --delete`                                      |
| Line up a table's pipes                          | `edit README.md --at 'table:Option' --reflow`, or `reflow README.md --tables`                |
| Add a table of contents that stays current       | `edit README.md --at 'heading:Contents' --append --toc`                                      |
| Copy part of a test into a document              | `edit README.md --at 'heading:Usage' --append --include t/basic.t#usage`                     |
| Update includes and tables of contents           | `refresh README.md docs/*.md`                                                                |
| Print a document's code blocks for tests         | `extract README.md --lang perl`, or `--json`                                                 |
| Check widths, links, anchors and references      | `check README.md docs/*.md`                                                                  |
| Refill a paragraph or comment after editing it   | `reflow FILE --at 'line:words in it'`, or `--lines N`                                        |
| Rewrap every line past the margin                | `reflow FILE`                                                                                |
<!-- ANCHOR_END: tasks -->

## Share a checklist or notes

Other agents can use the same file at once. Claim a task before starting it.

- `claim TODO.md --as NAME` takes the next free task and prints it. Add its text
  after the file to take that one. If it fails with status 2, another has it; 1
  means none is left.
- `done TODO.md 'TASK'` ticks it off. `unclaim TODO.md 'TASK' --as NAME` gives
  it back.
- `log LOG.md 'TEXT' --as NAME` adds a dated entry, and `log LOG.md` shows the
  last ones.
- `add TODO.md 'TEXT'` adds a task and `note TODO.md 'TEXT' --as NAME` a note.
  `--at 'item:TASK'` puts a note under a task.

## Keep a change log

- `add Changes 'TEXT'` adds a change to the newest release, or to another with
  `--at 1.2`. Use it for `CHANGELOG.md` too.
- `release Changes 1.3` starts a release.

## Pick the target

- `--at 'heading:Release/item:Recheck'` names a block by its text, or the start
  of it. The kinds are heading, head1 to head6, list, item, para, code, table
  and row. A number picks the Nth: `item:3`.
- `--at 'line:TEXT'` names one line, in any file.
- `--lines 10-20` takes whole lines; `$` is the last. Add `--expect TEXT` so the
  edit fails if the lines have moved.

## Write the new text

- `--text`, `--list-item`, `--heading` and the like are wrapped, indented and
  marked to fit their place.
- `--raw TEXT`, once per line, and `--raw-file PATH` are written exactly as
  given. Use them for code.

## Avoid these mistakes

- Batch steps all select from the original file, so line numbers do not shift
  as you go. Any failing step cancels them all.
- `substitute` expects one match; add `--all` for more. `sub` replaces every
  match in every tracked file, so add `--word` when the name is part of others.
- `edit --replace` on a heading changes its title only. `--subtree` replaces the
  whole section.
- Commands editing one file take turns, so other processes may edit it too. Name
  what you change by its text; line numbers may move.
- The tool does not understand code structure. Select a function by `--lines`,
  or with `substitute --exact`.

Exit status 1 means `check` found problems or `extract` found no code; 2 means
nothing was written.
