---
name: cli-compose-text
description: Compose new wrapped text with cli-compose-text, as plain text, markdown or POD. Use to write a pull request description, release note, report or document section, or to draw a text table, ASCII chart, flowchart or banner for a terminal. To change a file that already exists, use cli-edit-text; to commit, use git-compose-commit.
metadata:
  version: "5"
---

# Compose new text

cli-compose-text builds text from options, in the order given, and prints it.
It wraps and lays everything out, so pass each paragraph as one long string.

A pull request description, which must not be wrapped:

```sh
cli-compose-text --format=markdown --wrap-width 0 --output pr.md \
  --text 'Readers could see a half-written cache entry after a failed update.' \
  --heading '2:Changes' \
  --bullets --list-item 'Validate before publishing' \
  --list-item 'Keep the old entry until then' --list-end \
  --code-lang sh --code 'make test'
```

`--output FILE` replaces FILE. The default format is plain text; add
`--format=markdown` or `--format=pod` for a document.

| To add | Use | More |
|---|---|---|
| A paragraph, or a line left unwrapped | `--text`, `--line` | `--help=message` |
| A heading or code block | `--heading '2:Title'`, `--code-lang sh --code TEXT` | `--help=formats` |
| A label and value, or a callout | `--field 'Key:value'`, `--note`, `--warning` | `--help=message` |
| A list | `--bullets` or `--numlist`, then `--list-item TEXT`; close with `--list-end` | `--help=lists` |
| A checklist | `--checklist-item 'done:Schema'`, `--checklist-item 'todo:Backfill'` | `--help=lists` |
| A table | `--table-head 'A,B' --table-row '1,2'`; write `\,` for a comma in a cell | `--help=tables` |
| A footnote | `[#1]` in the text, then `--footer-1 TEXT` | `--help=footers` |
| A text bar chart or sparkline | `--hbar-chart 'Mon:3,Tue:5'`, `--sparkline '1,4,2'` | `--help=charts` |
| A text flowchart | `--hflow-chart 'Read,Check,Write'` | `--help=flowcharts` |
| A banner, badge or stamp | `--banner TEXT`, `--badges 'A,B'` | `--help=visuals` |
| A talking animal, only when wanted | `--bubble TEXT` | `--help=bubbles` |

Run `cli-compose-text --help=TOPIC` for the exact syntax and examples.
