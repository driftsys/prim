//! Regression tests for the blank line between the sections prim adds and
//! the content around them (issue #225): prim wrote each section directly
//! after the previous line, in the merge path and in the scaffold path alike.

use crate::init::{map, merge, run};

use super::{editorconfig, fixture};

const BLANK_LINE_SEPARATED_MAP: &str = "[*.md]\nprim_mdlint_strict = false\n\n[docs/**.md]\nprim_mdlint_strict = true\n\n[docs/wip/**.md]\nprim_mdlint_strict = false\n\n[docs/archive/**.md]\nprim_mdlint_strict = false\n\n[**/SUMMARY.md]\nprim_mdlint_strict = false\n";

#[test]
fn merge_separates_every_added_section_from_the_content_before_it() {
    let existing = "root = true\n\n[*]\nindent_style = space\nindent_size = 2\n\n[*.md]\nmax_line_length = 80\n";

    let merged = merge(existing, "docs/**.md");

    assert_eq!(
        merged.contents,
        "root = true\n\n[*]\nindent_style = space\nindent_size = 2\n\n[*.md]\nmax_line_length = 80\nprim_mdlint_strict = false\n\n[docs/**.md]\nprim_mdlint_strict = true\n\n[docs/wip/**.md]\nprim_mdlint_strict = false\n\n[docs/archive/**.md]\nprim_mdlint_strict = false\n\n[**/SUMMARY.md]\nprim_mdlint_strict = false\n"
    );
}

#[test]
fn merge_separates_the_root_line_from_the_content_it_precedes() {
    let merged = merge("[*]\nindent_style = space\n", "docs/**.md");

    assert_eq!(
        merged.contents,
        format!("root = true\n\n[*]\nindent_style = space\n\n{BLANK_LINE_SEPARATED_MAP}")
    );
}

#[test]
fn merge_separates_a_section_inserted_before_an_existing_header_on_both_sides() {
    let existing = "root = true\n\n[docs/**.md]\nprim_mdlint_strict = true\n\n[**/SUMMARY.md]\nprim_mdlint_strict = false\n";

    let merged = merge(existing, "docs/**.md");

    assert_eq!(
        merged.contents,
        "root = true\n\n[*.md]\nprim_mdlint_strict = false\n\n[docs/**.md]\nprim_mdlint_strict = true\n\n[docs/wip/**.md]\nprim_mdlint_strict = false\n\n[docs/archive/**.md]\nprim_mdlint_strict = false\n\n[**/SUMMARY.md]\nprim_mdlint_strict = false\n"
    );
}

#[test]
fn merge_separates_a_section_inserted_before_a_header_that_has_no_blank_line_above_it() {
    let existing = "root = true\n[docs/**.md]\nprim_mdlint_strict = true\n";

    let merged = merge(existing, "docs/**.md");

    assert!(
        merged
            .contents
            .starts_with("root = true\n\n[*.md]\nprim_mdlint_strict = false\n\n[docs/**.md]\n"),
        "got: {:?}",
        merged.contents
    );
}

#[test]
fn merge_adds_no_blank_line_when_it_only_adds_a_key_to_an_existing_section() {
    let existing = "root = true\n\n[*.md]\nmax_line_length = 80\n";
    let merged = merge(existing, "docs/**.md");

    assert!(
        merged
            .contents
            .starts_with("root = true\n\n[*.md]\nmax_line_length = 80\nprim_mdlint_strict = false\n\n[docs/**.md]\n"),
        "got: {:?}",
        merged.contents
    );
}

#[test]
fn merge_separates_a_section_added_after_a_last_line_with_no_line_ending() {
    let merged = merge("root = true\n\n[*.md]\nindent_size = 2", "docs/**.md");

    assert!(
        merged.contents.starts_with(
            "root = true\n\n[*.md]\nindent_size = 2\nprim_mdlint_strict = false\n\n[docs/**.md]\n"
        ),
        "got: {:?}",
        merged.contents
    );
}

#[test]
fn merge_adds_no_blank_line_where_one_already_stands_at_the_insertion_point() {
    let existing = "root = true\n\n[*]\nindent_size = 2\n\n";

    let merged = merge(existing, "docs/**.md");

    assert!(
        !merged.contents.contains("\n\n\n"),
        "got: {:?}",
        merged.contents
    );
    assert!(
        merged
            .contents
            .starts_with("root = true\n\n[*]\nindent_size = 2\n\n[*.md]\n"),
        "got: {:?}",
        merged.contents
    );
}

#[test]
fn merge_leaves_one_blank_line_after_the_root_line_of_a_file_that_starts_with_a_blank_line() {
    let merged = merge("\n[*]\nindent_style = space\n", "docs/**.md");

    assert_eq!(
        merged.contents,
        format!("root = true\n\n[*]\nindent_style = space\n\n{BLANK_LINE_SEPARATED_MAP}")
    );
}

#[test]
fn merge_does_not_remove_a_run_of_blank_lines_already_before_the_insertion_point() {
    let existing = "root = true\n\n\n[docs/**.md]\nprim_mdlint_strict = true\n";

    let merged = merge(existing, "docs/**.md");

    assert!(
        merged
            .contents
            .starts_with("root = true\n\n\n[*.md]\nprim_mdlint_strict = false\n\n[docs/**.md]\n"),
        "got: {:?}",
        merged.contents
    );
}

#[test]
fn scaffold_separates_root_and_every_section_with_one_blank_line() {
    let scaffold = map::checked_scaffold("docs/**.md").expect("prim's own map holds");

    assert_eq!(
        scaffold,
        format!("root = true\n\n{BLANK_LINE_SEPARATED_MAP}")
    );
}

#[test]
fn a_second_run_changes_nothing_in_a_merged_file() {
    let dir = fixture("[*]\nindent_style = space\n\n[*.md]\nmax_line_length = 80\n");

    run(dir.path()).unwrap();
    let once = editorconfig(dir.path());
    let second = run(dir.path()).unwrap();

    assert!(
        second.message.contains("already contains"),
        "got: {}",
        second.message
    );
    assert_eq!(editorconfig(dir.path()), once);
}

#[test]
fn a_warning_names_a_line_of_the_file_with_the_blank_separators_in_it() {
    // The floor `[*.md]` is added before `[docs/**.md]`, and with its two
    // blank lines it moves everything below it down by four lines.
    let existing = "root = true\n[docs/**.md]\nprim_mdlint_strict = true\n[docs/wip/**.md]\nprim_mdlint_strict = false\n[docs/archive/**.md]\nprim_mdlint_strict = false\n[**/SUMMARY.md]\nprim_mdlint_strict = false\n[docs/*.md]\nprim_mdlint_strict = true\n";

    let merged = merge(existing, "docs/**.md");

    assert_eq!(merged.warnings.len(), 1, "{:?}", merged.warnings);
    let leaves_behind: Vec<&str> = merged.contents.lines().collect();
    for header in ["[**/SUMMARY.md]", "[docs/*.md]"] {
        let line_number = leaves_behind
            .iter()
            .position(|line| *line == header)
            .expect("the header is in the merged file")
            + 1;
        assert!(
            merged.warnings[0].contains(&format!("{header} (line {line_number})")),
            "{header} is line {line_number} of the merged file; got: {}",
            merged.warnings[0]
        );
    }
}
