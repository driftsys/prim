// Behavioural acceptance tests for the `prim` operating modes, exercised
// against real temp files and real stdin (no mocks). At the scaffold stage
// the formatter is a no-op, so "already formatted" means "any input".
//
// These live in the bin crate (not the `spec` crate) so cargo provides
// `CARGO_BIN_EXE_prim` for reliable binary resolution.

use assert_cmd::Command;

fn prim() -> Command {
    Command::cargo_bin("prim").expect("prim binary builds")
}

#[test]
fn stdin_filepath_applies_whitespace_hygiene_to_stdout() {
    // Trailing whitespace is trimmed; the formatted result goes to stdout.
    prim()
        .args(["--stdin-filepath", "doc.md"])
        .write_stdin("# Title\n\nbody text  \n")
        .assert()
        .success()
        .stdout("# Title\n\nbody text\n");
}

#[test]
fn stdin_filepath_handles_whitespace_inside_a_word() {
    // Issue #115: the stdin dispatch path calls prim_fmt::format directly,
    // bypassing load_and_format, so it needs its own regression coverage for
    // white space that made dprint-plugin-markdown 0.22 panic in a debug build.
    let content = "a \u{2009}b\n";
    prim()
        .args(["fmt", "--stdin-filepath", "doc.md"])
        .write_stdin(content)
        .assert()
        .success()
        .stdout(content.to_string())
        .stderr(predicates::str::is_empty());
}

#[test]
fn stdin_for_unowned_filetype_passes_through_unchanged() {
    // prim does not own .rs, so stdin is emitted verbatim.
    let input = "fn main()  {}  \n";
    prim()
        .args(["--stdin-filepath", "main.rs"])
        .write_stdin(input)
        .assert()
        .success()
        .stdout(input.to_string());
}

#[test]
fn check_on_already_formatted_file_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.json");
    std::fs::write(&file, "{ \"a\": 1 }\n").unwrap();

    prim().arg("--check").arg(&file).assert().success();
}

#[test]
fn default_in_place_leaves_already_formatted_file_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("doc.md");
    let original = "# Heading\n\ntext\n";
    std::fs::write(&file, original).unwrap();

    prim().arg(&file).assert().success();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
}

#[test]
fn unreadable_path_reports_error_and_exits_two() {
    prim().arg("/no/such/prim/fixture.md").assert().code(2);
}

#[test]
fn explicit_nonexistent_unowned_path_errors() {
    // A named path that does not exist is an error even when prim would not
    // own the file type (previously: silent exit 0).
    prim().arg("/no/such/prim/fixture.xyz").assert().code(2);
}

#[test]
fn explicit_unowned_existing_file_warns_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.rs");
    std::fs::write(&file, "fn main() {}\n").unwrap();

    prim()
        .arg(&file)
        .assert()
        .success()
        .stderr(predicates::str::contains("not a file type prim formats"));
}

#[test]
fn walked_unowned_files_stay_silent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();

    prim().arg(dir.path()).assert().success().stderr("");
}

#[test]
fn stdin_filepath_conflicts_with_check_and_diff() {
    // clap reports argument conflicts as usage errors (exit 2).
    prim()
        .args(["--stdin-filepath", "a.md", "--check"])
        .write_stdin("x\n")
        .assert()
        .code(2);
    prim()
        .args(["--stdin-filepath", "a.md", "--diff"])
        .write_stdin("x\n")
        .assert()
        .code(2);
}
