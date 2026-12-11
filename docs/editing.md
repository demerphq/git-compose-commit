# Editing files

`cli-compose-text` changes existing markdown, POD, plain text and source files.
It changes only what you select and copies every other byte through, so a
one-item change makes a one-item diff. Permissions, line endings and the final
newline stay as they were. A command that fails writes nothing.

Add `--diff` to any change to see it without making it, or `--stdout` to print
the changed file instead.

## Contents

<!-- toc 2-3 -->

- [Common tasks](#common-tasks)
- [Select what to change](#select-what-to-change)
  - [A block, by its text](#a-block-by-its-text)
  - [Lines, by number](#lines-by-number)
- [Edit a block](#edit-a-block)
  - [New text](#new-text)
  - [Lists](#lists)
  - [Tables](#tables)
  - [Paragraphs and code](#paragraphs-and-code)
- [Find and replace](#find-and-replace)
  - [Rename across a repository](#rename-across-a-repository)
- [Make several changes at once](#make-several-changes-at-once)
- [Share a file between processes](#share-a-file-between-processes)
- [Keep a change log](#keep-a-change-log)
- [Rewrap prose and comments](#rewrap-prose-and-comments)
  - [Source code](#source-code)
  - [Margin](#margin)
- [Check documents](#check-documents)
- [Keep a table of contents](#keep-a-table-of-contents)
- [Keep code examples working](#keep-code-examples-working)
  - [Show code from a file](#show-code-from-a-file)
  - [Test the code in a document](#test-the-code-in-a-document)
- [File formats](#file-formats)
- [Exit status](#exit-status)

<!-- /toc -->

## Common tasks

Run `cli-compose-text` followed by the command shown.

<!-- include ../skills/cli-edit-text/SKILL.md#tasks -->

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

<!-- /include -->

## Select what to change

### A block, by its text

`--at` takes a path of `KIND:TEXT` steps separated by `/`. Each step looks
inside the block the one before it found:

```sh
cli-compose-text edit TODO.md --at 'heading:Release/item:Recheck' --done
```

| Kind | Selects |
| --- | --- |
| `heading`, `head1` to `head6` | A heading and its section |
| `list`, `item` | A list, or one item with what is nested in it |
| `para` | A paragraph |
| `code` | A code block, or POD verbatim text |
| `table`, `row` | A markdown table, by its header row, or a body row, by its cells |
| `line` | One line |

`TEXT` ignores list markers, checkboxes and differences in spacing. A block with
exactly that text is chosen first, then one that starts with it, then one that
contains it. A number picks the Nth block instead, so `item:3` is the third
item; put text that is all digits in double quotes, as `item:"2024"`.

Each step must match exactly one block. Otherwise the command lists the
candidates with their line numbers.

`line:TEXT` must be the last step, and `line:/RE/` matches a regular expression.
A selector that is only a line step works on any file.

### Lines, by number

`--lines` takes `7`, `10-20`, `30-$` to the end of the file, or a list such as
`1-3,9`. Lists work with `--show`, `--delete`, `--reflow` and `--as`.

Line numbers go stale when a file changes. `--expect TEXT` makes the command
fail unless the selection contains `TEXT`:

```sh
cli-compose-text edit Makefile --lines 7 --expect 'make test' --replace --raw 'New line.'
```

`--lines 0 --after` adds text at the start of a file, and is the only way to
write to an empty one.

## Edit a block

`edit FILE` takes one target, one action and, for some actions, new text.

| Action | Does |
| --- | --- |
| `--show` | Prints the selection |
| `--replace` | Replaces it |
| `--before`, `--after` | Adds text beside it |
| `--append` | Adds to the end of an item, list, table or a heading's own text |
| `--delete` | Removes it and everything nested in it |
| `--move-before WHERE`, `--move-after WHERE` | Moves it to a line number, `$` or a selector |
| `--done`, `--todo` | Ticks or clears a checkbox, adding one if needed |
| `--promote`, `--demote` | Raises or lowers a heading and its section one level |
| `--as KIND` | Turns it into another kind of block |
| `--reflow` | Rewraps its prose |

`--replace` keeps an item's marker, checkbox and nested items, and changes only
a heading's title. `--subtree` replaces the nested items or the section too.

### New text

Composed text uses the [writing options](writing.md), such as `--text`,
`--list-item` and `--code`. It is wrapped to the file's margin and takes the
list marker and indent of its place.

Raw text is written exactly as given. `--raw TEXT` writes a line and can be
repeated; `--raw-file PATH` writes a file, or standard input for `-`. Raw text
replaces a whole block, nested items and all.

### Lists

A new item continues its list's numbering, so one added after `b)` is `c)`.
`--renumber` then numbers the rest of the list in turn, from the number it
started at. Without it, a note warns you when numbers are left out of turn.

`--as bullets` and `--as numbers` change a list's style to the one the file uses
elsewhere. If the list would run into one beside it, it gets a different marker.

### Tables

`--table-row 'A,B,C'` adds one row and `--table-rows 'A,B;C,D'` several. Write
`\,` and `\;` for a comma or semicolon in a cell. Missing cells are left empty.
Any change to a table lines up its pipes.

### Paragraphs and code

`--as code` turns a paragraph into a code block, with `--code-lang` naming the
language, and `--as para` turns code into paragraphs. **Neither undoes the
other:** `--as code` loses emphasis, inline code and hard line breaks, and
`--as para` runs lines together.

## Find and replace

`substitute` replaces text in the files you name:

```sh
cli-compose-text substitute Changes --find 'configure-time AR' \
  --with 'configure-time AR and RANLIB' --reflow
```

A space in `--find` matches any spacing, including a line break, so a phrase is
found even where it wraps. Spaces at either end take in the spacing there.

| Option | Does |
| --- | --- |
| `--all` | Replaces every match; otherwise there must be exactly one |
| `--count N` | Replaces every match, and fails unless there are N |
| `--word` | Matches whole words only |
| `--exact` | Matches byte for byte, spacing included |
| `--regex` | Reads `--find` as a regular expression; `--with` can use `$1` and `${name}` |
| `--ignore-case` | Ignores case |
| `--at`, `--lines` | Looks only in one block or some lines |
| `--reflow` | Rewraps what changed |
| `--git` | Looks in every file Git tracks, under the paths given |

Given several files or `--git`, it replaces every match, and reads every file
before writing any.

### Rename across a repository

`sub FIND WITH [PATH...]` is short for `substitute --git`:

```sh
cli-compose-text sub OldName NewName --word --diff
cli-compose-text sub --regex 'Foo::(\w+)' 'Qux::$1' lib t
```

## Make several changes at once

`batch` makes several `edit` and `substitute` changes to one file, all or none:

```sh
cli-compose-text batch Changes edit --lines 14-15 --delete \
  --then substitute --find 'PR #288' --with 'GH #288'
```

Every step works from the file as it was at the start, so line numbers do not
shift. Two steps cannot change the same text: delete lines 3 and 4 with
`--lines 3-4`, not with `--lines 3` twice.

`--script PATH` reads the steps from a file, one per line. Put `--diff` and
other options for the whole command before the first step.

## Share a file between processes

Several processes can edit one file at the same time. Each command locks the
file, reads it, changes it and writes it before the next begins, so no change
is lost. A command waits up to 30 seconds for its turn. `--stdout`, `--diff`,
`check` and other commands that only read do not wait.

So workers can share a checklist or a file of notes:

| To                                    | Run                                          |
|---------------------------------------|----------------------------------------------|
| Take the next free task, and print it | `claim TODO.md --as NAME`                    |
| Take a particular task                | `claim TODO.md 'Build' --as NAME`            |
| Give it back                          | `unclaim TODO.md 'Build' --as NAME`          |
| Tick it off                           | `done TODO.md 'Build'`                       |
| Add a task                            | `add TODO.md 'Build'`                        |
| Add a note                            | `note TODO.md 'The build is broken'`         |
| Add a note to a task or section       | `note TODO.md 'Try again' --at 'item:Build'` |
| Add a dated entry to a log            | `log LOG.md 'Tests pass' --as NAME`          |
| Show the last entries                 | `log LOG.md --last 5`                        |

A task is a list item with a checkbox, and `'Build'` is the start of its text,
or any text no other task has. Only one worker can claim a task. The exit status
is 2 when the one you name is taken or done, and 1 when none is free.

Other commands take turns too. Name items by their text, not by line or
position, which other workers' changes can move. Programs that do not use the
lock, such as text editors, can still overwrite a change. A command that notices
one has changed the file stops and asks you to try again.

Locking needs version 0.6.0 or later, for every process that edits the file. The
commands above need 0.6.1.

## Keep a change log

| To                                 | Run                                 |
|------------------------------------|-------------------------------------|
| Add a change to the newest release | `add Changes 'Fix a leak'`          |
| Add it to another release          | `add Changes 'Fix a leak' --at 1.2` |
| Start a release                    | `release Changes 1.3`               |

This works on files such as `Changes`, `NEWS` and `CHANGELOG.md`, where each
release has a heading or a line of its own. A change takes the bullet and indent
of those around it. A new release is headed like the last, with today's date in
UTC. When it cannot tell how, it asks you for the whole heading.

## Rewrap prose and comments

`reflow FILE` rewraps the paragraphs, block quotes included, that have a line
past the margin, and leaves the rest alone. `--lines` or `--at` refills just the
paragraphs you name.

| Option | Does |
| --- | --- |
| `--renumber` | Numbers lists in turn |
| `--tables` | Lines up every table; otherwise only those you select |

Code, headings and lines with hard breaks are left alone. A change that would
alter how markdown renders, or how POD reads, is skipped and reported.

### Source code

In source files, `reflow`, `check` and `--reflow` work on comments and never
touch code. Refilling joins lines you broke by hand, so pick one comment:

```sh
cli-compose-text reflow src/lib.rs --at 'line:words in the comment'
```

Commented-out code, POD, tags such as `@param` and text in columns are left
alone.

### Margin

The margin is the first of these that is set: `--wrap-width`, `max_line_length`
in `.editorconfig`, `wrap_width` in `~/.compose-commit.toml`, or 72. The last
two widen to fit a file already wrapped wider.

## Check documents

`check FILE...` reports problems and exits with status 1 if it finds any:

- lines past the margin
- in markdown, links to anchors or files that do not exist, undefined
  references, and contents lists and includes that are out of date
- in POD, verbatim lines that `podcheck` would reject

It also prints notes, which do not fail the check, for things that may be
deliberate, such as a skipped heading level, an unused reference, or a comment
or tag in the text that will not show.

## Keep a table of contents

```sh
cli-compose-text edit README.md --at 'heading:Contents' --append --toc
```

This lists the level 2 and 3 headings that follow, or others with
`--toc-levels A-B`, between `<!-- toc 2-3 -->` and `<!-- /toc -->` markers.
Every later change made with `cli-compose-text` brings it up to date, and so
does `refresh`. Lists that other tools maintain are left alone. To remove one,
delete its lines, markers included.

## Keep code examples working

### Show code from a file

`--include` copies code from a file into a markdown document, so the example
people read is the one your tests run. In the source file, mark the lines to
copy:

```perl
# ANCHOR: usage
my $rocket = Rocket->new;
# ANCHOR_END: usage
```

Then add them to the document:

```sh
cli-compose-text edit README.md --at 'heading:Usage' --append --include t/basic.t#usage
```

The copy goes between `<!-- include t/basic.t#usage -->` and
`<!-- /include -->` markers. When the source changes, `check` reports the copy
as out of date, and `refresh` updates it:

```sh
cli-compose-text refresh README.md docs/*.md
```

Leave out `#usage` to copy a whole file. The file's extension sets the code
block's language; to choose, add it in the quotes, as in
`--include 't/basic.t#usage lang=perl'`. Markdown files are copied as they are,
as is any file with `raw`.

The file's path is relative to the document and must stay inside its
repository, so that a document from elsewhere cannot copy in private files.

### Test the code in a document

`extract` prints the code blocks in markdown and POD files:

```sh
cli-compose-text extract README.md --lang perl
cli-compose-text extract docs/*.md --json
```

`--at` takes only those in one section. `--json` adds each block's file, line
and language, to trace a failure back to the document. The exit status is 1 when
there are none.

## File formats

| Extension | Read as |
| --- | --- |
| `.md`, `.markdown` | Markdown |
| `.pod` | POD |
| `.pm`, `.pl`, `.t` | POD inside Perl |
| `.txt`, or none | Plain text |
| Anything else | Lines only, plus comments in source code |

`--format markdown`, `pod` or `plain` overrides this.

Plain text is read line by line. Lists can be at any indent, with markers such
as `a)` and `(iv)` too, and quoted mail is rewrapped inside its `>` marks.
Tables, columns, boxes, code, signatures and the header of a `Changes` entry are
left alone.

## Exit status

| Status | Means |
| --- | --- |
| 0 | It worked |
| 1 | `check` found problems, or `extract` found no code |
| 2 | It was refused or failed, and wrote nothing |

`cli-compose-text edit --help` has the complete guide, and each other command's
`--help` its own part.
