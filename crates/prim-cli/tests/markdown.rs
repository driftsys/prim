//! Behavioural tests: prim formats Markdown with prose wrap and guardrails.

use std::fs;

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;

fn prim() -> Command {
    Command::cargo_bin("prim").unwrap()
}

fn max_line_width(s: &str) -> usize {
    s.lines().map(|l| l.chars().count()).max().unwrap_or(0)
}

#[test]
fn keeps_prose_off_an_html_comment_closing_line() {
    // Issue #97: joining the prose onto the `-->` line makes CommonMark parse
    // the rest of that line as raw HTML, so the code span stops rendering.
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join(".editorconfig"),
        "root = true\n[*.md]\nindent_size = 2\ntrim_trailing_whitespace = false\n",
    )
    .unwrap();
    let file = dir.path().join("r.md");
    fs::write(
        &file,
        "# T\n\n- A list item whose prose runs on for a while before the note.\n  <!-- A correction note that spans\n  more than one line and ends here. -->\n  As-built `rest.rs` omits the two count fields.\n",
    )
    .unwrap();

    prim().arg(&file).assert().success();

    let out = fs::read_to_string(&file).unwrap();
    assert!(
        out.contains("more than one line and ends here. -->\n  As-built `rest.rs`"),
        "prose must start its own line after the comment: {out:?}"
    );

    // Formatting again must not move it back.
    prim().arg("--check").arg(&file).assert().success();
}

#[test]
fn normalizes_heading_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    fs::write(&file, "#    Title\n").unwrap();

    prim().arg(&file).assert().success();

    assert_eq!(fs::read_to_string(&file).unwrap(), "# Title\n");
}

#[test]
fn check_flags_noncanonical_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    fs::write(&file, "#    Title\n").unwrap();

    prim().arg("--check").arg(&file).assert().failure().code(1);
}

#[test]
fn markdown_extension_is_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.markdown");
    fs::write(&file, "#    Title\n").unwrap();

    prim().arg(&file).assert().success();

    assert_eq!(fs::read_to_string(&file).unwrap(), "# Title\n");
}

#[test]
fn editorconfig_max_line_length_drives_wrap() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join(".editorconfig"),
        "root=true\n[*.md]\nmax_line_length=40\n",
    )
    .unwrap();
    let file = dir.path().join("a.md");
    fs::write(&file, format!("{}\n", "word ".repeat(40))).unwrap();

    prim().arg(&file).assert().success();

    let out = fs::read_to_string(&file).unwrap();
    assert!(max_line_width(&out) <= 40, "wrapped to 40: {out:?}");
}

#[test]
fn fenced_code_and_link_preserved_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    let long = "word ".repeat(30);
    fs::write(
        &file,
        format!("{long}[link](https://example.com/a/very/long/path)\n\n```js\nconst x=1\n```\n"),
    )
    .unwrap();

    prim().arg(&file).assert().success();

    let out = fs::read_to_string(&file).unwrap();
    assert!(
        out.contains("https://example.com/a/very/long/path"),
        "URL intact: {out:?}"
    );
    assert!(out.contains("const x=1"), "fenced code verbatim: {out:?}");
}

#[test]
fn whitespace_inside_a_word_does_not_panic() {
    // Issue #115: dprint-plugin-markdown asserts, in debug builds only, that
    // a word holds no whitespace other than U+00A0 — see AD-0006 for the full
    // condition and the dev-profile override that silences it. This pins the
    // file path end to end; the whole character set is covered by
    // prim-fmt's markdown::tests::whitespace_inside_a_word_does_not_panic.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    let content = "a \u{2009}b\n";
    fs::write(&file, content).unwrap();

    prim().arg("fmt").arg(&file).assert().success();

    assert_eq!(fs::read(&file).unwrap(), content.as_bytes());
}

#[test]
fn check_passes_on_a_definition_list() {
    // Issue #229: dprint rewraps `Term` / `: definition` into one paragraph, so
    // a file kept as written by `markspec fmt` failed the gate.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("d.md");
    fs::write(&file, "# T\n\nTerm\n: first line\nsecond line.\n").unwrap();

    prim().arg("fmt").arg("--check").arg(&file).assert().code(0);
    prim().arg("fmt").arg(&file).assert().code(0);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# T\n\nTerm\n: first line\nsecond line.\n"
    );
}

#[test]
fn fmt_keeps_the_brackets_that_a_link_needs() {
    // Issue #243: without the angle brackets, neither line holds a link.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("l.md");
    let content = "# T\n\n[a](<b c.md>)\n\n[a](<b(c.md>)\n";
    fs::write(&file, content).unwrap();

    prim().arg("fmt").arg(&file).assert().code(0);
    assert_eq!(fs::read_to_string(&file).unwrap(), content);
    prim().arg("fmt").arg("--check").arg(&file).assert().code(0);
}

/// Formatting deletes the definition, so the link would be lost (AD-0023).
const REFUSED: &str = "[Foo*bar\\]]:my_(url) 'title (with parens)'\n\n[Foo*bar\\]]\n";

#[test]
fn a_named_file_whose_meaning_would_change_is_an_error_and_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("doc.md");
    fs::write(&file, REFUSED).unwrap();

    for args in [
        &["fmt"][..],
        &["fix"],
        &["fmt", "--check"],
        &["fmt", "--diff"],
        &["fmt", "--check-idempotence"],
        &["fmt", "--dry-run", "--format", "json"],
    ] {
        prim()
            .args(args)
            .arg(&file)
            .assert()
            .code(2)
            .stderr(predicates::str::contains(
                "doc.md: not formatted, because the result would change the meaning",
            ));
        assert_eq!(fs::read_to_string(&file).unwrap(), REFUSED, "{args:?}");
    }
}

#[test]
fn a_walk_warns_about_a_file_whose_meaning_would_change_and_formats_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("doc.md");
    let other = dir.path().join("other.md");
    fs::write(&file, REFUSED).unwrap();
    fs::write(&other, "#   Title\n").unwrap();

    prim()
        .arg(dir.path())
        .assert()
        .success()
        .stderr(predicates::str::is_match("warning: .*doc.md: not formatted").unwrap());

    assert_eq!(fs::read_to_string(&file).unwrap(), REFUSED);
    assert_eq!(fs::read_to_string(&other).unwrap(), "# Title\n");
}

#[test]
fn stdin_whose_meaning_would_change_is_returned_unchanged() {
    prim()
        .args(["fmt", "--stdin-filepath", "doc.md"])
        .write_stdin(REFUSED)
        .assert()
        .code(2)
        .stdout(REFUSED);
}

#[test]
fn a_file_that_prim_refuses_to_format_is_still_linted() {
    // The first result has another meaning, and the second is not stable.
    for refused in [REFUSED, "` `` `\n"] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.md");
        fs::write(&file, format!("{refused}\n[b](#missing)\n")).unwrap();

        prim().arg("fmt").arg(&file).assert().code(2);
        for path in [dir.path(), file.as_path()] {
            prim()
                .arg("lint")
                .arg(path)
                .assert()
                .code(1)
                .stdout(predicates::str::contains("MD051"))
                .stderr(predicates::str::contains("not formatted").not());
        }
    }
}
