// Formats every example of the CommonMark specification and checks that the
// result has the same meaning and is stable (FR-6.1). The examples that prim
// does not handle yet are listed below, so that a new failure and a correction
// both show up (issue #247). See `commonmark/README.md` for the source.

use prim_fmt::{FileKind, Style, format};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use serde::Deserialize;

/// prim returns an error and leaves the file unchanged.
const REFUSED: &[u32] = &[520, 549, 573, 574, 575, 587, 588, 589, 591];

/// The formatted example has another meaning.
const CHANGED: &[u32] = &[
    5, 6, 7, 61, 112, 118, 127, 129, 138, 146, 174, 192, 193, 194, 195, 196, 198, 200, 202, 205,
    206, 208, 210, 215, 216, 217, 218, 239, 240, 257, 259, 273, 274, 278, 292, 293, 313, 318, 330,
    331, 332, 333, 334, 335, 336, 337, 340, 349, 355, 438, 453, 461, 463, 469, 470, 541, 544, 550,
    558, 559, 564, 570, 640, 642,
];

/// A second run changes the formatted example again.
const UNSTABLE: &[u32] = &[
    61, 146, 174, 257, 259, 313, 330, 331, 334, 340, 461, 463, 470, 564,
];

#[derive(Deserialize)]
struct Example {
    example: u32,
    section: String,
    markdown: String,
}

fn examples() -> Vec<Example> {
    serde_json::from_str(include_str!("commonmark/examples.json")).expect("valid JSON")
}

fn formatted(source: &str) -> Option<String> {
    format(FileKind::Markdown, source, &Style::default()).ok()
}

/// What a CommonMark document says: one line for each start and end of an
/// element, each run of text, and each label with a link reference definition.
/// Two differences do not count. A run of white space in text equals one space,
/// because prim wraps text, and an HTML block can be indented. The case
/// of the letters in a label counts, although a link ignores it.
fn meaning(source: &str) -> Vec<String> {
    let parser = Parser::new(source);
    let mut definitions: Vec<String> = parser
        .reference_definitions()
        .iter()
        .map(|(label, link)| {
            let title = link.title.as_deref().unwrap_or_default();
            format!("definition {label:?} {:?} {title:?}", &*link.dest)
        })
        .collect();
    definitions.sort();

    let mut parts = Vec::new();
    // Text that the parser can divide into several events.
    let mut text = String::new();
    let mut is_code_block = false;
    let mut is_html_block = false;
    for event in parser {
        match &event {
            Event::Text(t) | Event::Html(t) => {
                text.push_str(t);
                continue;
            }
            Event::SoftBreak => {
                text.push(' ');
                continue;
            }
            _ => {}
        }
        if !text.is_empty() {
            let run = std::mem::take(&mut text);
            parts.push(if is_code_block {
                format!("text {run:?}")
            } else if is_html_block {
                format!("text {:?}", run.trim_start_matches(' '))
            } else {
                format!("text {:?}", collapse_white_space(&run))
            });
        }
        match &event {
            Event::Start(Tag::CodeBlock(_)) => is_code_block = true,
            Event::End(TagEnd::CodeBlock) => is_code_block = false,
            Event::Start(Tag::HtmlBlock) => is_html_block = true,
            Event::End(TagEnd::HtmlBlock) => is_html_block = false,
            _ => {}
        }
        parts.push(match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                format!("code block {:?}", &*info)
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => "code block \"\"".to_string(),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                let scheme = match link_type {
                    LinkType::Email => "mailto:",
                    _ => "",
                };
                format!("link {:?} {:?}", format!("{scheme}{dest_url}"), &*title)
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => format!("image {:?} {:?}", &*dest_url, &*title),
            Event::Code(code) => format!("code {:?}", &*code),
            Event::InlineHtml(html) => format!("inline HTML {:?}", &*html),
            other => format!("{other:?}"),
        });
    }
    parts.extend(definitions);
    parts
}

fn collapse_white_space(text: &str) -> String {
    let mut collapsed = String::new();
    for c in text.chars() {
        if !matches!(c, ' ' | '\t' | '\n') {
            collapsed.push(c);
        } else if !collapsed.ends_with(' ') {
            collapsed.push(' ');
        }
    }
    collapsed
}

/// Fails when the examples for which `is_failure` holds are not exactly `known`.
/// `is_failure` is `None` for an example that it cannot decide.
fn assert_known_failures(name: &str, known: &[u32], is_failure: impl Fn(&Example) -> Option<bool>) {
    let examples = examples();
    assert_eq!(examples.len(), 652);
    let mut problems = Vec::new();
    for e in &examples {
        match (is_failure(e), known.contains(&e.example)) {
            (Some(true), false) => problems.push(format!(
                "new failure, example {} ({}): {:?} -> {:?}",
                e.example,
                e.section,
                e.markdown,
                formatted(&e.markdown)
            )),
            (Some(false), true) => problems.push(format!(
                "corrected, remove example {} from the list",
                e.example
            )),
            _ => {}
        }
    }
    assert!(problems.is_empty(), "{name}:\n{}", problems.join("\n"));
}

#[test]
fn examples_are_formatted() {
    assert_known_failures("REFUSED", REFUSED, |e| {
        Some(formatted(&e.markdown).is_none())
    });
}

#[test]
fn examples_keep_their_meaning() {
    assert_known_failures("CHANGED", CHANGED, |e| {
        formatted(&e.markdown).map(|output| meaning(&e.markdown) != meaning(&output))
    });
}

#[test]
fn examples_are_stable() {
    assert_known_failures("UNSTABLE", UNSTABLE, |e| {
        formatted(&e.markdown).map(|once| formatted(&once).as_ref() != Some(&once))
    });
}

#[test]
fn meaning_ignores_the_way_a_document_is_written() {
    for (left, right) in [
        ("a\nb  c", "a b c"),
        ("*a* __b__", "_a_ **b**"),
        ("# a", "a\n="),
        ("* a", "- a"),
        ("[a](<b> 'c')", "[a](b \"c\")"),
        ("[a][b]\n\n[b]: c", "[a][B]\n\n[b]: <c>"),
        ("    a\n", "```\na\n```"),
        ("  <div>\n  a", "<div>\n  a"),
        ("a  \nb", "a\\\nb"),
    ] {
        assert_eq!(meaning(left), meaning(right), "{left:?} and {right:?}");
    }
}

#[test]
fn meaning_tells_different_documents_apart() {
    for (left, right) in [
        ("a *b*", "a*b*"),
        ("*a* b", "*a*b"),
        ("*a*", "**a**"),
        ("# a", "## a"),
        ("1. a", "2. a"),
        ("- a\n- b", "- a\n\n- b"),
        ("a  \nb", "a\nb"),
        ("`a  b`", "`a b`"),
        ("```\na  b\n```", "```\na b\n```"),
        ("```a\nb\n```", "```c\nb\n```"),
        ("[a](b)", "[a](c)"),
        ("[a](b 'c')", "[a](b 'd')"),
        ("![a](b)", "![a](c)"),
        ("![a](b 'c')", "![a](b 'd')"),
        ("<a@b.c>", "[a@b.c](a@b.c)"),
        ("[a]: b", ""),
        ("[a]: b", "[a]: c"),
        ("[a]: b 'c'", "[a]: b 'd'"),
        ("a <br> b", "a \\<br> b"),
        ("*<br>*", "*\\<br>*"),
        ("a <b c='d  e'>", "a <b c='d e'>"),
        ("<pre>\na\nb\n</pre>", "<pre>\na b\n</pre>"),
    ] {
        assert_ne!(meaning(left), meaning(right), "{left:?} and {right:?}");
    }
}
