---
name: cli-compose-documents
description: Use instead of sed, perl -i or hand edits to change an existing markdown, POD, plain-text or source file - edit a section, list item, paragraph or line; find and replace in one file or across git-tracked files; rewrap prose or comments after a change. It can also apply several edits atomically, renumber lists, move heading levels, turn paragraphs into code blocks and bullets into numbers; add, delete and line up markdown table rows; keep a table of contents current; check line widths, broken links, anchors and references in plain, markdown or POD files; copy marked regions of tests or source into markdown and refresh them; print a document's code blocks for tests to run.
metadata:
  version: "15"
---

# Edit existing files: prose, Changes, markdown, POD and source

Use cli-compose-text to change existing files instead of sed, perl -pi, a
one-off script or hand-wrapping text. It works on prose and source code alike,
changes only what it is asked to, and keeps every other byte, the permissions,
line endings and final newline. A target that is missing or matches more than
once fails without writing and lists the candidates with line numbers, so use
--show or --diff first when unsure; --stdout prints the result instead. Success
is silent apart from the counts substitute and refresh give and notes on stderr;
extract prints code. The exit status is 1 when check finds problems or extract
finds no code, and 2 when a command is refused, and a refused command writes
nothing. Each command's --help prints its part of the guide, and edit --help the
whole guide.

## Common tasks

Each command below runs as cli-compose-text followed by what is shown.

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

## Choose the target

- --at SELECTOR names a block by a path of KIND:TEXT steps, such as
  'heading:Release/item:Recheck'. KIND is heading, head1 to head6, list, item,
  para, code (a code block or POD verbatim), table or row (a markdown table's
  body row). TEXT picks the block whose whole text it is, else one starting with
  it, else one containing it; a number picks the Nth block, and "2024" in double
  quotes is text.
- A last step line:TEXT names one line by its text, and line:/RE/ by a regular
  expression, as in --at 'line:7.011' or 'item:Fix/line:wrapped'. A selector
  of one line step works on any file, source code included.
- --lines A-B selects whole lines: 7, 10-20, 30-$ or 1-3,9. Add --expect TEXT
  so the edit fails if the lines have moved.

## Edit

Run cli-compose-text edit FILE TARGET ACTION [CONTENT]. Actions are --show,
--replace (--subtree takes nested items or a whole section too), --before,
--after, --append, --delete, --reflow, --done and --todo for checkboxes,
--promote and --demote to move a heading and its whole section up or down a
level, --as code, para, bullets or numbers to turn a paragraph into code and
back or a list into bullets or numbers, and --move-before or --move-after WHERE,
where WHERE is a line number, $ or a selector. There is no default action.

Composed content, such as --text, --list-item or --checklist-item, takes the
list marker and indent of its place, continuing a sequence such as b) to c), and
is wrapped to the margin. Add --renumber to an edit that inserts or deletes
items to number the rest of the list in turn from where it started; without it,
an edit that leaves numbers out of turn says so on stderr. In a markdown table,
select table:HEADER and row:CELLS or row:N; rows take --table-row 'A,B,C' with
--before, --after or --replace, or --append on the table, and every edit that
changes a table lines up its pipes. --toc [--toc-levels 2-3], with --append on a
heading or --before or --after, writes a table of contents between <!-- toc 2-3
--> and <!-- /toc --> markers. Every command that changes the file, substitute,
sub and batch included, rebuilds it and says so on stderr; refresh or reflow
rebuilds one edited by hand, and a list between another tool's markers, such as
markdown-toc's <!-- toc -->, is left alone. Delete one with --lines A-B
--delete. For code, or anything to be written exactly, give --raw TEXT once per
line, or --raw-file PATH, with - for stdin; both work with --at and --lines.

## Find and replace

Run cli-compose-text substitute FILE --find TEXT --with TEXT. By default a space
in --find matches any whitespace, line breaks and indentation included, so
wrapped phrases are found, and spaces at the start or end take in the indent
there, and a newline there the line break, so --with replaces it exactly.
--exact matches byte for byte, which suits code; --regex reads a pattern in
which ^ and $ match at each line, and --with fills in $1 or ${name}. Either mode
takes --word, --ignore-case, and --at or --lines to limit the search. One match
is required unless --all or --count N is given; --reflow rewraps the prose the
replacements changed.

To rename something across a repository, cli-compose-text sub FIND WITH
[PATH...] replaces every match in the files git tracks, the way git grep -l
FIND | xargs perl -i -pe s/FIND/WITH/ would; it takes the substitute options
anywhere, -- before a FIND that starts with a dash, and works out every file
before writing any. substitute --git and substitute FILE... do the same with
substitute's options. Review with --diff first.

## Several changes at once

cli-compose-text batch FILE STEP --then STEP ... runs edit and substitute steps,
each written as its command without the FILE, as one change: every step selects
from the original text, so earlier steps never shift later line numbers, and
nothing is written unless every step succeeds and no two steps touch the same
text. Use it for several exact-text replacements that must all apply. --script
PATH, or - for stdin, reads one step per line. --format, --wrap-width, --stdout
and --diff go before the first step.

## Formats, margin, check and reflow

The extension sets the format: .md for markdown, .pod for POD, .pm, .pl and .t
for POD inside Perl, and .txt or none, as with Changes, for plain text, which is
read line by line with list markers, a) and (iv) among them, at any indent.
Rewrapping plain text keeps a paragraph's first-line and continuation indents
apart and rewraps quoted mail inside its > prefixes; columns, code lines,
signatures and a header such as a Changes entry's version and date, with the
entry indented under the date, are left alone. --format markdown, pod or plain
overrides it. Other files need --format only for block selectors, composed
content and rewrapping, and source code rewraps its comments without it.

The margin is --wrap-width N, else .editorconfig max_line_length, else
wrap_width from ~/.compose-commit.toml or 72, widened to the file's own margin
when its prose is wrapped wider. cli-compose-text check FILE reports prose,
comment and quoted lines past it, and for POD the verbatim lines podcheck
rejects. For markdown it also reports links to anchors or files that do not
exist, undefined `[text][ref]` references, a stale table of contents and an
include region out of step with its file. Use reflow with --at or --lines to
refill text after editing it by hand. reflow FILE, or --all, rewraps only
paragraphs with a line past the margin, rebuilds this tool's tables of contents
and leaves the rest alone. reflow --renumber also numbers ordered lists in turn
from each list's first item, 1, 2, 3 or a), b), c), in the whole file or the
lists --lines or --at pick. reflow --tables lines up the pipes of every markdown
table; without it only the tables --lines or --at reach are touched.

## Include regions and code examples

--include 'FILE[#ANCHOR] [raw | lang=LANG]' is content of its own, like --toc,
for --append on a heading, --before, --after or --replace: a copy of FILE,
relative to the document, between <!-- include FILE#ANCHOR --> and <!-- /include
--> markers, so a document shows the code its tests run. #ANCHOR copies the
lines between ones holding ANCHOR: name and ANCHOR_END: name, as mdBook marks
them, usually in comments; anchor lines are dropped and the shared indent
removed. Code is fenced in the language its extension suggests, or LANG;
markdown, or any file with raw, is copied as it is. FILE must be inside the
document's repository. Other commands never update the copy: cli-compose-text
refresh FILE... updates every include region and table of contents, all files or
none, and check reports a stale or unreadable one.

cli-compose-text extract FILE... prints the code blocks of markdown and POD
files, a blank line between them, for a test to run a document's examples:
markdown code without fences, and each run of POD verbatim paragraphs as one
block, dedented. --at SELECTOR limits it to one block's code, --lang LANG to
markdown code whose info string starts with LANG (perl matches perl,ignore), and
--json prints an array of {file, line, lang, info, text}, line being where the
code starts. Exit status 1 means no code was found.

## Comments in source code

In source code, such as .c, .h, .xs, .rs, .pl, .pm, .sh or .py files, reflow,
edit --reflow, substitute --reflow and check work on comments: each run of # or
// lines, and each /* */ block, is rewrapped as plain text inside its prefixes,
and code is never touched. To rewrap one comment after changing it, use
cli-compose-text reflow FILE --lines N or --at 'line:TEXT' with a line inside
it. Comments holding POD, paragraphs of commented-out code, tagged lines such as
@param, and text indented or aligned in columns are left as they are, and text
that puts two spaces after its sentences keeps them. Refilling a comment joins
lines broken by hand, so pick the comment with --lines or --at; reflow FILE only
fixes comments with a line past the margin.

## Limits

Moves keep their indent. Nothing understands code structure, so select a
function body or a braced block by --lines or with --find on its exact text. Run
cli-compose-text --help=documents for the full reference.
