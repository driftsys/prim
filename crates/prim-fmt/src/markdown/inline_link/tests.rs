use dprint_plugin_markdown::configuration::{ConfigurationBuilder, TextWrap};
use dprint_plugin_markdown::format_text;

use super::*;
use crate::{FileKind, Style};

fn is_guarded(source: &str) -> bool {
    guard(source).text != source
}

fn formatted(source: &str) -> String {
    crate::format(FileKind::Markdown, source, &Style::default()).expect("formats")
}

/// dprint's output without any guard of prim.
fn dprint(source: &str, width: u32) -> String {
    let config = ConfigurationBuilder::new()
        .line_width(width)
        .text_wrap(TextWrap::Always)
        .build();
    format_text(source, &config, |_, _, _| Ok(None))
        .expect("formats")
        .unwrap_or_else(|| source.to_string())
}

#[test]
fn a_link_that_dprint_would_break_is_kept_as_written() {
    for inner in [
        "<b c.md>",
        "<b(c.md>",
        r#"<b c.md> "t""#,
        r"b\(c.md",
        r"<b\>c d.md>",
        "b&#32;c.md",
        "b&amp;amp;c",
        r#"b "ti\"tle""#,
        "b 'ti\"tle'",
        r#"<> "t""#,
        "<b((((c))))>",
        r"\ ",
        "<b\u{a0}>",
        "b\u{a0}",
    ] {
        let source = format!("[a]({inner})\n");
        assert!(is_guarded(&source), "not guarded: {source:?}");
        assert_eq!(formatted(&source), source);
    }
}

#[test]
fn a_link_that_dprint_writes_correctly_is_left_to_dprint() {
    for (inner, expected) in [
        ("b.md", "b.md"),
        ("<b.md>", "b.md"),
        ("<b(c)d.md>", "b(c)d.md"),
        ("<>", ""),
        ("b 'T'", r#"b "T""#),
        (r#" b  "t" "#, r#"b "t""#),
        ("<é.md>", "é.md"),
    ] {
        let source = format!("[a]({inner})\n");
        assert!(!is_guarded(&source), "guarded: {source:?}");
        assert_eq!(formatted(&source), format!("[a]({expected})\n"));
    }
}

#[test]
fn a_link_that_needs_no_guard_is_not_guarded() {
    for source in [
        "`[a](<b c>)`\n",
        "```text\n[a](<b c>)\n```\n",
        "    [a](<b c>)\n",
        "<div>\n[a](<b c>)\n</div>\n",
        "![a](<b c>)\n",
        "![x [a](<b c>)](y.png)\n",
        "[a]\n\n[a]: <b c>\n",
        // dprint writes these exactly as they are.
        "[a](b&c)\n",
        "[a](b((((c)))))\n",
        // A known limit: the parentheses span two lines.
        "[a](<b c>\n\"t\")\n",
    ] {
        assert!(!is_guarded(source), "guarded: {source:?}");
    }
}

#[test]
fn a_guard_that_could_change_the_blocks_is_not_applied() {
    for source in [
        "[foo]: [a](<b c>)\nmore text\n",
        "- [foo]: [a](<b c>)\n  more text\n- next\n",
        "> [foo]: [a](<b c>)\n> more text\n",
        "[x](<a|b>) | y\n--- | ---\n",
        "a | [x](<a|b>)\n",
    ] {
        assert!(!is_guarded(source), "guarded: {source:?}");
    }
    // One of the two conditions alone is no reason.
    for source in [
        "see [foo]: [a](<b c>)\n",
        "[x](<a b>) | y\n",
        "[x](<a|b>) y\n",
        "| h |\n| - |\n| [x](<a\\|b>) [y](<c\\|d>) |\n",
        "> [x\n> ](<b c>)\n",
        "[x <https://example.com> y](<b c>)\n",
    ] {
        assert!(is_guarded(source), "not guarded: {source:?}");
    }
}

#[test]
fn restore_gives_the_source_back() {
    for source in [
        "[a](<b c.md>) and [d](<e f.md> \"t\")\n",
        "\u{e000}\u{e002} [a](<b \u{e001}c.md>) \u{e003}\n",
        "[one\ntwo](<b c>) [`x]` ![i](j.png)](<k l>)\n",
    ] {
        let guarded = guard(source);
        assert_ne!(guarded.text, source);
        assert_eq!(guarded.restore(&guarded.text), source);
    }
}

#[test]
fn a_placeholder_never_stands_for_text_of_the_author() {
    let source = "Term \u{e000}\n: \u{e001} [a](<b c>)\n\n\u{e002} [a](<b\u{e000} c>) \u{e003}\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn hiding_a_link_does_not_change_the_layout() {
    // Every link is hidden here, also one that dprint writes correctly, so
    // that dprint's output for the visible link is the expected output.
    let words = "word ".repeat(12);
    let link = r#"[a link](https://example.com/a-b_c?d=e#f "a title")"#;
    let sources = [
        format!("{words}{link} {words}{link} {words}\n"),
        format!("- {words}{link} {words}\n  1. {link} {words}\n"),
        format!("> {words}{link} {words}\n"),
        format!(
            "| a | b | c | d |\n| - | :- | -: | :-: |\n| {link} | {link} | {link} | {link} |\n| x | x | x | x |\n"
        ),
    ];
    for source in &sources {
        let guarded = guard_where(source, |_, _| true);
        assert_ne!(&guarded.text, source);
        for width in [40, 80] {
            assert_eq!(
                guarded.restore(&dprint(&guarded.text, width)),
                dprint(source, width)
            );
        }
    }
}

#[test]
fn a_change_outside_the_link_destinations_is_seen() {
    let source = "[a](<b c>) text\n";
    assert!(is_same_apart_from_links(source, "[a](x) text\n"));
    for other in [
        "[a](x) other\n",
        "[a](x) text\n\nmore\n",
        "# [a](x) text\n",
        "text\n",
    ] {
        assert!(!is_same_apart_from_links(source, other), "{other:?}");
    }
}
