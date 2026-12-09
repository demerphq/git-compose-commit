---
name: cli-compose-documents
description: Edit one heading, item, paragraph, line range or phrase of a text, markdown or POD file, check widths, or rewrap prose.
metadata:
  version: "5"
---

# Edit markdown and POD files

Use cli-compose-text edit to change part of an existing markdown or POD file
instead of hand-editing wrapped text. Select the block with --at and a path
such as 'heading:Release/item:Recheck', then choose --show, --replace,
--before, --after, --append, --delete or --reflow, or --done and --todo to
tick or clear a checkbox. Give new content with the usual options, such as
--text, --list-item or --checklist-item. The tool keeps the list's marker and
indent and wraps to the file's margin. A selector that matches no block or
several blocks fails and lists the candidates, so --show first when unsure.
Use --diff to review a change before writing it.

For plain files such as Perl Changes, or edits that do not fit a block, select
whole lines with --lines A-B (30-$ runs to the end) and give --expect TEXT so
the edit fails if the lines moved, or name one line by its text with --at
'line:7.011'; --raw TEXT writes a line exactly as given, and --raw-file PATH
(or - for stdin) writes a whole file, also with --at. Move a block or lines with
--move-before or --move-after and a line number or selector. Use
cli-compose-text substitute FILE --find TEXT --with TEXT to change a phrase even
where it was wrapped (spaces at the start of --find take in the indent, so
--with replaces it exactly), or add --regex for a pattern with $1 groups; it
requires exactly one match unless --all or --count N is given, and --reflow
rewraps the changed paragraphs.

To make several changes to one file, run cli-compose-text batch FILE with edit
and substitute steps separated by --then: every step selects from the original
text, so earlier steps never shift later line numbers, and nothing is written
unless every step succeeds. To rename something across a repository, use
cli-compose-text sub FIND WITH [PATH...], which replaces every match in the
files git tracks; review with --diff first.

The margin is the file's own when its prose is wrapped wider than 72; set it
with --wrap-width N. Use cli-compose-text check FILE to find prose lines past
the margin, and for POD the verbatim lines podcheck rejects. Use reflow with
--lines or --at after editing text yourself; reserve --all for files you own,
because it rewraps every paragraph. Run cli-compose-text --help=documents for
the full reference.
