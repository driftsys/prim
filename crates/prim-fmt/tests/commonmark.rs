// Formats every example of the CommonMark specification and checks that the
// result has the same meaning (FR-6.2) and is stable (FR-6.1). The examples
// that prim does not handle yet are listed below, so that a new failure and a
// correction both show up (issue #247). See `commonmark/README.md` for the source.

use prim_fmt::{FileKind, Style, format};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use serde::Deserialize;

/// prim returns an error and leaves the file unchanged.
const REFUSED: &[u32] = &[520, 549, 573, 574, 575, 587, 588, 589, 591];

/// The formatted example has another meaning.
const CHANGED: &[u32] = &[
    5, 6, 7, 61, 112, 118, 127, 129, 138, 146, 174, 192, 193, 194, 195, 196, 198, 200, 202, 205,
    206, 208, 210, 215, 216, 217, 218, 239, 240, 257, 259, 273, 274, 278, 292, 293, 313, 318, 330,
    331, 332, 333, 334, 335, 336, 337, 340, 349, 355, 438, 453, 461, 463, 469, 470, 541, 544, 550,
    558, 559, 564, 570, 640,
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

/// What a CommonMark document says, without the way it is written: one line for
/// each block, inline element, run of text and link reference definition. White
/// space in text counts as one space, because prim wraps text, and so does white
/// space in HTML.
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
    let mut text = String::new();
    let mut is_verbatim = false;
    for event in parser {
        match &event {
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => {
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
            parts.push(if is_verbatim {
                format!("verbatim {run:?}")
            } else {
                format!("text {:?}", collapse_white_space(&run).trim())
            });
        }
        match &event {
            Event::Start(Tag::CodeBlock(_)) => is_verbatim = true,
            Event::End(TagEnd::CodeBlock) => is_verbatim = false,
            _ => {}
        }
        parts.push(match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                format!("code block {:?}", &*info)
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => "code block \"\"".to_string(),
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => format!("link {:?} {:?}", &*dest_url, &*title),
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => format!("image {:?} {:?}", &*dest_url, &*title),
            Event::Code(code) => format!("code {:?}", &*code),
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
fn assert_known_failures(name: &str, known: &[u32], is_failure: impl Fn(&Example) -> bool) {
    let examples = examples();
    assert_eq!(examples.len(), 652);
    let failures: Vec<&Example> = examples.iter().filter(|e| is_failure(e)).collect();
    let new: Vec<String> = failures
        .iter()
        .filter(|e| !known.contains(&e.example))
        .map(|e| {
            format!(
                "{} ({}): {:?} -> {:?}",
                e.example,
                e.section,
                e.markdown,
                formatted(&e.markdown)
            )
        })
        .collect();
    let corrected: Vec<&u32> = known
        .iter()
        .filter(|n| !failures.iter().any(|e| e.example == **n))
        .collect();
    assert!(
        new.is_empty(),
        "examples that newly belong to {name}:\n{}",
        new.join("\n")
    );
    assert!(
        corrected.is_empty(),
        "remove the corrected examples from {name}: {corrected:?}"
    );
}

#[test]
fn examples_are_formatted() {
    assert_known_failures("REFUSED", REFUSED, |e| formatted(&e.markdown).is_none());
}

#[test]
fn examples_keep_their_meaning() {
    assert_known_failures("CHANGED", CHANGED, |e| {
        formatted(&e.markdown).is_some_and(|output| meaning(&e.markdown) != meaning(&output))
    });
}

#[test]
fn examples_are_stable() {
    assert_known_failures("UNSTABLE", UNSTABLE, |e| {
        formatted(&e.markdown).is_some_and(|once| formatted(&once).as_ref() != Some(&once))
    });
}
