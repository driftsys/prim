//! Guards for the Markdown pass (FR-1.1a, issue #229).
//!
//! `dprint-plugin-markdown` reads a definition list in a paragraph that holds
//! a line starting with `:`, and takes an indented code block that follows as
//! text of the definition. CommonMark has no definition lists. Guard: a
//! CommonMark parser finds the paragraphs. A paragraph with a term line and
//! `:` lines is swapped for a one-word sentinel before dprint runs and put back
//! afterwards. In every other paragraph or heading a private-use character
//! stands for the `:` of each marker while dprint runs.
//!
//! The same parse finds the HTML blocks. dprint keeps the indentation of the
//! first line of an HTML block while it indents the list around it again, so
//! that indentation is removed before dprint runs.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::meaning::split_front_matter;

/// The block extensions that dprint reads too.
const EXTENSIONS: Options = Options::ENABLE_TABLES.union(Options::ENABLE_FOOTNOTES);

/// A guarded source plus the paragraphs it replaced.
pub(super) struct Guarded {
    pub(super) text: String,
    stem: String,
    /// Stands for the `:` of each hidden marker. Absent from the source.
    colon: char,
    /// The kept paragraphs: the column of the first line, and the lines.
    paragraphs: Vec<(usize, Vec<String>)>,
}

enum Block {
    /// A paragraph, a heading, or the text of a tight list item.
    Text,
    /// An HTML block whose first line has this many spaces of its own.
    Html(usize),
}

fn is_inline(tag: &Tag) -> bool {
    use Tag::*;
    matches!(
        tag,
        Emphasis | Strong | Strikethrough | Superscript | Subscript | Link { .. } | Image { .. }
    )
}

fn is_inline_end(tag: &TagEnd) -> bool {
    use TagEnd::*;
    matches!(
        tag,
        Emphasis | Strong | Strikethrough | Superscript | Subscript | Link | Image
    )
}

/// The paragraphs, headings and HTML blocks of `source`, in order. Front matter
/// is not Markdown and has none.
fn blocks(source: &str) -> Vec<(Block, Range<usize>)> {
    let body = split_front_matter(source).1;
    let start = source.len() - body.len();
    body_blocks(body)
        .into_iter()
        .map(|(block, range)| (block, range.start + start..range.end + start))
        .collect()
}

fn body_blocks(source: &str) -> Vec<(Block, Range<usize>)> {
    let mut blocks = Vec::new();
    // Whether each open block is a list item. The parser gives no paragraph
    // for the text of a tight list item, so that text is collected here.
    let mut open: Vec<bool> = Vec::new();
    let mut item_text: Option<Range<usize>> = None;
    let mut html: Option<usize> = None;
    for (event, range) in Parser::new_ext(source, EXTENSIONS).into_offset_iter() {
        let boundary = match &event {
            Event::Start(tag) => !is_inline(tag),
            Event::End(tag) => !is_inline_end(tag),
            Event::Rule => true,
            _ => false,
        };
        if boundary && let Some(text) = item_text.take() {
            blocks.push((Block::Text, text));
        }
        match event {
            Event::Start(tag) if boundary => {
                match tag {
                    Tag::Paragraph | Tag::Heading { .. } => {
                        blocks.push((Block::Text, range.clone()));
                    }
                    Tag::HtmlBlock => html = Some(blocks.len()),
                    _ => {}
                }
                if matches!(tag, Tag::HtmlBlock) {
                    blocks.push((Block::Html(0), range.clone()));
                }
                open.push(matches!(tag, Tag::Item));
            }
            Event::End(_) if boundary => {
                open.pop();
                html = None;
            }
            Event::Rule => html = None,
            // The parser reports the indentation of an HTML block as a text
            // event with an empty range.
            Event::Text(indent)
                if range.is_empty()
                    && let Some(index) = html =>
            {
                if indent.bytes().all(|c| c == b' ') && source[..range.start].ends_with(&*indent) {
                    blocks[index].0 = Block::Html(indent.len());
                }
                html = None;
            }
            _ if open.last() == Some(&true) => {
                let start = item_text.as_ref().map_or(range.start, |text| text.start);
                item_text = Some(start..range.end);
            }
            _ => html = None,
        }
    }
    blocks
}

pub(super) fn guard(source: &str) -> Guarded {
    let stem = sentinel_stem(source);
    let colon = colon_placeholder(source);
    let mut text = String::with_capacity(source.len());
    let mut paragraphs = Vec::new();
    let mut copied = 0;
    for (block, range) in blocks(source) {
        if range.start < copied {
            continue;
        }
        if let Block::Html(indent) = block {
            text.push_str(&source[copied..range.start - indent]);
            copied = range.start;
            continue;
        }
        let body = source[range.clone()].trim_end();
        let lines: Vec<&str> = body.lines().collect();
        if !lines.iter().any(|line| definition_marker(line).is_some()) {
            continue;
        }
        text.push_str(&source[copied..range.start]);
        copied = range.start + body.len();
        let column = range.start - source[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let kept = (column, lines.iter().map(|line| line.to_string()).collect());
        if definition_marker(lines[0]).is_none()
            && is_one_paragraph(&restored_lines(&kept, "").join("\n"))
        {
            text.push_str(&format!("{stem}{}", paragraphs.len()));
            paragraphs.push(kept);
        } else {
            for line in body.split_inclusive('\n') {
                match definition_marker(line) {
                    Some(offset) => {
                        text.push_str(&line[..offset]);
                        text.push(colon);
                        text.push_str(&line[offset + 1..]);
                    }
                    None => text.push_str(line),
                }
            }
        }
    }
    text.push_str(&source[copied..]);
    Guarded {
        text,
        stem,
        colon,
        paragraphs,
    }
}

/// True when CommonMark reads `text` as one paragraph and nothing else. Lines
/// that are text only because of their indentation can start another block
/// when the paragraph is written back at another indentation.
fn is_one_paragraph(text: &str) -> bool {
    let mut starts = Parser::new_ext(text, EXTENSIONS).filter(|event| {
        matches!(event, Event::Start(tag) if !is_inline(tag)) || *event == Event::Rule
    });
    starts.next() == Some(Event::Start(Tag::Paragraph)) && starts.next().is_none()
}

/// The lines of a kept paragraph, written after `prefix`: the container prefix
/// that dprint gave the sentinel line.
fn restored_lines((column, lines): &(usize, Vec<String>), prefix: &str) -> Vec<String> {
    // On the lines after the first, quote markers stay, a footnote label becomes
    // four spaces, and every other marker becomes a space.
    let label = prefix.find("[^").and_then(|start| {
        let end = start + prefix[start..].find("]: ")? + 3;
        Some(start..end)
    });
    let mut unlabelled = prefix.to_string();
    if let Some(label) = label {
        unlabelled.replace_range(label, "    ");
    }
    let indent: String = unlabelled
        .chars()
        .map(|c| if c == '>' || c == '\t' { c } else { ' ' })
        .collect();
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .map(|(position, line)| {
            let line = if position == 0 {
                format!("{prefix}{line}")
            } else {
                // Drop the container prefix that the line has in the source.
                let own = line
                    .char_indices()
                    .take(*column)
                    .take_while(|(_, c)| matches!(c, ' ' | '\t' | '>'))
                    .last()
                    .map_or(0, |(offset, c)| offset + c.len_utf8());
                format!("{indent}{}", &line[own..])
            };
            // Whitespace hygiene strips trailing spaces, so a two-space hard
            // break is written as a backslash, as dprint does for prose.
            if position < last && line.ends_with("  ") && !line.trim().is_empty() {
                format!("{}\\", line.trim_end())
            } else {
                line
            }
        })
        .collect()
}

impl Guarded {
    /// Put the hidden colons back, and the kept lines in place of each
    /// sentinel line of `formatted`. A sentinel with text after it
    /// is not replaced; the check after formatting then refuses the file.
    pub(super) fn restore(&self, formatted: &str) -> String {
        let formatted = formatted.replace(self.colon, ":");
        if self.paragraphs.is_empty() {
            return formatted;
        }
        let mut out = String::with_capacity(formatted.len());
        for line in formatted.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            let ending = if body.len() == line.len() {
                "\n"
            } else {
                &line[body.len()..]
            };
            let kept = body.find(&self.stem).and_then(|start| {
                let number: usize = body[start + self.stem.len()..].parse().ok()?;
                Some((&body[..start], self.paragraphs.get(number)?))
            });
            match kept {
                Some((prefix, kept)) => {
                    for restored in restored_lines(kept, prefix) {
                        out.push_str(&restored);
                        out.push_str(ending);
                    }
                }
                None => out.push_str(line),
            }
        }
        out
    }
}

/// The offset of the `:` that dprint reads as a definition marker: the first
/// character after indentation and quote markers, before white space or the end
/// of the line.
fn definition_marker(line: &str) -> Option<usize> {
    let content = line.trim_start_matches([' ', '\t', '>']);
    let after = content.strip_prefix(':')?;
    (after.is_empty() || after.starts_with([' ', '\t', '\r', '\n']))
        .then_some(line.len() - content.len())
}

/// A sentinel prefix that does not occur in `source`, so restoration cannot
/// replace text the author wrote.
fn sentinel_stem(source: &str) -> String {
    let mut nonce = 0u32;
    loop {
        let stem = format!("prim-guard-{nonce}-deflist-");
        if !source.contains(&stem) {
            return stem;
        }
        nonce += 1;
    }
}

/// A private-use character that does not occur in `source`. It is one column
/// wide, as the colon is, so dprint wraps the line at the same place. A source
/// that holds all of them gets the colon itself; the check after formatting
/// then refuses the file if dprint changed its meaning.
fn colon_placeholder(source: &str) -> char {
    ('\u{e000}'..='\u{f8ff}')
        .find(|c| !source.contains(*c))
        .unwrap_or(':')
}

#[cfg(test)]
mod tests {
    use crate::markdown::format;
    use crate::{LineEnding, Style};

    /// Format `src`, and check that a second run changes nothing.
    fn fmt(src: &str) -> String {
        let once = format(src, &Style::default()).unwrap();
        assert_eq!(
            format(&once, &Style::default()).unwrap(),
            once,
            "not idempotent"
        );
        once
    }

    /// The input is not canonical elsewhere, so dprint rewrites the document
    /// and the restore step has to run.
    fn forcing_restore(src: &str) -> String {
        format!("{src}\nx  y\n")
    }

    fn assert_kept(src: &str) {
        let out = fmt(&forcing_restore(src));
        assert_eq!(out, format!("{src}\nx y\n"), "definition list changed");
        assert_eq!(fmt(&out), out, "not idempotent");
    }

    #[test]
    fn keeps_a_definition_list_on_separate_lines() {
        assert_kept("Term\n: first line\nsecond line.\n");
    }

    #[test]
    fn keeps_several_definitions_and_a_long_definition_as_written() {
        assert_kept(
            "Term two\n: a definition that is quite long and goes on and on past the eighty column wrap width\n: second definition\n",
        );
    }

    #[test]
    fn restores_two_guarded_paragraphs_in_order() {
        assert_kept("A\n: one\n\nB\n: two\n");
    }

    #[test]
    fn keeps_a_definition_list_inside_a_list_item() {
        assert_kept("- [SRS_X_0001] Title\n\n  Term\n  : first line\n  second line.\n");
    }

    #[test]
    fn re_indents_a_definition_list_when_dprint_renormalises_the_marker() {
        let out = fmt("-   Term\n    : first\n    second\n");
        assert_eq!(out, "- Term\n  : first\n  second\n");
    }

    #[test]
    fn keeps_a_definition_list_inside_a_blockquote() {
        assert_kept("> Term\n> : first line\n> second line.\n");
    }

    #[test]
    fn keeps_a_definition_list_indented_four_columns_inside_a_list_item() {
        // dprint re-indents the item's content to two columns; the definition
        // keeps its lines and is not rewrapped.
        let out = fmt("- item\n\n    Term\n    : first\n    second line   is   here\n");
        assert_eq!(
            out,
            "- item\n\n  Term\n  : first\n  second line   is   here\n"
        );
    }

    #[test]
    fn still_formats_the_text_around_a_definition_list() {
        let out = fmt("#   Title\n\nTerm\n: first line\n\nA  paragraph   with   odd spacing.\n");
        assert_eq!(
            out,
            "# Title\n\nTerm\n: first line\n\nA paragraph with odd spacing.\n"
        );
    }

    #[test]
    fn a_sibling_list_item_stays_a_sibling() {
        let out = fmt("- a\n- Term\n  : def\n- b\n\nx  y\n");
        assert_eq!(out, "- a\n- Term\n  : def\n- b\n\nx y\n");
    }

    #[test]
    fn a_lazy_continuation_line_stays_in_the_blockquote_definition() {
        let out = fmt("> Term\n> : def\nlazy   line\n");
        assert!(!out.contains("prim-guard"), "{out:?}");
        assert_eq!(out, "> Term\n> : def\n> lazy   line\n");
        let out = fmt("> > Term\n> > : def\n> lazy\n");
        assert!(!out.contains("prim-guard"), "{out:?}");
        assert_eq!(out, ">> Term\n>> : def\n>> lazy\n");
    }

    #[test]
    fn a_thematic_break_after_a_definition_ends_it() {
        let out = fmt("Term\n: def\n***\n");
        assert_eq!(out, "Term\n: def\n\n---\n");
    }

    #[test]
    fn an_indented_line_continues_the_definition() {
        assert_kept("Term\n: def\n    # not   heading\n");
    }

    #[test]
    fn only_an_ordered_item_numbered_one_interrupts_a_definition() {
        assert_kept("Term\n: def\n2. x   y\n");
        let out = fmt("Term\n: def\n1. x   y\n");
        assert_eq!(out, "Term\n: def\n\n1. x y\n");
    }

    #[test]
    fn indented_code_after_a_list_is_not_a_fence() {
        assert_kept("- item\n\npara\n\n    ```\n    code\n\nTerm\n: d   e\n");
    }

    #[test]
    fn a_closing_fence_carries_no_info_string() {
        // dprint lengthens the outer fence; the definition is what matters.
        let out = fmt("```\n```text\n```\n\nTerm\n: d   e\n");
        assert!(out.ends_with("Term\n: d   e\n"), "{out:?}");
    }

    #[test]
    fn a_backtick_fence_has_no_backtick_in_its_info_string() {
        assert_kept("``` a`b\nTerm\n: d   e\n");
    }

    #[test]
    fn trailing_spaces_on_the_last_definition_line_are_dropped() {
        assert_eq!(fmt("Term\n: a\nb  \n"), "Term\n: a\nb\n");
    }

    #[test]
    fn a_heading_directly_before_a_term_is_formatted() {
        assert_eq!(fmt("#   H\nTerm\n: d\n"), "# H\n\nTerm\n: d\n");
    }

    #[test]
    fn a_fence_directly_after_a_definition_is_separate() {
        assert_eq!(
            fmt("Term\n: def\n```\ncode\n```\n"),
            "Term\n: def\n\n```\ncode\n```\n"
        );
    }

    #[test]
    fn a_sibling_ordered_item_stays_a_sibling() {
        let src = "1. x\n2. Term\n   : d\n3. y\n\nx  y\n";
        assert_eq!(fmt(src), "1. x\n2. Term\n   : d\n3. y\n\nx y\n");
    }

    #[test]
    fn a_setext_underline_makes_a_heading_not_a_definition_list() {
        let out = fmt("Term\n: x\n---\n");
        assert!(out.starts_with("## Term"), "{out:?}");
        assert!(!out.contains("prim-guard"), "{out:?}");
        assert_eq!(fmt(&out), out);
    }

    #[test]
    fn a_colon_line_before_a_setext_underline_stays_in_the_heading() {
        assert_eq!(fmt("Term\n: x\n---\n"), "## Term : x\n");
        assert_eq!(fmt("Term\n: x\n===\n"), "# Term : x\n");
        assert_eq!(fmt("> Term\n> : x\n> ---\n"), "> ## Term : x\n");
        assert_eq!(fmt("- Term\n  : x\n  ---\n"), "- ## Term : x\n");
    }

    #[test]
    fn code_after_a_definition_stays_code() {
        let code = "\n    code   here\n    more\n";
        for paragraph in [
            "Term\n: d\n",
            "Term\n:\n",
            "Term\n:\td\n",
            "Term\n\n: d\n",
            "Term\n\n:\n",
            "Term\n\n:\td\n",
        ] {
            let out = fmt(&format!("{paragraph}{code}"));
            assert!(out.ends_with(code), "{paragraph:?} gave {out:?}");
        }
    }

    #[test]
    fn a_markspec_trailer_after_a_definition_is_kept() {
        let src = "- [A_0001] T\n\n  Body.\n\n  Term\n  : d\n\n      Id: 01ABC\n      Type: Req\n";
        assert_eq!(fmt(src), src);
        let out = fmt(&src.replace("Term\n", "Term\n\n"));
        assert!(
            out.ends_with("\n\n      Id: 01ABC\n      Type: Req\n"),
            "{out:?}"
        );
    }

    #[test]
    fn a_colon_without_white_space_is_no_marker() {
        assert_eq!(fmt("Term\n:smile: x\n"), "Term :smile: x\n");
    }

    #[test]
    fn a_placeholder_character_in_the_source_is_kept() {
        assert_eq!(fmt("\u{e000}   a\n\n: b\n: c\n"), "\u{e000} a\n\n: b : c\n");
    }

    #[test]
    fn a_heading_after_a_definition_is_still_formatted() {
        let out = fmt("Term\n: def\n#   Heading\n");
        assert!(out.contains("# Heading\n"), "{out:?}");
        assert!(out.starts_with("Term\n: def\n"), "{out:?}");
    }

    #[test]
    fn a_blockquote_after_a_definition_is_still_formatted() {
        let out = fmt("Term\n: def\n> a   b\n");
        assert!(out.starts_with("Term\n: def\n"), "{out:?}");
        assert!(out.contains("> a b\n"), "{out:?}");
    }

    #[test]
    fn a_colon_line_after_a_blank_line_is_wrapped_as_prose() {
        let out = fmt("Term\n\n: a   b\n: c   d\n");
        assert_eq!(out, "Term\n\n: a b : c d\n");
    }

    #[test]
    fn a_colon_line_in_a_fenced_block_is_left_to_the_fence_rule() {
        let src = "```text\nTerm\n: not a definition\n```\n";
        assert_eq!(fmt(src), src);
        let src = "- ```text\n  Term\n  : definition\n  ```\n";
        assert_eq!(fmt(src), src);
    }

    #[test]
    fn a_fence_inside_indented_code_does_not_switch_the_guard_off() {
        assert_kept("para\n\n    ```\n    code\n\nTerm\n: d   e\n");
    }

    #[test]
    fn keeps_a_two_space_hard_break_inside_a_definition() {
        let out = fmt("Term\n: a  \nb\n");
        assert_eq!(out, "Term\n: a\\\nb\n");
    }

    #[test]
    fn keeps_crlf_endings_around_a_definition_list() {
        let style = Style {
            end_of_line: LineEnding::CrLf,
            ..Style::default()
        };
        let src = "Term\r\n: first line\r\nsecond line.\r\n";
        assert_eq!(format(src, &style).unwrap(), src);
    }

    #[test]
    fn a_sentinel_like_text_in_the_source_is_not_replaced() {
        let src = "Term\n: d\n\nprim-guard-0-deflist-0\n\nx  y\n";
        assert_eq!(fmt(src), "Term\n: d\n\nprim-guard-0-deflist-0\n\nx y\n");
    }

    #[test]
    fn code_after_a_definition_stays_code_in_each_container() {
        for source in [
            "```text\n> ```\n```\n\nTerm\n: d\n\n    code   x\n    y\n",
            "> ```\n> code\n\nTerm\n: d\n\n    code   x\n    y\n",
            "<!--\n```\n-->\n\nTerm\n: d\n\n    code   x\n    y\n",
            "z[^1]\n\n[^1]: note\n\n    : d\n\n        code   x\n        y\n",
            "Term\r\n\r\n:\r\n\r\n    code   x\r\n    y\r\n",
            "Term\r\n\r\n:\r\nd\r\n\r\n    code   x\r\n    y\r\n",
        ] {
            let out = fmt(source);
            assert!(out.contains("code   x\n"), "{source:?} -> {out:?}");
        }
    }

    #[test]
    fn two_definition_lists_side_by_side_are_kept() {
        for (source, formatted) in [
            (" Term\n : d\n2. b\n   : e\n", "Term\n: d\n2. b\n  : e\n"),
            (
                "> Term\n> : d\n>     > x\n>     : e\n",
                "> Term\n> : d\n>     > x\n>     : e\n",
            ),
        ] {
            assert_eq!(fmt(source), formatted);
        }
    }

    #[test]
    fn text_that_would_start_another_block_is_not_kept_as_written() {
        assert_eq!(
            fmt(" Term\n : first\n    - not a list\n"),
            "Term : first - not a list\n"
        );
    }

    #[test]
    fn a_definition_list_is_kept_in_each_place() {
        for source in [
            "**Term**\n: a [link](u) and `code`\n",
            "- **Term**\n  : def\n  more\n",
            "- ***\n  Term\n  : def\n",
            "- a\n  ***\n  Term\n  : def\n  more\n",
            "[^long-label]: Some text\n    : more\n\nx[^long-label]\n",
            "> [^note]: Term\n>     : d\n>\n> x[^note]\n",
            "[^note]: > - Term\n    >   : d\n\nx[^note]\n",
            "Term\n\n: d\n\n    code   x\n    y\n",
        ] {
            assert_eq!(fmt(source), source);
        }
    }

    #[test]
    fn a_table_ends_a_definition_list() {
        assert_eq!(
            fmt("Term\n: d\n| a | b |\n|---|---|\n| 1 | 2 |\n"),
            "Term\n: d\n\n| a | b |\n| - | - |\n| 1 | 2 |\n"
        );
    }

    #[test]
    fn a_marker_before_a_line_feed_is_hidden() {
        assert_eq!(
            fmt("Term\n\n:\nd\n\n    code   x\n    y\n"),
            "Term\n\n: d\n\n    code   x\n    y\n"
        );
    }

    #[test]
    fn tab_indentation_becomes_spaces() {
        for (source, formatted) in [
            ("- a\n\n\t<!-- c -->\n", "- a\n\n  <!-- c -->\n"),
            (
                "- item\n\n\tTerm\n\t: def\n\t: more\n",
                "- item\n\n  Term\n  : def\n  : more\n",
            ),
            ("-\tTerm\n\t: def\n\tmore\n", "- Term\n  : def\n  more\n"),
        ] {
            assert_eq!(fmt(source), formatted);
        }
    }

    #[test]
    fn front_matter_is_not_read_as_markdown() {
        for source in [
            "---\ndescription: |\n  <p>Hello</p>\n---\n\n# Title\n",
            "---\nd: |\n  Use:\n\n  <example>\n  Context: x\n  </example>\n---\n\nbody\n",
            "+++\nd = '''\n  <p>x</p>\n'''\n+++\n\nx\n",
            "---\nTerm\n: d\n---\n\nTerm\n: d\n",
        ] {
            assert_eq!(fmt(source), source);
        }
        let crlf = "---\r\nd: |\r\n  <p>Hello</p>\r\n---\r\n\r\n# T\r\n";
        assert_eq!(fmt(crlf), crlf.replace("\r\n", "\n"));
    }
}
