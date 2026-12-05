---
name: cli-compose-message
description: Compose wrapped prose, headings, fields and callouts from CLI arguments.
metadata:
  version: "2"
---

# Compose the text

Use cli-compose-text when structured text needs prose or details. Put the
heading in --subject, use --text for wrapped paragraphs, --detail for indented
literal text, and --line for an unwrapped line. Fields and callouts can make
related information easier to scan. Review the output before using it.

In a document rather than a commit message, cli-compose-text also takes
--heading LEVEL:TEXT for section headings and --code with --code-lang for code
blocks that are neither wrapped nor indented; git-compose-commit rejects these.

Run cli-compose-text --help=message for syntax and examples, and
--help=formats for headings and code. The other message options also work
with git-compose-commit.
