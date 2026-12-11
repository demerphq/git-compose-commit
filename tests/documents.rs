//! End-to-end tests for cli-compose-text edit, check and reflow.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// A scratch directory that is also used as HOME, so no user
/// configuration leaks into the tests.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("cli-compose-text-docs-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).expect("create scratch directory");
        Self(path)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).expect("write scratch file");
        path
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).expect("read scratch file")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
            .args(args)
            .env("HOME", &self.0)
            .current_dir(&self.0)
            .output()
            .expect("run cli-compose-text")
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("UTF-8 output")
    }

    fn fails(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(!output.status.success(), "{args:?} unexpectedly succeeded");
        String::from_utf8(output.stderr).expect("UTF-8 error")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn path(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}

const TODO: &str = "\
# Plan

## Release

- [x] Build the release.
- [ ] Recheck the published release assets and package-manager
  installations.
  - nested detail
- [ ] Review the license.

Closing paragraph.

## Docs

1. First step.
2. Second step.
";

#[test]
fn replace_keeps_marker_box_children_and_other_bytes() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    dir.ok(&[
        "edit",
        "todo.md",
        "--wrap-width=40",
        "--at",
        "heading:Release/item:Recheck",
        "--replace",
        "--text",
        "Recheck the assets once the mirrors have caught up with the release.",
    ]);
    let expected = TODO.replace(
        "- [ ] Recheck the published release assets and package-manager\n  installations.\n",
        "- [ ] Recheck the assets once the\n  mirrors have caught up with the\n  release.\n",
    );
    assert_eq!(dir.read("todo.md"), expected);

    dir.ok(&[
        "edit",
        "todo.md",
        "--at=item:Build",
        "--replace",
        "--text",
        "Publish the release.",
    ]);
    assert_eq!(
        dir.read("todo.md"),
        expected.replace("- [x] Build the release.", "- [x] Publish the release.")
    );
}

#[test]
fn checklist_item_content_changes_the_box() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    let diff = dir.ok(&[
        "edit",
        "todo.md",
        "--at=item:Review",
        "--replace",
        "--checklist-item",
        "done:Review the license.",
        "--diff",
    ]);
    assert!(
        diff.contains("-- [ ] Review the license.\n+- [x] Review the license.\n"),
        "{diff}"
    );
    // --diff leaves the file alone.
    assert_eq!(dir.read("todo.md"), TODO);
}

#[test]
fn siblings_follow_the_target_list() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    let out = dir.ok(&[
        "edit",
        "todo.md",
        "--at",
        "item:Second",
        "--after",
        "--text",
        "Third step.",
        "--stdout",
    ]);
    assert!(out.contains("2. Second step.\n3. Third step.\n"), "{out}");
    let out = dir.ok(&[
        "edit",
        "todo.md",
        "--at",
        "item:Build",
        "--before",
        "--text",
        "Plan the release.",
        "--stdout",
    ]);
    // A new item in a checklist gets an empty box.
    assert!(
        out.contains("- [ ] Plan the release.\n- [x] Build the release.\n"),
        "{out}"
    );
}

#[test]
fn append_adds_nested_items_and_section_text() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    let out = dir.ok(&[
        "edit",
        "todo.md",
        "--at",
        "item:Review",
        "--append",
        "--bullets",
        "--list-item",
        "child",
        "--stdout",
    ]);
    assert!(
        out.contains("- [ ] Review the license.\n  - child\n"),
        "{out}"
    );
    let out = dir.ok(&[
        "edit",
        "todo.md",
        "--at",
        "item:Recheck",
        "--append",
        "--text",
        "second detail",
        "--stdout",
    ]);
    assert!(
        out.contains("  - nested detail\n  - second detail\n"),
        "{out}"
    );
    let out = dir.ok(&[
        "edit",
        "todo.md",
        "--at",
        "heading:Release",
        "--append",
        "--code-lang",
        "sh",
        "--code",
        "make release",
        "--stdout",
    ]);
    assert!(
        out.contains("Closing paragraph.\n\n```sh\nmake release\n```\n\n## Docs"),
        "{out}"
    );
}

#[test]
fn delete_and_show() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    assert_eq!(
        dir.ok(&["edit", "todo.md", "--at", "item:Recheck", "--show"]),
        "- [ ] Recheck the published release assets and package-manager\n  installations.\n  - nested detail\n"
    );
    dir.ok(&["edit", "todo.md", "--at", "para:Closing", "--delete"]);
    assert_eq!(
        dir.read("todo.md"),
        TODO.replace("Closing paragraph.\n\n", "")
    );
}

#[test]
fn ambiguous_and_missing_selectors_fail_with_candidates() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    let error = dir.fails(&["edit", "todo.md", "--at", "item:R", "--show"]);
    assert!(error.contains("matches 2 items"), "{error}");
    let error = dir.fails(&["edit", "todo.md", "--at", "item:Nope", "--show"]);
    assert!(error.contains("candidates:"), "{error}");
    let error = dir.fails(&["edit", "todo.md", "--at", "item:Review", "--replace"]);
    assert!(error.contains("needs content"), "{error}");
    let error = dir.fails(&["edit", "notes.rst", "--at", "item:x", "--show"]);
    assert!(error.contains("could not read"), "{error}");
    dir.write("notes.rst", "x\n");
    let error = dir.fails(&["edit", "notes.rst", "--at", "item:x", "--show"]);
    assert!(error.contains("--format markdown"), "{error}");
}

#[test]
fn crlf_final_newline_permissions_and_symlinks_survive() {
    let dir = Scratch::new();
    let crlf = TODO.replace('\n', "\r\n");
    let crlf = crlf.strip_suffix("\r\n").unwrap();
    dir.write("real.md", crlf);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.0.join("real.md"), fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink("real.md", dir.0.join("link.md")).unwrap();
    }
    let target = if cfg!(unix) { "link.md" } else { "real.md" };
    dir.ok(&[
        "edit",
        target,
        "--at",
        "item:Second",
        "--replace",
        "--text",
        "Final step.",
    ]);
    let result = dir.read("real.md");
    assert_eq!(result, crlf.replace("2. Second step.", "2. Final step."));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert!(fs::symlink_metadata(dir.0.join("link.md"))
            .unwrap()
            .file_type()
            .is_symlink());
        let mode = fs::metadata(dir.0.join("real.md"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o640);
    }
}

#[test]
fn diff_applies_to_a_file_without_a_final_newline() {
    let dir = Scratch::new();
    for (before, after) in [
        ("Old text", "New text"),
        ("# Heading\r\n\r\nOld text", "# Heading\r\n\r\nNew text"),
    ] {
        dir.write("doc.md", before);
        let diff = dir.ok(&[
            "edit",
            "doc.md",
            "--at=para:Old",
            "--replace",
            "--text",
            "New text",
            "--diff",
        ]);
        assert_eq!(
            diff.matches("\\ No newline at end of file\n").count(),
            2,
            "{diff:?}"
        );
        assert_eq!(dir.read("doc.md"), before);
        let patch = dir.write("change.patch", &diff);
        let output = Command::new("git")
            .arg("apply")
            .arg(patch)
            .current_dir(&dir.0)
            .output()
            .expect("apply document diff");
        assert!(
            output.status.success(),
            "{}\n{diff}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(dir.read("doc.md"), after);
    }
}

#[test]
fn check_reports_and_sets_exit_status() {
    let dir = Scratch::new();
    let file = dir.write(
        "doc.md",
        "Short.\n\nThis line is much too long for the margin we ask for here.\n\n```\ncode is never checked, however long the line happens to be\n```\n",
    );
    let output = dir.run(&["check", "--wrap-width", "30", path(&file)]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(
        stdout.contains("doc.md:3: line is 58 columns, past the 30-column margin"),
        "{stdout}"
    );
    assert_eq!(dir.ok(&["check", "--wrap-width", "80", path(&file)]), "");
}

#[test]
fn editorconfig_sets_the_margin() {
    let dir = Scratch::new();
    dir.write(
        ".editorconfig",
        "root = true\n[*.md]\nmax_line_length = 30\n",
    );
    dir.write(
        "doc.md",
        "This line is much too long for a thirty column margin.\n",
    );
    let output = dir.run(&["check", "doc.md"]);
    assert_eq!(output.status.code(), Some(1));
    let out = dir.ok(&["reflow", "doc.md", "--all", "--stdout"]);
    assert_eq!(
        out,
        "This line is much too long for\na thirty column margin.\n"
    );
}

#[test]
fn reflow_by_lines_touches_only_those_paragraphs() {
    let dir = Scratch::new();
    dir.write("doc.md", "one two\nthree\n\nfour five\nsix\n");
    dir.ok(&["reflow", "doc.md", "--lines", "4-4"]);
    assert_eq!(dir.read("doc.md"), "one two\nthree\n\nfour five six\n");
    // A bare FILE, like --all, rewraps only paragraphs with a line past
    // the margin, so the short lines of the first stay as they are.
    dir.write(
        "doc.md",
        &format!("one two\nthree\n\n{}\n", "word ".repeat(20)),
    );
    dir.ok(&["reflow", "doc.md"]);
    assert!(dir
        .read("doc.md")
        .starts_with("one two\nthree\n\nword word"));
    assert!(dir.read("doc.md").lines().all(|line| line.len() <= 72));
    let error = dir.fails(&["reflow", "doc.md", "--all", "--lines", "1"]);
    assert!(error.contains("takes one of"), "{error}");
}

const POD: &str = "\
=head1 NAME

sample - a sample

=head2 Changes

=over 4

=item *

Regex compilation is faster.

=back

=cut
";

#[test]
fn pod_edit_and_check() {
    let dir = Scratch::new();
    dir.write("doc.pod", POD);
    dir.ok(&[
        "edit",
        "doc.pod",
        "--at",
        "head2:Changes/item:Regex",
        "--after",
        "--text",
        "Hash iteration is quicker when C<keys> is called in void context.",
        "--wrap-width",
        "40",
    ]);
    assert_eq!(
        dir.read("doc.pod"),
        POD.replace(
            "Regex compilation is faster.\n",
            "Regex compilation is faster.\n\n=item *\n\nHash iteration is quicker when C<keys>\nis called in void context.\n"
        )
    );
    let long = format!(
        "=over 4\n\n=item *\n\nText.\n\n    {}\n\n=back\n",
        "x".repeat(71)
    );
    dir.write("long.pod", &long);
    let output = dir.run(&["check", "long.pod"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("podcheck allows 70"));
}

#[test]
fn replacing_a_pod_list_keeps_its_delimiters() {
    let dir = Scratch::new();
    let original = "=head1 Lists\n\n=over 7\n\n=item *\n\nOld.\n\n=back\n\n=cut\n";
    dir.write("doc.pod", original);
    dir.ok(&[
        "edit",
        "doc.pod",
        "--at=list:1",
        "--replace",
        "--text",
        "New.",
    ]);
    assert_eq!(dir.read("doc.pod"), original.replace("Old.", "New."));
}

#[test]
fn subcommand_help_and_commit_tool_rejections() {
    let dir = Scratch::new();
    assert!(dir.ok(&["edit", "--help"]).contains("SELECTORS"));
    let output = Command::new(env!("CARGO_BIN_EXE_git-compose-commit"))
        .args(["--code", "x", "--stdout"])
        .env("HOME", &dir.0)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("--code is only available in cli-compose-text"));
}

#[test]
fn done_and_todo_flip_or_add_boxes() {
    let dir = Scratch::new();
    dir.write("todo.md", TODO);
    assert_eq!(
        dir.ok(&["edit", "todo.md", "--at=item:Build", "--done", "--diff"]),
        ""
    );
    dir.ok(&["edit", "todo.md", "--at", "item:Review", "--done"]);
    dir.ok(&["edit", "todo.md", "--at", "item:Build", "--todo"]);
    dir.ok(&["edit", "todo.md", "--at", "item:nested", "--done"]);
    assert_eq!(
        dir.read("todo.md"),
        TODO.replace("- [ ] Review", "- [x] Review")
            .replace("- [x] Build", "- [ ] Build")
            .replace("  - nested detail", "  - [x] nested detail")
    );
    let error = dir.fails(&["edit", "todo.md", "--at", "para:Closing", "--done"]);
    assert!(error.contains("markdown list items"), "{error}");
}

#[test]
fn plain_text_files_use_plain_output() {
    let dir = Scratch::new();
    dir.write("notes.txt", "Notes\n\n* one\n* two\n");
    dir.ok(&[
        "edit",
        "notes.txt",
        "--at",
        "item:two",
        "--after",
        "--text",
        "three",
    ]);
    assert_eq!(dir.read("notes.txt"), "Notes\n\n* one\n* two\n* three\n");
    dir.write("MESSAGE", "Subject\n\nshort\nlines\n");
    assert_eq!(
        dir.ok(&["reflow", "MESSAGE", "--format", "plain", "--lines", "3", "--stdout"]),
        "Subject\n\nshort lines\n"
    );
}

#[test]
fn plain_edits_indented_changes_entries() {
    let dir = Scratch::new();
    dir.write(
        "Changes",
        "1.01\n    * Fix the first thing that went\n      wrong.\n    * Fix the second.\n",
    );
    dir.ok(&[
        "edit",
        "Changes",
        "--format",
        "plain",
        "--at",
        "item:Fix the first",
        "--after",
        "--wrap-width",
        "40",
        "--text",
        "Accept hyphens and underscores in policy names.",
    ]);
    assert_eq!(
        dir.read("Changes"),
        "1.01\n    * Fix the first thing that went\n      wrong.\n    * Accept hyphens and underscores in\n      policy names.\n    * Fix the second.\n"
    );
}

const ENTRIES: &str = "1.02\n    * Fix the first thing that went\n      wrong.\n    * Fix the second.\n\n1.01\n    * Initial release.\n";

#[test]
fn edit_lines_replaces_and_inserts_whole_lines() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    let plain = ["--format", "plain"];
    let run = |extra: &[&str]| {
        let mut args = vec!["edit", "Changes"];
        args.extend(plain);
        args.extend(extra);
        dir.ok(&args)
    };
    assert_eq!(
        run(&["--lines", "2-3", "--show"]),
        "    * Fix the first thing that went\n      wrong.\n"
    );
    // Two lines become one, indented like the first line replaced.
    run(&[
        "--lines",
        "2-3",
        "--expect",
        "first thing",
        "--replace",
        "--bullets",
        "--list-item",
        "Fix the first thing.",
    ]);
    assert_eq!(
        dir.read("Changes"),
        ENTRIES.replace(
            "Fix the first thing that went\n      wrong.",
            "Fix the first thing."
        )
    );
    run(&[
        "--lines",
        "$",
        "--after",
        "--raw",
        "",
        "--raw",
        "1.00",
        "--raw",
        "  * Prehistory.",
    ]);
    assert!(dir
        .read("Changes")
        .ends_with("    * Initial release.\n\n1.00\n  * Prehistory.\n"));
    run(&["--lines", "4-$", "--delete"]);
    assert_eq!(
        dir.read("Changes"),
        "1.02\n    * Fix the first thing.\n    * Fix the second.\n"
    );
}

#[test]
fn edit_lines_refuses_stale_or_bad_ranges() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    let error = dir.fails(&[
        "edit", "Changes", "--format", "plain", "--lines", "2", "--expect", "second", "--delete",
    ]);
    assert!(error.contains("do not contain 'second'"), "{error}");
    assert!(error.contains("Fix the first thing"), "{error}");
    let error = dir.fails(&[
        "edit", "Changes", "--format", "plain", "--lines", "7-9", "--show",
    ]);
    assert!(error.contains("the file has 7 lines"), "{error}");
    let error = dir.fails(&[
        "edit",
        "Changes",
        "--lines",
        "2,4",
        "--replace",
        "--raw",
        "x",
    ]);
    assert!(error.contains("several --lines ranges"), "{error}");
    assert_eq!(dir.read("Changes"), ENTRIES);
}

#[test]
fn substitute_finds_wrapped_phrases_and_guards_counts() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    let plain = ["--format", "plain"];
    fn run<'a>(plain: [&'a str; 2], extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec!["substitute", "Changes"];
        args.extend(plain);
        args.extend(extra);
        args
    }
    let error = dir.fails(&run(plain, &["--find", "Fix", "--with", "Repair"]));
    assert!(error.contains("matches 2 times"), "{error}");
    assert!(
        error.contains("line 2:") && error.contains("line 4:"),
        "{error}"
    );
    let error = dir.fails(&run(
        plain,
        &["--find", "Fix", "--with", "Repair", "--count", "3"],
    ));
    assert!(error.contains("not 3"), "{error}");
    // --word skips "Fixes"-style partial matches; the diff shows whole lines.
    assert_eq!(
        dir.ok(&run(plain, &["--find", "Fix", "--word", "--all", "--with", "Repair", "--diff"])),
        "--- a/Changes\n+++ b/Changes\n@@ -1,7 +1,7 @@\n 1.02\n-    * Fix the first thing that went\n+    * Repair the first thing that went\n       wrong.\n-    * Fix the second.\n+    * Repair the second.\n \n 1.01\n     * Initial release.\n"
    );
    // A phrase wrapped across lines is found, and --reflow rewraps its item.
    dir.ok(&run(
        plain,
        &[
            "--find",
            "went wrong",
            "--with",
            "broke when the input was empty",
            "--reflow",
            "--wrap-width",
            "40",
        ],
    ));
    assert_eq!(
        dir.read("Changes"),
        ENTRIES.replace(
            "went\n      wrong.",
            "broke\n      when the input was empty."
        )
    );
}

#[test]
fn substitute_regex_expands_groups() {
    let dir = Scratch::new();
    dir.write(
        "Changes",
        "1.02\n    * Fix it (PR #12).\n    * Fix more (pr #13).\n",
    );
    dir.ok(&[
        "substitute",
        "Changes",
        "--format",
        "plain",
        "--regex",
        "--ignore-case",
        "--find",
        r"\(PR #(\d+)\)",
        "--with",
        "(GH-$1)",
        "--all",
    ]);
    assert_eq!(
        dir.read("Changes"),
        "1.02\n    * Fix it (GH-12).\n    * Fix more (GH-13).\n"
    );
    // ^ and $ anchor at each line.
    dir.ok(&[
        "substitute",
        "Changes",
        "--format",
        "plain",
        "--regex",
        "--find",
        r"^(\d+)\.(\d+)$",
        "--with",
        "v$1.$2",
    ]);
    assert!(dir.read("Changes").starts_with("v1.02\n"));
    let error = dir.fails(&[
        "substitute",
        "Changes",
        "--format",
        "plain",
        "--regex",
        "--find",
        "(",
        "--with",
        "",
    ]);
    assert!(error.contains("not a valid pattern"), "{error}");
}

#[test]
fn edit_moves_blocks_and_lines() {
    let dir = Scratch::new();
    let src = "# Plan\n\n- one\n- two\n  - two.a\n- three\n\nPara A.\n\nPara B.\n";
    dir.write("plan.md", src);
    dir.ok(&[
        "edit",
        "plan.md",
        "--at",
        "item:2",
        "--move-after",
        "item:three",
    ]);
    assert_eq!(
        dir.read("plan.md"),
        src.replace("- two\n  - two.a\n- three\n", "- three\n- two\n  - two.a\n")
    );
    dir.write("plan.md", src);
    dir.ok(&[
        "edit",
        "plan.md",
        "--at",
        "para:Para B",
        "--move-before",
        "para:Para A",
    ]);
    assert_eq!(
        dir.read("plan.md"),
        src.replace("Para A.\n\nPara B.", "Para B.\n\nPara A.")
    );
    dir.write("plan.md", src);
    dir.ok(&["edit", "plan.md", "--lines", "1-2", "--move-after", "$"]);
    assert_eq!(dir.read("plan.md"), format!("{}# Plan\n\n", &src[8..]));
    dir.write("plan.md", src);
    let error = dir.fails(&[
        "edit",
        "plan.md",
        "--at",
        "item:2",
        "--move-before",
        "item:two.a",
    ]);
    assert!(error.contains("inside what is being moved"), "{error}");
    assert_eq!(dir.read("plan.md"), src);
}

#[test]
fn format_is_needed_only_for_structure() {
    let dir = Scratch::new();
    // No extension: plain text, so selectors work without --format.
    dir.write("Changes", "1.01\n    * Fix it.\n");
    assert_eq!(
        dir.ok(&["edit", "Changes", "--at", "item:Fix", "--show"]),
        "    * Fix it.\n"
    );
    // An unknown extension still takes line edits and literal substitutes.
    dir.write("code.c", "int a;\nint b;\n");
    dir.ok(&[
        "substitute",
        "code.c",
        "--find",
        "int b",
        "--with",
        "long b",
    ]);
    dir.ok(&["edit", "code.c", "--lines", "1", "--move-after", "$"]);
    dir.ok(&[
        "edit",
        "code.c",
        "--lines",
        "1",
        "--before",
        "--raw",
        "#include <x.h>",
    ]);
    assert_eq!(dir.read("code.c"), "#include <x.h>\nlong b;\nint a;\n");
    // Structure still needs a known format.
    let error = dir.fails(&["edit", "code.c", "--lines", "1", "--replace", "--text", "x"]);
    assert!(error.contains("cannot tell the format"), "{error}");
    // Source code rewraps only its comments; another extension cannot
    // rewrap at all.
    dir.write("data.xyz", "int a;\n");
    let error = dir.fails(&[
        "substitute",
        "data.xyz",
        "--find",
        "a",
        "--with",
        "c",
        "--reflow",
    ]);
    assert!(error.contains("cannot tell the format"), "{error}");
}

#[test]
fn batch_applies_steps_against_the_original() {
    let dir = Scratch::new();
    let src = "1.02\n    * Fix one.\n    * Fix two.\n\n1.01\n    * Initial release.\n";
    dir.write("Changes", src);
    // Line numbers in every step refer to the file as it was read.
    dir.ok(&[
        "batch",
        "Changes",
        "edit",
        "--lines",
        "2",
        "--delete",
        "--then",
        "edit",
        "--lines",
        "6",
        "--replace",
        "--raw",
        "    * First release.",
        "--then",
        "substitute",
        "--find",
        "Fix two",
        "--with",
        "Fix both",
    ]);
    assert_eq!(
        dir.read("Changes"),
        "1.02\n    * Fix both.\n\n1.01\n    * First release.\n"
    );
    dir.write("Changes", src);
    dir.write(
        "steps",
        "# comments and blank lines are skipped\n\nedit --at 'item:Fix two' --move-before 'item:Fix one'\nsubstitute --find \"Initial\" --with 'First'\n",
    );
    dir.ok(&["batch", "Changes", "--script", "steps"]);
    assert_eq!(
        dir.read("Changes"),
        "1.02\n    * Fix two.\n    * Fix one.\n\n1.01\n    * First release.\n"
    );
    // A failing or overlapping step leaves the file alone.
    dir.write("Changes", src);
    let error = dir.fails(&[
        "batch", "Changes", "edit", "--lines", "2", "--delete", "--then", "edit", "--lines", "99",
        "--delete",
    ]);
    assert!(error.contains("step 2:"), "{error}");
    let error = dir.fails(&[
        "batch",
        "Changes",
        "edit",
        "--lines",
        "2-3",
        "--delete",
        "--then",
        "substitute",
        "--find",
        "Fix two",
        "--with",
        "x",
    ]);
    assert!(
        error.contains("steps 1 and 2 both change line 3"),
        "{error}"
    );
    assert_eq!(dir.read("Changes"), src);
}

#[test]
fn sub_replaces_across_tracked_files() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("lib")).unwrap();
    dir.write("lib/A.pm", "use Foo::Bar;\nFoo::Bar->new;\n");
    dir.write("notes.md", "The Foo::Bar\nmodule.\n");
    dir.write("other.txt", "nothing\n");
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&dir.0)
            .env("HOME", &dir.0)
            .status()
            .expect("run git");
        assert!(status.success());
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    dir.write("untracked.txt", "Foo::Bar\n");
    let error = dir.fails(&["sub", "Foo::Bar", "X", "--count", "2"]);
    assert!(error.contains("matches 3 times, not 2"), "{error}");
    assert!(error.contains("lib/A.pm: 2"), "{error}");
    let output = dir.run(&["sub", "--regex", r"Foo::(\w+)", "Qux::$1"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "lib/A.pm: 2 replaced\nnotes.md: 1 replaced\n"
    );
    assert_eq!(dir.read("lib/A.pm"), "use Qux::Bar;\nQux::Bar->new;\n");
    assert_eq!(dir.read("notes.md"), "The Qux::Bar\nmodule.\n");
    // Untracked files are searched only when named.
    assert_eq!(dir.read("untracked.txt"), "Foo::Bar\n");
    dir.ok(&["sub", "Foo::Bar", "Baz", "untracked.txt"]);
    assert_eq!(dir.read("untracked.txt"), "Baz\n");
    // Several explicit files replace every match without --git.
    dir.ok(&[
        "substitute",
        "lib/A.pm",
        "notes.md",
        "--find",
        "Qux",
        "--with",
        "Q",
    ]);
    assert_eq!(dir.read("notes.md"), "The Q::Bar\nmodule.\n");
}

#[test]
fn lines_and_raw_content_work_everywhere() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    // One --lines syntax: lists, $ and merged neighbours.
    assert_eq!(
        dir.ok(&["edit", "Changes", "--lines", "1,6-$", "--show"]),
        "1.02\n1.01\n    * Initial release.\n"
    );
    dir.ok(&["edit", "Changes", "--lines", "5,4,7", "--delete"]);
    assert_eq!(
        dir.read("Changes"),
        "1.02\n    * Fix the first thing that went\n      wrong.\n1.01\n"
    );
    dir.write("Changes", ENTRIES);
    assert_eq!(
        dir.ok(&[
            "substitute",
            "Changes",
            "--lines",
            "1-2,6-$",
            "--find",
            "1",
            "--with",
            "9",
            "--all",
            "--stdout"
        ]),
        ENTRIES.replace("1.02", "9.02").replace("1.01", "9.09")
    );
    // Raw content from a file replaces a selected block exactly.
    dir.write("entry", "    * Replaced\n      exactly.");
    dir.ok(&[
        "edit",
        "Changes",
        "--at",
        "item:Fix the second",
        "--replace",
        "--raw-file",
        "entry",
    ]);
    assert_eq!(
        dir.read("Changes"),
        ENTRIES.replace(
            "    * Fix the second.\n",
            "    * Replaced\n      exactly.\n"
        )
    );
    let output = Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
        .args([
            "edit",
            "Changes",
            "--lines",
            "$",
            "--after",
            "--raw-file",
            "-",
        ])
        .current_dir(&dir.0)
        .env("HOME", &dir.0)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"\n1.00\n")?;
            child.wait_with_output()
        })
        .expect("run with stdin");
    assert!(output.status.success());
    assert!(dir
        .read("Changes")
        .ends_with("    * Initial release.\n\n1.00\n"));
    // Errors from a file command point at its own help.
    let output = dir.run(&["edit", "Changes"]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("Try 'cli-compose-text edit --help'"));
}

#[test]
fn compose_is_the_default_command() {
    let dir = Scratch::new();
    let verb = dir.ok(&["compose", "--text", "Hello  there."]);
    assert_eq!(verb, "Hello there.\n");
    assert_eq!(dir.ok(&["--text", "Hello  there."]), verb);
    assert!(dir.ok(&["--help"]).contains("Commands:\n  compose"));
    assert!(dir
        .ok(&["compose", "--help"])
        .starts_with("cli-compose-text compose"));
    let error = dir.fails(&["edti", "x"]);
    assert!(error.contains("unknown command 'edti'"), "{error}");
    let error = dir.fails(&["--bogus"]);
    assert!(
        error.contains("Try 'cli-compose-text compose --help'"),
        "{error}"
    );
}

#[test]
fn line_selector_names_one_line() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    let plain = |extra: &[&str]| {
        let mut args = vec!["edit", "Changes", "--format", "plain"];
        args.extend(extra);
        args.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let run = |extra: &[&str]| {
        let args = plain(extra);
        dir.ok(&args.iter().map(String::as_str).collect::<Vec<_>>())
    };
    assert_eq!(
        run(&["--at", "item:Fix the first/line:wrong", "--show"]),
        "      wrong.\n"
    );
    run(&[
        "--at",
        "line:1.02",
        "--before",
        "--raw",
        "1.03",
        "--raw",
        "    * New.",
        "--raw",
        "",
    ]);
    assert!(dir
        .read("Changes")
        .starts_with("1.03\n    * New.\n\n1.02\n"));
    let args = plain(&["--at", "line:1.0", "--show"]);
    let error = dir.fails(&args.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(error.contains("'line:1.0' matches 3 lines"), "{error}");
    assert!(error.contains("line 4: 1.02"), "{error}");
    // A line is not a block, so a line step must come last.
    let error = dir.fails(&[
        "edit",
        "Changes",
        "--at",
        "line:1.01/item:Initial",
        "--show",
    ]);
    assert!(error.contains("must be the last selector step"), "{error}");
}

#[test]
fn substitute_takes_in_the_indent_find_starts_with() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    dir.ok(&[
        "substitute",
        "Changes",
        "--find",
        "    * Fix the first thing that went\n      wrong.",
        "--with",
        "    * Fix the first thing\n      that went wrong.",
    ]);
    assert_eq!(
        dir.read("Changes"),
        ENTRIES.replace(
            "    * Fix the first thing that went\n      wrong.",
            "    * Fix the first thing\n      that went wrong."
        )
    );
}

#[test]
fn the_margin_widens_to_the_files_own() {
    let dir = Scratch::new();
    let words = "Every paragraph in this file runs past the usual seventy-two \
                 columns, because its author wraps prose nearer to eighty, and \
                 an edit should match the paragraphs around it.";
    let para = format!("{words}\n\n");
    dir.write("wide.md", &para.repeat(3));
    dir.ok(&["reflow", "wide.md", "--all", "--wrap-width", "79"]);
    let widest = |name: &str| dir.read(name).lines().map(str::len).max().unwrap();
    assert!(widest("wide.md") > 72);
    dir.ok(&["check", "wide.md"]);
    dir.ok(&[
        "edit",
        "wide.md",
        "--at",
        "para:2",
        "--replace",
        "--text",
        &words.replace("Every", "This"),
    ]);
    let text = dir.read("wide.md");
    let second = text.split("\n\n").nth(1).unwrap();
    assert!(second.starts_with("This paragraph"));
    assert!(second.lines().map(str::len).max().unwrap() > 72, "{second}");
    // A file wrapped a little short of 72 is not rewrapped narrower.
    dir.write("short.md", &para.repeat(3));
    dir.ok(&["reflow", "short.md", "--all", "--wrap-width", "60"]);
    // --all leaves it alone, since nothing is past the margin; a refill
    // by lines takes it out to 72.
    dir.ok(&["reflow", "short.md", "--all"]);
    assert!(widest("short.md") <= 60);
    dir.ok(&["reflow", "short.md", "--lines", "1-$"]);
    assert!(widest("short.md") > 60);
    assert!(widest("short.md") <= 72);
}

#[test]
fn errors_point_at_the_missing_action_and_the_margin_option() {
    let dir = Scratch::new();
    dir.write("Changes", ENTRIES);
    let error = dir.fails(&["edit", "Changes", "--lines", "2", "--raw", "x"]);
    assert!(error.contains("add --replace"), "{error}");
    let error = dir.fails(&["edit", "Changes", "--lines", "2", "--width", "79", "--show"]);
    assert!(error.contains("--wrap-width N"), "{error}");
    let error = dir.fails(&["check", "--width=79", "Changes"]);
    assert!(error.contains("--wrap-width N"), "{error}");
}

#[test]
fn line_steps_take_a_regex_and_work_on_any_file() {
    let dir = Scratch::new();
    let source =
        "static int f(void) {\n    return 1;\n}\n\nstatic int g(void) {\n    return 2;\n}\n";
    dir.write("x.h", source);
    dir.ok(&[
        "edit",
        "x.h",
        "--at",
        r"line:/^\s+return 2;$/",
        "--replace",
        "--raw",
        "    return 3;",
    ]);
    assert_eq!(dir.read("x.h"), source.replace("return 2", "return 3"));
    dir.ok(&[
        "edit",
        "x.h",
        "--at",
        "line:static int g",
        "--before",
        "--raw",
        "/* g */",
    ]);
    assert!(dir.read("x.h").contains("\n/* g */\nstatic int g"));
    let error = dir.fails(&["edit", "x.h", "--at", "line:/return/", "--show"]);
    assert!(error.contains("matches 2 lines"), "{error}");
    let error = dir.fails(&["edit", "x.h", "--at", "line:/(/", "--show"]);
    assert!(error.contains("not a valid pattern"), "{error}");
    // Block steps still need to know the format.
    let error = dir.fails(&["edit", "x.h", "--at", "para:static", "--show"]);
    assert!(error.contains("cannot tell the format"), "{error}");
}

#[test]
fn a_few_long_lines_do_not_set_the_margin() {
    let dir = Scratch::new();
    let item = "    * An entry wrapped at seventy-six columns like the others in\n      this file, which runs to two lines.\n";
    let stray = "    * An old entry with a line well past the margin, written long ago by hand\n      and left alone.\n";
    let mut text = String::from("1.01\n");
    text.push_str(&item.repeat(6));
    text.push_str(&stray.repeat(2));
    dir.write("Changes", &text);
    let output = dir.run(&["check", "Changes"]);
    assert!(!output.status.success());
    let report = String::from_utf8(output.stdout).expect("UTF-8 report");
    assert!(report.contains("past the 72-column margin"), "{report}");
    assert_eq!(report.lines().count(), 2, "{report}");
}

const C_SOURCE: &str = "\
#include <stdio.h>

/* This comment was written by hand and runs well past the margin that the rest of the file keeps to.
 * It goes on
 * here.
 *
 * - a list item long enough that it has to wrap under its own marker text here
 */
static int f(void) {
    // A line comment that also runs on and on past the margin of seventy-two columns.
    return 1; /* trailing */
}

/*
=for apidoc f
A POD paragraph in a comment, which is not plain text and must not be rewrapped by this.
=cut
*/

/* Old code:
 *   if (x) { y = 1; }
 */

/*
 * @param x the first one
 * @param y the second one
 */
";

const C_REWRAPPED: &str = "\
#include <stdio.h>

/* This comment was written by hand and runs well past the margin that
 * the rest of the file keeps to. It goes on here.
 *
 * - a list item long enough that it has to wrap under its own marker
 *   text here
 */
static int f(void) {
    // A line comment that also runs on and on past the margin of
    // seventy-two columns.
    return 1; /* trailing */
}
";

#[test]
fn reflow_rewraps_comments_in_source_code() {
    let dir = Scratch::new();
    dir.write("a.c", C_SOURCE);
    dir.ok(&["reflow", "a.c", "--all"]);
    let text = dir.read("a.c");
    assert!(text.starts_with(C_REWRAPPED), "{text}");
    // POD, commented-out code and tagged lines are left alone.
    assert!(text.ends_with(&C_SOURCE[C_SOURCE.find("\n/*\n=for").unwrap()..]));
}

#[test]
fn comments_rewrap_by_line_and_after_substitute() {
    let dir = Scratch::new();
    dir.write("a.c", C_SOURCE);
    // Only the comment holding line 10 changes.
    dir.ok(&["edit", "a.c", "--lines", "10", "--reflow"]);
    let text = dir.read("a.c");
    assert!(text.contains("    // A line comment that also runs on and on past the margin of\n    // seventy-two columns.\n"));
    assert!(text.contains("keeps to.\n * It goes on\n"));
    dir.ok(&[
        "substitute",
        "a.c",
        "--find",
        "It goes on",
        "--with",
        "It goes",
        "--reflow",
    ]);
    assert!(dir
        .read("a.c")
        .contains(" * the rest of the file keeps to. It goes here.\n"));
    // Block selectors and composed content still need a prose format.
    let error = dir.fails(&["edit", "a.c", "--at", "para:This", "--show"]);
    assert!(error.contains("cannot tell the format"), "{error}");
    // check reports comment lines past the margin.
    dir.write("b.c", C_SOURCE);
    let output = dir.run(&["check", "b.c"]);
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("b.c:3: comment line is"), "{report}");
    assert!(!report.contains("b.c:17:"), "{report}");
}

#[test]
fn perl_and_rust_comments() {
    let dir = Scratch::new();
    let perl = "#!/usr/bin/perl -w\n\
# A comment in Perl source that is long enough to need rewrapping at the margin.\n\
#\n\
# my $x = 1;\n\
sub f { 1 }\n\
\n\
=head1 NAME\n\
\n\
M - a module\n\
\n\
=cut\n\
\n\
__END__\n\
# after the end, long enough to be past the margin of seventy-two columns here\n";
    dir.write("m.pm", perl);
    dir.ok(&["reflow", "m.pm", "--all"]);
    assert_eq!(
        dir.read("m.pm"),
        perl.replace(
            "rewrapping at the margin.\n",
            "rewrapping at the\n# margin.\n"
        )
    );
    let rust = "/// Doc text that is long enough that it has to wrap at the margin of the file.\n//! inner\nfn main() {}\n";
    dir.write("r.rs", rust);
    dir.ok(&["reflow", "r.rs", "--all"]);
    assert_eq!(
        dir.read("r.rs"),
        "/// Doc text that is long enough that it has to wrap at the margin of\n/// the file.\n//! inner\nfn main() {}\n"
    );
}

#[test]
fn rewrapping_keeps_two_spaces_after_sentences() {
    let dir = Scratch::new();
    dir.write(
        "notes.md",
        "One sentence here.  Another one follows it, and the paragraph runs on past the margin.\n\nA second paragraph that ends a sentence at a line end.\nThen it goes on, and on, until it too needs to be rewrapped to fit.\n",
    );
    dir.ok(&["reflow", "notes.md", "--lines", "1-$"]);
    assert_eq!(
        dir.read("notes.md"),
        "One sentence here.  Another one follows it, and the paragraph runs on\npast the margin.\n\nA second paragraph that ends a sentence at a line end.  Then it goes on,\nand on, until it too needs to be rewrapped to fit.\n"
    );
}

#[test]
fn reflowing_a_whole_file_keeps_comments_that_fit() {
    let dir = Scratch::new();
    let source = "/* Short lines, broken by hand,\n * which already fit the margin.\n */\nint x;\n";
    let path = dir.write("a.c", source);
    dir.ok(&["reflow", "a.c"]);
    assert_eq!(dir.read("a.c"), source);
    // An explicit target refills even a comment that fits.
    dir.ok(&["reflow", "a.c", "--lines", "1"]);
    assert_eq!(
        dir.read("a.c"),
        "/* Short lines, broken by hand, which already fit the margin.\n */\nint x;\n"
    );
    // A diff of an absolute path names it as git would.
    dir.write("b.c", "// one two\n// three\n");
    let diff = dir.ok(&[
        "reflow",
        path.with_file_name("b.c").to_str().unwrap(),
        "--lines",
        "1",
        "--diff",
    ]);
    assert!(
        diff.starts_with("--- a/") && !diff.starts_with("--- a//"),
        "{diff}"
    );
}

#[test]
fn quoted_mail_rewraps_inside_its_prefix() {
    let dir = Scratch::new();
    dir.write(
        "mail.txt",
        "On Tue, Bob wrote:\n> I think that the proposal is broadly fine but there are a few things that I would want to see changed.\n> In particular the error handling\n> is weak.\n>> Alice wrote: we should never ship code that has not been reviewed by two people.\n\nI agree with this, mostly, though the details matter a great deal here.\n\n-- \nYves\n",
    );
    let check = dir.run(&["check", "mail.txt", "--wrap-width", "60"]);
    assert!(
        String::from_utf8_lossy(&check.stdout).contains(":2: quoted line is 104 columns"),
        "{check:?}"
    );
    dir.ok(&["reflow", "mail.txt", "--lines", "1-$", "--wrap-width", "60"]);
    // Each depth of quoting wraps on its own, and the signature is kept.
    assert_eq!(
        dir.read("mail.txt"),
        "On Tue, Bob wrote:\n> I think that the proposal is broadly fine but there are a\n> few things that I would want to see changed. In particular\n> the error handling is weak.\n>> Alice wrote: we should never ship code that has not been\n>> reviewed by two people.\n\nI agree with this, mostly, though the details matter a great\ndeal here.\n\n-- \nYves\n"
    );
}

#[test]
fn plain_text_keeps_columns_and_version_headers() {
    let dir = Scratch::new();
    dir.write(
        "Changes",
        "0.17    Wed Nov 1 2017\n        Fix a bug with ignored rows in MySQL2, thanks to a contributor who found it.\n\nName:     Value here\nOther:    Another value that is long enough to pass the margin of sixty columns\n",
    );
    dir.ok(&["reflow", "Changes", "--lines", "1-$", "--wrap-width", "60"]);
    assert_eq!(
        dir.read("Changes"),
        "0.17    Wed Nov 1 2017\n        Fix a bug with ignored rows in MySQL2, thanks to a\n        contributor who found it.\n\nName:     Value here\nOther:    Another value that is long enough to pass the margin of sixty columns\n"
    );
}

#[test]
fn plain_text_lettered_items_and_hanging_indents() {
    let dir = Scratch::new();
    dir.write(
        "notes.txt",
        "5. Update the documentation for the new options added last week by the team.\n  a) the --width option\n  b) the --check option which reports what would change without changing anything.\n\nNOTE: a hanging paragraph whose first line has a label and the rest sits\n      under the text that follows the label, and it runs on past the margin.\n",
    );
    dir.ok(&[
        "reflow",
        "notes.txt",
        "--lines",
        "1-$",
        "--wrap-width",
        "60",
    ]);
    assert_eq!(
        dir.read("notes.txt"),
        "5. Update the documentation for the new options added last\n   week by the team.\n  a) the --width option\n  b) the --check option which reports what would change\n     without changing anything.\n\nNOTE: a hanging paragraph whose first line has a label and\n      the rest sits under the text that follows the label,\n      and it runs on past the margin.\n"
    );
}

#[test]
fn plain_text_tabs_reach_column_eight_and_code_stays() {
    let dir = Scratch::new();
    dir.write(
        "Changes",
        "\t- a tab before the marker counts to column eight, so this line is too long.\n\t- one still has to:\n\t    $dbh->do(\"set names utf8\"); $dbh->do(\"set character set utf8 please\");\n",
    );
    dir.ok(&["reflow", "Changes", "--lines", "1-$", "--wrap-width", "60"]);
    assert_eq!(
        dir.read("Changes"),
        "\t- a tab before the marker counts to column eight, so\n          this line is too long.\n\t- one still has to:\n\t    $dbh->do(\"set names utf8\"); $dbh->do(\"set character set utf8 please\");\n"
    );
}

#[test]
fn new_items_continue_a_label_sequence() {
    let dir = Scratch::new();
    dir.write(
        "notes.txt",
        "Plan:\n\n  a) first thing\n  b) second thing\n\nSteps:\n\n(i) one\n(ii) two\n",
    );
    dir.ok(&[
        "edit",
        "notes.txt",
        "--at",
        "item:second",
        "--after",
        "--list-item",
        "third thing",
    ]);
    dir.ok(&[
        "edit",
        "notes.txt",
        "--at",
        "item:two",
        "--after",
        "--list-item",
        "three",
    ]);
    assert_eq!(
        dir.read("notes.txt"),
        "Plan:\n\n  a) first thing\n  b) second thing\n  c) third thing\n\nSteps:\n\n(i) one\n(ii) two\n(iii) three\n"
    );
}

#[test]
fn renumber_numbers_lists_in_turn() {
    let dir = Scratch::new();
    // A marker that grows moves the item's wrapped and nested lines.
    dir.write(
        "list.md",
        "1. a\n1. b\n1. c\n1. d\n1. e\n1. f\n1. g\n1. h\n1. i\n1. j wraps\n   onto here\n   - child\n1.  k with two spaces\n    under\n",
    );
    dir.ok(&["reflow", "list.md", "--renumber"]);
    assert_eq!(
        dir.read("list.md"),
        "1. a\n2. b\n3. c\n4. d\n5. e\n6. f\n7. g\n8. h\n9. i\n10. j wraps\n    onto here\n    - child\n11. k with two spaces\n    under\n"
    );
    // Renumbering goes with the rewrap, and --lines picks the lists.
    dir.write(
        "Changes",
        "List:\n\n1. one\n3. a long item that runs on and on well past the margin of sixty columns so it wraps\n4. four\n\nOther:\n\n7. seven\n9. nine\n",
    );
    dir.ok(&["reflow", "Changes", "--renumber", "--lines", "9-10"]);
    assert!(dir.read("Changes").ends_with("7. seven\n8. nine\n"));
    assert!(dir.read("Changes").contains("3. a long"));
    dir.ok(&["reflow", "Changes", "--renumber", "--wrap-width", "60"]);
    assert_eq!(
        dir.read("Changes"),
        "List:\n\n1. one\n2. a long item that runs on and on well past the margin of\n   sixty columns so it wraps\n3. four\n\nOther:\n\n7. seven\n8. nine\n"
    );
}

#[test]
fn edit_renumber_closes_up_the_list() {
    let dir = Scratch::new();
    dir.write(
        "steps.txt",
        "Steps:\n\n  a) first\n  b) second\n  c) third\n",
    );
    dir.ok(&[
        "edit",
        "steps.txt",
        "--at",
        "item:first",
        "--after",
        "--list-item",
        "inserted",
        "--renumber",
    ]);
    assert_eq!(
        dir.read("steps.txt"),
        "Steps:\n\n  a) first\n  b) inserted\n  c) second\n  d) third\n"
    );
    dir.ok(&[
        "edit",
        "steps.txt",
        "--at",
        "item:inserted",
        "--delete",
        "--renumber",
    ]);
    assert_eq!(
        dir.read("steps.txt"),
        "Steps:\n\n  a) first\n  b) second\n  c) third\n"
    );
    dir.write("steps.c", "// 1. one\n// 3. two\nint x;\n");
    let refused = dir.run(&["reflow", "steps.c", "--renumber"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--renumber works on lists"),
        "{refused:?}"
    );
}

#[test]
fn find_ending_in_a_newline_takes_in_the_line_break() {
    let dir = Scratch::new();
    dir.write(
        "a.c",
        "int f() {\n#ifdef X\n    /* note */\n\n    y();\n}\n",
    );
    let out = dir.run(&[
        "substitute",
        "a.c",
        "--find",
        "#ifdef X\n    /* note */\n",
        "--with",
        "#ifdef X\n    /* note */\n    Z;\n",
    ]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "a.c: 1 replaced\n");
    assert_eq!(
        dir.read("a.c"),
        "int f() {\n#ifdef X\n    /* note */\n    Z;\n\n    y();\n}\n"
    );
    // The next line's indent stays out of the match.
    dir.write("b.c", "/* note */\n    y();\n");
    dir.ok(&[
        "substitute",
        "b.c",
        "--find",
        "/* note */\n",
        "--with",
        "/* note */\nZ;\n",
    ]);
    assert_eq!(dir.read("b.c"), "/* note */\nZ;\n    y();\n");
}

#[test]
fn renumber_works_in_pod() {
    let dir = Scratch::new();
    dir.write(
        "a.pod",
        "=head1 Steps\n\n=over\n\n=item 1.\n\nOne.\n\n=item 3. Three\n\n=item 7\n\nSeven.\n\n=back\n\n=cut\n",
    );
    dir.ok(&["reflow", "a.pod", "--renumber"]);
    assert_eq!(
        dir.read("a.pod"),
        "=head1 Steps\n\n=over\n\n=item 1.\n\nOne.\n\n=item 2. Three\n\n=item 3\n\nSeven.\n\n=back\n\n=cut\n"
    );
}

#[test]
fn promote_and_demote_move_a_whole_section() {
    let dir = Scratch::new();
    dir.write(
        "a.pod",
        "=head1 NAME\n\nFoo\n\n=head2 Steps\n\nText.\n\n=head3 Deep\n\nText.\n\n=head1 OTHER\n\nx\n",
    );
    dir.ok(&["edit", "a.pod", "--at", "head2:Steps", "--promote"]);
    assert_eq!(
        dir.read("a.pod"),
        "=head1 NAME\n\nFoo\n\n=head1 Steps\n\nText.\n\n=head2 Deep\n\nText.\n\n=head1 OTHER\n\nx\n"
    );
    let refused = dir.run(&["edit", "a.pod", "--at", "head1:NAME", "--promote"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("level-1 heading cannot go up"),
        "{refused:?}"
    );
    dir.write(
        "b.md",
        "# Title\n\nSub\n---\n\n## Two\n\n### Three\n\n# Next\n",
    );
    dir.ok(&["edit", "b.md", "--at", "heading:Two", "--promote"]);
    dir.ok(&["edit", "b.md", "--at", "heading:Sub", "--promote"]);
    dir.ok(&["edit", "b.md", "--at", "heading:Next", "--demote"]);
    assert_eq!(
        dir.read("b.md"),
        "# Title\n\nSub\n===\n\n# Two\n\n## Three\n\n## Next\n"
    );
    let refused = dir.run(&[
        "edit",
        "b.md",
        "--at",
        "heading:Sub",
        "--demote",
        "--demote",
    ]);
    assert!(!refused.status.success());
}

#[test]
fn as_code_and_para_convert_pod_paragraphs() {
    let dir = Scratch::new();
    let pod = "=head1 SYNOPSIS\n\nCall C<< $obj->frob(1) >> and B<check> the E<lt>resultE<gt>\nfor X<frob>errors.\n\n  use Foo;\n  my $x = Foo->new(C<1>);\n\n=head1 SEE ALSO\n\nL<Bar>\n";
    dir.write("a.pod", pod);
    // Codes give way to what a formatter shows; the indent follows the
    // file's existing verbatim text.
    dir.ok(&["edit", "a.pod", "--at", "para:Call", "--as", "code"]);
    assert_eq!(
        dir.read("a.pod"),
        "=head1 SYNOPSIS\n\n  Call $obj->frob(1) and check the <result>\n  for errors.\n\n  use Foo;\n  my $x = Foo->new(C<1>);\n\n=head1 SEE ALSO\n\nL<Bar>\n"
    );
    // Back again: wrapped to fit, with C< escaped so it still shows.
    dir.ok(&["edit", "a.pod", "--lines", "3-7", "--as", "para"]);
    assert_eq!(
        dir.read("a.pod"),
        "=head1 SYNOPSIS\n\nCall $obj->frob(1) and check the <result> for errors.\n\nuse Foo; my $x = Foo->new(CE<lt>1>);\n\n=head1 SEE ALSO\n\nL<Bar>\n"
    );
    let refused = dir.run(&["edit", "a.pod", "--at", "para:L<Bar>", "--as", "verbatim"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("L<Bar> is a link"),
        "{refused:?}"
    );
    let refused = dir.run(&["edit", "a.pod", "--at", "heading:SEE", "--as", "para"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("this --as takes code"),
        "{refused:?}"
    );
    // A verbatim line starting with = must not become a command.
    dir.write("b.pod", "=pod\n\n    =head1 x\n\n=cut\n");
    dir.ok(&[
        "edit",
        "b.pod",
        "--at",
        "verbatim:=head1",
        "--as",
        "paragraph",
    ]);
    assert_eq!(dir.read("b.pod"), "=pod\n\nZ<>=head1 x\n\n=cut\n");
    dir.write("c.txt", "Text.\n");
    let refused = dir.run(&["edit", "c.txt", "--lines", "1", "--as", "code"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("work on markdown and POD"),
        "{refused:?}"
    );
}

#[test]
fn as_code_and_para_convert_markdown() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "# T\n\nRun `make test` and **then** check\n*each* result.\n\n- item\n\n  Nested para with ``a ``` tick``.\n\n```perl\nmy $x = $h->{a} * 2;\n- not a list\n\nsnake_case [x]\n```\n",
    );
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "para:Run",
        "--as",
        "code",
        "--code-lang",
        "sh",
    ]);
    dir.ok(&["edit", "a.md", "--at", "para:Nested", "--as", "code"]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n```sh\nRun make test and then check\neach result.\n```\n\n- item\n\n  ````\n  Nested para with a ``` tick.\n  ````\n\n```perl\nmy $x = $h->{a} * 2;\n- not a list\n\nsnake_case [x]\n```\n"
    );
    // Back to text: markup is escaped, blank lines part paragraphs.
    dir.ok(&["edit", "a.md", "--at", "code:my", "--as", "para"]);
    dir.ok(&["edit", "a.md", "--at", "code:Nested", "--as", "para"]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n```sh\nRun make test and then check\neach result.\n```\n\n- item\n\n  Nested para with a \\`\\`\\` tick.\n\nmy $x = $h->{a} \\* 2; \\- not a list\n\nsnake_case \\[x\\]\n"
    );
    dir.write("b.md", "See [docs](x.md).\n");
    let refused = dir.run(&["edit", "b.md", "--at", "para:See", "--as", "code"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("the link to x.md"),
        "{refused:?}"
    );
    let refused = dir.run(&[
        "edit",
        "b.md",
        "--at",
        "para:See",
        "--as",
        "para",
        "--code-lang",
        "x",
    ]);
    assert!(!refused.status.success());
}

#[test]
fn as_bullets_and_numbers_convert_lists() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "* one\n* two\n  more two\n  * nested\n* [ ] three\n\nText.\n\n1) alpha\n2) beta\n   more beta\n",
    );
    dir.ok(&["edit", "a.md", "--at", "list:one", "--as", "numbers"]);
    dir.ok(&["edit", "a.md", "--at", "item:beta", "--as", "bullets"]);
    // Numbers take the file's ) style; bullets its *; nested lists stay.
    assert_eq!(
        dir.read("a.md"),
        "1) one\n2) two\n   more two\n   * nested\n3) [ ] three\n\nText.\n\n* alpha\n* beta\n  more beta\n"
    );
    dir.write(
        "b.pod",
        "=over\n\n=item * one\n\n=item * two\n\n=back\n\n=over\n\n=item foo\n\n=back\n",
    );
    dir.ok(&["edit", "b.pod", "--at", "item:two", "--as", "numbers"]);
    assert_eq!(
        dir.read("b.pod"),
        "=over\n\n=item 1. one\n\n=item 2. two\n\n=back\n\n=over\n\n=item foo\n\n=back\n"
    );
    let refused = dir.run(&["edit", "b.pod", "--at", "item:foo", "--as", "bullets"]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("is a label"),
        "{refused:?}"
    );
    dir.write("c.txt", "Notes:\n\n  a) first\n     wrapped\n  b) second\n");
    dir.ok(&["edit", "c.txt", "--lines", "3", "--as", "bullets"]);
    assert_eq!(
        dir.read("c.txt"),
        "Notes:\n\n  - first\n    wrapped\n  - second\n"
    );
}

#[test]
fn renumber_keeps_a_checkbox() {
    let dir = Scratch::new();
    dir.write("a.md", "1. [ ] one\n3. [x] two\n");
    dir.ok(&["reflow", "a.md", "--renumber"]);
    assert_eq!(dir.read("a.md"), "1. [ ] one\n2. [x] two\n");
}

#[test]
fn table_rows_are_edited_and_lined_up() {
    let dir = Scratch::new();
    let table = "# T\n\n| Option | Meaning | Default |\n|:--|--|--:|\n| --width | wrap width | 72 |\n| --all | every match | off |\n";
    dir.write("a.md", table);
    // A whole-file reflow leaves tables alone; --tables lines them up.
    dir.ok(&["reflow", "a.md"]);
    assert_eq!(dir.read("a.md"), table);
    dir.ok(&["reflow", "a.md", "--tables"]);
    let aligned = "# T\n\n| Option  | Meaning     | Default |\n|:--------|-------------|--------:|\n| --width | wrap width  |      72 |\n| --all   | every match |     off |\n";
    assert_eq!(dir.read("a.md"), aligned);
    // New rows take the table's columns; a short row is filled out.
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "row:--width",
        "--after",
        "--table-row",
        "--long-option,x|y",
    ]);
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "table:Option",
        "--append",
        "--table-rows",
        "a,b,c;d",
    ]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n| Option        | Meaning     | Default |\n|:--------------|-------------|--------:|\n| --width       | wrap width  |      72 |\n| --long-option | x\\|y        |         |\n| --all         | every match |     off |\n| a             | b           |       c |\n| d             |             |         |\n"
    );
    dir.ok(&["edit", "a.md", "--at", "row:--long", "--delete"]);
    dir.ok(&["edit", "a.md", "--at", "row:a", "--delete"]);
    dir.ok(&["edit", "a.md", "--at", "row:d", "--delete"]);
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "row:--all",
        "--move-before",
        "row:--width",
    ]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n| Option  | Meaning     | Default |\n|:--------|-------------|--------:|\n| --all   | every match |     off |\n| --width | wrap width  |      72 |\n"
    );
    let refused = dir.run(&[
        "edit",
        "a.md",
        "--at",
        "row:--all",
        "--after",
        "--table-row",
        "a,b,c,d",
    ]);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("4 cells, but the table has 3"),
        "{refused:?}"
    );
    // A table inside a list keeps its indent.
    dir.write("b.md", "- item\n\n  |a|b|\n  |-|-|\n  |1|2|\n");
    dir.ok(&[
        "edit",
        "b.md",
        "--at",
        "table:a/row:1",
        "--replace",
        "--table-row",
        "x,y",
    ]);
    assert_eq!(
        dir.read("b.md"),
        "- item\n\n  | a   | b   |\n  |-----|-----|\n  | x   | y   |\n"
    );
}

#[test]
fn toc_is_inserted_and_kept_up_to_date() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "# Project\n\n## Contents\n\n## Install\n\n### From `source`\n\n#### Deep\n\n## Usage [beta]\n\n## Install\n",
    );
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "heading:Contents",
        "--append",
        "--toc",
    ]);
    let toc = "# Project\n\n## Contents\n\n<!-- toc 2-3 -->\n\n- [Install](#install)\n  - [From source](#from-source)\n- [Usage \\[beta\\]](#usage-beta)\n- [Install](#install-1)\n\n<!-- /toc -->\n\n## Install\n\n### From `source`\n\n#### Deep\n\n## Usage [beta]\n\n## Install\n";
    assert_eq!(dir.read("a.md"), toc);
    // Any change brings it up to date.
    dir.ok(&[
        "substitute",
        "a.md",
        "--find",
        "## Usage [beta]",
        "--with",
        "## Usage",
    ]);
    assert!(dir.read("a.md").contains("- [Usage](#usage)\n"));
    // A change made by hand is reported, and reflow rebuilds the list.
    let stale = dir.read("a.md").replace("#### Deep", "### Deep");
    dir.write("a.md", &stale);
    let checked = dir.run(&["check", "a.md"]);
    assert!(
        String::from_utf8_lossy(&checked.stdout)
            .contains("a.md:5: the table of contents is out of date"),
        "{checked:?}"
    );
    dir.ok(&["reflow", "a.md"]);
    assert!(dir
        .read("a.md")
        .contains("  - [From source](#from-source)\n  - [Deep](#deep)\n"));
    dir.ok(&["check", "a.md"]);
    // Levels are kept in the marker.
    dir.write(
        "b.md",
        "# A\n\n<!-- toc 1-1 -->\n<!-- /toc -->\n\n# B\n\n## C\n",
    );
    dir.ok(&["reflow", "b.md"]);
    assert_eq!(
        dir.read("b.md"),
        "# A\n\n<!-- toc 1-1 -->\n\n- [B](#b)\n\n<!-- /toc -->\n\n# B\n\n## C\n"
    );
    // Another tool's list is left as it is, by edits and by reflow.
    let foreign = "# T\n\n<!-- toc -->\n- [Hand](#t)\n<!-- tocstop -->\n\n## A\n\nText.\n";
    dir.write("c.md", foreign);
    dir.ok(&[
        "edit",
        "c.md",
        "--at",
        "para:Text",
        "--replace",
        "--text",
        "Text.",
    ]);
    dir.ok(&["reflow", "c.md"]);
    assert_eq!(dir.read("c.md"), foreign);
    // An edit elsewhere that rebuilds a list says so.
    dir.write(
        "d.md",
        "# T\n\n<!-- toc 2-2 -->\n<!-- /toc -->\n\n## A\n\nText.\n",
    );
    let output = dir.run(&[
        "edit",
        "d.md",
        "--at",
        "para:Text",
        "--replace",
        "--text",
        "Other.",
    ]);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("rebuilt the table of contents at line 3"),
        "{output:?}"
    );
    assert!(dir.read("d.md").contains("- [A](#a)\n"));
    let refused = dir.run(&[
        "edit",
        "b.md",
        "--at",
        "heading:A",
        "--append",
        "--toc",
        "--toc-levels",
        "4-2",
    ]);
    assert!(!refused.status.success());
}

#[test]
fn check_reports_broken_markdown_links() {
    let dir = Scratch::new();
    dir.write("b.md", "# There\n");
    dir.write(
        "a.md",
        "# Install\n\n### Deep {#custom}\n\n<a id=\"here\"></a>\n\nSee [a](#install), [b](#custom), [c](#here), [d](b.md#there),\n[e](https://example.com/x#y), [f][ok] and [g][] and [shortcut].\n\nBroken: [h](#nope), [i](b.md#gone), [j](c.md) and [k][undefined].\n\n[ok]: b.md\n[g]: b.md\n[spare]: b.md\n",
    );
    let checked = dir.run(&["check", "a.md"]);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        out,
        "a.md:3: note: the heading skips from level 1 to 3\n\
         a.md:10: [undefined] is not defined; add a [undefined]: definition\n\
         a.md:10: #nope matches no heading or id in this file\n\
         a.md:10: #gone matches no heading or id in b.md\n\
         a.md:10: c.md does not exist\n\
         a.md:14: note: the reference [spare] is never used\n",
        "{checked:?}"
    );
    assert!(!checked.status.success());
    // A link that differs from a heading only in case is noted, in this
    // file and another; notes alone leave the check passing.
    dir.write("c.md", "# Links\n\nSee [x](#Links) and [y](b.md#There).\n");
    let checked = dir.run(&["check", "c.md"]);
    assert_eq!(
        String::from_utf8_lossy(&checked.stdout),
        "c.md:3: note: #Links differs in case from #links in this file\n\
         c.md:3: note: #There differs in case from #there in b.md\n",
        "{checked:?}"
    );
    assert!(checked.status.success(), "{checked:?}");
}

/// The words a documented command is made of, read as a shell would read
/// single quotes.
fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in command.chars() {
        match ch {
            '\'' => {
                quoted = !quoted;
                started = true;
            }
            ' ' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                word.push(ch);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// The commands a task index lists: in the help, each indented line under
/// COMMON TASKS, two to a line where they are set apart; in markdown, each
/// code span of the index table that is a whole command.
fn indexed_commands(source: &str, markdown: bool) -> Vec<String> {
    const COMMANDS: [&str; 14] = [
        "edit ",
        "substitute ",
        "sub ",
        "batch ",
        "check ",
        "reflow ",
        "refresh ",
        "extract ",
        "claim ",
        "done ",
        "add ",
        "note ",
        "release ",
        "log ",
    ];
    let is_command = |text: &str| COMMANDS.iter().any(|name| text.starts_with(name));
    let mut found = Vec::new();
    if markdown {
        let span = regex::Regex::new("`([^`]+)`").unwrap();
        let table = source
            .lines()
            .skip_while(|line| !line.starts_with("| To "))
            .take_while(|line| line.starts_with('|'));
        for line in table {
            for captured in span.captures_iter(line) {
                if is_command(&captured[1]) {
                    found.push(captured[1].to_owned());
                }
            }
        }
    } else {
        let gap = regex::Regex::new(" {3,}").unwrap();
        let section = source
            .lines()
            .skip_while(|line| *line != "COMMON TASKS")
            .skip(1)
            .take_while(|line| !line.starts_with(|ch: char| ch.is_ascii_uppercase()));
        for line in section {
            if let Some(rest) = line.strip_prefix("    ") {
                found.extend(
                    gap.split(rest.trim())
                        .filter(|command| is_command(command))
                        .map(str::to_owned),
                );
            }
        }
    }
    found
}

/// A file holding everything the task indexes name, so each documented
/// command has something to work on.
const TASKS: &str = "\
# Tool

## Install

Install it with cargo, then try the words in it here.

Run make test to check OldName.

```sh
make test
```

## Release

- [ ] Recheck the assets
- [ ] Tag it

## Lists

- First item
- Second item

## Options

| Option | Meaning | Default |
|--------|---------|---------|
| --all  | every   | off     |
| --old  | gone    | x       |

## Contents

## Old

Stale old phrase, see plan A.

## Usage

```perl
use Tool;
```
";

#[test]
fn every_indexed_task_command_runs() {
    let help = include_str!("../src/help/documents.txt");
    let skill = include_str!("../skills/cli-edit-text/SKILL.md");
    let guide = include_str!("../docs/editing.md");
    let from_help = indexed_commands(help, false);
    let from_skill = indexed_commands(skill, true);
    let from_guide = indexed_commands(guide, true);
    assert!(from_help.len() >= 20, "{from_help:?}");
    assert!(from_skill.len() >= 20, "{from_skill:?}");
    // The guide includes the skill's table.
    assert_eq!(from_guide, from_skill);
    for command in from_help.iter().chain(&from_skill) {
        let dir = Scratch::new();
        dir.write("README.md", TASKS);
        dir.write("TODO.md", TASKS);
        fs::create_dir(dir.0.join("t")).expect("create t");
        dir.write(
            "t/basic.t",
            "# ANCHOR: usage\nuse Tool;\n# ANCHOR_END: usage\n",
        );
        let git = |args: &[&str]| {
            let status = Command::new("git")
                .args(args)
                .env("HOME", &dir.0)
                .current_dir(&dir.0)
                .stdout(std::process::Stdio::null())
                .status()
                .expect("run git");
            assert!(status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "README.md", "TODO.md"]);
        let words: Vec<String> = shell_words(command)
            .into_iter()
            .map(|word| {
                if word == "FILE" {
                    "README.md".to_owned()
                } else if word.contains('*') {
                    "TODO.md".to_owned()
                } else {
                    word
                }
            })
            .collect();
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let output = dir.run(&args);
        assert!(
            output.status.success(),
            "the documented command `{command}` failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn renumber_keeps_an_inserted_item() {
    let dir = Scratch::new();
    for (selector, action, content, expected) in [
        (
            "item:two",
            "--after",
            "ins",
            "1. one\n2. two\n3. ins\n4. three\n",
        ),
        (
            "item:two",
            "--before",
            "ins",
            "1. one\n2. ins\n3. two\n4. three\n",
        ),
        (
            "item:one",
            "--before",
            "ins",
            "1. ins\n2. one\n3. two\n4. three\n",
        ),
        (
            "item:three",
            "--after",
            "ins",
            "1. one\n2. two\n3. three\n4. ins\n",
        ),
    ] {
        dir.write("a.md", "1. one\n2. two\n3. three\n");
        dir.ok(&[
            "edit",
            "a.md",
            "--at",
            selector,
            action,
            "--list-item",
            content,
            "--renumber",
        ]);
        assert_eq!(dir.read("a.md"), expected, "{selector} {action}");
    }
    dir.write("b.txt", "Steps:\n\n  a) one\n  b) two\n  c) three\n");
    dir.ok(&[
        "edit",
        "b.txt",
        "--at",
        "item:two",
        "--after",
        "--list-item",
        "ins",
        "--renumber",
    ]);
    assert_eq!(
        dir.read("b.txt"),
        "Steps:\n\n  a) one\n  b) two\n  c) ins\n  d) three\n"
    );
    dir.write("c.pod", "=over\n\n=item 1. one\n\n=item 2. two\n\n=back\n");
    dir.ok(&[
        "edit",
        "c.pod",
        "--at",
        "item:one",
        "--after",
        "--list-item",
        "ins",
        "--renumber",
    ]);
    assert_eq!(
        dir.read("c.pod"),
        "=over\n\n=item 1. one\n\n=item 2.\n\nins\n\n=item 3. two\n\n=back\n"
    );
}

#[test]
fn edits_on_a_large_file_stay_fast() {
    // Line numbers were once found by counting from the start of the file
    // for every block, so a write to a file of thousands of blocks took
    // seconds. This file took over a minute that way in a debug build.
    let dir = Scratch::new();
    let mut src = String::from("# Big\n\n| a | b |\n|---|---|\n");
    for row in 0..2000 {
        src.push_str(&format!("| r{row} | v{row} |\n"));
    }
    for section in 0..1000 {
        src.push_str(&format!("\n## Section {section}\n\nText {section}.\n\n"));
        for item in 0..5 {
            src.push_str(&format!("- item {section}.{item}\n"));
        }
    }
    dir.write("big.md", &src);
    let started = std::time::Instant::now();
    dir.ok(&["edit", "big.md", "--lines", "5", "--delete"]);
    dir.ok(&[
        "edit",
        "big.md",
        "--at",
        "row:r1000",
        "--after",
        "--table-row",
        "x,y",
    ]);
    dir.ok(&["check", "big.md"]);
    let took = started.elapsed();
    assert!(took.as_secs() < 20, "three commands took {took:?}");
}

#[test]
fn selectors_prefer_an_exact_match() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "# Section 5\n\nfive\n\n# Section 50\n\nfifty\n\n- 2024 notes\n- second\n",
    );
    assert!(dir
        .ok(&["edit", "a.md", "--at", "heading:Section 5", "--show"])
        .contains("five"));
    // Quoted text is text, not a position.
    assert_eq!(
        dir.ok(&["edit", "a.md", "--at", "item:\"2024\"", "--show"]),
        "- 2024 notes\n"
    );
    assert_eq!(
        dir.ok(&["edit", "a.md", "--at", "item:2", "--show"]),
        "- second\n"
    );
    let refused = dir.fails(&["edit", "a.md", "--at", "code:x", "--show"]);
    assert!(
        refused.contains("there are no code blocks here"),
        "{refused}"
    );
}

#[test]
fn renumber_keeps_where_a_list_starts() {
    let dir = Scratch::new();
    dir.write("a.md", "1. one\n2. two\n3. three\n");
    dir.ok(&["edit", "a.md", "--at", "item:one", "--delete", "--renumber"]);
    assert_eq!(dir.read("a.md"), "1. two\n2. three\n");
    dir.write("a.md", "1. one\n2. two\n3. three\n");
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "item:one",
        "--move-after",
        "item:three",
        "--renumber",
    ]);
    assert_eq!(dir.read("a.md"), "1. two\n2. three\n3. one\n");
    // A list that starts elsewhere keeps its start.
    dir.write("b.md", "5. five\n6. six\n7. seven\n");
    dir.ok(&[
        "edit",
        "b.md",
        "--at",
        "item:five",
        "--delete",
        "--renumber",
    ]);
    assert_eq!(dir.read("b.md"), "5. six\n6. seven\n");
    dir.write("c.txt", "Steps:\n\n  a) one\n  b) two\n  c) three\n");
    dir.ok(&[
        "edit",
        "c.txt",
        "--at",
        "item:one",
        "--delete",
        "--renumber",
    ]);
    assert_eq!(dir.read("c.txt"), "Steps:\n\n  a) two\n  b) three\n");
    // A labelled POD item among numbered ones is left alone.
    dir.write(
        "d.pod",
        "=over\n\n=item 1. one\n\n=item 3. three\n\n=item Note\n\n=back\n",
    );
    dir.ok(&["reflow", "d.pod", "--renumber"]);
    assert_eq!(
        dir.read("d.pod"),
        "=over\n\n=item 1. one\n\n=item 2. three\n\n=item Note\n\n=back\n"
    );
}

#[test]
fn as_numbers_keeps_a_list_apart_from_its_neighbour() {
    let dir = Scratch::new();
    dir.write("a.md", "- a\n- b\n\n1. one\n2. two\n");
    dir.ok(&["edit", "a.md", "--at", "item:a", "--as", "numbers"]);
    assert_eq!(dir.read("a.md"), "1) a\n2) b\n\n1. one\n2. two\n");
    dir.ok(&["check", "a.md"]);
    dir.write("b.md", "1. one\n2. two\n\n- a\n- b\n");
    dir.ok(&["edit", "b.md", "--at", "item:one", "--as", "bullets"]);
    assert_eq!(dir.read("b.md"), "* one\n* two\n\n- a\n- b\n");
    // With text between them, the lists are apart already.
    dir.write("c.md", "- a\n\nText.\n\n1. one\n");
    dir.ok(&["edit", "c.md", "--at", "item:a", "--as", "numbers"]);
    assert_eq!(dir.read("c.md"), "1. a\n\nText.\n\n1. one\n");
}

#[test]
fn table_row_cells_take_escaped_commas() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "| Size | Note |\n|------|------|\n| 1    | one  |\n",
    );
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "table:Size",
        "--append",
        "--table-rows",
        r"1\,000,a\; b;2,c",
    ]);
    assert_eq!(
        dir.read("a.md"),
        "| Size  | Note |\n|-------|------|\n| 1     | one  |\n| 1,000 | a; b |\n| 2     | c    |\n"
    );
}

#[test]
fn lines_zero_adds_to_the_start_or_an_empty_file() {
    let dir = Scratch::new();
    for name in ["e.md", "e.txt", "e.pod"] {
        dir.write(name, "");
        dir.ok(&["edit", name, "--lines", "0", "--after", "--line", "first"]);
        assert_eq!(dir.read(name), "first\n", "{name}");
    }
    dir.write("e.md", "");
    dir.ok(&[
        "edit", "e.md", "--lines", "0", "--after", "--text", "Hello.",
    ]);
    assert_eq!(dir.read("e.md"), "Hello.\n");
    dir.write("a.md", "two\n");
    dir.ok(&["edit", "a.md", "--lines", "0", "--after", "--line", "one"]);
    assert_eq!(dir.read("a.md"), "one\ntwo\n");
    let refused = dir.fails(&["edit", "a.md", "--lines", "0", "--before", "--line", "x"]);
    assert!(refused.contains("takes only --after"), "{refused}");
    dir.write("e.md", "");
    let refused = dir.fails(&["edit", "e.md", "--lines", "1", "--before", "--line", "x"]);
    assert!(refused.contains("--lines 0 --after"), "{refused}");
}

#[test]
fn substitute_lists_each_matching_line_once() {
    let dir = Scratch::new();
    dir.write("s.txt", "a x x\nb\nc x\n");
    let refused = dir.fails(&["substitute", "s.txt", "--find", "x", "--with", "y"]);
    assert!(
        refused.contains("matches 3 times, not 1")
            && refused.contains("\n  line 1 (2 matches): a x x\n  line 3: c x"),
        "{refused}"
    );
}

#[test]
fn an_odd_label_leaves_a_lettered_list_lettered() {
    let dir = Scratch::new();
    dir.write(
        "m.txt",
        "Steps:\n\n  a) first\n  b) second\n  (iv) odd one\n  c) third\n",
    );
    dir.ok(&[
        "edit",
        "m.txt",
        "--at",
        "item:second",
        "--after",
        "--list-item",
        "inserted",
    ]);
    assert_eq!(
        dir.read("m.txt"),
        "Steps:\n\n  a) first\n  b) second\n  c) inserted\n  (iv) odd one\n  c) third\n"
    );
}

#[test]
fn an_insert_that_breaks_the_numbering_says_so() {
    let dir = Scratch::new();
    dir.write("a.md", "1. one\n2. two\n3. three\n");
    let output = dir.run(&[
        "edit",
        "a.md",
        "--at",
        "item:two",
        "--after",
        "--list-item",
        "ins",
    ]);
    assert!(output.status.success());
    assert_eq!(dir.read("a.md"), "1. one\n2. two\n3. ins\n3. three\n");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("add --renumber"),
        "{output:?}"
    );
    // Adding at the end keeps the numbers in turn, so nothing is said.
    dir.write("a.md", "1. one\n2. two\n3. three\n");
    let output = dir.run(&[
        "edit",
        "a.md",
        "--at",
        "item:three",
        "--after",
        "--list-item",
        "four",
    ]);
    assert!(output.stderr.is_empty(), "{output:?}");
    dir.write("b.md", "- a\n- b\n");
    let output = dir.run(&[
        "edit",
        "b.md",
        "--at",
        "item:a",
        "--after",
        "--list-item",
        "x",
    ]);
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn each_command_has_its_own_help() {
    let dir = Scratch::new();
    let whole = dir.ok(&["edit", "--help"]);
    for section in [
        "COMMON TASKS\n",
        "FORMATS\n",
        "SELECTORS\n",
        "EDIT\n",
        "BATCH\n",
        "OPTIONS\n",
    ] {
        assert!(whole.contains(section), "edit --help lacks {section}");
    }
    for (command, has, lacks) in [
        ("substitute", "SUBSTITUTE\n", "\nEDIT\n"),
        ("sub", "\nSUB\n", "\nBATCH\n"),
        ("batch", "BATCH\n", "\nSUBSTITUTE\n"),
        ("check", "CHECK\n", "\nREFLOW\n"),
        ("reflow", "SELECTORS\n", "\nCHECK\n"),
    ] {
        let help = dir.ok(&[command, "--help"]);
        assert!(help.contains(has), "{command} --help lacks {has}");
        assert!(!help.contains(lacks), "{command} --help has {lacks}");
        assert!(help.contains("OPTIONS\n") && help.contains("cli-compose-text edit --help"));
        assert!(
            help.len() < whole.len() / 2,
            "{command} --help is most of the guide"
        );
    }
}

#[test]
fn crlf_files_keep_their_line_endings_through_every_pass() {
    let dir = Scratch::new();
    let lf = "# T\n\n<!-- toc 2-2 -->\n<!-- /toc -->\n\n## A\n\nRun make.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n1. one\n2. two\n";
    dir.write("a.md", &lf.replace('\n', "\r\n"));
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "item:one",
        "--after",
        "--list-item",
        "ins",
        "--renumber",
    ]);
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "row:1",
        "--after",
        "--table-row",
        "long cell,x",
    ]);
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "para:Run make",
        "--as",
        "code",
        "--code-lang",
        "sh",
    ]);
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "heading:A",
        "--after",
        "--heading",
        "2:B",
    ]);
    let out = dir.read("a.md");
    assert!(
        !out.replace("\r\n", "").contains('\n'),
        "a bare LF crept in: {out:?}"
    );
    assert_eq!(
        out.replace("\r\n", "\n"),
        "# T\n\n<!-- toc 2-2 -->\n\n- [A](#a)\n- [B](#b)\n\n<!-- /toc -->\n\n## A\n\n```sh\nRun make.\n```\n\n| a         | b   |\n|-----------|-----|\n| 1         | 2   |\n| long cell | x   |\n\n1. one\n2. ins\n3. two\n\n## B\n"
    );
}

#[test]
fn renumbering_tables_and_contents_follow_one_edit_together() {
    // One write runs the edit, then --renumber, then table alignment, then
    // the table of contents, each on the text the one before produced.
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "# T\n\n<!-- toc 2-2 -->\n<!-- /toc -->\n\n## A\n\n1. one\n2. two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
    );
    dir.ok(&[
        "batch",
        "a.md",
        "edit",
        "--at",
        "item:one",
        "--before",
        "--list-item",
        "zero",
        "--renumber",
        "--then",
        "edit",
        "--at",
        "row:1",
        "--replace",
        "--table-row",
        "wide cell,2",
        "--then",
        "edit",
        "--at",
        "heading:A",
        "--replace",
        "--text",
        "Renamed",
    ]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n<!-- toc 2-2 -->\n\n- [Renamed](#renamed)\n\n<!-- /toc -->\n\n## Renamed\n\n1. zero\n2. one\n3. two\n\n| a         | b   |\n|-----------|-----|\n| wide cell | 2   |\n"
    );
}

/// A repository with a test file holding a marked region, and a document
/// in a subdirectory.
fn include_repo() -> Scratch {
    let dir = Scratch::new();
    for sub in [".git", "t", "docs"] {
        fs::create_dir(dir.0.join(sub)).expect("create directory");
    }
    dir.write(
        "t/basic.t",
        "use Test::More;\nsub example {\n    # ANCHOR: synopsis\n    my $doc = Doc->new;\n\n    $doc->save;\n    # ANCHOR_END: synopsis\n}\ndone_testing;\n",
    );
    dir.write(
        "docs/README.md",
        "# Doc\n\n## Contents\n\n<!-- toc 2-2 -->\n<!-- /toc -->\n\n## Synopsis\n\nIntro.\n\n## Other\n\nText.\n",
    );
    dir
}

#[test]
fn include_regions_are_inserted_checked_and_refreshed() {
    let dir = include_repo();
    dir.ok(&[
        "edit",
        "docs/README.md",
        "--at",
        "heading:Synopsis",
        "--append",
        "--include",
        "../t/basic.t#synopsis",
    ]);
    let region = "<!-- include ../t/basic.t#synopsis -->\n\n```perl\nmy $doc = Doc->new;\n\n$doc->save;\n```\n\n<!-- /include -->\n";
    assert_eq!(
        dir.read("docs/README.md"),
        format!("# Doc\n\n## Contents\n\n<!-- toc 2-2 -->\n\n- [Synopsis](#synopsis)\n- [Other](#other)\n\n<!-- /toc -->\n\n## Synopsis\n\nIntro.\n\n{region}\n## Other\n\nText.\n")
    );
    dir.ok(&["check", "docs/README.md"]);

    // An unrelated edit does not read the included file again.
    let source = dir.read("t/basic.t").replace("save", "store");
    dir.write("t/basic.t", &source);
    dir.ok(&[
        "edit",
        "docs/README.md",
        "--at",
        "para:Text",
        "--replace",
        "--text",
        "More.",
    ]);
    assert!(dir.read("docs/README.md").contains("$doc->save;\n"));
    let checked = dir.run(&["check", "docs/README.md"]);
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&checked.stdout),
        "docs/README.md:16: the include is out of date; cli-compose-text refresh updates it\n"
    );

    // refresh --diff shows the change without writing or reporting it.
    let shown = dir.run(&["refresh", "docs/README.md", "--diff"]);
    assert!(shown.status.success());
    assert!(String::from_utf8_lossy(&shown.stdout).contains("-$doc->save;\n+$doc->store;\n"));
    assert!(shown.stderr.is_empty(), "{shown:?}");
    assert!(dir.read("docs/README.md").contains("$doc->save;\n"));

    let refreshed = dir.run(&["refresh", "docs/README.md"]);
    assert!(refreshed.status.success());
    assert_eq!(
        String::from_utf8_lossy(&refreshed.stderr),
        "docs/README.md: 1 region refreshed\n"
    );
    assert!(dir.read("docs/README.md").contains("$doc->store;\n"));
    dir.ok(&["check", "docs/README.md"]);
    // Nothing left to do: no note, no write.
    let again = dir.run(&["refresh", "docs/README.md"]);
    assert!(
        again.status.success() && again.stderr.is_empty(),
        "{again:?}"
    );

    // refresh rebuilds a table of contents edited by hand too.
    let stale = dir
        .read("docs/README.md")
        .replace("- [Other](#other)\n", "");
    dir.write("docs/README.md", &stale);
    dir.ok(&["refresh", "docs/README.md"]);
    assert!(dir.read("docs/README.md").contains("- [Other](#other)\n"));
}

#[test]
fn include_refuses_unsafe_or_broken_specs() {
    let dir = include_repo();
    let base = dir.read("docs/README.md");
    let include = |spec: &str| {
        dir.fails(&[
            "edit",
            "docs/README.md",
            "--at",
            "heading:Other",
            "--append",
            "--include",
            spec,
        ])
    };
    assert!(include("/etc/passwd").contains("is an absolute path"));
    // The repository bounds what may be included, symlinks resolved.
    let outside = dir.0.parent().unwrap().join(format!(
        "cli-compose-text-outside-{}.txt",
        std::process::id()
    ));
    fs::write(&outside, "secret\n").unwrap();
    let escape = format!("../../{}", outside.file_name().unwrap().to_str().unwrap());
    assert!(include(&escape).contains("outside the document's repository"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, dir.0.join("docs/link.txt")).unwrap();
        assert!(include("link.txt").contains("outside the document's repository"));
    }
    fs::remove_file(&outside).unwrap();
    assert!(include("../t/basic.t#nope").contains("../t/basic.t has no ANCHOR: nope line"));
    assert!(include("../t/missing.t").contains("could not read ../t/missing.t"));
    assert!(include("../t/basic.t raw lang=perl").contains("raw or has a language, not both"));
    assert!(include("../t/basic.t fenced").contains("unknown include option 'fenced'"));
    // Markers inside a raw copy would end its region early.
    dir.write(
        "docs/part.md",
        "Text.\n\n<!-- include x.md -->\n<!-- /include -->\n",
    );
    assert!(include("part.md").contains("holds include or table of contents markers"));
    assert!(dir
        .fails(&[
            "edit",
            "docs/README.md",
            "--at",
            "heading:Other",
            "--append",
            "--include",
            "part.md",
            "--text",
            "x",
        ])
        .contains("--include is content on its own"));
    dir.write("notes.txt", "Notes.\n");
    assert!(dir
        .fails(&[
            "edit",
            "notes.txt",
            "--lines",
            "1",
            "--after",
            "--include",
            "t/basic.t"
        ])
        .contains("--include works on markdown"));
    assert!(dir
        .fails(&["refresh", "notes.txt"])
        .contains("refresh works on markdown"));
    assert_eq!(dir.read("docs/README.md"), base);

    // check reports a region whose file has gone, and refresh refuses to
    // write anything while one does, in any of its files.
    dir.ok(&[
        "edit",
        "docs/README.md",
        "--at",
        "heading:Synopsis",
        "--append",
        "--include",
        "../t/basic.t#synopsis",
    ]);
    dir.write(
        "docs/other.md",
        "# Other\n\n<!-- toc 1-1 -->\n<!-- /toc -->\n",
    );
    fs::remove_file(dir.0.join("t/basic.t")).unwrap();
    let checked = dir.run(&["check", "docs/README.md"]);
    assert_eq!(checked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&checked.stdout)
        .starts_with("docs/README.md:16: include: could not read ../t/basic.t"));
    let other = dir.read("docs/other.md");
    assert!(dir
        .fails(&["refresh", "docs/other.md", "docs/README.md"])
        .contains("docs/README.md:16: could not read ../t/basic.t"));
    assert_eq!(dir.read("docs/other.md"), other);
}

#[test]
fn include_fences_raw_text_and_batches() {
    let dir = include_repo();
    // The fence outgrows any run of backticks in the text, and lang= names
    // the language.
    dir.write("t/fence.txt", "a\n```\nb\n````\n");
    dir.ok(&[
        "edit",
        "docs/README.md",
        "--lines",
        "1",
        "--after",
        "--include",
        "../t/fence.txt lang=text",
    ]);
    assert!(dir.read("docs/README.md").starts_with(
        "# Doc\n\n<!-- include ../t/fence.txt lang=text -->\n\n`````text\na\n```\nb\n````\n`````\n\n<!-- /include -->\n\n## Contents"
    ));
    // Markdown is copied raw, and a batch step may include.
    dir.write("docs/part.md", "Shared **text**.\n\n- one\n");
    dir.ok(&[
        "batch",
        "docs/README.md",
        "edit",
        "--at",
        "heading:Other",
        "--append",
        "--include",
        "part.md",
        "--then",
        "edit",
        "--at",
        "para:Intro",
        "--replace",
        "--text",
        "Start.",
    ]);
    let doc = dir.read("docs/README.md");
    assert!(doc.contains("Start.\n"));
    assert!(doc.ends_with(
        "## Other\n\nText.\n\n<!-- include part.md -->\n\nShared **text**.\n\n- one\n\n<!-- /include -->\n"
    ));
    dir.ok(&["check", "docs/README.md"]);
    // Two regions in one file are refreshed together.
    dir.write("t/fence.txt", "c\n");
    dir.write("docs/part.md", "Changed.\n");
    let refreshed = dir.run(&["refresh", "docs/README.md"]);
    assert_eq!(
        String::from_utf8_lossy(&refreshed.stderr),
        "docs/README.md: 2 regions refreshed\n"
    );
    let doc = dir.read("docs/README.md");
    assert!(doc.contains("```text\nc\n```\n"));
    assert!(doc.contains("<!-- include part.md -->\n\nChanged.\n\n<!-- /include -->\n"));
}

const EXAMPLES: &str = "\
# Examples

Run it:

```perl,ignore
print \"hi\\n\";
```

## Shell

- In a list:

  ```sh
  make test
  ```

Indented:

    plain code

```Perl
1;
```
";

#[test]
fn extract_prints_code_blocks() {
    let dir = Scratch::new();
    dir.write("a.md", EXAMPLES);
    assert_eq!(
        dir.ok(&["extract", "a.md"]),
        "print \"hi\\n\";\n\nmake test\n\nplain code\n\n1;\n"
    );
    assert_eq!(
        dir.ok(&["extract", "a.md", "--lang", "perl"]),
        "print \"hi\\n\";\n\n1;\n"
    );
    assert_eq!(
        dir.ok(&["extract", "a.md", "--at", "heading:Shell", "--json"]),
        "[\n  {\"file\": \"a.md\", \"line\": 14, \"lang\": \"sh\", \"info\": \"sh\", \"text\": \"make test\\n\"},\n  {\"file\": \"a.md\", \"line\": 19, \"lang\": null, \"info\": \"\", \"text\": \"plain code\\n\"},\n  {\"file\": \"a.md\", \"line\": 22, \"lang\": \"Perl\", \"info\": \"Perl\", \"text\": \"1;\\n\"}\n]\n"
    );
    let json = dir.ok(&["extract", "--json", "a.md", "--lang", "perl"]);
    assert!(json.contains("\"line\": 6, \"lang\": \"perl\", \"info\": \"perl,ignore\""));
    // Nothing found is status 1, as with grep.
    let none = dir.run(&["extract", "a.md", "--lang", "python", "--json"]);
    assert_eq!(none.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&none.stdout), "[]\n");
    assert!(String::from_utf8_lossy(&none.stderr).contains("no code blocks found"));
    dir.write("notes.txt", "Notes.\n");
    assert!(dir
        .fails(&["extract", "notes.txt"])
        .contains("extract works on markdown and POD"));
    assert!(dir
        .fails(&["extract", "a.md", "notes.txt", "--at", "heading:Shell"])
        .contains("--at takes a single file"));
}

#[test]
fn extract_joins_pod_verbatim_runs() {
    let dir = Scratch::new();
    dir.write(
        "Mod.pm",
        "package Mod;\n1;\n__END__\n\n=head1 SYNOPSIS\n\n    use Mod;\n    my $m = Mod->new;\n\n      $m->run;\n\n=head1 METHODS\n\n=over 4\n\n=item new\n\n        Mod->new(x => 1);\n\n=back\n\n=cut\n",
    );
    dir.write("b.md", "```perl\n2;\n```\n");
    assert_eq!(
        dir.ok(&["extract", "Mod.pm"]),
        "use Mod;\nmy $m = Mod->new;\n\n  $m->run;\n\nMod->new(x => 1);\n"
    );
    let json = dir.ok(&["extract", "Mod.pm", "--json", "--at", "head1:METHODS"]);
    assert_eq!(
        json,
        "[\n  {\"file\": \"Mod.pm\", \"line\": 18, \"lang\": null, \"info\": \"\", \"text\": \"Mod->new(x => 1);\\n\"}\n]\n"
    );
    // --lang passes over POD's unlabelled code in a mixed list of files.
    assert_eq!(
        dir.ok(&["extract", "--lang", "perl", "Mod.pm", "b.md"]),
        "2;\n"
    );
}

#[test]
fn refresh_and_extract_have_their_own_help() {
    let dir = Scratch::new();
    let refresh = dir.ok(&["refresh", "--help"]);
    assert!(refresh.contains("REFRESH\n") && !refresh.contains("\nSUBSTITUTE\n"));
    let extract = dir.ok(&["extract", "--help"]);
    assert!(extract.contains("EXTRACT\n") && extract.contains("SELECTORS\n"));
}

#[test]
fn markers_shown_as_code_are_left_alone() {
    let dir = include_repo();
    let doc = "# D\n\nAn example:\n\n    <!-- toc 2-3 -->\n    <!-- /toc -->\n\n    <!-- include ../t/basic.t -->\n    <!-- /include -->\n\n## A\n\nText.\n";
    dir.write("docs/x.md", doc);
    dir.ok(&["refresh", "docs/x.md"]);
    assert_eq!(dir.read("docs/x.md"), doc);
    dir.ok(&["check", "docs/x.md"]);
    dir.ok(&[
        "substitute",
        "docs/x.md",
        "--find",
        "Text.",
        "--with",
        "More.",
    ]);
    assert_eq!(dir.read("docs/x.md"), doc.replace("Text.", "More."));
}

#[test]
fn replacing_a_heading_with_a_region_needs_subtree() {
    let dir = include_repo();
    let doc = "# D\n\n## X\n\nBody.\n\n### Y\n\nMore.\n";
    dir.write("docs/x.md", doc);
    for content in [&["--toc"][..], &["--include", "../t/basic.t"][..]] {
        let mut args = vec!["edit", "docs/x.md", "--at", "heading:X", "--replace"];
        args.extend(content);
        let error = dir.fails(&args);
        assert!(error.contains("add --subtree"), "{error}");
        assert_eq!(dir.read("docs/x.md"), doc);
        args.extend(["--subtree", "--stdout"]);
        assert!(!dir.ok(&args).contains("Body."));
    }
}

#[test]
fn an_include_in_a_list_item_keeps_its_indent() {
    let dir = include_repo();
    dir.write(
        "docs/x.md",
        "- one\n\n  <!-- include ../t/basic.t#synopsis -->\n  <!-- /include -->\n\n- two\n",
    );
    dir.ok(&["refresh", "docs/x.md"]);
    assert_eq!(
        dir.read("docs/x.md"),
        "- one\n\n  <!-- include ../t/basic.t#synopsis -->\n\n  ```perl\n  my $doc = Doc->new;\n\n  $doc->save;\n  ```\n\n  <!-- /include -->\n\n- two\n"
    );
    dir.ok(&["check", "docs/x.md"]);
    let again = dir.run(&["refresh", "docs/x.md"]);
    assert!(
        again.status.success() && again.stderr.is_empty(),
        "{again:?}"
    );
}

#[test]
fn include_markers_without_a_partner_are_noted() {
    let dir = include_repo();
    let doc = "<!-- include a.md -->\n\nText.\n\n<!-- include ../t/basic.t#synopsis -->\n<!-- /include -->\n\n<!-- /include -->\n";
    dir.write("docs/x.md", doc);
    let refreshed = dir.run(&["refresh", "docs/x.md"]);
    assert!(refreshed.status.success());
    assert_eq!(
        String::from_utf8_lossy(&refreshed.stderr),
        "cli-compose-text: docs/x.md:1: ignored an include marker with no partner\ncli-compose-text: docs/x.md:8: ignored an include marker with no partner\ndocs/x.md: 1 region refreshed\n"
    );
    assert!(dir
        .ok(&["check", "docs/x.md"])
        .contains("docs/x.md:1: note: an include marker with no partner is ignored\n"));
    assert!(dir
        .fails(&[
            "edit",
            "docs/x.md",
            "--lines",
            "1",
            "--before",
            "--include",
            "a-->b"
        ])
        .contains("cannot hold -->"));
}

#[test]
fn copied_text_is_not_rewrapped_or_lined_up() {
    let dir = include_repo();
    let long = "word ".repeat(40).trim_end().to_owned();
    dir.write("docs/part.md", &format!("{long}\n\n|a|b|\n|-|-|\n|c|d|\n"));
    dir.write(
        "docs/x.md",
        &format!("{long}\n\n<!-- include part.md -->\n<!-- /include -->\n"),
    );
    dir.ok(&["refresh", "docs/x.md"]);
    dir.ok(&["reflow", "docs/x.md", "--tables"]);
    let doc = dir.read("docs/x.md");
    assert!(!doc.starts_with(&long), "{doc}");
    assert!(
        doc.contains(&format!("\n{long}\n\n|a|b|\n|-|-|\n|c|d|\n")),
        "{doc}"
    );
    assert_eq!(dir.ok(&["check", "docs/x.md"]), "");
}

#[cfg(unix)]
#[test]
fn an_include_is_found_from_where_a_linked_document_is_stored() {
    let dir = include_repo();
    dir.write(
        "docs/x.md",
        "<!-- include ../t/basic.t#synopsis -->\n<!-- /include -->\n",
    );
    fs::create_dir_all(dir.0.join("a/b")).unwrap();
    std::os::unix::fs::symlink("../../docs/x.md", dir.0.join("a/b/x.md")).unwrap();
    dir.ok(&["refresh", "a/b/x.md"]);
    assert!(dir.read("docs/x.md").contains("$doc->save;"));
}

#[test]
fn regions_start_an_empty_file_or_the_first_line() {
    let dir = include_repo();
    let region = "<!-- include ../t/basic.t#synopsis -->\n\n```perl\nmy $doc = Doc->new;\n\n$doc->save;\n```\n\n<!-- /include -->\n";
    for (before, after) in [
        ("", region.to_owned()),
        ("# D\n", format!("{region}\n# D\n")),
    ] {
        dir.write("docs/x.md", before);
        dir.ok(&[
            "edit",
            "docs/x.md",
            "--lines",
            "0",
            "--after",
            "--include",
            "../t/basic.t#synopsis",
        ]);
        assert_eq!(dir.read("docs/x.md"), after);
    }
}

#[test]
fn extract_reads_a_pandoc_language() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "```{.perl .numberLines}\n1;\n```\n\n```{.sh}\nls\n```\n",
    );
    assert_eq!(dir.ok(&["extract", "a.md", "--lang", "perl"]), "1;\n");
    assert_eq!(dir.ok(&["extract", "a.md", "--lang", "sh"]), "ls\n");
}

/// The repository's own documents pass their own check, so contents lists,
/// links and the task table copied from the skill stay right.
#[test]
fn the_documentation_passes_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("README.md")];
    for entry in fs::read_dir(root.join("docs")).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_some_and(|extension| extension == "md") {
            files.push(file);
        }
    }
    for entry in fs::read_dir(root.join("skills")).unwrap() {
        files.push(entry.unwrap().path().join("SKILL.md"));
    }
    assert!(files.len() >= 9, "{files:?}");
    let dir = Scratch::new();
    for file in &files {
        let checked = dir.run(&["check", "--wrap-width", "0", path(file)]);
        assert!(
            checked.status.success() && checked.stdout.is_empty(),
            "{}{}",
            String::from_utf8_lossy(&checked.stdout),
            String::from_utf8_lossy(&checked.stderr)
        );
    }
}

/// Every option a skill names is one the help describes.
#[test]
fn skills_name_only_real_options() {
    let help = [
        include_str!("../src/help/documents.txt"),
        include_str!("../src/help/formats.txt"),
        include_str!("../src/help/long.txt"),
    ]
    .concat();
    let option = regex::Regex::new("--[a-z][a-z-]*").unwrap();
    for skill in [
        include_str!("../skills/git-compose-commit/SKILL.md"),
        include_str!("../skills/cli-compose-text/SKILL.md"),
        include_str!("../skills/cli-edit-text/SKILL.md"),
    ] {
        for found in option.find_iter(skill) {
            let name = found.as_str().trim_end_matches('-');
            // Git's own, and the numbered footers.
            if matches!(name, "--amend" | "--file") {
                continue;
            }
            assert!(help.contains(name), "{name}");
        }
    }
}

#[test]
fn check_notes_text_that_will_not_show() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        "# T\n\nBetween <!-- toc 2-3 --> and here.\n\nRun tool <file> with a<br>break, <b>bold</b> and `<name>`.\n\nSee <https://example.com>.\n\n<!-- a comment alone -->\n",
    );
    assert_eq!(
        dir.ok(&["check", "a.md"]),
        "a.md:3: note: an HTML comment does not show; put it in backticks to show it\na.md:5: note: a tag that is not HTML does not show; put it in backticks to show it\n"
    );
}

#[test]
fn unknown_help_topics_list_the_tools_own() {
    let dir = Scratch::new();
    let error = dir.fails(&["--help=nope"]);
    assert!(
        error.contains("formats") && error.contains("documents"),
        "{error}"
    );
    let tables = dir.ok(&["--help=tables"]);
    assert!(tables.contains("cli-compose-text - tables"), "{tables}");
    assert!(dir.ok(&["--help"]).contains("flowcharts, visuals"));
}

#[test]
fn check_reports_a_code_block_never_closed() {
    let dir = Scratch::new();
    dir.write(
        "ok.md",
        "```\na\n```\n\n> ~~~sh\n> b\n> ~~~~\n\n- c\n\n  ```\n  d\n  ```\n\n```\n```\n",
    );
    assert_eq!(dir.ok(&["check", "ok.md"]), "");
    dir.write("bad.md", "# T\n\n````text\n```sh\na\n```\n\n## Lost\n");
    let checked = dir.run(&["check", "bad.md"]);
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&checked.stdout),
        "bad.md:3: the code block starting here is never closed\n"
    );
    dir.write("alone.md", "```");
    assert!(!dir.run(&["check", "alone.md"]).status.success());
}

#[test]
fn batch_keeps_an_insertion_beside_a_deletion() {
    let dir = Scratch::new();
    dir.write("a.md", "# T\n\nText.\n\nMore.\n");
    let out = dir.ok(&[
        "batch",
        "a.md",
        "--stdout",
        "edit",
        "--at",
        "para:Text",
        "--delete",
        "--then",
        "edit",
        "--at",
        "para:More",
        "--before",
        "--text",
        "new",
    ]);
    assert_eq!(out, "# T\n\nnew\n\nMore.\n");
    dir.write("l.md", "- a\n- b\n");
    let out = dir.ok(&[
        "batch", "l.md", "edit", "--at", "item:a", "--delete", "--then", "edit", "--at", "item:b",
        "--before", "--raw", "- n", "--stdout",
    ]);
    assert_eq!(out, "- n\n- b\n");
}

#[test]
fn sub_names_files_it_cannot_read_as_text() {
    let dir = Scratch::new();
    fs::write(dir.0.join("lat.txt"), b"caf\xe9 old\n").unwrap();
    fs::write(dir.0.join("other.txt"), b"caf\xe9\n").unwrap();
    dir.write("ok.txt", "old\n");
    let out = dir.run(&[
        "substitute",
        "lat.txt",
        "other.txt",
        "ok.txt",
        "--find",
        "old",
        "--with",
        "new",
        "--all",
    ]);
    assert!(out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("skipped lat.txt") && !said.contains("other.txt"),
        "{said}"
    );
    assert_eq!(dir.read("ok.txt"), "new\n");
}

#[test]
fn line_anchors_stop_at_the_last_line() {
    let dir = Scratch::new();
    dir.write("a.txt", "a\nb\n");
    let sub = |find: &str, with: &str| {
        dir.ok(&[
            "substitute",
            "a.txt",
            "--regex",
            "--find",
            find,
            "--with",
            with,
            "--all",
            "--stdout",
        ])
    };
    assert_eq!(sub("^", "> "), "> a\n> b\n");
    assert_eq!(sub("$", ";"), "a;\nb;\n");
    let out = dir.run(&[
        "substitute",
        "a.txt",
        "--regex",
        "--find",
        "(a)",
        "--with",
        "\\1",
    ]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("${1}"));
}

#[test]
fn reflow_keeps_spaces_in_code_and_lines_broken_on_purpose() {
    let dir = Scratch::new();
    let long = "word ".repeat(14);
    dir.write("a.md", &format!("{long}`grep  -c   x` end.\n"));
    assert!(dir
        .ok(&["reflow", "a.md", "--stdout"])
        .contains("`grep  -c   x`"));
    let changes = format!("1.0 today\n! One.pm\n  Fixed it\n  {long}{long}\n! Two.pm\n  Fixed\n");
    dir.write("Changes", &changes);
    let out = dir.run(&["reflow", "Changes"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("broken on purpose"));
    assert_eq!(dir.read("Changes"), changes);
}

#[test]
fn reflow_settles_in_one_pass_when_links_are_long() {
    let dir = Scratch::new();
    let mut text = String::new();
    for i in 0..4 {
        text += &format!(
            "See [link{i}](http://example.com/{}) for the details of this.\n\n",
            "x".repeat(70 + i)
        );
    }
    text += &format!(
        "Some words that come first, [big link](http://example.com/{}) and more.\n",
        "y".repeat(150)
    );
    dir.write("a.md", &text);
    dir.ok(&["reflow", "a.md"]);
    let once = dir.read("a.md");
    dir.ok(&["reflow", "a.md"]);
    assert_eq!(dir.read("a.md"), once);
    assert!(dir.run(&["check", "a.md"]).status.success());
}

#[test]
fn reflow_leaves_the_indent_of_an_unstarred_comment() {
    let dir = Scratch::new();
    let long = "word ".repeat(20);
    dir.write(
        "a.c",
        &format!("/* title\n\nprose here\n\n\t[Words:3]\n\t  <ac>\n\n{long}\n*/\n"),
    );
    dir.ok(&["reflow", "a.c"]);
    let out = dir.read("a.c");
    assert!(
        out.starts_with("/* title\n\nprose here\n\n\t[Words:3]\n\t  <ac>\n\nword "),
        "{out}"
    );
}

#[test]
fn deleting_beside_a_table_leaves_the_table() {
    let dir = Scratch::new();
    let table = "| A | Long header |\n|---|---|\n| 1 | 2 |\n";
    dir.write("a.md", &format!("{table}\nPara.\n"));
    dir.ok(&["edit", "a.md", "--at", "para:Para", "--delete"]);
    assert_eq!(dir.read("a.md"), table);
}

#[test]
fn renumber_starts_where_the_list_did_beside_another_list() {
    let dir = Scratch::new();
    dir.write("a.md", "1. one\n2. two\n3. three\n\n* x\n");
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "item:three",
        "--move-before",
        "item:one",
        "--renumber",
    ]);
    assert_eq!(dir.read("a.md"), "1. three\n2. one\n3. two\n\n* x\n");
}

#[test]
fn composed_code_replaces_indented_code() {
    let dir = Scratch::new();
    dir.write("a.md", "Para.\n\n    old code\n\nEnd.\n");
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "code:old",
        "--replace",
        "--code",
        "new code",
    ]);
    assert_eq!(dir.read("a.md"), "Para.\n\n```\nnew code\n```\n\nEnd.\n");
}

#[test]
fn an_item_moved_to_another_list_takes_its_shape() {
    let dir = Scratch::new();
    let moved = |text: &str, from: &str, to: &str| {
        dir.write("a.md", text);
        dir.ok(&["edit", "a.md", "--at", from, "--move-after", to]);
        dir.read("a.md")
    };
    let text = "- a\n  - a1\n  - a2\n\n* x\n  more\n* y\n";
    assert_eq!(
        moved(text, "item:x", "item:a1"),
        "- a\n  - a1\n  - x\n    more\n  - a2\n\n* y\n"
    );
    assert_eq!(
        moved(text, "item:a2", "item:x"),
        "- a\n  - a1\n\n* x\n  more\n* a2\n* y\n"
    );
    assert_eq!(
        moved("- [ ] a\n  more\n\n1) b\n", "item:a", "item:b").trim_start(),
        "1) b\n2) [ ] a\n   more\n"
    );
}

#[test]
fn check_accepts_an_email_link() {
    let dir = Scratch::new();
    dir.write("a.md", "Mail <jo@example.com>.\n");
    assert_eq!(dir.ok(&["check", "a.md"]), "");
}

#[test]
fn a_diff_of_a_crlf_file_has_plain_headers() {
    let dir = Scratch::new();
    dir.write("a.txt", "a\r\nb\r\n");
    let diff = dir.ok(&[
        "substitute",
        "a.txt",
        "--find",
        "b",
        "--with",
        "c",
        "--diff",
    ]);
    assert!(diff.starts_with("--- a/a.txt\n+++ b/a.txt\n@@"), "{diff:?}");
    assert!(diff.ends_with(" a\r\n-b\r\n+c\r\n"), "{diff:?}");
}

#[test]
fn a_byte_order_mark_is_kept_and_not_read_as_text() {
    let dir = Scratch::new();
    dir.write("a.md", "\u{feff}# H\n\ntext\n");
    dir.ok(&[
        "edit",
        "a.md",
        "--at",
        "heading:H",
        "--replace",
        "--text",
        "New",
    ]);
    assert_eq!(dir.read("a.md"), "\u{feff}# New\n\ntext\n");
}

#[test]
fn block_quotes_are_checked_and_rewrapped() {
    let dir = Scratch::new();
    let words = "word ".repeat(18);
    let words = words.trim_end();
    dir.write(
        "a.md",
        &format!("Intro.\n\n> [!NOTE]\n> {words}\n>\n> - {words}\n>\n> > {words}\n"),
    );
    let out = dir.run(&["check", "a.md"]);
    let said = String::from_utf8_lossy(&out.stdout);
    for line in [4, 6, 8] {
        assert!(
            said.contains(&format!("a.md:{line}: quoted line is")),
            "{said}"
        );
    }
    dir.ok(&["reflow", "a.md"]);
    let text = dir.read("a.md");
    assert!(text.starts_with("Intro.\n\n> [!NOTE]\n> word"), "{text}");
    assert!(
        text.contains("\n>   word") && text.contains("\n> > word"),
        "{text}"
    );
    assert_eq!(dir.ok(&["check", "a.md"]), "");
    dir.write("b.md", "> one\n> two\n");
    dir.ok(&["edit", "b.md", "--lines", "2", "--replace", "--text", "new"]);
    assert_eq!(dir.read("b.md"), "> one\n> new\n");
    dir.write("c.md", "```\n> code\n```\n");
    dir.ok(&["edit", "c.md", "--lines", "2", "--replace", "--text", "new"]);
    assert_eq!(dir.read("c.md"), "```\nnew\n```\n");
}

#[test]
fn an_edit_cannot_split_an_include_region() {
    let dir = Scratch::new();
    let text = "<!-- include x.md -->\n\n# In\n\ntext\n\n<!-- /include -->\n\nAfter.\n";
    dir.write("a.md", text);
    assert!(dir
        .fails(&["edit", "a.md", "--at", "heading:In", "--delete"])
        .contains("include marker"));
    assert_eq!(dir.read("a.md"), text);
}

#[test]
fn unknown_options_are_named_with_what_to_use() {
    let dir = Scratch::new();
    dir.write("a.md", "- a\n");
    assert!(dir
        .fails(&["edit", "a.md", "--at", "item:a", "--tick"])
        .contains("'--tick'; --done"));
    assert!(dir
        .fails(&["edit", "a.md", "--dry-run"])
        .contains("'--dry-run'; --diff"));
    assert!(dir
        .fails(&["substitute", "a.md", "--replace", "x"])
        .contains("'--replace'; use --with"));
    assert!(dir
        .fails(&["substitute", "a.md", "--find", "a\\w+", "--with", "x"])
        .contains("add --regex"));
}

#[test]
fn a_dotted_text_file_name_is_plain_text() {
    let dir = Scratch::new();
    dir.write("tool.1", ".TH TOOL 1\n.SH NAME\ntool\n");
    assert!(dir
        .fails(&["reflow", "tool.1"])
        .contains("cannot tell the format"));
    for name in ["Changes-6.57", "README.Debian"] {
        dir.write(name, "Some text.\n");
        dir.ok(&["check", name]);
    }
}

/// Start every command at once, and wait for them all.
fn run_together(dir: &Scratch, commands: &[Vec<String>]) -> Vec<Output> {
    let running: Vec<_> = commands
        .iter()
        .map(|args| {
            Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
                .args(args)
                .env("HOME", &dir.0)
                .current_dir(&dir.0)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("start a command")
        })
        .collect();
    running
        .into_iter()
        .map(|child| child.wait_with_output().expect("wait for a command"))
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.split('|').map(str::to_owned).collect()
}

#[test]
fn commands_editing_one_file_at_once_take_turns() {
    let dir = Scratch::new();
    let list = |mark: &str| {
        (0..30)
            .map(|i| format!("- [{mark}] task-{i:02}\n"))
            .collect::<String>()
    };
    dir.write("a.md", &list(" "));
    let commands: Vec<_> = (0..30)
        .map(|i| match i % 4 {
            0 => words(&format!("batch|a.md|edit|--at|item:task-{i:02}|--done")),
            1 => words(&format!(
                "substitute|a.md|--find|[ ] task-{i:02}|--with|[x] task-{i:02}"
            )),
            2 => words(&format!(
                "substitute|a.md|./a.md|--find|[ ] task-{i:02}|--with|[x] task-{i:02}"
            )),
            _ => words(&format!("edit|a.md|--at|item:task-{i:02}|--done")),
        })
        .collect();
    for out in run_together(&dir, &commands) {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(dir.read("a.md"), list("x"));
    let left = fs::read_dir(&dir.0).unwrap().count();
    assert_eq!(left, 1, "nothing is left beside the file");
}

#[test]
fn only_one_command_can_claim_an_item() {
    let dir = Scratch::new();
    dir.write("a.md", "- [ ] Build\n- [ ] Test\n");
    let commands: Vec<_> = (0..12)
        .map(|i| {
            words(&format!(
                "substitute|a.md|--at|item:Build|--find|[ ] Build|--with|[ ] (worker-{i}) Build"
            ))
        })
        .collect();
    let won: Vec<usize> = run_together(&dir, &commands)
        .iter()
        .enumerate()
        .filter(|(_, out)| out.status.success())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(won.len(), 1);
    assert_eq!(
        dir.read("a.md"),
        format!("- [ ] (worker-{}) Build\n- [ ] Test\n", won[0])
    );
}

#[cfg(unix)]
#[test]
fn a_command_waits_for_the_lock_and_sees_what_was_written() {
    let dir = Scratch::new();
    let path = dir.write("a.md", "- [ ] one\n");
    std::os::unix::fs::symlink("a.md", dir.0.join("link.md")).unwrap();
    let held = fs::File::open(&path).unwrap();
    held.lock().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
        .args(["edit", "link.md", "--at", "item:two", "--done"])
        .current_dir(&dir.0)
        .spawn()
        .unwrap();
    // Reading needs no lock.
    assert_eq!(
        dir.ok(&["edit", "a.md", "--at", "item:one", "--show"]),
        "- [ ] one\n"
    );
    std::thread::sleep(std::time::Duration::from_millis(200));
    fs::write(dir.0.join("new"), "- [ ] one\n- [ ] two\n").unwrap();
    fs::rename(dir.0.join("new"), &path).unwrap();
    drop(held);
    assert!(child.wait_with_output().unwrap().status.success());
    assert_eq!(dir.read("a.md"), "- [ ] one\n- [x] two\n");
}

#[test]
fn tasks_are_claimed_done_and_given_back() {
    let dir = Scratch::new();
    dir.write("a.md", "# T\n\n- [x] T1: Plan\n- [ ] T2: Build\n  - T3: a detail\n- [ ] T3: Test\n- [ ] T30: Ship\n");
    assert_eq!(dir.ok(&["claim", "a.md", "--as", "codex"]), "T2: Build\n");
    assert_eq!(
        dir.ok(&["claim", "a.md", "T2", "--as", "codex"]),
        "T2: Build\n"
    );
    assert!(dir
        .fails(&["claim", "a.md", "T2", "--as", "claude"])
        .contains("already claimed by codex"));
    assert!(dir
        .fails(&["claim", "a.md", "T1", "--as", "claude"])
        .contains("already done"));
    assert!(dir
        .fails(&["claim", "a.md", "T9", "--as", "claude"])
        .contains("T30: Ship"));
    assert!(dir.fails(&["claim", "a.md"]).contains("--as NAME"));
    assert_eq!(
        dir.ok(&["claim", "a.md", "T3", "--as", "claude"]),
        "T3: Test\n"
    );
    assert!(dir
        .fails(&["done", "a.md", "T3", "--as", "codex"])
        .contains("claimed by claude"));
    assert!(dir
        .fails(&["unclaim", "a.md", "T3", "--as", "codex"])
        .contains("claimed by claude"));
    dir.ok(&["unclaim", "a.md", "T3", "--as", "claude"]);
    dir.ok(&["done", "a.md", "T2", "--as", "codex"]);
    dir.ok(&["done", "a.md", "T2"]);
    assert_eq!(
        dir.read("a.md"),
        "# T\n\n- [x] T1: Plan\n- [x] (claimed by codex) T2: Build\n  - T3: a detail\n- [ ] T3: Test\n- [ ] T30: Ship\n"
    );
    dir.ok(&["done", "a.md", "T30"]);
    dir.ok(&["done", "a.md", "Test"]);
    assert_eq!(
        dir.run(&["claim", "a.md", "--as", "x"]).status.code(),
        Some(1)
    );
    dir.write("b.md", "No list.\n");
    assert!(dir.fails(&["done", "b.md", "x"]).contains("no tasks"));
}

#[test]
fn tasks_and_notes_are_added_where_they_belong() {
    let dir = Scratch::new();
    let added = |text: &str, args: &[&str]| {
        dir.write("a.md", text);
        let mut words = vec![args[0], "a.md"];
        words.extend(&args[1..]);
        dir.ok(&words);
        let out = dir.read("a.md");
        assert_eq!(dir.ok(&["check", "a.md"]), "");
        out
    };
    assert_eq!(
        added("- [ ] a\n\nEnd.\n", &["add", "b"]),
        "- [ ] a\n- [ ] b\n\nEnd.\n"
    );
    assert_eq!(added("* [x] a\n", &["add", "b"]), "* [x] a\n* [ ] b\n");
    assert_eq!(added("", &["add", "b"]), "- [ ] b\n");
    assert_eq!(added("# T\n", &["add", "b"]), "# T\n\n- [ ] b\n");
    assert_eq!(
        added(
            "# T\n\n- [ ] a\n\n# U\n\nText.\n",
            &["add", "b", "--at", "heading:U"]
        ),
        "# T\n\n- [ ] a\n\n# U\n\nText.\n\n- [ ] b\n"
    );
    assert_eq!(added("Text.\n", &["note", "n"]), "Text.\n\n- n\n");
    assert_eq!(
        added("Text.\n\n- m\n", &["note", "n", "--as", "codex"]),
        "Text.\n\n- m\n- codex: n\n"
    );
    assert_eq!(added("- [ ] a\n", &["note", "n"]), "- [ ] a\n\nn\n");
    assert_eq!(
        added("- [ ] a\n- [ ] b\n", &["note", "n", "--at", "item:a"]),
        "- [ ] a\n  - n\n- [ ] b\n"
    );
    assert_eq!(
        added(
            "# N\n\n- m\n\n# U\n\nText.\n",
            &["note", "n", "--at", "heading:N"]
        ),
        "# N\n\n- m\n- n\n\n# U\n\nText.\n"
    );
    assert_eq!(
        added("Text.\n", &["note", "--", "--odd"]),
        "Text.\n\n- --odd\n"
    );
    assert!(dir
        .fails(&["note", "a.md", "two", "words"])
        .contains("quote it"));
}

#[test]
fn workers_share_out_every_task_once() {
    let dir = Scratch::new();
    dir.write(
        "a.md",
        &(10..30)
            .map(|i| format!("- [ ] t{i}\n"))
            .collect::<String>(),
    );
    let commands: Vec<_> = (0..24)
        .map(|i| words(&format!("claim|a.md|--as|w{i}")))
        .collect();
    let mut got: Vec<String> = run_together(&dir, &commands)
        .iter()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|task| !task.is_empty())
        .collect();
    got.sort();
    assert_eq!(got, (10..30).map(|i| format!("t{i}")).collect::<Vec<_>>());
    let notes: Vec<_> = (0..20)
        .map(|i| words(&format!("{}|a.md|text{i}", ["add", "note"][i % 2])))
        .collect();
    run_together(&dir, &notes);
    let text = dir.read("a.md");
    for i in 0..20 {
        assert_eq!(text.matches(&format!("text{i}\n")).count(), 1, "{text}");
    }
}

#[test]
fn code_without_an_extension_is_not_rewrapped_as_prose() {
    let dir = Scratch::new();
    let long = "word ".repeat(20);
    let code = format!("all: one\n\tcc -o one one.c {long}\n\ntwo: three {long}\nfour {long}\n");
    for name in [
        "Makefile",
        "GNUmakefile",
        "Dockerfile",
        "Jenkinsfile",
        "cpanfile",
        ".bashrc",
        "CMakeLists.txt",
        "requirements.txt",
        "MANIFEST",
    ] {
        dir.write(name, &code);
        dir.ok(&["reflow", name]);
        assert_eq!(dir.read(name), code, "{name}");
    }
    let script = format!("#!/bin/sh\n# {long}\necho {long}\nls {long}\n");
    for name in ["README", "run", "tool-1.10"] {
        dir.write(name, &script);
        dir.ok(&["reflow", name]);
        let out = dir.read(name);
        assert!(
            out.ends_with(&format!("\necho {long}\nls {long}\n")),
            "{name}: {out}"
        );
        assert!(
            out.contains("word\n# word"),
            "comments are still rewrapped: {out}"
        );
    }
    dir.write("seed", &code);
    assert!(dir
        .fails(&["reflow", "seed"])
        .contains("cannot tell the format"));
    for name in ["README", "Changes", "NOTES", "todo", "Plans"] {
        dir.write(name, &format!("{long}\n"));
        dir.ok(&["reflow", name]);
        assert!(dir.read(name).lines().count() > 1, "{name}");
    }
}

#[test]
fn changes_are_added_to_a_release() {
    let dir = Scratch::new();
    let added = |text: &str, args: &[&str]| {
        dir.write("Changes", text);
        let mut all = vec!["add", "Changes"];
        all.extend(args);
        dir.ok(&all);
        dir.read("Changes")
    };
    let text =
        "Revision history\n\n1.10 2020-01-01\n    * new\n\n1.1 2019-01-01\n    * old\n      more\n";
    // The newest by default, or the one named.
    assert_eq!(
        added(text, &["fix"]),
        text.replace("* new\n", "* new\n    * fix\n")
    );
    assert_eq!(
        added(text, &["fix", "--at", "1.1"]),
        format!("{text}    * fix\n")
    );
    // A release with none yet takes the shape of another.
    let empty = text.replace("1.10 2020-01-01\n", "1.11 2020-02-02\n\n1.10 2020-01-01\n");
    assert_eq!(
        added(&empty, &["fix"]),
        empty.replace("1.11 2020-02-02\n", "1.11 2020-02-02\n    * fix\n")
    );
    // Tabs are kept, and so is a layout with no blank lines.
    assert_eq!(
        added("1.2\n\t- b\n1.1\n\t- a\n", &["fix"]),
        "1.2\n\t- b\n\t- fix\n1.1\n\t- a\n"
    );
    // A change in a group of them.
    assert_eq!(
        added(
            "1.2\n  * Fixes\n    - b\n  * New\n    - c\n",
            &["fix", "--at", "item:Fixes"]
        ),
        "1.2\n  * Fixes\n    - b\n    - fix\n  * New\n    - c\n"
    );
    // So is a blank line under the heading, with no list to follow.
    assert_eq!(
        added("1.2\n\n1.1\n\nBob:\n    a\n", &["fix"]),
        "1.2\n\n* fix\n\n1.1\n\nBob:\n    a\n"
    );
    // A rule between releases stays there.
    assert_eq!(
        added(
            "____\n1.2 2020-02-02\n\n____\n1.1 2020-01-01\n\n  - a\n",
            &["fix"]
        ),
        "____\n1.2 2020-02-02\n\n  - fix\n\n____\n1.1 2020-01-01\n\n  - a\n"
    );
    dir.write(
        "CHANGELOG.md",
        "# Changes\n\n## [1.1] - 2020-01-01\n\n- a\n\n## [1.0]\n\n- z\n",
    );
    dir.ok(&["add", "CHANGELOG.md", "b"]);
    assert!(dir.read("CHANGELOG.md").contains("- a\n- b\n\n## [1.0]"));
}

#[test]
fn releases_are_started_like_the_last() {
    let dir = Scratch::new();
    let started = |name: &str, text: &str, version: &str| {
        dir.write(name, text);
        let out = Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
            .args(["release", name, version])
            .env("HOME", &dir.0)
            .env("SOURCE_DATE_EPOCH", "1796860800") // 2026-12-10
            .current_dir(&dir.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        dir.read(name)
    };
    let old = "1.10  2020-01-01 10:00:00+0900 (x)\n  - a\n\n\n1.09  2019-01-01\n  - b\n";
    assert_eq!(
        started("Changes", old, "1.11"),
        format!("1.11  2026-12-10 (x)\n\n\n{old}")
    );
    assert_eq!(
        started(
            "Changes",
            "1.2 2020/01/01\n- a\n1.1 2019/01/01\n- b\n",
            "v1.3"
        ),
        "1.3 2026/12/10\n1.2 2020/01/01\n- a\n1.1 2019/01/01\n- b\n"
    );
    // Changes waiting for a release become it.
    assert_eq!(
        started(
            "CHANGELOG.md",
            "## Unreleased\n\n- b\n\n## 1.0.0\n\n- a\n",
            "1.1.0"
        ),
        "## 1.1.0\n\n- b\n\n## 1.0.0\n\n- a\n"
    );
    // A rule goes over each.
    assert_eq!(
        started("Changes", "____\n2020-01-01  Release 6.04\n\n  - a\n\n____\n2019-01-01  Release 6.03\n", "6.05"),
        "____\n2026-12-10  Release 6.05\n\n____\n2020-01-01  Release 6.04\n\n  - a\n\n____\n2019-01-01  Release 6.03\n"
    );
    for (old, new) in [
        (
            "1.1  Fri May 23 07:40:00 2014",
            "1.2  Thu Dec 10 00:00:00 2026",
        ),
        (
            "1.1  Mon Feb  7 08:50:48 2005",
            "1.2  Thu Dec 10 00:00:00 2026",
        ),
        (
            "1.1  Sun, 13 Mar 2016 18:45:00 -0400",
            "1.2  Thu, 10 Dec 2026 00:00:00 +0000",
        ),
        (
            "1.1: Thu Nov 30 23:34:29 EST 2000 by x",
            "1.2: Thu Dec 10 00:00:00 UTC 2026 by x",
        ),
        ("1.1 11 April 2022", "1.2 10 December 2026"),
        ("1.1 - 3rd January 2001", "1.2 - 10th December 2026"),
        ("1.1 (Nov 2025)", "1.2 (Dec 2026)"),
        (
            "1.1 2023-03-06 13:50:03+01:00 Europe/Brussels",
            "1.2 2026-12-10",
        ),
        ("1.1 (Mar 7 2014)", "1.2 (Dec 10 2026)"),
    ] {
        assert_eq!(
            started("Changes", &format!("{old}\n  - a\n"), "1.2"),
            format!("{new}\n\n{old}\n  - a\n")
        );
    }
    let odd = "1.1  Mon, 1 Jun 2020 08:14 AM\n  - a\n";
    dir.write("Changes", odd);
    assert!(dir
        .fails(&["release", "Changes", "1.2"])
        .contains("whole heading"));
    assert!(dir
        .fails(&["release", "Changes", "1.1"])
        .contains("already has"));
    assert_eq!(
        started("Changes", odd, "1.2  Tue, 2 Jun 2020"),
        format!("1.2  Tue, 2 Jun 2020\n\n{odd}")
    );
    dir.write("Changes", "Stuff\n\nNothing.\n");
    assert!(dir.fails(&["add", "Changes", "x"]).contains("--at"));
    dir.write(
        "Changes",
        "2020-01-02 Me (1.1)\n  - a\n\n2019-01-01 Me (1.0)\n  - b\n",
    );
    assert!(dir
        .fails(&["release", "Changes", "1.2"])
        .contains("whole heading"));
    dir.ok(&["add", "Changes", "x"]);
    assert!(dir.read("Changes").contains("  - a\n  - x\n"));
    dir.write("TODO", "");
    dir.ok(&["add", "TODO", "x"]);
    assert_eq!(dir.read("TODO"), "* [ ] x\n");
    dir.ok(&["done", "TODO", "x"]);
    dir.write("Changes", "Nothing.\n");
    assert!(dir
        .fails(&["release", "Changes", "1.2"])
        .contains("no release headings"));
}

#[test]
fn log_entries_are_added_and_shown() {
    let dir = Scratch::new();
    let log = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_cli-compose-text"))
            .arg("log")
            .arg("LOG.md")
            .args(args)
            .env("HOME", &dir.0)
            .env("SOURCE_DATE_EPOCH", "1796860800")
            .current_dir(&dir.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    dir.write("LOG.md", "# Log\n");
    log(&["Started", "--as", "codex"]);
    log(&["Plain"]);
    assert_eq!(
        dir.read("LOG.md"),
        "# Log\n\n- 2026-12-10 00:00 UTC, codex: Started\n- 2026-12-10 00:00 UTC: Plain\n"
    );
    assert_eq!(log(&["--last", "1"]), "- 2026-12-10 00:00 UTC: Plain\n");
    assert_eq!(
        log(&["--as", "codex"]),
        "- 2026-12-10 00:00 UTC, codex: Started\n"
    );
    // Sections, oldest or newest first, are followed.
    dir.write(
        "LOG.md",
        "## 2026-01-01 a\n\nOne.\n\n## 2026-02-01 b\n\nTwo.\n",
    );
    log(&["Three.", "--as", "c"]);
    assert_eq!(
        dir.read("LOG.md"),
        "## 2026-01-01 a\n\nOne.\n\n## 2026-02-01 b\n\nTwo.\n\n## 2026-12-10 00:00 UTC c\n\nThree.\n"
    );
    assert_eq!(
        log(&["--last", "1"]),
        "## 2026-12-10 00:00 UTC c\n\nThree.\n"
    );
    dir.write(
        "LOG.md",
        "# L\n\n## 2026-02-01\n\nTwo.\n\n## 2026-01-01\n\nOne.\n",
    );
    log(&["Three."]);
    assert_eq!(
        dir.read("LOG.md"),
        "# L\n\n## 2026-12-10 00:00 UTC\n\nThree.\n\n## 2026-02-01\n\nTwo.\n\n## 2026-01-01\n\nOne.\n"
    );
    assert_eq!(log(&["--last", "1"]), "## 2026-12-10 00:00 UTC\n\nThree.\n");
}

#[test]
fn plain_text_sections_can_be_edited() {
    let dir = Scratch::new();
    let text = "Tool\n====\n\nIntro.\n\nUse\n---\n\nRun it.\n\nMore\n----\n\nEnd.\n";
    dir.write("README", text);
    assert_eq!(
        dir.ok(&["edit", "README", "--at", "heading:Use", "--show"]),
        "Use\n---\n\nRun it.\n"
    );
    dir.ok(&[
        "edit",
        "README",
        "--at",
        "heading:Use",
        "--replace",
        "--text",
        "How to use",
    ]);
    assert!(dir
        .read("README")
        .contains("\nHow to use\n----------\n\nRun"));
    dir.ok(&["edit", "README", "--at", "heading:More", "--delete"]);
    assert!(dir.read("README").ends_with("Run it.\n"));
    assert!(dir
        .fails(&["edit", "README", "--at", "heading:How", "--promote"])
        .contains("cannot be changed"));
}
