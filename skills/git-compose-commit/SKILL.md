---
name: git-compose-commit
description: Write a structured Git commit message and make the commit with git-compose-commit, without heredocs or repeated -m. Use when a commit is authorized, especially when its message needs wrapped paragraphs, a list, a table or issue references.
metadata:
  version: "2"
---

# Make a commit

Commit only when authorized, and follow the user's instructions and the
repository's conventions over anything here.

1. Read the staged changes and a few recent messages.
2. Preview the message with `--stdout`, which makes no commit:

   ```sh
   git-compose-commit --subject 'Refresh cache after writes' \
     --text 'Readers could see a stale value until the next restart.' \
     --bullets --list-item 'Validate the new value' \
     --list-item 'Then publish it' --list-end \
     --line 'Fixes: #123' --stdout
   ```

3. Run it again without `--stdout`. This commits. Add Git's own options here,
   not to the preview, which refuses them.

| To add | Use |
|---|---|
| The subject, once | `--subject TEXT` |
| A paragraph, wrapped for you | `--text TEXT` |
| A trailer or other line left unwrapped | `--line 'Fixes: #123'` |
| Output or code, kept as it is | `--detail TEXT` |
| A list | `--bullets` or `--numlist`, then `--list-item TEXT` |
| A table | `--table-head 'A,B' --table-row '1,2'` |

Git's own options include `--all`, `--amend` and `-- PATH`. Do not add `-m` or
`--file`, which conflict with the message. `--help=TOPIC` has the rest; the
topics include message, lists, tables and footers. Leave charts, banners and
talking animals out unless they were asked for.
