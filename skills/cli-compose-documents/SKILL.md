---
name: cli-compose-documents
description: Edit one heading, item or paragraph of a markdown or POD file, check widths, or rewrap prose.
metadata:
  version: "1"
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

Use cli-compose-text check FILE to find prose lines past the margin, and for
POD the verbatim lines podcheck rejects. Use reflow with --lines or --at
after editing text yourself; reserve --all for files you own, because it
rewraps every paragraph. Run cli-compose-text --help=documents for the full
reference.
