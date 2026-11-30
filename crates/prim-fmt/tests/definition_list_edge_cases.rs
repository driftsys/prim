// Edge cases of the definition-list guard (AD-0021) that the guard's own unit
// tests do not pin. Every case is current behaviour, pinned on purpose.
//
// Each input is followed by `x  y`, which dprint rewrites to `x y`. That makes
// dprint rewrite the whole document, so these tests exercise the branch of
// `markdown::format` where dprint returns changed text. When dprint changes
// nothing, the restore step runs as well, on the guarded text.

use prim_fmt::{FileKind, LineEnding, Style, format};

const NON_CANONICAL_TAIL: &str = "\nx  y\n";
const CANONICAL_TAIL: &str = "\nx y\n";

fn format_markdown(source: &str) -> String {
    format(FileKind::Markdown, source, &Style::default()).expect("markdown formats")
}

/// Format `input` with a non-canonical tail, expect `expected` followed by the
/// canonical tail, and expect a second run to change nothing.
fn assert_formats_to(input: &str, expected: &str) {
    let once = format_markdown(&format!("{input}{NON_CANONICAL_TAIL}"));
    assert_eq!(
        once,
        format!("{expected}{CANONICAL_TAIL}"),
        "input {input:?}"
    );
    assert_eq!(format_markdown(&once), once, "not idempotent for {input:?}");
}

fn assert_kept(input: &str) {
    assert_formats_to(input, input);
}

#[test]
fn a_tab_indented_definition_line_is_kept() {
    assert_kept("Term\n\t: def\n");
}

#[test]
fn a_tab_indented_continuation_after_a_definition_is_kept() {
    assert_kept("Term\n: def\n\tmore\n");
}

#[test]
fn a_tab_counts_as_four_columns_so_a_tab_marker_is_not_a_list_item() {
    assert_kept("Term\n: def\n\t- not a list\n");
}

#[test]
fn four_spaces_before_a_marker_are_not_a_list_item_either() {
    assert_kept("Term\n: def\n    - not a list\n");
}

#[test]
fn a_colon_without_a_following_space_is_not_a_definition() {
    assert_formats_to("Term\n:def\n", "Term :def\n");
}

#[test]
fn a_list_item_term_has_its_lazy_definition_indented_into_the_item() {
    assert_formats_to("- Term\n: def\n", "- Term\n  : def\n");
}

#[test]
fn a_quoted_term_has_its_lazy_definition_quoted() {
    assert_formats_to("> Term\n: def\n", "> Term\n> : def\n");
}

// dprint lets an HTML block interrupt a paragraph. The guard does not: the
// guarded paragraph takes the HTML lines in, and the sentinel replaces the
// whole paragraph, so dprint never parses them. The lines are kept only while
// the term, the HTML lines and the definition line sit in one paragraph with no
// blank line.
#[test]
fn a_div_between_term_and_definition_is_kept() {
    assert_kept("Term\n<div>\n: def\n</div>\n");
}

#[test]
fn an_html_comment_between_term_and_definition_is_kept() {
    assert_kept("Term\n<!-- c -->\n: def\n");
}

#[test]
fn a_blank_line_inside_an_html_block_ends_the_guarded_paragraph() {
    assert_formats_to(
        "Term\n<div>\ncontent  here\n\nmore  text\n</div>\n: def\n",
        "Term\n\n<div>\ncontent  here\n\nmore  text\n</div>\n: def\n",
    );
}

#[test]
fn a_colon_followed_by_a_tab_is_not_a_definition() {
    assert_formats_to("Term\n:\tdef\n", "Term :\tdef\n");
}

#[test]
fn a_tab_indented_definition_in_a_list_item_is_kept_indented_into_the_item() {
    assert_formats_to("- Term\n\t: def\n", "- Term\n  : def\n");
}

#[test]
fn a_tab_after_a_quote_marker_is_normalised_to_a_space() {
    assert_formats_to("> Term\n>\t: def\n", "> Term\n> : def\n");
}

#[test]
fn a_tab_indented_definition_keeps_crlf_endings() {
    let style = Style {
        end_of_line: LineEnding::CrLf,
        ..Style::default()
    };
    let source = "Term\r\n\t: def\r\n";
    let once = format(FileKind::Markdown, source, &style).expect("markdown formats");
    assert_eq!(once, source);
    let tailed = format(FileKind::Markdown, &format!("{source}\r\nx  y\r\n"), &style)
        .expect("markdown formats");
    assert_eq!(tailed, format!("{source}\r\nx y\r\n"));
}
