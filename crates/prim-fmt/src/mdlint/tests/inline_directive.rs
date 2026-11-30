//! What a document's own `markdownlint-configure-file` / `rumdl-configure-file`
//! directive can and cannot change (AD-0012, AD-0014, #195).
//!
//! rumdl rebuilds any rule the directive names from the JSON it carries, so a
//! document can set any option of a rule the tier selected, the options prim
//! pins in `prim_config` included. prim keeps that as a per-file escape hatch.
//! These tests pin the behaviour — the reverted pins, an option prim does not
//! pin, and the one limit, a rule outside the selected tier — so a rumdl
//! upgrade that changes any of them fails here instead of going unnoticed.

use super::super::lint;

/// A two-H1 document with a front-matter title. With the pin in force the
/// front-matter title is not a heading, so only the second body H1 is a
/// duplicate. A single body H1 reports nothing either way on rumdl 0.2.69.
const FRONT_MATTER_TWO_H1: &str = "---\ntitle: X\n---\n\n# A\n\n# B\n";

const DIRECTIVE_NAMES: [&str; 2] = ["markdownlint-configure-file", "rumdl-configure-file"];

fn directive(name: &str, json: &str) -> String {
    format!("<!-- {name} {json} -->\n")
}

fn lines_of(rule: &str, source: &str, strict: bool, line_length: Option<usize>) -> Vec<usize> {
    lint(source, strict, &[], line_length)
        .iter()
        .filter(|diagnostic| diagnostic.rule == rule)
        .map(|diagnostic| diagnostic.line)
        .collect()
}

#[test]
fn md025_pin_ignores_the_front_matter_title_without_a_directive() {
    assert_eq!(
        lines_of("MD025", FRONT_MATTER_TWO_H1, true, None),
        vec![7],
        "only the second body H1 is a duplicate"
    );
}

#[test]
fn a_configure_file_directive_reverts_the_md025_front_matter_title_pin() {
    for name in DIRECTIVE_NAMES {
        for key in ["front_matter_title", "front-matter-title"] {
            let json = format!(r#"{{"MD025":{{"{key}":"title"}}}}"#);
            let source = format!("{FRONT_MATTER_TWO_H1}\n{}", directive(name, &json));
            assert_eq!(
                lines_of("MD025", &source, true, None),
                vec![5, 7],
                "{name} with {key}: the front-matter title counts as the first heading"
            );
        }
    }
}

/// One pinned MD013 option, a document where it decides the outcome, the
/// directive JSON that reverts it, and the lines MD013 reports before and
/// after the directive.
struct RevertedOption {
    option: &'static str,
    body: String,
    json: &'static str,
    pinned: Vec<usize>,
    reverted: Vec<usize>,
}

fn reverted_options() -> Vec<RevertedOption> {
    let long_words = "word ".repeat(30);
    // The excess is only the final token, which MD013 forgives unless `stern`.
    let long_last_token = format!("{}{}", "word ".repeat(14), "x".repeat(50));
    vec![
        RevertedOption {
            option: "tables",
            body: format!("# T\n\n| a | b |\n|---|---|\n| {long_words}| y |\n"),
            json: r#"{"tables":true}"#,
            pinned: vec![],
            reverted: vec![5],
        },
        RevertedOption {
            option: "code-blocks",
            body: format!("# T\n\n```\n{long_words}\n```\n"),
            json: r#"{"code-blocks":true}"#,
            pinned: vec![],
            reverted: vec![4],
        },
        RevertedOption {
            option: "code-spans",
            body: format!("# T\n\n`{long_words}`\n"),
            json: r#"{"code-spans":true}"#,
            pinned: vec![],
            reverted: vec![3],
        },
        RevertedOption {
            option: "line-length",
            body: format!("# T\n\n{long_words}\n"),
            json: r#"{"line-length":200}"#,
            pinned: vec![3],
            reverted: vec![],
        },
        RevertedOption {
            option: "stern",
            body: format!("# T\n\n{long_last_token}\n"),
            json: r#"{"stern":true}"#,
            pinned: vec![],
            reverted: vec![3],
        },
    ]
}

#[test]
fn a_configure_file_directive_reverts_each_pinned_md013_option() {
    for case in reverted_options() {
        for strict in [false, true] {
            assert_eq!(
                lines_of("MD013", &case.body, strict, Some(80)),
                case.pinned,
                "{} pinned, strict={strict}",
                case.option
            );
            for name in DIRECTIVE_NAMES {
                let json = format!(r#"{{"MD013":{}}}"#, case.json);
                let source = format!("{}\n{}", case.body, directive(name, &json));
                assert_eq!(
                    lines_of("MD013", &source, strict, Some(80)),
                    case.reverted,
                    "{name} reverts {}, strict={strict}",
                    case.option
                );
            }
        }
    }
}

#[test]
fn a_configure_file_directive_reverts_the_md013_headings_pin_in_both_directions() {
    let heading = format!("# {}\n", "word ".repeat(30));
    let name = "markdownlint-configure-file";
    let enabled = format!(
        "{heading}\n{}",
        directive(name, r#"{"MD013":{"headings":true}}"#)
    );
    let disabled = format!(
        "{heading}\n{}",
        directive(name, r#"{"MD013":{"headings":false}}"#)
    );

    assert!(lines_of("MD013", &heading, false, Some(80)).is_empty());
    assert_eq!(
        lines_of("MD013", &enabled, false, Some(80)),
        vec![1],
        "the floor tier pins headings off; the directive turns them on"
    );
    assert_eq!(lines_of("MD013", &heading, true, Some(80)), vec![1]);
    assert!(
        lines_of("MD013", &disabled, true, Some(80)).is_empty(),
        "the strict tier pins headings on; the directive turns them off"
    );
}

/// rumdl evaluates the heading, table and code-block exemptions, the
/// standalone-link and HTML-only exemptions, and the long-final-token
/// forgiveness only while MD013's own `strict` is false, so reverting `strict`
/// exposes all of them. The code-span exemption is evaluated outside that
/// branch and survives.
#[test]
fn a_configure_file_directive_reverting_md013_strict_exposes_what_strict_false_exempts() {
    let long_words = "word ".repeat(30);
    let long_last_token = format!("{}{}", "word ".repeat(14), "x".repeat(50));
    let long_link = format!("[{}](https://example.com)", "word ".repeat(14));
    let body = format!(
        "# {long_words}\n\n```\n{long_words}\n```\n\n`{long_words}`\n\n| a |\n|---|\n| {long_words}|\n\n{long_last_token}\n\n{long_link}\n"
    );
    assert!(lines_of("MD013", &body, false, Some(80)).is_empty());

    let source = format!(
        "{body}\n{}",
        directive(
            "markdownlint-configure-file",
            r#"{"MD013":{"strict":true}}"#
        )
    );
    assert_eq!(
        lines_of("MD013", &source, false, Some(80)),
        vec![1, 4, 11, 13, 15],
        "the heading, code block, table row, long final token and link-only line are reported; the code span is not"
    );
}

/// `siblings_only` is an option prim does not pin: a directive reaches the
/// options of a selected rule whether or not prim sets them.
#[test]
fn a_configure_file_directive_sets_an_option_prim_does_not_pin() {
    let headings = "# T\n\n## A\n\n### X\n\n## B\n\n### X\n";
    let source = format!(
        "{headings}\n{}",
        directive(
            "markdownlint-configure-file",
            r#"{"MD024":{"siblings_only":false,"allow_different_nesting":false}}"#
        )
    );
    assert!(lines_of("MD024", headings, true, None).is_empty());
    assert_eq!(lines_of("MD024", &source, true, None), vec![9]);
}

#[test]
fn a_directive_cannot_select_a_rule_outside_the_selected_tier() {
    let long_line = "word ".repeat(30);
    let name = "markdownlint-configure-file";

    let md013_without_a_width = format!(
        "{long_line}\n\n{}",
        directive(name, r#"{"MD013":{"line-length":20}}"#)
    );
    assert!(lines_of("MD013", &md013_without_a_width, true, None).is_empty());

    let md025_at_the_floor_tier = format!(
        "# A\n\n# B\n\n{}",
        directive(name, r#"{"MD025":{"level":1}}"#)
    );
    assert!(lines_of("MD025", &md025_at_the_floor_tier, false, None).is_empty());

    // MD047 is formatter territory: prim builds no rule for it at any tier.
    let md047_without_a_final_newline = format!("# A\n\n{}", directive(name, r#"{"MD047":{}}"#));
    assert!(
        lines_of(
            "MD047",
            md047_without_a_final_newline.trim_end(),
            true,
            Some(80)
        )
        .is_empty()
    );
}
