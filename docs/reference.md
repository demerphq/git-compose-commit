# git-compose-commit

The package also provides `cli-compose-text`, which accepts the same message
options and writes to stdout by default or to `--output FILE`. It never invokes
Git and rejects Git options and paths. The examples below use the compatible
`git-compose-commit` wrapper, which can create a commit or preview its message.

Build a clear, structured commit message from command-line options, then pass
it to `git commit`.  Alongside wrapped prose, lists, and tables, it can draw
charts and crucially talking ASCII animals for that whimsical flourish a good
commit needs.  Compose options can be mixed with Git commit options.

```sh
git-compose-commit \
  --subject 'Refresh cache after writes' \
  --text 'Keep cached values in sync after each successful write.' \
  --line 'Fixes: #123' \
  --all
```

This creates a commit with the message:

```text
Refresh cache after writes

Keep cached values in sync after each successful write.

Fixes: #123
```

## Contents

<!-- toc 2-2 -->

- [Install](#install)
- [Preview and commit](#preview-and-commit)
- [User defaults](#user-defaults)
- [Compose a message](#compose-a-message)
- [Fields and callouts](#fields-and-callouts)
- [Tables](#tables)
- [ASCII bar charts](#ascii-bar-charts)
- [Sparklines and progress](#sparklines-and-progress)
- [ASCII flow charts](#ascii-flow-charts)
- [Branching flowcharts](#branching-flowcharts)
- [Lists](#lists)
- [Numbered footers](#numbered-footers)
- [Visual headings and badges](#visual-headings-and-badges)
- [Speech and thought bubbles](#speech-and-thought-bubbles)
- [Markdown and POD output](#markdown-and-pod-output)
- [Editing existing files](#editing-existing-files)
- [How this interacts with Git](#how-this-interacts-with-git)
- [Option aliases](#option-aliases)
- [Tests](#tests)

<!-- /toc -->

## Install

From the project directory, install the executable with Cargo:

```sh
cargo install --path .
```

You need Git and a Rust toolchain. `--flow-chart` also needs Graphviz, with
its `dot` command on your `PATH` (for example, `brew install graphviz`). Use
`git-compose-commit -h` (or `--help=short`) for a compact synopsis, and
`git-compose-commit --help`, `--help=long`, or `--man` for the detailed guide
with examples and their output. Use `--version` to print the installed version.

To focus on one subject, use `--help=TOPIC`. Available topics are `message`,
`output`, `tables`, `lists`, `footers`, `charts`, `flowcharts`, `visuals`,
`bubbles`, and `examples`. For instance, `--help=tables` shows the table options
and table example, while `--help=examples` gathers commands with their output.
Use `-h` to see the quick synopsis and topic list.

For an assistant or a script composing a message, a useful workflow is to
read the relevant topic, choose the sections you need, and preview with
`--stdout`. Check the result, then run the command without `--stdout` to
create the commit. Set bubble options explicitly when you need repeatable
output. Examples below assume the default configuration unless shown otherwise.

## Preview and commit

By default, `git-compose-commit` builds the message and runs `git commit`.
To inspect the message first, use `--stdout`:

```sh
git-compose-commit --subject 'Preview this message' --text 'No commit is made.' --stdout
```

The preview reads Git's configured comment prefix and prints the composed
message. To create a commit, rerun the command without `--stdout`.

Use `--output FILE` to write the message to a file instead. **This also skips
`git commit`**: it does not both write the file and create a commit.

```sh
git-compose-commit --subject 'Preview this message' \
  --text 'No commit is made.' --output /tmp/message.txt
```

`--output` overwrites an existing file. Neither output mode can be combined
with Git commit options such as `--all` or `--signoff`, and the two output
modes cannot be combined with each other.

## User defaults

The optional `~/.compose-commit.toml` file sets defaults for wrapping,
random choices, and bubble appearance. Use flat top-level TOML assignments;
blank lines and `#` comments are allowed. Command-line settings take
precedence. For example:

```toml
wrap_width = 68
rand_seed = 123
bubble_speaker = "cat"
bubble_style = "thought"
bubble_speaker_side = "below"
bubble_side = "center"
bubble_float = "center"
```

Every setting is optional. The speaker sits below the bubble by default.
Without a configured bubble default or explicit bubble clause, other choices
remain random. `rand_seed` seeds any random choices the tool makes;
`--rand-seed` overrides it for one invocation.
Supported bubble values are the same as the `speaker`, `style`,
`speaker-side`, `bubble-side`, and `float` clauses accepted by `--bubble`.
Unknown settings and invalid values in the config file are errors.

## Compose a message

`cli-compose-text compose` takes these options and prints the text, or writes it
with `--output FILE`. `compose` is the default command, so
`cli-compose-text --text ...` means the same, and the examples below leave it
out. `git-compose-commit` takes the same options. The subject is always the
first line, wherever `--subject` appears in the arguments. Other message
sections appear in argument order, separated by blank lines.

| Option | Output |
| --- | --- |
| `--subject TEXT` | Subject line. May be specified once. |
| `--text TEXT` | Prose paragraph. Whitespace is normalized and text wraps to the message margin. |
| `--field KEY:VALUE` | Add an aligned key/value row. Adjacent fields form one block. |
| `--note TEXT` | Add a wrapped paragraph labeled `Note:`. |
| `--warning TEXT` | Add a wrapped paragraph labeled `Warning:`. |
| `--wrap-width N` | Set the global message margin; defaults to 72 columns without a config setting (20–256). |
| `--detail TEXT` | Unwrapped text block with four spaces added before each line. |
| `--line TEXT` | One unwrapped line. Embedded newlines are rejected. |

Repeat `--text`, `--detail`, and `--line` to add sections. Values may follow
the option or use `=`:

```sh
--text 'A paragraph of prose.'
--text='A paragraph of prose.'
```

`--detail` keeps line breaks and indents every line; `--line` keeps one line
unwrapped. For example:

```sh
git-compose-commit --subject 'Document runtime settings' \
  --text 'Keep the current defaults.' \
  --detail 'BACKEND=sqlite
RETRIES=3' \
  --line 'Reviewed-by: Ada' --stdout
```

Output:

```text
Document runtime settings

Keep the current defaults.

    BACKEND=sqlite
    RETRIES=3

Reviewed-by: Ada
```

Words longer than the wrap margin are kept intact. `--wrap-width` also sets
the alignment margin for charts and bubbles, and the wrapping width for lists,
fields, callouts, and footers. Literal `--detail` and `--line` content stays
unwrapped. Git may apply its normal commit-message cleanup after the wrapper
supplies the message.


## Fields and callouts

Use repeated `--field=KEY:VALUE` options for a compact aligned block. The
value may contain colons; the first colon separates key from value. Keys and
values must both be non-empty.

```sh
git-compose-commit \
  --subject 'Document runtime settings' \
  --field 'Backend:sqlite' \
  --field 'Endpoint:https://example.test/api' \
  --field 'Retries:3' --stdout
```

This renders as:

```text
Document runtime settings

Backend : sqlite
Endpoint: https://example.test/api
Retries : 3
```

Use `--note` or `--warning` for labeled prose. Their continuation lines align
with the start of the text:

```sh
git-compose-commit --subject 'Migration note' \
  --note 'Existing config files remain compatible.' \
  --warning 'The legacy index is removed.' --stdout
```

Output:

```text
Migration note

Note: Existing config files remain compatible.

Warning: The legacy index is removed.
```

The global `--wrap-width` option changes the default 72-column margin for
wrapped content and alignment:

```sh
git-compose-commit --subject 'Wrap this paragraph' --wrap-width=30 \
  --text 'This deliberately long sentence will wrap at the selected message margin.' \
  --stdout
```

Output:

```text
Wrap this paragraph

This deliberately long
sentence will wrap at the
selected message margin.
```

## Tables

Use `--table-head` to define comma-separated column headings. Add rows with
`--table-row`, or pass several semicolon-separated rows to `--table-rows`. Write
`\,` for a comma and `\;` for a semicolon inside a cell, as in
`--table-row '1\,000,ok'`:

```sh
git-compose-commit \
  --subject 'Record cache status' \
  --table-head 'Name,State' \
  --table-row 'cache,ready' \
  --table-row 'worker,waiting' --stdout
```

The table section looks like this:

```text
Record cache status

+--------+---------+
| Name   | State   |
+--------+---------+
| cache  | ready   |
| worker | waiting |
+--------+---------+
```

For several rows at once:

```sh
--table-rows='cache,ready;worker,waiting'
```

Each row must have the same number of cells as the header. Cells are trimmed
and columns are sized to fit. These are simple delimiters, not full CSV:
quoting and escaping within a cell are not supported.

`--th` and `--tr` are shorter aliases for `--table-head` and `--table-row`.

## ASCII bar charts

Use `--hbar-chart` for bars extending to the right. Each data item is a
`label:value` pair; `width=10` sets the longest bar to ten `#` characters:

```sh
git-compose-commit --subject 'Test coverage' \
  --hbar-chart 'float=left;width=10;data=tests:10,docs:5,review:3' \
  --stdout
```

Output:

```text
Test coverage

tests  | ########## 10
docs   | ##### 5
review | ### 3
```

Use `--vbar-chart` for upright bars. `height=5` sets the tallest bar to five
rows:

```sh
git-compose-commit --subject 'Test coverage' \
  --vbar-chart 'float=left;height=5;data=tests:10,docs:5' --stdout
```

Output:

```text
Test coverage

10 |   #
   |   #
   |   #     #
   |   #     #
   |   #     #
 0 +------------
     tests docs
```

For either chart, use at least two comma-separated items with non-negative
whole-number values. Pass a bare list such as
`--hbar-chart='tests:10,docs:5'` when no settings are needed. With settings,
separate clauses with semicolons and put the list after `data=`. `float` places
the chart at the `left`, `center` (default), or `right` of the message margin.
The default horizontal width is 24; the default vertical height is 6. Both
sizes accept 1–256. Labels cannot contain commas or semicolons.

## Sparklines and progress

Use `--sparkline` for a compact series of finite numbers, including negative
values. A bare list works, or use settings separated by semicolons:

```sh
cli-compose-text --sparkline 'float=left;label=Load;data=-2,0,2'
```

Output:

```text
Load: .+@
```

The output can also be used as a field or table cell with ordinary shell
command substitution. This avoids introducing a separate interpolation syntax:

```sh
cli-compose-text --table-head 'Metric,Trend' \
  --table-row "Load,$(cli-compose-text --sparkline 'float=left;data=-2,0,2')"
```

Output:

```text
+--------+-------+
| Metric | Trend |
+--------+-------+
| Load   | .+@   |
+--------+-------+
```

Optional `min` and `max` set the scale, `endpoints=true` shows the first and
last values, and `float` sets alignment. Values must fit the specified scale.
Constant sequences use a middle level. If the line exceeds the message margin,
reduce the number of values or increase `--wrap-width`.

`--progress` accepts a percentage or fraction, with optional `label`, `width`,
and `float` settings:

```sh
cli-compose-text --progress 'float=left;label=Migration;width=5;value=2/5'
```

Output:

```text
Migration: [##...] 40%
```

`--charset=unicode` selects Unicode borders and blocks for tables, bar charts,
flow charts, sparklines, progress bars, banners, and boxed badges.
The default is ASCII; no terminal detection is performed.

## ASCII flow charts

Use `--hflow-chart` for a straight chain of boxes from left to right:

```sh
git-compose-commit --subject 'Release flow' \
  --hflow-chart 'float=left;data=Parse,Validate,Commit' --stdout
```

Output:

```text
Release flow

+----------+     +----------+     +----------+
|  Parse   | --> | Validate | --> |  Commit  |
+----------+     +----------+     +----------+
```

Use `--vflow-chart` to stack the boxes:

```sh
git-compose-commit --subject 'Release flow' \
  --vflow-chart 'float=left;data=Input,Transform,Output' --stdout
```

Output:

```text
Release flow

+-----------+
|   Input   |
+-----------+
      |
      v
+-----------+
| Transform |
+-----------+
      |
      v
+-----------+
|  Output   |
+-----------+
```

Both options need at least two comma-separated labels. Pass labels directly
when no settings are needed, as in `--vflow-chart='Input,Output'`. With
settings, separate clauses with semicolons and use `data=` for the labels.
`float=left|center|right` places the diagram in the message margin; the
default is `center`. Labels stay on one line and boxes share a width.

## Branching flowcharts

When the path splits, use `--flow-chart`. Give each shape a short ID, then
connect the IDs with `--flow-edge`. This example sends valid input one way and
invalid input another:

```sh
git-compose-commit \
  --subject 'Choose a path' \
  --flow-chart 'direction=vertical;float=left' \
  --flow-terminal='start:Start' \
  --flow-decision='valid:Valid?' \
  --flow-node='save:Save' \
  --flow-node='reject:Reject' \
  --flow-edge='start -> valid' \
  --flow-edge='valid -> save [label="yes"]' \
  --flow-edge='valid -> reject [label="no"]' \
  --stdout
```

Output:

```text
Choose a path

         (-------)
         ( Start )
         (-------)
             |
             |
             |
             |
             v
        /--------\
        | Valid? |
        \--------/
             |
    +--------+--------+
    | yes             | no
    |                 |
    v                 v
+------+         +--------+
| Save |         | Reject |
+------+         +--------+
```

The pieces are:

| Option | Draws or does |
| --- | --- |
| `--flow-chart` | Starts the diagram and sets its direction and placement. |
| `--flow-node ID:TEXT` | Adds a box. |
| `--flow-decision ID:TEXT` | Adds a decision shape. |
| `--flow-terminal ID:TEXT` | Adds a rounded start or end shape. |
| `--flow-edge 'FROM -> TO'` | Connects two shapes. Add `[label="yes"]` when the arrow needs a label. |

Use `direction=horizontal` to run the diagram from left to right, or
`direction=vertical` (the default) for top to bottom. `float=left|center|right`
places the diagram within the message margin; the default is `center`.
`nodesep=N` and `ranksep=N` adjust spacing. Their defaults are 0.8 and 1.0,
and both accept numbers greater than zero through 10.

IDs begin with a letter or underscore, followed by letters, digits, or
underscores. You need at least two nodes and one edge. You can write a chain
as `A -> B -> C`, and add more nodes and edges by repeating the options. The
next non-flowchart message option ends the diagram. Graphs cannot be nested.

This feature needs Graphviz's `dot` command. The tool asks Graphviz for node
order, then lays out ordinary forward arrows itself. For links that skip a
level or point backwards, it uses Graphviz's positions; those diagrams may
look different across Graphviz versions. It builds DOT internally, so the
options accept the forms shown here rather than arbitrary DOT source.

## Lists

Each `--list-item` adds an item. With no active list, the first item starts a
numbered list. Use `--numlist` for a numbered list or `--bullets` for a bullet
list; equivalently, use `--list=numbered` or `--list=bullets`.

Starting a list inside an open list nests it. `--list-end` closes the current
list and returns to its parent:

```sh
git-compose-commit \
  --subject 'Refresh the cache safely' \
  --numlist \
  --list-item 'Write the new value' \
  --bullets \
  --list-item 'Keep readers on the previous generation' \
  --list-end \
  --list-item 'Advance the generation' --stdout
```

Output:

```text
Refresh the cache safely

1. Write the new value
  * Keep readers on the previous generation
2. Advance the generation
```

List items wrap with continuation lines indented. You can omit `--list-end` at
the end of the arguments or before another message section.

For a checklist, repeat `--checklist-item` with `done:TEXT` for a ticked item,
and `todo:TEXT` or plain `TEXT` for an open one:

```sh
cli-compose-text --checklist-item 'done:Schema' --checklist-item 'todo:Backfill'
```

Output:

```text
[x] Schema
[ ] Backfill
```

`--bullet-char` chooses the bullet: `-`, `*` (the default) or `+`. With it,
checklist items also get the bullet, so `--bullet-char=-` turns the checklist
above into a markdown task list:

```text
- [x] Schema
- [ ] Backfill
```

`bullet_char` in `~/.compose-commit.toml` sets the same default.

## Numbered footers

Put a `[#N]` reference in a `--text` paragraph or `--line`, then define its
text with `--footer-N`:

```sh
git-compose-commit \
  --subject 'Validate cache updates' \
  --text 'Publish the new generation only after validation [#1].' \
  --footer-1 'Readers keep using the previous generation until then.' \
  --stdout
```

The footer is appended to the message:

```text
Validate cache updates

Publish the new generation only after validation [#1].

[#1] Readers keep using the previous generation until then.
```

Footer options may appear before or after references. Footers are listed at
the bottom in number order, with aligned labels and wrapped text. Missing
footers, unreferenced footers, and duplicate definitions are errors.
References inside backtick-delimited code spans are treated as literal text.
Only `--text` and `--line` are scanned for references.

## Visual headings and badges

`--banner` adds a heading. It accepts bare text or `text=`, `style=`,
`width=`, and `float=` settings. Styles are `plain`, `box`, `double`, `heavy`,
and `retro`. `--badges` accepts comma-separated labels, with optional
`style=plain|boxed` and `float=`. These are message sections, so neither
changes the commit subject.

`--stamp` adds compact named artwork. Choose `approved`, `warning`, `tests`,
`achievement`, `bug`, `rip`, `deprecated`, or `performance`; use `name=`,
optional `label=`, and `float=` to customize its caption and placement.

```sh
cli-compose-text --banner 'text=RELEASE;style=box;width=11;float=left' \
  --badges 'labels=TESTED,READY;float=left'
```

Output:

```text
+---------+
| RELEASE |
+---------+

[ TESTED ] [ READY ]
```

## Speech and thought bubbles

Use `--bubble` to draw a phrase with an ASCII speaker avatar. The phrase may
contain spaces; separate clauses with semicolons.

For a surprise, pass the phrase on its own:

```sh
git-compose-commit --subject 'A quick note' --bubble 'Hello there!' --stdout
```

The speaker and other choices follow your configured defaults, or are chosen
randomly when not configured. The speaker is below the bubble by default.
The entire value is treated as text unless it starts with a recognized clause
such as `phrase=` or `speaker=`. For explicit settings, use clauses:

For a speech bubble above the cat:

```sh
git-compose-commit --subject 'A quick note' \
  --bubble 'speaker=cat;style=speech;phrase=Hi;speaker-side=below;bubble-side=center;float=left' \
  --stdout
```

Output:

```text
A quick note

 .--.
( Hi )
 '--'
   \
 /\_/\
( o.o )
 > ^ <
```

The cat cannot review the patch, sadly.

`--fortune=1` through `--fortune=6` selects an original programming joke and
puts it in a bubble. `--fortune=random` chooses one using the same random seed
as the bubble speaker and placement. Fortunes are entirely optional.

For a thought bubble, the tail becomes a trail of little circles. The stick
figure looks suitably contemplative:

```sh
git-compose-commit --subject 'Consider the change' \
  --bubble 'speaker=stick-figure;style=thought;phrase=Maybe;speaker-side=below;bubble-side=center;float=left' \
  --stdout
```

Output:

```text
Consider the change

( Maybe )
    O
    o
    .
    O
   /|\
   / \
```

Choose `speaker=cat`, `dog`, `stick-figure`, `cow`, `robot`, `owl`, `dragon`,
`penguin`, `duck` (also `rubber-duck`), or `ghost`. The style
may be `voice` (also `speech`) or `thought`. `speaker-side=left|right` puts the
avatar beside the bubble; `below` (the default) places it underneath. For an
avatar below, `bubble-side=left|center|right` positions the bubble relative
to it, with the speaker toward the opposite edge. `float` aligns the entire
composition within the message and accepts `left`, `center`, or `right`.
Other omitted bubble settings are chosen randomly unless configured in
`~/.compose-commit.toml`; specify settings to choose their exact values.
Phrases wrap to fit the message margin. Above the speaker, speech bubbles use
one `\` or `/` pointer aimed at the speaker's head; thought bubbles use dots.

Use `--rand-seed=N` to control all random choices made by the tool, including
bubble defaults. The same seed and arguments produce the same output when the
configuration and program version are also unchanged; without a seed, choices
vary between runs. Adding speakers can change the result of an existing seed
across versions. Specify the speaker and placement explicitly when the exact
artwork needs to remain stable across upgrades.

## Markdown and POD output

These options belong to `cli-compose-text` only; `git-compose-commit` rejects
them with an error rather than passing them to Git.

`--format=markdown` or `--format=pod` renders the same message options for a
markdown file or a POD document. Plain output stays the default, and `format`
in `~/.compose-commit.toml` changes it for `cli-compose-text`.

```sh
cli-compose-text --format=markdown --heading '2:Layer 1' \
  --text 'Keep readers on the previous generation.' \
  --bullets --list-item 'Validate' --list-item 'Publish' \
  --code-lang sh --code 'make check'
```

Output:

````text
## Layer 1

Keep readers on the previous generation.

- Validate
- Publish

```sh
make check
```
````

- `--heading LEVEL:TEXT` adds a heading from level 1 to 6. Plain and
  markdown output write `## TEXT`; POD writes `=head2 TEXT`.
- `--code TEXT` and `--code-file PATH` add code that is neither wrapped nor
  indented. `--code-file -` reads stdin. A preceding `--code-lang LANG` sets
  the fence language. The fence is longer than any run of backticks in the
  code. POD indents code as a verbatim block.
- `--wrap-width 0` turns wrapping off. GitHub shows line breaks in pull request
  descriptions and comments as written, so text for them should not be wrapped.

Markdown output uses `-` bullets, nests lists under their parent item's text,
writes checklists as task lists, tables as pipe tables and footers as `[^N]`
footnotes, and fences charts, bubbles and other drawings as `text`. POD output
uses `=over` and `=item` lists, `B<Note:>` callouts and verbatim blocks for
tables and drawings. Text is not escaped: write `` `code` `` or `C<code>`
yourself.

Wrapping keeps code spans, links and POD formatting codes such as
`C<< $x->{y} >>` on one line. It never starts a line with text the format would
read as markup: `-`, `1.`, `#` or `>` in markdown, or `=` in POD. Commit
messages get only the comment rule: no line starts with `#`, or with the
prefix set by Git's `core.commentString` or `core.commentChar`, since Git may
strip such a line from the message.

## Editing existing files

`cli-compose-text edit`, `substitute`, `check` and `reflow` work on existing
text, markdown and POD files. They change only the lines they select and copy
every other byte through, so a one-item change makes a one-item diff. The format
comes from the file extension: `.md` is markdown, `.pod` is POD, `.pm`, `.pl`
and `.t` hold POD embedded in Perl, and `.txt`, or no extension at all as with
`Changes` or `README`, is plain text. `--format markdown|pod|plain` overrides
it. Other files need `--format` only for block selectors, composed content and
rewrapping, and source code rewraps its comments without it. Line edits with
`--raw`, deletes, moves to a line, and `substitute` without `--reflow` work on
any file. Plain text, such as a commit message or a Perl Changes file, is read
line by line: a list marker counts at any indent, with its continuation lines
under the item text, and rewrapping keeps a paragraph's first-line and
continuation indents apart, as `fmt` does. Markers such as `a)` and `(iv)` count
as items. Quoted mail is rewrapped inside its `>` prefixes, one depth at a time.
Rules, banners boxed in `+`, `-` and `|` characters, tables, text set in aligned
columns as in an option list, lines of code, a mail signature after `--`, and a
header such as a `Changes` entry's version and date, with the entry indented
under the date, are left alone. New text in it is written in the composer's
plain style.

New text comes in two kinds. Composed content uses the message options described
above, such as `--text`, `--list-item`, `--checklist-item`, `--heading` and
`--code`, and is written in the file's format, marked and indented like its
neighbours and wrapped to the margin. Raw content, from `--raw` or `--raw-file`,
is written exactly as given.

A command that fails writes nothing, and a file is written through a temporary
file renamed into place. On success `edit`, `check` and `reflow` print nothing,
`substitute` and `sub` print how many places changed in each file, `refresh` how
many regions it brought up to date, and `extract` prints code. Notes, such as a
rebuilt table of contents or list numbers left out of turn, go to standard
error; `--diff` and `--stdout` show the result instead of writing it. The exit
status is 0 on success, 1 when `check` finds problems or `extract` finds no
code, and 2 when a command is refused or fails. `cli-compose-text edit --help`
prints the whole guide, and each other command's `--help` prints its own part.

The common tasks, each run as `cli-compose-text` followed by what is shown:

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

A selector names a block by a path of `KIND:TEXT` steps, each searched inside
the block the previous step found. `KIND` is `heading`, `head1` to `head6`,
`list`, `item`, `para`, `code` (a markdown code block or a POD verbatim
paragraph), `table`, `row` (a table's body row, by its cells) or `line`. `TEXT`
is compared with whitespace collapsed and list markers and checkboxes ignored: a
block whose whole text is `TEXT` is chosen first, so `heading:Section 5` is not
confused with `Section 50`; then a block starting with it; then, when none does,
a block containing it, so `heading:Block model` finds `3. Block model`. A number
picks the Nth block of that kind instead; text that is all digits goes in double
quotes, as `item:"2024"`. A last step of `line:TEXT` names the one line starting
with, or else containing, `TEXT`, such as `line:7.011`, for the actions
`--lines` takes; `line:/RE/` names the one line a regular expression matches. A
selector of one line step works on a file of any format. Every step must match
exactly one block; otherwise the command fails and lists the candidates with
their line numbers.

```sh
cli-compose-text edit TODO.md --at 'heading:Release/item:Recheck' \
  --replace --checklist-item 'done:Recheck the published release assets.'
```

The replacement keeps the item's marker, indent and nested items and is wrapped
to the file's margin. `--replace` on a heading likewise replaces only its title
and keeps its section; `--subtree` replaces an item with its nested items, or a
heading with its section. A paragraph, list, code block, table or row is
replaced whole, and raw content always replaces the whole block. Other actions
are `--show`, `--before`, `--after`, `--append` (nested items, list items, or
text at the end of a section), `--delete` and `--reflow`. `--promote` and
`--demote` raise or lower a heading one level along with every heading in its
section. `--as KIND` changes a block's kind. `--as code` turns a paragraph into
a fenced markdown code block, its language set by `--code-lang`, or POD verbatim
text, showing what its markup showed; a link is refused, since code cannot hold
one. `--as para` turns code into paragraphs wrapped to fit, escaped so they show
as written. Neither undoes the other: `--as code` keeps only the text the markup
showed, so emphasis, inline code and hard line breaks are lost, and `--as para`
joins a code block's lines into paragraphs. `--as bullets` and `--as numbers`
turn a list, or the list an item belongs to, into one in the bullet or number
style the file uses elsewhere. Markdown runs two neighbouring lists together
when they share a bullet character or number delimiter, so a list next to one in
that style gets another, such as `1)` beside `1.`. With `--lines`, `--as`
converts every block of that kind the lines touch. In a markdown table, `table:`
selects the table by its header row and `row:` a body row by its cells or
number. `--before`, `--after` and `--replace` on a row, and `--append` on a
table, take `--table-row 'A,B,C'` or `--table-rows 'A,B;C,D'`, filling out a
short row with empty cells, and `--delete` and the moves work on rows. Any edit
that changes a table lines up its pipes, keeping each column's alignment.
`--toc` is content of its own for `--before`, `--after`, `--append` or
`--replace`: a markdown table of contents of the headings after it, levels 2 and
3 unless `--toc-levels A-B` says otherwise, written as a nested list of links
between `<!-- toc 2-3 -->` and `<!-- /toc -->` markers. The markers record the
levels, so every command that changes the file rebuilds the list, `check`
reports one edited by hand out of step with the headings, and `refresh` or
`reflow` rebuilds it. A command that rebuilds a list already in the file says so
on standard error. Only markers with a level range are read, so a list between
another tool's markers, such as markdown-toc's `<!-- toc -->`, is left to that
tool. To remove a table of contents, delete its lines, markers included, with
`--lines A-B --delete`. Anchors follow GitHub's, numbering repeated headings
`-1`, `-2`. `--done` and `--todo` tick or clear a markdown item's checkbox
without retyping its text:

```sh
cli-compose-text edit TODO.md --at 'heading:Release/item:Recheck' --done
```

`--subtree` makes `--replace` replace an item's nested items, or a heading's
whole section. New items take the marker, numbering and indent of the list they
join, so an item added after `b)` is `c)`, and `--renumber` then numbers the
items of the lists the edit touched in turn, so the items after it move up or
down by one. `--diff` prints a unified diff and `--stdout` prints the changed
file; otherwise the file is replaced in place, keeping its permissions, line
endings and final newline.

`--lines A-B` selects whole lines instead of a block, whatever blocks they cut
through: `7`, `10-20`, `30-$` for the rest of the file, or a list such as
`1-3,9`; `substitute` and `reflow` take the same syntax. One range takes
`--show`, `--replace`, `--before`, `--after`, `--delete`, `--reflow`, `--as` and
the moves, and several take `--show`, `--delete`, `--reflow` and `--as`.
`--lines 0 --after` adds text at the start of the file, before line 1, which is
how to write the first line of an empty file. Composed content is indented like
the first line replaced, or the line it is placed beside, and wrapped to fit.
Raw content is written exactly as given: `--raw TEXT` adds one line and may be
repeated, and `--raw-file PATH` adds a file, or standard input for `-`. Raw
content also works with `--at`, where `--replace` swaps the whole block. Line
numbers go stale after an earlier edit, so `--expect TEXT` makes the command
fail unless the selection contains `TEXT`. It works with `--at` too.
`--move-before WHERE` and `--move-after WHERE` move the selected block, with
everything nested in it, or the selected lines. `WHERE` is a line number, `$`
for the last line, or a selector. A block placed beside a block is spaced like
its neighbours, with no gap in a tight list, while lines move exactly as they
are.

```sh
cli-compose-text edit Changes --lines 14-15 --expect 'configured archiver' \
  --replace --bullets --list-item 'Use the configured archiver for bundled Zstd.'
```

`substitute` replaces text. A space in `--find` matches any run of whitespace,
line breaks and indentation included, so a phrase is found where it was wrapped,
and spaces at the start or end of `--find` take in the indent or spacing there,
and a newline there the line break, so `--with` replaces it exactly; `--exact`
turns that off and `--word` matches whole words only. `--regex` reads `--find`
as a regular expression in which `^` and `$` match at each line, and `--with`
fills in `$1` or `${name}` from the match. `--ignore-case` works in either mode.
One match is required unless `--all` or `--count N` is given; otherwise the
matches are listed with their line numbers. `--at` and `--lines` limit the
search, and `--reflow` rewraps the paragraphs and items the replacements
changed.

```sh
cli-compose-text substitute Changes --find 'configure-time AR' \
  --with 'configure-time AR and RANLIB' --reflow
```

Given several files, or `--git`, `substitute` replaces every match in each, and
`--count N` checks the total. `--git` searches the files git tracks under the
paths given, or under the current directory; a file named outright is searched
even when untracked. Binary files and files without a match are skipped, every
file is searched before any is written, and each changed file is reported on
standard error. `--reflow` rewraps only files whose format is known and the
comments of source code. `sub FIND WITH [PATH...]` is short for
`substitute --find FIND --with WITH --git`, the equivalent of
`git grep -l FIND | xargs perl -pi -e s/FIND/WITH/g`:

```sh
cli-compose-text sub --regex 'Foo::(\w+)' 'Qux::$1' lib t
```

`batch FILE` runs several `edit` and `substitute` steps, separated by `--then`
or read one per line from `--script PATH` with shell quoting, and writes the
file once. The steps do not run one after another: every step selects from the
file as it was read, so line numbers and selectors do not shift as earlier steps
change it. Deleting lines 3 and 4 is one step, `--lines 3-4`, not two steps of
`--lines 3`, which `batch` refuses as two changes to one line. If any step
fails, or two steps change the same text, nothing is written.

```sh
cli-compose-text batch Changes edit --lines 14-15 --delete \
  --then substitute --find 'PR #288' --with 'GH #288'
```

`check` reports prose lines past the margin and exits with status 1 when it
finds any. It skips code, tables and HTML, and reports a single long word or a
long heading as a note only. For POD it applies podcheck's rule for verbatim
blocks: 78 columns, counting a base indent of 4 and the indent of every
enclosing `=over`. For markdown it also reports a table of contents out of step
with the headings; a link to an `#anchor` that no heading, explicit `{#id}` or
HTML `id` gives, in the file or in another markdown file it links to; a relative
link to a file that does not exist; a `[text][ref]` or `[ref][]` reference with
no definition; and an include region out of step with its file, or whose file or
anchor cannot be read. Anchors follow GitHub's, which are lower case; a browser
matches a fragment exactly, so a link that matches only when case is ignored,
such as `#Install`, is a note. A bare `[ref]` is too common in prose to report.
A reference definition nothing uses, a heading that skips a level, and such a
case difference are notes, which do not fail the check.

`--include 'FILE[#ANCHOR] [raw | lang=LANG]'` is content of its own, like
`--toc`: a copy of FILE, named relative to the document, between
`<!-- include FILE#ANCHOR -->` and `<!-- /include -->` markers, so a document
shows the code its tests run. `#ANCHOR` copies only the lines between one
holding `ANCHOR: name` and one holding `ANCHOR_END: name`, usually comments, as
mdBook marks them; lines marking any anchor are left out, and the indent the
lines share is removed. Code is fenced in the language its extension suggests,
or LANG, with a fence longer than any run of backticks in it; markdown, or any
file with `raw`, is copied as it is. FILE must resolve, symlinks followed,
inside the document's repository, so a document from elsewhere cannot copy
private files into itself. Other commands leave the copy alone, since updating
it reads other files: `cli-compose-text refresh FILE...` brings every include
region and table of contents up to date, reading every file before it writes
any, and `check` reports a copy out of step with its file.

`cli-compose-text extract FILE...` prints the code blocks of markdown and POD
files for a test suite to run, with a blank line between them: markdown code
without its fences or the indent of a list item around it, and POD verbatim
paragraphs with only blank lines between them as one block, without the indent
they share. `--at SELECTOR` takes only the code inside one block, `--lang LANG`
only markdown code whose info string starts with LANG, so `perl` matches
`perl,ignore`, and `--json` prints an array with each block's `file`, the `line`
its code starts on, `lang`, the whole `info` string and its `text`. The exit
status is 1 when no block is found.

`reflow` rewraps paragraphs and list items. `--lines 10-20` and `--at SELECTOR`
refill the paragraphs they select. `--all`, the default, rewraps only paragraphs
with a line past the margin, so text wrapped by hand keeps its breaks wherever
they already fit. `--renumber` also numbers each ordered list's items in turn
from its first, as `1.`, `2.`, `3.` or `a)`, `b)`, `c)`, in the whole file or in
the lists `--lines` or `--at` pick. Markdown tables that `--lines` or `--at`
reach have their pipes lined up; a whole-file reflow leaves tables alone unless
`--tables` is given, so a small rewrap does not realign every table in the file.
When a marker grows from `9.` to `10.`, the spaces after it take up the
difference if they can, and otherwise the item's wrapped lines and nested blocks
move with its text. It leaves out, and reports, any change that would alter what
a formatter makes of the file. For markdown it compares the rendered HTML before
and after. For POD it reads the file as Pod::Simple does, so text after `=cut`
and data in a `=begin` region that broken POD leaves open stay as they are.

In source code, such as `.c`, `.h`, `.xs`, `.rs`, `.pl`, `.pm`, `.sh` and `.py`
files, `reflow`, `edit --reflow`, `substitute --reflow` and `check` work on
comments. Each run of `#` or `//` lines, and each `/* */` block, is read as
plain text inside its prefixes, rewrapped to the margin less the prefix, and
given its prefixes back; code is never touched. Comments holding POD, paragraphs
of commented-out code, tagged lines such as `@param`, and text indented or
aligned in columns are left as they are. Text that puts two spaces after its
sentences keeps them, in prose and comments alike.

The margin comes from `--wrap-width`, then the file's `.editorconfig`
`max_line_length`, then `wrap_width` in `~/.compose-commit.toml` or 72, widened
to the file's own margin when its prose is wrapped wider. Run
`cli-compose-text --help=documents` for the full reference.

## How this interacts with Git

When neither `--stdout` nor `--output` is present, the tool writes the
composed message to a temporary file and runs `git commit -F` with that file.
Git handles the commit normally, including its configured cleanup and hooks.
Arguments the tool does not consume are passed to `git commit`, so you can
mix Git options with message options:

```sh
git-compose-commit --all --subject 'Refresh the cache' --signoff
```

Do not pass Git message options such as `-m`, `--message`, or `--file`; they
conflict with the generated message file. Use the compose options to build
the message instead.

`--` keeps its usual Git meaning: it ends option parsing and is passed through
to Git. Arguments after it are pathspecs:

```sh
git-compose-commit --subject 'Update the parser' -- src/parser.rs
```

## Option aliases

The examples use the unprefixed option names. For scripts that must avoid
collisions with future Git options, add `compose-` after the leading dashes:
for example, `--subject` becomes `--compose-subject` and `--table-row` becomes
`--compose-table-row`. Both forms are accepted. `--th` and `--tr` are also
available as shorter table aliases.

## Tests

Install Graphviz so its `dot` command is on `PATH`, then run the same checks
as CI:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --locked
```

The test suite includes:

- `src/tests/mod.rs` has unit tests for parsing and formatting.
- `src/document/tests.rs` tests the markdown and POD block model. It also
  rewraps the repository's own markdown at several widths and checks that the
  rendered HTML does not change.
- `tests/documents.rs` runs `edit`, `check` and `reflow` on temporary files.
- `tests/end_to_end.rs` runs the executable in temporary Git repositories
  and checks the resulting commits.
- `tests/fixtures/` has readable argument-and-output examples. Each line
  before the blank separator is passed as one argument; the rest of the file
  is the exact expected commit message. Fixture lines are not shell-parsed.
- `tests/fixtures/errors/` records invalid argument combinations and their
  exact stderr output.

When adding a fixture, list it in `tests/end_to_end.rs`.
