use super::cli::{check_doc, reflow_candidates, reflow_splices, render_ctx};
use super::*;
use crate::Charset;

fn md(src: &str) -> Doc {
    Doc::parse(DocFormat::Markdown, src.to_owned())
}

fn pod(src: &str) -> Doc {
    Doc::parse(DocFormat::Pod, src.to_owned())
}

fn shown(doc: &Doc, selector: &str) -> String {
    let index = doc.resolve(selector).unwrap();
    doc.src[doc.blocks[index].range.clone()].to_owned()
}

const TODO: &str = "\
# Plan

## Release

- [x] Build the release.
- [ ] Recheck the published release assets and package-manager installations
  after the mirrors catch up.
  - nested detail
- [ ] Review the license.

Closing paragraph.

## Docs

1. First step.
2. Second step.
";

#[test]
fn selectors_walk_headings_and_items() {
    let doc = md(TODO);
    assert_eq!(
        shown(&doc, "heading:Release/item:Recheck the published"),
        "- [ ] Recheck the published release assets and package-manager installations\n  after the mirrors catch up.\n  - nested detail\n"
    );
    // Prefixes match across the wrapped line break and ignore the box.
    assert!(doc
        .resolve(
            "item:Recheck the published release assets and package-manager installations after"
        )
        .is_ok());
    assert_eq!(shown(&doc, "head2:Docs/item:2"), "2. Second step.\n");
    assert_eq!(
        shown(&doc, "heading:Release/item:3"),
        "- [ ] Review the license.\n"
    );
    assert_eq!(shown(&doc, "para:Closing"), "Closing paragraph.\n");
    // Ordinals count only the nearest items, so the nested one is skipped.
    assert_eq!(
        shown(&doc, "heading:Release/item:2/item:1"),
        "  - nested detail\n"
    );
}

#[test]
fn selector_errors_list_candidates() {
    let doc = md(TODO);
    let error = doc.resolve("item:R").unwrap_err();
    assert!(error.contains("matches 2 items"), "{error}");
    assert!(error.contains("line 6: item Recheck"), "{error}");
    let error = doc.resolve("heading:Release/item:Nothing").unwrap_err();
    assert!(error.contains("candidates:"), "{error}");
    assert!(doc
        .resolve("chapter:x")
        .unwrap_err()
        .contains("unknown selector kind"));
    assert!(doc.resolve("item:0").is_err());
}

#[test]
fn selector_text_may_contain_slashes() {
    let doc = md("- read and/or write\n- other\n");
    assert_eq!(shown(&doc, "item:read and/or"), "- read and/or write\n");
}

#[test]
fn heading_sections_nest_by_level() {
    let doc = md(TODO);
    let plan = doc.resolve("head1:Plan").unwrap();
    assert_eq!(doc.blocks[plan].range, 0..TODO.len());
    let release = doc.resolve("heading:Release").unwrap();
    assert!(doc.src[doc.blocks[release].range.clone()].ends_with("Closing paragraph.\n"));
}

#[test]
fn loose_item_paragraph_belongs_to_the_item() {
    let doc = md("- first item\n\n  second paragraph\n\n- next\n");
    let item = doc.resolve("item:first").unwrap();
    assert!(doc.blocks[item].loose);
    assert_eq!(
        doc.src[doc.blocks[item].own.clone()].to_owned(),
        "- first item\n"
    );
    // Only the second paragraph is selectable as a paragraph.
    assert_eq!(shown(&doc, "para:second"), "  second paragraph\n");
    assert!(doc.resolve("para:first").is_err());
}

#[test]
fn opaque_blocks_hide_their_contents() {
    let doc = md("> - quoted item\n\n```\n- not an item\n```\n\n- real item\n");
    assert!(doc.resolve("item:quoted").is_err());
    assert!(doc.resolve("item:not").is_err());
    assert!(doc.resolve("item:real").is_ok());
}

#[test]
fn diff_shows_only_changed_lines() {
    let src = "a\nb\nc\nd\n";
    let diff = unified_diff(
        "f",
        src,
        &[Splice {
            range: 2..6,
            text: "b\nX\n".into(),
        }],
    );
    assert_eq!(
        diff,
        "--- a/f\n+++ b/f\n@@ -1,4 +1,4 @@\n a\n b\n-c\n+X\n d\n"
    );
}

#[test]
fn diff_counts_insertions() {
    let src = "a\nb\n";
    let diff = unified_diff(
        "f",
        src,
        &[Splice {
            range: 2..2,
            text: "new\n".into(),
        }],
    );
    assert_eq!(diff, "--- a/f\n+++ b/f\n@@ -1,2 +1,3 @@\n a\n+new\n b\n");
}

fn reflow_all(doc: &Doc, width: usize) -> Vec<Splice> {
    let ctx = render_ctx(doc, Some(width), Charset::Ascii, None);
    reflow_splices(doc, &doc.prose_blocks(), &ctx).unwrap()
}

/// Every markdown file in the repository must render the same after a
/// rewrap at any width, without the safety net dropping a change.
#[test]
fn reflow_keeps_repository_markdown_rendering() {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut files = vec![format!("{root}/README.md"), format!("{root}/TODO.md")];
    for entry in std::fs::read_dir(format!("{root}/docs")).unwrap() {
        files.push(entry.unwrap().path().display().to_string());
    }
    for file in files {
        let src = std::fs::read_to_string(&file).unwrap();
        let doc = md(&src);
        let before = markdown::normalized_html(&src);
        for width in [30, 50, 72, 100] {
            let ctx = render_ctx(&doc, Some(width), Charset::Ascii, None);
            // Check the raw rewraps, without the guard that drops bad ones.
            let raw = reflow_candidates(&doc, &doc.prose_blocks(), &ctx);
            let after = apply(&src, &raw);
            assert_eq!(
                markdown::normalized_html(&after),
                before,
                "{file} at {width}"
            );
            // Reflow is idempotent.
            let again = md(&after);
            assert!(
                reflow_all(&again, width).is_empty(),
                "{file} at {width} is not stable"
            );
        }
    }
}

#[test]
fn reflow_skips_hard_breaks_and_keeps_markers() {
    let doc = md("- an item with words\n  continued here\n\nline one  \nline two\n");
    let splices = reflow_all(&doc, 72);
    assert_eq!(
        apply(&doc.src, &splices),
        "- an item with words continued here\n\nline one  \nline two\n"
    );
}

#[test]
fn reflow_does_not_start_lines_with_block_markers() {
    let doc = md("Numbers like\n2024. and - dashes and # hashes stay inline in this paragraph.\n");
    for width in 20..60 {
        let after = apply(&doc.src, &reflow_all(&doc, width));
        assert_eq!(
            markdown::normalized_html(&after),
            markdown::normalized_html(&doc.src),
            "{width}: {after}"
        );
    }
}

const POD: &str = "\
=head1 NAME

thing - sample

=head2 Changes

=over 4

=item *

Regex compilation is faster.

=item *

Hash iteration got quicker.

    my %h;

=over 2

=item 1.

Nested.

    nested verbatim

=back

=back

=head2 Fixes

=over

=item Fixed C<split>

Text.

=back
";

#[test]
fn pod_items_and_sections() {
    let doc = pod(POD);
    assert_eq!(
        shown(&doc, "head2:Changes/item:Regex"),
        "=item *\n\nRegex compilation is faster.\n"
    );
    assert_eq!(
        doc.blocks[doc.resolve("item:Fixed").unwrap()].text,
        "Fixed C<split>"
    );
    assert!(shown(&doc, "item:Hash").ends_with("    nested verbatim\n\n=back\n"));
    assert_eq!(
        shown(&doc, "item:Hash/item:1"),
        "=item 1.\n\nNested.\n\n    nested verbatim\n"
    );
}

#[test]
fn pod_verbatim_uses_podcheck_indent() {
    let long = "x".repeat(70);
    let src = format!("=over 4\n\n=item *\n\nText.\n\n    {long}\n\n=back\n\n    {long}\n");
    let doc = pod(&src);
    let problems = check_doc(&doc, None);
    // 74 columns fit at the top level (74 + 4 <= 78) but not inside =over 4.
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("7: verbatim line is 74 columns; podcheck allows 70"),
        "{problems:?}"
    );
}

#[test]
fn embedded_pod_skips_code() {
    let src = "package X;\nmy $x = 1;  # a very long line of code that is well past any margin you would set\n\n=head1 NAME\n\nX - a module\n\n=cut\n\nsub y { 'and more code that runs past the margin as well, on purpose here' }\n";
    let doc = pod(src);
    assert!(check_doc(&doc, Some(40)).is_empty());
    assert_eq!(shown(&doc, "head1:NAME"), "=head1 NAME\n\nX - a module\n");
}

#[test]
fn check_separates_notes_from_errors() {
    let doc = md(&format!(
        "short words that run on past the margin here\n\n{}\n\n# {}\n",
        "y".repeat(50),
        "z".repeat(50)
    ));
    let problems = check_doc(&doc, Some(30));
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].starts_with("1: line is"));
    assert!(problems[1].contains("note: one word"));
    assert!(problems[2].contains("note: heading"));
}

#[test]
fn whole_lines_extends_and_trims() {
    let src = "aa\nbb\n\n\ncc";
    assert_eq!(whole_lines(src, 4..5), 3..6);
    assert_eq!(whole_lines(src, 0..8), 0..6);
    assert_eq!(whole_lines(src, 9..10), 8..10);
}

#[test]
fn front_matter_is_left_alone() {
    let src = "---\nname: x\ndescription: a b c d e f g h i j k l m n o p\n---\n\nshort\ntext\n";
    let doc = md(src);
    assert!(doc.resolve("heading:name").is_err());
    let after = apply(src, &reflow_all(&doc, 20));
    assert_eq!(after, src.replace("short\ntext", "short text"));
}

#[test]
fn selector_text_falls_back_to_containing() {
    let doc = md("# 1. Intro\n\n# 2. Block model\n\ntext\n\n# 3. Block layout\n");
    assert_eq!(
        shown(&doc, "heading:Block model"),
        "# 2. Block model\n\ntext\n"
    );
    // Starting matches win, so a fallback never makes a selector ambiguous.
    assert_eq!(shown(&doc, "heading:1."), "# 1. Intro\n");
    assert!(doc.resolve("heading:Block").is_err());
}

#[test]
fn pod_starts_at_a_command_in_any_file() {
    let src = "stray line\n=head1 NAME\n\nshort\ntext\n\n=cut\n\nnot pod\nat all\n";
    let doc = pod(src);
    assert_eq!(
        apply(src, &reflow_all(&doc, 40)),
        src.replace("short\ntext", "short text")
    );
}

#[test]
fn pod_reflow_matches_pod_simple_rules() {
    // =E<gt> is ordinary text, so the paragraph may be rewrapped.
    let src = "=pod\n\nSpecifying C<LIST_CACHE\n=E<gt> MERGE> works.\n";
    let doc = pod(src);
    let after = apply(src, &reflow_all(&doc, 72));
    assert_eq!(
        after,
        "=pod\n\nSpecifying C<LIST_CACHE =E<gt> MERGE> works.\n"
    );
    // A =cut line ends POD even inside a paragraph.
    let src = "=pod\n\nsome\ntext\n=cut\nmore\ncode\n";
    let after = apply(src, &reflow_all(&pod(src), 72));
    assert_eq!(after, src.replace("some\ntext", "some text"));
}

#[test]
fn pod_guard_keeps_unclosed_data_regions() {
    // The =over inside =begin hides the =end from Pod::Simple, so the
    // region never closes and the later paragraph is data, kept exactly.
    let src = "=begin _private\n\n=over\n\n=end _private\n\n=head1 X\n\nkeep  these\nspaces\n";
    let doc = pod(src);
    assert!(!reflow_candidates(
        &doc,
        &doc.prose_blocks(),
        &render_ctx(&doc, Some(40), Charset::Ascii, None)
    )
    .is_empty());
    assert!(reflow_all(&doc, 40).is_empty());
}

const CHANGES: &str = "\
Revision history

****************************************
* Upgrade the readers FIRST.           *
* - not an item                        *
****************************************

7.011
    * Fix Snappy compression in MSVC builds. The bundled Snappy took
      its big-endian path on little-endian Windows.
    * Accept hyphens in checksum policy
      names.
        - nested detail
    * Last entry.

3.014 Dec  7 2015
  * Fix builds under 5.8.9
";

#[test]
fn plain_reads_indented_bullets_as_items() {
    let doc = Doc::parse_plain(CHANGES.to_owned());
    assert_eq!(
        shown(&doc, "item:Accept hyphens"),
        "    * Accept hyphens in checksum policy\n      names.\n        - nested detail\n"
    );
    assert_eq!(shown(&doc, "item:nested"), "        - nested detail\n");
    assert_eq!(
        shown(&doc, "item:builds under"),
        "  * Fix builds under 5.8.9\n"
    );
    assert!(shown(&doc, "heading:7.011").starts_with("7.011\n    * Fix Snappy"));
    // The boxed banner is left alone, so its lines are not items.
    assert!(doc.resolve("item:Upgrade the readers").is_err());
    assert!(doc.resolve("item:not an item").is_err());
}

#[test]
fn plain_reflow_keeps_item_layout_and_banner() {
    let src = "****\n* box *\n****\n\n1.0\n    * one two three four five six\n      seven\n";
    let doc = Doc::parse_plain(src.to_owned());
    let ctx = render_ctx(&doc, Some(24), Charset::Ascii, None);
    let after = apply(
        src,
        &reflow_splices(&doc, &doc.prose_blocks(), &ctx).unwrap(),
    );
    assert_eq!(
        after,
        "****\n* box *\n****\n\n1.0\n    * one two three four\n      five six seven\n"
    );
}

#[test]
fn line_of_counts_lines_from_one() {
    let doc = md("a\nbb\n\nc");
    assert_eq!(
        [0, 1, 2, 4, 5, 6, 7].map(|offset| doc.line_of(offset)),
        [1, 1, 2, 2, 3, 4, 4]
    );
}

#[test]
fn plain_text_headings_are_found() {
    let headings = |src: &str| -> Vec<String> {
        Doc::parse_plain(src.to_owned())
            .blocks
            .iter()
            .filter_map(|block| match block.kind {
                Kind::Heading(level) => Some(format!("{level} {}", block.text)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        headings("Title\n=====\n\nText.\n\nPart\n----\n\nMore.\n\nLast\n====\n"),
        ["1 Title", "2 Part", "1 Last"]
    );
    assert_eq!(headings("*****\nTitle\n*****\n\nText.\n"), ["1 Title"]);
    assert_eq!(
        headings("NAME\n    tool - does it\n\nSEE ALSO\n\nOther.\n"),
        ["1 NAME", "1 SEE ALSO"]
    );
    assert_eq!(
        headings("1. Intro\n\nText.\n\n1.1 Scope\n\nText.\n\n2. Use\n\nText.\n"),
        ["1 1. Intro", "2 1.1 Scope", "1 2. Use"]
    );
    assert_eq!(
        headings("Revision history\n\n1.1 2020-01-01\n- a\n1.0 2019-01-01\n- b\n\n0.9\n  - c\n"),
        ["1 1.1 2020-01-01", "1 1.0 2019-01-01", "1 0.9"]
    );
    assert_eq!(
        headings(
            "_______\n2012-02-18  Release 6.04\n\nText.\n\n_______\n2012-02-11  Release 6.03\n"
        ),
        ["1 2012-02-18 Release 6.04", "1 2012-02-11 Release 6.03"]
    );
    // None of these is a heading.
    for src in [
        "1. First thing\n\n2. Second thing\n",
        "Name  Value\n-----------\na     b\n",
        "Some text that ends.\n---\n\nMore.\n",
        "STOP! DO NOT DO IT.\n\nText.\n",
        "Text about\n5.38.0 (the best)\nand more.\n",
        "FOO_BAR=1\n\nText.\n",
        "YES\nit is text\n",
        "- AN ITEM\n\nText.\n",
        "    INDENTED\n\nText.\n",
    ] {
        assert_eq!(headings(src), Vec::<String>::new(), "{src}");
    }
}
