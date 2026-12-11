# TODO

## Release and agent adoption

- [x] Review and merge the release preparation and agent-skill changes.
- [x] Run the manual release workflow with publication disabled on the intended
  release commit; inspect all five real platform builds, archives, checksums,
  installers, and the generated Homebrew formula.
- [x] Remove the temporary release-preparation push trigger from the release
  workflow before merging; the manual dispatch remains available afterward.
- [x] Validate both installers, cargo-binstall, and Homebrew against actual
  nonpublished artifacts from the five-platform release matrix.
- [ ] Recheck the published release assets and package-manager installations.
- [x] Run an online crates.io publication dry run; package verification passed
  and a search found no matching crate.
- [x] Confirm crates.io publishing authorization and review the crate package
  before publishing; the registry makes the final name availability check.
- [ ] Review the license attribution and third-party license notices.
- [ ] Decide whether to sign/notarize macOS and Windows binaries.
- [x] When explicitly approved, tag and publish the GitHub Release and crate;
  add the generated formula to the existing Homebrew tap separately.
- [ ] Review the announcement drafts and community rules before posting.

See docs/releasing.md for the detailed release procedure.

# Visual and Whimsical Features for git-compose-commit

Extend git-compose-commit with additional ASCII-art and visualization
capabilities. Preserve existing CLI behavior, reuse rendering infrastructure,
and avoid unnecessary abstractions.

**General principles:**
- ASCII by default; Unicode explicitly opt-in.
- All decorative features opt-in.
- Deterministic output with fixed inputs and random seed.
- Respect --wrap-width, alignment, and existing section ordering.
- Keep output readable in Git logs, terminals, and email patches.
- Prefer extending existing functionality over introducing redundant features.

## 1. Character sets and rendering

- [x] Fix branching flowchart labels consisting only of zero-width combining
  marks; the current grid reserves a cell for them.
- [x] Add --charset=ascii|unicode, defaulting to ASCII.
- [x] Introduce shared character palettes for borders, arrows, bars, and other
  graphical elements.
- [x] Support Unicode box-drawing and block characters where useful.
- [x] Handle Unicode display widths correctly.
- [x] Preserve existing ASCII output exactly.
- [x] Avoid automatic terminal charset detection.

## 2. Sparklines

- [x] Add --sparkline for compact numeric sequences.
- [x] ASCII rendering using intensity characters such as .:-=+*#@.
- [x] Unicode rendering using ▁▂▃▄▅▆▇█.
- [x] Support labels, optional scaling limits, and endpoint values.
- [x] Handle negative values, constant sequences, and invalid inputs.
- [x] Support existing alignment conventions.
- [x] Reuse chart parsing/scaling where practical.
- [x] Design the renderer to return a string suitable for future use in fields
  and table cells.

Example:

~~~text
Latency : @#*+=:.
Memory  : .:-=+*#
Errors  : ##*=::..
~~~

## 3. Additional speech-bubble characters

Extend the existing bubble system with:

- [x] Cow
- [x] Robot
- [x] Owl
- [x] Dragon
- [x] Penguin
- [x] Rubber duck
- [x] Ghost

Reuse existing bubble layout, random selection, and configuration mechanisms.
Keep artwork compact and recognizable.

## 4. Banners and headings

- [x] Add decorative section headings or banners.
- [x] Support a few styles: plain, box, double, heavy, retro.
- [x] Support alignment and configured width.
- [x] Use shared character palettes for Unicode alternatives.
- [x] Avoid excessively large ASCII-art typography.

Example:

~~~text
====================================
           BREAKING CHANGE
====================================
~~~

## 5. Commit stamps

Add compact, optionally labeled ASCII-art stamps:

- [x] Approved / OK
- [x] Warning / danger
- [x] Tests passed
- [x] Achievement unlocked
- [x] Bug eliminated
- [x] RIP / tombstone
- [x] Deprecated
- [x] Performance improvement

Reuse existing alignment and text-rendering capabilities.

## 6. Progress bars and checklists

- [x] Add percentage- and fraction-based progress bars.
- [x] Support configurable widths and labels.
- [x] Add completed/incomplete checklist items.
- [x] Reuse list-rendering infrastructure where appropriate.
- [x] Design progress-bar rendering for possible inline use.

Example:

~~~text
Migration: [########............] 40%

[x] Schema migration
[x] Backfill
[ ] Remove dual writes
[ ] Legacy cleanup
~~~

## 7. Badges

- [x] Add compact ASCII badges with custom labels, including status labels.
- [ ] **Paused for review:** predefined badge names duplicate custom labels and
  the named stamps; decide whether aliases add enough value to justify them.
- [x] Support multiple badges on one line.
- [x] Provide plain and boxed styles.
- [x] Integrate with Unicode mode where appropriate.
- [x] Avoid interfering with conventional commit subjects.

Example:

~~~text
[ PERF ] [ TESTED ] [ READY ]
~~~

## 8. Fortune cookies

- [x] Add a small collection of original programming jokes and aphorisms.
- [x] Support explicit selection and seeded random selection.
- [x] Reuse existing boxes or speech bubbles.
- [x] Keep entirely opt-in.

## 9. Visual themes

Explore optional themes such as plain, retro, terminal, comic, and fancy.

**Paused for review:** themes would overlap with --charset and the banner and
badge styles. Decide whether a coherent combination provides enough value to
justify another setting.

- [ ] Share styling primitives across features.
- [ ] Keep existing appearance as the default.
- [ ] Avoid altering message semantics or numerical interpretation.
- [ ] Implement only if themes provide meaningful benefits beyond --charset.

## 10. Reusable inline rendering

Investigate a lightweight internal abstraction allowing generated fragments
to appear inside existing fields and table cells.

**Investigated:** cli-compose-text can generate a fragment for ordinary shell
command substitution in a field or table cell. This works with sparklines,
progress bars, and badges without adding a second interpolation language; see
the reference example. **Paused for review:** a separate structured
composition API overlaps with that existing mechanism; consider it later if
shell composition proves insufficient.

Candidates:

- Sparklines
- Progress bars
- Badges
- Compact status indicators

For example:

~~~text
+----------+---------+----------+
| Metric   | Current | Trend    |
+----------+---------+----------+
| Latency  | 42 ms   | @#*+=:.  |
| Memory   | 128 MB  | .:-=+*#  |
+----------+---------+----------+
~~~

Avoid a general-purpose template language or incompatible feature-specific
interpolation syntaxes. Preserve existing CLI compatibility.

## 11. Documentation and tests

- [x] Add relevant examples to --help=TOPIC.
- [x] Update corresponding agent skills.
- [x] Test ASCII and Unicode output, alignment, wrapping, and edge cases.
- [x] Preserve existing output through regression tests.
- [x] Keep the README concise; detailed syntax belongs in topic help or
  reference documentation.

## Suggested priority

1. Character palettes and Unicode support.
2. Sparklines.
3. Additional talking characters.
4. Banners, stamps, and badges.
5. Progress bars and checklists.
6. Inline rendering integration.
7. Themes and fortune cookies.

Treat this as a feature backlog rather than a mandate to implement everything
simultaneously. Choose straightforward implementations, reuse existing
components, and avoid expanding the CLI where existing options already solve
the problem.

# Output formats and document editing

User feedback: people want git-compose-commit and cli-compose-text to emit
markdown and POD, not only plain text. POD matters as much as markdown for
perldelta, the module docs and perlasync, and hand-wrapping POD is where
podcheck failures come from. The same feedback points out that most real bugs
come from changing one item inside an existing file rather than composing a new
document, so formats alone do not solve the editing problem.

A second report, from daily use, asks for the same things as concrete options: a
bullet marker choice, markdown headings, unwrapped code blocks, splicing into a
file and a width check. Its priority is splicing first, then the bullet marker
and code blocks. Its workarounds were piping through sed to change * to -, and
splicing code blocks in with cat; this section was itself composed with the sed
workaround.

The plan has three layers. Output formats change how composed sections are
rendered. A shared block model of markdown and POD files, with source line
ranges for every block, underpins check, reflow and structured editing. Those
three features are thin layers over the block model, so it comes first among the
file-handling work.

## 1. Output formats

Add --format=plain|markdown|pod, defaulting to plain. format_message already
renders a Vec<Section>, so a format is a second and third renderer over the same
sections; parsing and footer, table and list validation stay shared. One switch
replaces the five separate flags originally suggested.

- [x] Add --format=plain|markdown|pod to both executables and the config file.
- [x] Add --bullet-char=-|* (also a config key). It is useful on its own in
  plain output, which every markdown file here needs today; --format=markdown
  defaults it to -. This can ship before --format.
- [x] Add --code LANG TEXT (LANG may be empty): neither wrapped nor indented.
  Markdown fences it with the language; POD emits a verbatim block; plain emits
  it as is. --detail indents by four spaces, which is wrong inside markdown
  documents. This can ship before --format.
- [x] Treat input text as already in the target markup: users write C<foo> or
  `foo` themselves. Do not escape *, _, < or E<lt>; only make wrapping safe.
- [x] Add a heading section: --heading N TEXT, for example --heading 2 "Layer 1"
  giving ## Layer 1 with blank lines around it. Only --banner exists today, and
  it is decorative; markdown needs #/## headings with blank lines around them
  and POD needs =head1 to =head4.
- [x] Add a no-wrap setting, such as --wrap-width=0. GitHub renders single
  newlines in PR descriptions and comments as line breaks, so wrapped markdown
  passed to gh pr create --body-file renders ragged. Committed .md files do not
  have this problem.
- [x] Decide whether --format is useful for git-compose-commit itself or only
  for cli-compose-text; keep it in the shared parser either way.

Section mapping:

| Section          | markdown                   | pod                         |
|------------------|----------------------------|-----------------------------|
| bullets, numbers | `-` / `1.`, hanging indent | =over 4, =item * / =item 1. |
| checklist        | `- [ ]` / `- [x]`          | =item [ ] / =item [x]       |
| headings         | `#` / `##`, blank lines    | =head1 to =head4            |
| code, detail     | fenced, unwrapped          | verbatim, 4-space indent    |
| tables           | GFM pipe table             | ASCII table as verbatim     |
| footers          | `[^N]` and definitions     | keep `[#N]` and a list      |
| charts, bubbles  | fenced as text             | verbatim                    |
| note, warning    | `**Note:**`                | `B<Note:>`                  |

## 2. Markup-aware wrapping

wrap_paragraph_at splits on whitespace only. The feedback worried about breaking
links and code spans, but CommonMark allows a newline inside link text and
treats one inside a code span as a space. The real hazard is a wrapped line that
begins with a character carrying block meaning.

- [x] Treat `[text](url)`, `code`, C<...>, L<...> and similar inline constructs
  as unbreakable words. This costs little and avoids renderers that differ from
  CommonMark.
- [x] Markdown: never start a continuation line with #, -, +, *, >, |, = or a
  number followed by . or ); it would become a heading, list item, quote, table
  row or setext underline.
- [x] POD: never start a continuation line with = (a command) or whitespace (a
  verbatim paragraph).
- [x] Share this wrapper between composing, reflow and editing.

## 3. Block model

A lossless model of a markdown or POD file: a tree of blocks, each with its
kind, nesting, list marker style, indent and source byte or line range.
Everything outside the blocks being changed is copied through byte for byte;
nothing is reprinted from an AST.

- [x] POD: paragraphs are separated by blank lines; a paragraph starting with =
  is a command, one starting with whitespace is verbatim, the rest are ordinary
  text. Track =head nesting, =over/=item/=back lists, and skip =begin/=end and
  =for regions.
- [x] POD inside code: in .pm and .pl files, model only the POD regions between
  =pod (or any command) and =cut.
- [x] Markdown: CommonMark plus GFM tables and footnotes, using pulldown-cmark
  and its into_offset_iter source ranges to locate headings, list items and
  paragraphs. Fenced and indented code, tables, HTML and link reference
  definitions are opaque.
- [x] Plain text: --format plain and .txt files use the markdown model, which
  fits the composer's plain output, and new text is written in the plain style.
- [x] Detect the format from the file extension (.pod, .pm, .pl, .md); --format
  overrides it.

## 4. Check

- [x] Add --check FILE [--wrap-width N] that reports prose lines over the
  margin, with file and line, skipping fenced code and tables, and exits
  nonzero. Use it as a porting-style check for planning/ and the markdown
  documents. Reflow that would change nothing means reflowable text is clean.
- [x] Also report overlong lines the tool cannot fix, such as verbatim, code and
  table lines; otherwise a clean reflow does not mean a clean file.

## 5. Reflow

Rewrap ordinary paragraphs and list item text in an existing file, leaving code,
verbatim, tables and headings alone, so text can be edited naturally and
reflowed afterwards.

Prior art: prettier --prose-wrap always and mdformat --wrap reprint the whole
markdown file from an AST, which also rewrites bullets, emphasis and tables and
produces noisy diffs. CPAN Pod::Tidy (podtidy) already reflows POD ordinary
paragraphs and leaves verbatim alone. par and fmt are the plain-text versions.

- [x] Reflow has no default scope: it takes --lines A-B, --at SELECTOR or an
  explicit --all, so unrelated paragraphs are never rewrapped by accident.
  Mapping git diff hunks to --lines is left to the caller, since
  cli-compose-text never invokes Git.
- [x] POD first: block classification is trivial, so reflow is a small job.
  Markdown second, rewrapping only the byte ranges pulldown-cmark reports for
  paragraphs.
- [x] Preserve each list item's hanging indent and marker while rewrapping its
  text.

## 6. Structured editing (slice and dice)

Select a block in an existing file and show, replace, insert, delete or reflow
it, composing new content with the usual message options. Agents can already
splice text with Edit; the value here is that new content takes its layout from
where it lands. The tool knows the list depth, hanging indent, marker style (-
or *, numbering, =item * or =item 1.), the file format and the wrap width, so a
spliced item comes out indented and wrapped correctly. That is the mistake
behind the podcheck failures that prompted this work.

Sketch:

~~~text
cli-compose-text edit FILE --at SELECTOR ACTION [COMPOSE OPTIONS]

--at 'head2:Performance Enhancements/item:Regex compilation'
--at 'heading:Lists/item:3'
~~~

Selectors are a short path of kind:prefix steps, each searched inside the block
the previous step found. Kinds are heading (or head1 to head4), item and para,
with the same names for markdown and POD. A step may use an ordinal instead of a
text prefix.

Marker ranges need no block model: --between START END replaces the lines
strictly between the unique line containing START and the next line containing
END. It works on any text file, so it could ship before the block model, for
delimited regions. --item-starting TEXT from the second report is the item:TEXT
selector.

- [ ] Add --between START END only once a file with genuine markers needs it;
  see the adversarial findings below.
- [x] Each selector step must match exactly one block; otherwise fail and list
  the candidates with line numbers, so a wrong match is a loud error instead of
  a silent bad edit.
- [x] Do not let selectors grow into a query language; consistent with the rule
  against template languages above.
- [x] Actions: --show prints the selected block (read-only slice); --replace,
  --before and --after replace or insert siblings; --append adds a child, such
  as a new list item or a paragraph in a section; --delete removes the block and
  its children; --reflow rewraps only that block.
- [x] Write atomically. --stdout previews the result and --diff prints a unified
  diff, matching the composer's output options.
- [x] Edit options are parsed by the edit subcommand before compose options, so
  the two sets must not share names.

## Tool split

Both executables share parse_args, which forwards unrecognised options to
git_args: git-compose-commit hands them to git commit and cli-compose-text
rejects them. Text-only features therefore need explicit handling, not just
separate documentation.

| Feature                    | Where     | Reason                          |
|----------------------------|-----------|---------------------------------|
| --bullet-char              | shared    | - bullets are common in commits |
| no wrapped line starting # | shared    | Git strips comment lines        |
| --heading                  | text only | # lines are commit comments     |
| --code, --code-file        | text only | --detail is the commit idiom    |
| --format=markdown\|pod     | text only | commit messages are plain       |
| no-wrap (--wrap-width=0)   | text only | commit bodies should wrap       |
| edit, --check, reflow      | text only | file operations; Git has --edit |

- [x] Pass Tool::Commit or Tool::Text to parse_args. In commit mode, recognise
  text-only options and reject them with a clear error such as "--heading is
  only available in cli-compose-text", so they never fall through to Git.
- [x] Dispatch the edit subcommand in run_compose_text_inner before compose;
  git-compose-commit never sees it.
- [x] Text-only options also get --compose- prefixed aliases. They are not
  needed to avoid Git collisions, but keep the rule that every compose option
  has one.
- [x] Shared wrapper: never begin a wrapped line with #, or with the prefix in
  Git's core.commentString or core.commentChar. With --edit or --cleanup=strip
  passed through, Git deletes such lines from the commit.
- [x] Give cli-compose-text its own help topics for text-only features instead
  of reusing git-compose-commit topics with string replacement, and keep them
  out of git-compose-commit help and skills.
- [x] Text-only config keys such as format live in ~/.compose-commit.toml and
  are ignored by git-compose-commit.

## Adversarial findings

- podcheck checks only verbatim lines (t/porting/podcheck.t, MAX_LINE_LENGTH 78
  including the indent of enclosing =over blocks); ordinary POD paragraphs are
  never length-checked. The reported one-column failures were therefore verbatim
  lines that no reflow can fix. POD --check must reproduce that rule (=over
  depth, tab expansion, 78 columns), which makes it more urgent than POD reflow.
- Edit mode cannot use --edit FILE in the shared parser: git commit owns --edit
  and --file. Use a cli-compose-text subcommand instead. This also replaces the
  separate cli-edit-text binary considered earlier, which would add another
  release matrix entry, installer and formula and another copy of the embedded
  skills. cli-compose-text takes no positional arguments today, so the
  subcommand is unambiguous.
- --between START END does not solve the reported problem. TODO items have no
  marker lines, so the agent would quote the next item as END, which breaks when
  items move, and inserted text containing START makes the next edit ambiguous.
  The item selector is the real fix; --between waits for a file with genuine
  markers.
- Selectors must match whitespace-normalised text, ignoring the list marker and
  checkbox, because a copied prefix may cross a wrapped line. Match the source
  markup, so backticks count.
- Replace has three meanings: item text only, item with nested children, item
  with checkbox state. Default --replace keeps children and the checkbox;
  --subtree replaces everything; an explicit --checklist-item done: overrides
  the box. Marker, number and indent always come from the target.
- Width resolution: --wrap-width, then .editorconfig max_line_length for the
  file, then config, then 72. TODO.md wraps at 80, so the default would rewrap
  every edited item; guessing from existing line lengths is too fragile.
- format_message emits a whole message, with a subject, blank-line separators
  and a trailing newline. Splicing needs fragment rendering with a base indent,
  marker and width, which is a refactor of format_list and wrap_paragraph_at
  around a render context.
- Markdown wrapping hazards appear as soon as splicing rewraps a list item: a
  continuation line starting with - or 1. becomes a nested list. The
  hazard-aware wrapper is needed for editing, not only for --format=markdown.
- --code needs --code-file PATH|- because argv is awkward for code; markdown
  fences must be longer than any backtick run in the content, or use ~~~; POD
  verbatim needs indentation and tab expansion.
- With --bullet-char set, plain checklists gain the marker (- [ ]) so they are
  GFM task lists; without it, output stays byte-identical.
- Reflow driven by git diff would make cli-compose-text invoke Git. Take --lines
  A-B and leave mapping hunks to a wrapper or the agent.
- File writes: temp file and rename, preserving mode; write through symlinks
  rather than replacing them; preserve CRLF and the presence or absence of a
  final newline; refuse non-UTF-8 input. Byte-for-byte preservation outside the
  edited span is the core promise and needs direct tests.
- Correctness check for markdown: rendering with pulldown-cmark must give the
  same HTML, whitespace-normalised, before and after a reflow or wrap. Run it as
  a property test over the repository's own .md files. For POD, compare
  whitespace-normalised paragraph texts from the block model.
- POD embedded in .pm files has edge cases such as =word lines inside heredocs.
  Start with .pod files.

## Implementation plan

1. Render context refactor, no behaviour change: pass RenderCtx { width,
   base_indent, bullet, format, tool } through the list, wrap and footer
   renderers; parse_args takes Tool. The regression suite stays byte-identical.
2. Quick wins: shared --bullet-char (config bullet_char) and the # wrap rule;
   text-only --heading N TEXT, --code [LANG] TEXT and --code-file with
   fence-length calculation, the markdown hazard-aware wrapper, and
   cli-compose-text help topics and skills. Removes the sed and cat workarounds.
3. cli-compose-text edit FILE for markdown: block model from pulldown-cmark
   offsets (new pure-Rust dependency); heading:, item: and para: selectors with
   prefix or ordinal and exact-one matching; --show, --replace, --before,
   --after, --append, --delete and --subtree; --stdout, --diff or atomic
   in-place write; width resolution as above. Tests for untouched bytes, --show
   after --replace, and HTML equivalence. This is the reported top priority.
4. --check: markdown prose over the width, skipping fences and tables and
   reporting unbreakable tokens separately; POD with the podcheck verbatim rule
   plus prose width. Run it over planning/ as a porting-style check.
5. POD block model and edit for .pod files: =head, =item and paragraph
   selectors, =begin and =for regions, verbatim blocks. Embedded POD in .pm
   files later.
6. --format=markdown|pod renderers: pipe tables, [^N] footnotes, =over and
   =item, C<>, verbatim for visuals, and --wrap-width=0 for GitHub bodies.
7. edit --reflow and --lines A-B, guarded by the HTML and block-text equivalence
   checks.

Later and only on demand: --between START END, and selectors for POD embedded in
.pm files. Steps 1 and 2 cover the reported bullet and code priorities, step 3
the top priority, and step 4 the actual podcheck failures.

## Ideas from the 0.4.1 review

A second model reviewed the editing commands in December 2026. Its bugs and
documentation gaps are fixed; these are the feature ideas it raised, in its
order, still open:

1. A success summary on standard error, such as changed lines 12-15 and 2 items
   renumbered, and --json for agents. --diff covers the dry run.
2. --all for edit, so one selector can act on every block it matches, such as
   ticking every item:TODO.
3. Table columns: add, delete and reorder them, and sort rows. Also a repeatable
   --cell, or a JSON row, for cells full of punctuation.
4. Renaming a heading updates the links to it, here and in other files, and
   check --fix rewrites stale anchors.
5. More markdownlint-style checks, such as duplicate headings, unclosed fences,
   runs of blank lines and inconsistent list markers, with --fix for the
   mechanical ones. Trailing spaces need care, since two make a hard break.
6. POD checks podchecker does: =over and =back balance, heading order and L<>
   syntax.
7. Moving or copying a section between files, and --insert-from FILE.
8. Selecting a heading by its {#id}, as anchor:#id, so the selector survives a
   title change.
9. A wrap mode of one sentence per line.

Two quirks found while fixing these are by design but surprise: rewrapping
cannot refill an option's hanging description in plain text, since text set in
aligned columns is left alone, and in plain text a line indented under a
paragraph's first line rewraps as its continuation, as with fmt.

## Keeping docs and code in step

Ideas from December 2026, after 0.4.2. The first two work as a pair: one copies
tested code into a document, the other copies a document's examples out so a
test can run them. Both are done, as edit --include, refresh and extract. Left
for when a need shows: include regions in POD, which has no comment that
survives every formatter; line ranges such as file.pl#L5-L20, which drift
silently as the file changes; refresh --git; and keeping reflow and check away
from a raw markdown copy, which reflow can rewrap so that check then reports it
out of date.

1. Include regions: markers such as `<!-- include t/example.t#synopsis -->` and
 `<!-- /include -->` whose contents a command refills from a file or from a
 named region of one, the way --toc rebuilds a table of contents. Prior art:
 mdBook {{#include}}, embedme, markdown-magic, cog. Files only: running a
 command to fill a region, as cog and markdown-magic can, makes an edit execute
 code and gives output that differs between machines.
2. Extract code blocks, such as cct extract --code-block lang:perl, so a test
   suite can run every example in a document. Prior art: rustdoc doctests,
   mdbook test, Python doctest, codedown.
3. Sort a list's items, sharing one --sort with the row sorting in idea 3 above,
   for glossaries, dependency lists and changelog entries.
4. Only if needed: read and set the YAML or TOML front matter of a markdown
   file, top-level scalar keys only, so no full YAML parser is needed. Prior
   art: yq --front-matter.

Not planned: reformatting a whole file as mdformat or prettier do, since cct
changes only what was asked and keeps diffs small; spell checking and smart
quotes, which other tools do well; footnote renumbering, which our documents
rarely need.

## Other kinds of text file

- [ ] Consider which other text formats the editing commands should understand.
