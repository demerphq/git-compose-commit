---
name: cli-compose-output
description: Write composed text to stdout or a file, or prepare it for Git.
metadata:
  version: "2"
---

# Output

Use cli-compose-text for text on stdout; --output FILE writes a file instead
and overwrites it. Neither invokes Git. The same message options also work
with git-compose-commit, whose --stdout and --output options skip the commit.
See cli-compose-text --help=output for details.

cli-compose-text writes plain text by default. Use --format=markdown or
--format=pod when the text goes into a markdown file or Perl documentation.
Use --wrap-width 0 for text that should not be wrapped, such as a GitHub pull
request description, which shows every line break as written.

For an authorized Git commit, use the git-compose-commit skill and follow the
user's instructions and repository conventions.
