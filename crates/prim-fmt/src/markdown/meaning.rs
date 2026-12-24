//! What a CommonMark document says, for the check after formatting.

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// True when `formatted` says what `source` says: the same elements in the
/// same order, with the same text, link destinations, titles and link
/// reference definitions. These differences do not count, because prim makes
/// them on purpose: a run of white space in text or in a code span equals one
/// space (prim wraps text and joins the lines of a code span), an HTML block
/// can be indented, and a line of a code block can lose white space at its end
/// (FR-2.1), as a code block can lose empty lines at its end.
pub(super) fn is_same(source: &str, formatted: &str) -> bool {
    meaning(&line_feeds(source)) == meaning(&line_feeds(formatted))
}

/// The line ending is a setting (FR-2.3), so it does not count.
fn line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn meaning(source: &str) -> Vec<String> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES;
    let parser = Parser::new_ext(source, options);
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
        let run = std::mem::take(&mut text);
        let run = if is_code_block {
            // White space at the end of a line, and empty lines at the end of
            // the block, do not count.
            let lines: Vec<&str> = run
                .lines()
                .map(|line| line.trim_end_matches([' ', '\t']))
                .collect();
            lines.join("\n").trim_end_matches('\n').to_string()
        } else if is_html_block {
            run.trim_start_matches(' ').to_string()
        } else {
            collapse_white_space(&run)
        };
        if !run.is_empty() {
            parts.push(format!("text {run:?}"));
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
            Event::Code(code) => format!("code {:?}", collapse_white_space(&code)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_a_document_is_written_does_not_count() {
        for (left, right) in [
            ("a\nb  c", "a b c"),
            ("a\r\n\r\n    b\r\n    c\r\n", "a\n\n```\nb\nc\n```\n"),
            ("<div>\r\na\r\n</div>\r\n", "<div>\na\n</div>\n"),
            ("*a* __b__", "_a_ **b**"),
            ("# a", "a\n="),
            ("[a](<b> 'c')", "[a](b \"c\")"),
            ("`a\n  b`", "`a b`"),
            ("```\na  \nb\n\n```", "```\na\nb\n```"),
            ("  <div>\n  a", "<div>\n  a"),
        ] {
            assert!(is_same(left, right), "{left:?} and {right:?}");
        }
    }

    #[test]
    fn what_a_document_says_counts() {
        for (left, right) in [
            ("a b", "a c"),
            ("a *b*", "a*b*"),
            ("# a", "## a"),
            ("- a\n- b", "- a\n\n- b"),
            ("a  \nb", "a\nb"),
            ("`a`", "a"),
            ("```\na\n\nb\n```", "```\na\nb\n```"),
            ("```\n a\n```", "```\na\n```"),
            ("```a\nb\n```", "```c\nb\n```"),
            ("[a](b)", "[a](c)"),
            ("[a](b 'c')", "[a](b 'd')"),
            ("![a](b)", "![a](c)"),
            ("<b>a", "<i>a"),
            ("[a]: b", ""),
            ("[a]: b", "[a]: c"),
            ("| a |\n| - |\n| b |", "a\n\nb"),
            ("a[^1]\n\n[^1]: b", "a[^1]\n\n[^1]: c"),
        ] {
            assert!(!is_same(left, right), "{left:?} and {right:?}");
        }
    }
}
