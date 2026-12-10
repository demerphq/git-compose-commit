---
name: cli-compose-tables
description: Use compact tables when comparing structured values in composed text. To add, delete or line up rows of a table already in a markdown file, use cli-compose-documents.
metadata:
  version: "3"
---

# Tables

Use a table when rows share columns and the comparison helps the reader. With
cli-compose-text, start with --table-head and add --table-row or --table-rows.
Cells use simple delimiters, not CSV quoting; write \, and \; for a comma or
semicolon inside a cell. Prefer prose when a table adds noise. See
cli-compose-text --help=tables for examples. The same options work with
git-compose-commit.
