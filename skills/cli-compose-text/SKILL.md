---
name: cli-compose-text
description: Compose structured, wrapped text from command-line arguments without invoking Git.
metadata:
  version: "4"
---

# Compose structured text

Use cli-compose-text compose to build text from arguments for a file, a
terminal, or another tool; compose is the default command, so cli-compose-text
--text ... works too. It writes to stdout by default; --output FILE writes a
file. Use --help=TOPIC for focused syntax and examples, and choose specialized
cli-compose skills when a table, list, chart, or other feature fits.

For a markdown or POD document, add --format=markdown or --format=pod, use
--heading LEVEL:TEXT for headings and --code for code blocks; see
--help=formats. To change an existing file of any kind, prose or source, use the
cli-compose-documents skill rather than sed, perl -i or editing wrapped text by
hand.

When preparing a Git commit, follow the user's instructions and repository
conventions. Use the git-compose-commit skill for the Git-specific workflow;
do not create commits without authorization.
