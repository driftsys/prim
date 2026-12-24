//! What a CommonMark document says, for the check after formatting.

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// True when `formatted` says what `source` says: the same elements in the
/// same order, with the same text, link destinations, titles and link
/// reference definitions. These differences do not count, because prim makes
/// them on purpose:
///
/// - a run of white space in text or in a code span equals one space when it
///   holds an ASCII white space character, because prim wraps text and joins the
///   lines of a code span
/// - white space at the end of a line (FR-2.1), except a hard line break
/// - empty lines at the end of a code block, an HTML block or front matter,
///   except front matter with a block scalar that keeps them (`|+`)
/// - the indentation of the lines of an HTML block; when it can have an effect
///   (see `html`), only that of the first line
/// - the case of the letter in a task marker, `[X]`
/// - the line ending, which is a setting (FR-2.3)
pub(super) fn is_same(source: &str, formatted: &str) -> bool {
    meaning(&line_feeds(source)) == meaning(&line_feeds(formatted))
}

fn line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Task lists are not enabled: the parser drops the marker of an item that does
/// not start with a paragraph, and dprint uses the same parser. Without the
/// option a marker is text, so its loss counts.
fn meaning(source: &str) -> Vec<String> {
    let (front_matter, source) = split_front_matter(source);
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_STRIKETHROUGH;
    let parser = Parser::new_ext(source, options);
    let mut definitions: Vec<String> = parser
        .reference_definitions()
        .iter()
        .map(|(label, link)| {
            let title = link.title.as_deref().unwrap_or_default();
            format!(
                "definition {label:?} {:?} {:?}",
                &*link.dest,
                trim_line_ends(title)
            )
        })
        .collect();
    definitions.sort();

    let mut parts = vec![format!("front matter {front_matter:?}")];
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
            without_line_ends(&run)
        } else if is_html_block {
            html(&run)
        } else if ends_a_line(&event) {
            collapse_white_space(run.trim_end())
        } else {
            collapse_white_space(&run)
        };
        if !run.is_empty() {
            let run = match run.strip_prefix("[X]") {
                Some(rest) if !is_code_block => format!("[x]{rest}"),
                _ => run,
            };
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
                format!(
                    "link {:?} {:?}",
                    format!("{scheme}{dest_url}"),
                    trim_line_ends(&title)
                )
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => format!("image {:?} {:?}", &*dest_url, trim_line_ends(&title)),
            Event::Code(code) => format!("code {:?}", collapse_white_space(&code)),
            Event::InlineHtml(html) => format!("inline HTML {:?}", trim_line_ends(&html)),
            other => format!("{other:?}"),
        });
    }
    parts.extend(definitions);
    parts
}

/// The front matter that starts the document, and the rest of the document. A
/// fence before an empty line or another fence does not start front matter.
fn split_front_matter(source: &str) -> (String, &str) {
    let Some((first, rest)) = source.split_once('\n') else {
        return (String::new(), source);
    };
    let fence = first.trim_end();
    let next = rest.lines().next().unwrap_or_default().trim();
    if !["---", "+++"].contains(&fence) || next.is_empty() || next == fence {
        return (String::new(), source);
    }
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == fence {
            let (front_matter, body) = (&rest[..end], &rest[end + line.len()..]);
            // A block scalar such as `|+` or `>2+` keeps the empty lines.
            let keeps_empty_lines = front_matter
                .split_whitespace()
                .any(|word| word.starts_with(['|', '>']) && word.contains('+'));
            let front_matter = if keeps_empty_lines {
                trim_line_ends(front_matter)
            } else {
                without_line_ends(front_matter)
            };
            return (format!("{fence}\n{front_matter}"), body);
        }
        end += line.len();
    }
    (String::new(), source)
}

/// False when text and `event` can stand on one line.
fn ends_a_line(event: &Event) -> bool {
    !matches!(
        event,
        Event::Start(
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ) | Event::End(
            TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image
        ) | Event::Code(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
    )
}

fn trim_line_ends(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    lines.join("\n")
}

/// `text` without white space at the end of a line and without empty lines at
/// the end.
fn without_line_ends(text: &str) -> String {
    trim_line_ends(text).trim_end_matches('\n').to_string()
}

/// The indentation counts where it often has an effect: in `<pre>`, `<textarea>`
/// and `<script>`, and with the CSS property `white-space`.
fn html(text: &str) -> String {
    let text = without_line_ends(text);
    let text = text.trim_start_matches(' ');
    let lower = text.to_ascii_lowercase();
    if ["<pre", "<textarea", "<script", "white-space"]
        .iter()
        .any(|name| lower.contains(name))
    {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().map(str::trim_start).collect();
    lines.join("\n")
}

/// Replace each run of white space that holds an ASCII white space character
/// with one space. prim can wrap at such a run.
fn collapse_white_space(text: &str) -> String {
    let mut collapsed = String::new();
    let mut run = String::new();
    for c in text.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|c| c.is_whitespace()) {
            run.push(c);
            continue;
        }
        if run.contains([' ', '\t', '\n']) {
            collapsed.push(' ');
        } else {
            collapsed.push_str(&run);
        }
        run.clear();
        collapsed.extend(c);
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
            ("a <b\r\nc='d'> e", "a <b\nc='d'> e"),
            ("[a](b 'c\r\nd')", "[a](b 'c\nd')"),
            ("*a* __b__", "_a_ **b**"),
            ("# a", "a\n="),
            ("[a](<b> 'c')", "[a](b \"c\")"),
            ("`a\n  b`", "`a b`"),
            ("```\na  \nb\n\n```", "```\na\nb\n```"),
            ("  <div>\n  a", "<div>\n  a"),
            ("<div>  \nx\n</div>", "<div>\nx\n</div>\n"),
            ("1.  a\n\n    <p>\n    b", "1. a\n\n   <p>\n    b"),
            ("<pre>\na  \n</pre>", "<pre>\na\n</pre>"),
            ("- [X] a", "- [x] a"),
            ("***\n***", "---\n\n---"),
            ("---\n---", "---\n\n---"),
            ("| a |\n| - |\n| b |", "| a   |\n| --- |\n| b   |"),
            ("a[^1]\n\n[^1]: b\n  c", "a[^1]\n\n[^1]: b c"),
            ("a ~b~", "a ~~b~~"),
            ("---\na: b  \n---\n", "---\na: b\n---\n"),
            ("a\u{a0}\n\nb\u{3000}\n", "a\n\nb\n"),
            ("a\u{3000}\nb", "a b"),
            ("- a\u{a0}\n  - b", "- a\n  - b"),
            ("a\u{a0}\\\nb", "a\u{a0}\\\r\nb"),
            ("a\rb\r\rc", "a\nb\n\nc"),
            ("<!-- a\n\n\n", "<!-- a\n"),
            ("  <PRE>\n a\n</PRE>", "<PRE>\n a\n</PRE>"),
            ("```\na\u{3000}\n```", "```\na\n```"),
            ("a <b  \nc='d'> e", "a <b\nc='d'> e"),
            ("[a](b 'c  \nd')", "[a](b 'c\nd')"),
            ("+++\na = 1  \nb = 2\n+++\n", "+++\na = 1\nb = 2\n+++\n"),
            ("---  \na: b\n--- \n", "---\na: b\n---\n"),
            ("---\na: b\n\n---\n\nx  y\n", "---\na: b\n---\n\nx y\n"),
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
            ("a[^1]\n\n[^1]: b *c*", "a[^1]\n\n[^1]: b _c_ d"),
            ("| a |\n| - |\n| b |", "| a |\n| :-: |\n| b |"),
            ("*a*", "**a**"),
            ("1. a", "2. a"),
            ("- [x] a", "- [ ] a"),
            ("a ~~b~~", "a b"),
            ("![a](b 'c')", "![a](b 'd')"),
            ("[a]: b 'c'", "[a]: b 'd'"),
            ("<a@b.c>", "[a@b.c](a@b.c)"),
            ("---\na: b\nc: d\n---\n", "---\na: b c: d\n---\n"),
            ("<pre>\na\n  b\n</pre>", "<pre>\na\nb\n</pre>"),
            ("a\u{a0}b", "a b"),
            ("- [ ] <!-- a --> b\n- [ ] c", "- <!-- a --> b\n- [ ] c"),
            ("- [x] # a\n- b", "- # a\n- [x] b"),
            ("a\n\n---\nb\n\n---\n\nc", "a\n\n---\nb\n---\n\nc"),
            ("---\na: |+\n  b\n\n---\n", "---\na: |+\n  b\n---\n"),
            ("---\na: >2+\n  b\n\n---\n", "---\na: >2+\n  b\n---\n"),
            ("---\na:\n  b: c\n---\n", "---\na:\nb: c\n---\n"),
            ("[a ](b)c", "[a](b)c"),
            ("a <b>b", "a<b>b"),
            ("<PRE>\na\n b", "<PRE>\na\nb"),
            ("<div>\na\n</div>", "<div>\nb\n</div>"),
            ("<textarea>\na\n b", "<textarea>\na\nb"),
            ("<script>\na\n b\n</script>", "<script>\na\nb\n</script>"),
            (
                "<p style='white-space: pre'>\n a",
                "<p style='white-space: pre'>\na",
            ),
        ] {
            assert!(!is_same(left, right), "{left:?} and {right:?}");
        }
    }
}
