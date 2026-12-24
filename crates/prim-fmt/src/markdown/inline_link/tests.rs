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

/// The result before the check that can refuse it (AD-0023).
fn formatted_once(source: &str) -> String {
    crate::markdown::format_once(source, &Style::default()).expect("formats")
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
        r"\<b",
        r"b\)\(c",
        r#"b " t ""#,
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
        ("<b(((c)))>", "b(((c)))"),
        (r#"<b.md> "a title""#, r#"b.md "a title""#),
        (
            "<https://e.com/a-b_c~d?e=f%20@+,;!*'#g>",
            "https://e.com/a-b_c~d?e=f%20@+,;!*'#g",
        ),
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
        "[a](<b c>\r\"t\")\n",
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
        "> $$x$$\n> [foo]: [a](<b c>) more text\n",
        "[x](<a|b>) | y\n--- | ---\n",
        "a | [x](<a|b>)\n",
    ] {
        assert!(!is_guarded(source), "guarded: {source:?}");
    }
    // On one line, hiding changes no block. dprint moves the end to a new line,
    // and then it would.
    let long = "c".repeat(66);
    let definition = format!("[foo]: [a](<b {long}>) more text\n");
    for source in [
        definition.clone(),
        format!("intro\n\n{definition}"),
        format!("| h |\n| - |\n| x |\n\n{definition}"),
        format!("$$x$$\n{definition}"),
    ] {
        assert!(!is_guarded(&source), "guarded: {source:?}");
        let once = formatted_once(&source);
        assert_eq!(formatted_once(&once), once);
    }
    for source in [
        format!("[f\\]o]: [a](<b {long}>) more text\n"),
        format!("- [ ] [foo]: [a](b\\({long}) more text\n"),
        format!("[a](<b|c>) | {long} --- | ---\n"),
    ] {
        assert!(!is_guarded(&source), "guarded: {source:?}");
    }
    // Hiding the `}` would turn the text into display math.
    assert!(!is_guarded("see [y](<d e>) and\n$$[x](<b} c>)$$ here\n"));
    // Nothing here can become a definition or a table row.
    for source in [
        "see [foo]: [a](<b c>)\n",
        "[Guide](guide.md) has options [default]: see [here](<my file.md>).\n",
        "- [ ] Fix [x]: see [doc](<my file.md>)\n",
        "[a] and [b]: see [c](<d e>)\n",
        "[a [b]: see [c](<d e>)\n",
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
    // dprint changes this text, so that both guards restore its output.
    assert_eq!(
        formatted("Term\n: \u{e001} x\n\nsome   text [a](<b c>)\n"),
        "Term\n: \u{e001} x\n\nsome text [a](<b c>)\n"
    );
    // dprint writes the character that a numeric reference names.
    assert_eq!(
        formatted("[a](<b c>) [x](&#57344;) [y](&#xE001;) [z](u \"&#XE002;\")\n"),
        "[a](<b c>) [x](\u{e000}) [y](\u{e001}) [z](u \"\u{e002}\")\n"
    );
}

#[test]
fn a_file_without_a_free_placeholder_is_not_guarded() {
    // One is free, but the link needs three.
    let used: String = ('\u{e000}'..'\u{f8ff}').collect();
    assert!(!is_guarded(&format!("{used} [a](<b c>)\n")));
}

#[test]
fn a_link_is_found_whatever_its_text_and_place() {
    for source in [
        "[](<b c>)\n",
        "[*e* b](<b c>)\n",
        "[**s** b](<b c>)\n",
        "[~~s~~ b](<b c>)\n",
        "[x<br>y](<b c>)\n",
        "[$m$ b](<b c>)\n",
        "[$$m$$ b](<b c>)\n",
        "[`c` ![i](j.png)](<b c>)\n",
        "[a  \nb](<b c>)\n",
        "[x\n\t](<b c>)\n",
        "[x<br>](<b c>)\n",
        "x\n\n[^1]: [a](<b c>)\n\ntext [^1]\n",
    ] {
        assert!(is_guarded(source), "not guarded: {source:?}");
    }
}

#[test]
fn a_byte_order_mark_does_not_change_the_result() {
    for source in [
        "[a](<b c.md>)\n",
        "see [foo]: [a](<b c.md>)\nmore text\n",
        "text\n[note]: see [a](<b c.md>)\n",
        "```markdown\n*  x\n```\n\n[a](<b c.md>)\n",
    ] {
        for marks in ["\u{feff}", "\u{feff}\u{feff}"] {
            let marked = format!("{marks}{source}");
            let result = |text: &str| {
                crate::format(FileKind::Markdown, text, &Style::default())
                    .map_err(|error| error.to_string())
            };
            assert_eq!(result(&marked), result(source));
        }
    }
}

#[test]
fn a_link_is_kept_beside_the_other_guards() {
    for source in [
        "<!-- a comment -->\n\n[a](<b c>)\n",
        "```markdown\n*  [a](<b c>)\n```\n\n[a](<b c>)\n",
        "Term\n: [a](<b c>)\n\n[a](<b c>)\n",
    ] {
        assert_eq!(formatted(source), source);
        let changed = format!("{source}\nsome   text\n");
        assert_eq!(formatted(&changed), format!("{source}\nsome text\n"));
    }
    let crlf = "[a](<b c>)\r\nand [d](<e f>)\r\n";
    assert_eq!(formatted(crlf), "[a](<b c>) and [d](<e f>)\n");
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
