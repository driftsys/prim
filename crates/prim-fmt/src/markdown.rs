//! Markdown formatting + prose wrap (FR-1.1/1.1a/1.6) via `dprint-plugin-markdown`.

use dprint_plugin_markdown::configuration::{ConfigurationBuilder, TextWrap};
use dprint_plugin_markdown::{ArenaPool, format_text};

mod definition_list;
mod meaning;

use crate::hygiene::hygiene;
use crate::{FormatError, Style};

/// Format `source` as Markdown under `style`, then apply whitespace hygiene for
/// the configured line ending and final newline.
///
/// Prose is hard-wrapped to `style.max_line_length` (else 80) with the FR-1.1a
/// guardrails honored by dprint (inline code atomic, links not split, tables and
/// fenced code not wrapped, hard breaks preserved). A definition list is kept
/// as written by prim's own guard (`definition_list`). The content of a fenced
/// code block is preserved verbatim (FR-1.6).
///
/// The result is stable (FR-6.1) and says what `source` says. Without such a
/// result this returns an error, and the caller leaves the file unchanged
/// (FR-6.3).
pub fn format(source: &str, style: &Style) -> Result<String, FormatError> {
    // dprint drops a byte-order mark. The guards must see the text that dprint
    // parses, so none may be left for it to drop.
    let source = source.trim_start_matches('\u{feff}');
    let result = until_stable(source, |text| format_once(text, style))?;
    if result == source || meaning::is_same(source, &result) {
        Ok(result)
    } else {
        Err(FormatError::MeaningChanged)
    }
}

/// The last run only confirms that the result is stable.
const MAX_RUNS: usize = 3;

/// The first result of `run` that another run does not change.
fn until_stable(
    source: &str,
    run: impl Fn(&str) -> Result<String, FormatError>,
) -> Result<String, FormatError> {
    let mut result = source.to_string();
    for _ in 0..MAX_RUNS {
        let next = run(&result)?;
        if next == result {
            return Ok(result);
        }
        result = next;
    }
    Err(FormatError::Unstable)
}

fn format_once(source: &str, style: &Style) -> Result<String, FormatError> {
    let config = ConfigurationBuilder::new()
        .line_width(style.max_line_length.unwrap_or(80) as u32)
        .text_wrap(TextWrap::Always)
        .wrap_code_spans(false)
        // FR-1.6: the content of a fence is kept, also one tagged `markdown`.
        .code_block_skip_format(true)
        .code_block_preserve_indentation(true)
        .code_block_preserve_blank_lines(true)
        .html_skip_format(true)
        .build();

    let guarded = definition_list::guard(source);
    let formatted = format_text(&guarded.text, &config, &ArenaPool::new(), |_, _, _| {
        Ok(None)
    })
    .map_err(|err| FormatError::Parse(err.to_string()))?;
    let formatted = formatted.as_deref().unwrap_or(&guarded.text);
    Ok(hygiene(&guarded.restore(formatted), style))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LineEnding;

    fn max_line_width(s: &str) -> usize {
        s.lines().map(|l| l.chars().count()).max().unwrap_or(0)
    }

    #[test]
    fn a_result_that_changes_the_meaning_is_refused() {
        let result = format("> - a\n>   > q\n", &Style::default());
        assert!(matches!(result, Err(FormatError::MeaningChanged)));
    }

    #[test]
    fn the_result_is_the_first_stable_one() {
        // Each run removes one letter until `stable` is left.
        let result = |source: &str, stable: &str| {
            until_stable(source, |text| {
                Ok(if text == stable {
                    text.to_string()
                } else {
                    text[1..].to_string()
                })
            })
        };
        assert_eq!(result("c", "c").unwrap(), "c");
        assert_eq!(result("bc", "c").unwrap(), "c");
        assert_eq!(result("abc", "c").unwrap(), "c");
        assert!(matches!(result("aabc", "c"), Err(FormatError::Unstable)));
    }

    #[test]
    fn a_code_span_that_crosses_the_width_stays_on_one_line() {
        let source = format!(
            "{}`code span that crosses the limit` end\n",
            "word ".repeat(13)
        );
        let out = format(&source, &Style::default()).unwrap();
        assert!(
            out.contains("`code span that crosses the limit`"),
            "{out:?}"
        );
    }

    #[test]
    fn a_tab_in_a_code_span_does_not_panic() {
        let source = "`a\tb`\n";
        assert_eq!(format(source, &Style::default()).unwrap(), source);
    }

    #[test]
    fn the_content_of_a_fence_is_kept_for_each_tag() {
        for tag in ["markdown", "md", "MD", "Markdown", "js", "json", ""] {
            let source = format!("```{tag}\n#    x\n*   y\n\n\n  {{ }}\n```\n");
            for marks in ["", "\u{feff}"] {
                let marked = format!("{marks}{source}");
                assert_eq!(format(&marked, &Style::default()).unwrap(), source);
            }
        }
    }

    #[test]
    fn front_matter_is_kept() {
        let source = "---\na:   b\nlist: [1,2]\n---\n\n# T\n";
        let changed = source.replace("# T", "#   T");
        assert_eq!(format(&changed, &Style::default()).unwrap(), source);
    }

    #[test]
    fn an_html_block_stays_in_its_container() {
        for (source, formatted) in [
            (
                "- a\n    - b\n\n    <!-- about a -->\n",
                "- a\n  - b\n\n  <!-- about a -->\n",
            ),
            (
                "-   item\n\n  <!-- end -->\n\n-   other\n",
                "- item\n\n<!-- end -->\n\n- other\n",
            ),
            (
                "-   step\n\n  <pre>\nraw\n  </pre>\n",
                "- step\n\n<pre>\nraw\n  </pre>\n",
            ),
        ] {
            assert_eq!(format(source, &Style::default()).unwrap(), formatted);
        }
    }

    #[test]
    fn normalizes_atx_heading_spacing() {
        let out = format("#   Title\n", &Style::default()).unwrap();
        assert!(out.contains("# Title"), "{out:?}");
    }

    #[test]
    fn hard_wraps_long_prose_to_width() {
        let para = "word ".repeat(40); // ~200 chars, no newlines
        let out = format(&format!("{para}\n"), &Style::default()).unwrap();
        assert!(out.contains('\n'), "wrapped onto multiple lines: {out:?}");
        assert!(max_line_width(&out) <= 80, "no line exceeds 80: {out:?}");
    }

    #[test]
    fn never_breaks_inline_code() {
        let long = "a ".repeat(50);
        let src = format!("{long}`do not break this code span` {long}\n");
        let out = format(&src, &Style::default()).unwrap();
        assert!(
            out.contains("`do not break this code span`"),
            "inline code intact: {out:?}"
        );
    }

    #[test]
    fn preserves_fenced_code_verbatim() {
        let src = "```js\nconst x=1\n```\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(out.contains("const x=1"), "code not reformatted: {out:?}");
    }

    #[test]
    fn never_splits_a_link_url() {
        let long = "word ".repeat(30);
        let src = format!("{long}[link](https://example.com/a/very/long/path/here)\n");
        let out = format(&src, &Style::default()).unwrap();
        assert!(
            out.contains("https://example.com/a/very/long/path/here"),
            "URL intact: {out:?}"
        );
    }

    #[test]
    fn preserves_hard_break() {
        // Two-space hard break: the two lines must stay separate.
        let out = format("line one  \nline two\n", &Style::default()).unwrap();
        let one = out.find("line one").unwrap();
        let two = out.find("line two").unwrap();
        assert!(out[one..two].contains('\n'), "hard break kept: {out:?}");
    }

    #[test]
    fn wraps_to_editorconfig_width() {
        let style = Style {
            max_line_length: Some(40),
            ..Style::default()
        };
        let para = "word ".repeat(40);
        let out = format(&format!("{para}\n"), &style).unwrap();
        assert!(max_line_width(&out) <= 40, "no line exceeds 40: {out:?}");
    }

    #[test]
    fn crlf_end_of_line_from_style() {
        let style = Style {
            end_of_line: LineEnding::CrLf,
            ..Style::default()
        };
        let out = format("# Title\n", &style).unwrap();
        assert!(out.contains("\r\n"), "{out:?}");
    }

    #[test]
    fn inline_code_spanning_a_newline_does_not_panic() {
        // dprint-core 0.67 panicked on this in a debug build.
        let src =
            "A paragraph with `format_text(input,\n&Opts) -> Result<String, Error>` inline.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(out.contains("format_text(input"), "code text kept: {out:?}");
        // Idempotent on its own output (which may keep the span across lines).
        assert_eq!(format(&out, &Style::default()).unwrap(), out);
    }

    #[test]
    fn whitespace_inside_a_word_does_not_panic() {
        // Issue #115: dprint-plugin-markdown 0.22 asserted that a word holds
        // no whitespace other than U+00A0, but it divided words at ASCII space
        // and line feed only, so a debug build panicked on any other whitespace
        // character inside a word after the first.
        const WHITESPACE: [char; 22] = [
            '\u{0009}', '\u{000b}', '\u{000c}', '\u{0085}', '\u{00a0}', '\u{1680}', '\u{2000}',
            '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}',
            '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}',
            '\u{3000}',
        ];

        for character in WHITESPACE {
            let src = format!("alpha bra{character}vo charlie\n");
            let out = format(&src, &Style::default())
                .unwrap_or_else(|error| panic!("U+{:04X}: {error}", character as u32));
            assert_eq!(out, src, "U+{:04X} must round-trip", character as u32);
        }
    }

    #[test]
    fn preserves_markdown_tagged_fence_verbatim() {
        let src = "```markdown\nThis single line is deliberately much longer than eighty columns so that the formatter would want to wrap it.\n```\n";
        let out = format(src, &Style::default()).unwrap();
        assert_eq!(out, src, "markdown fence content and tag must survive");
    }

    #[test]
    fn preserves_md_tagged_fence_and_restores_the_tag() {
        let src = "```md\n#    spaced heading stays exactly as written\n```\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(out.contains("```md\n"), "{out:?}");
        assert!(out.contains("#    spaced heading"), "{out:?}");
    }

    #[test]
    fn no_sentinel_leaks_into_output() {
        let src = "prose\n\n```markdown\ntext\n```\n\n```md\ntext\n```\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(!out.contains("prim-guard-"), "{out:?}");
    }

    #[test]
    fn does_not_join_prose_onto_a_multi_line_comment_in_a_list_item() {
        let src = "- A list item whose prose runs on for a while before the note.\n  <!-- A correction note that spans\n  more than one line and ends here. -->\n  As-built `rest.rs` omits the two count fields.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("more than one line and ends here. -->\n"),
            "the closing line must stay free of prose: {out:?}"
        );
    }

    #[test]
    fn does_not_join_prose_onto_a_single_line_comment_in_a_list_item() {
        let src = "- A list item whose prose runs on for a while before the note.\n  <!-- A single line note. -->\n  As-built `rest.rs` omits the two count fields.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("  <!-- A single line note. -->\n  As-built `rest.rs`"),
            "the closing line must stay free of prose: {out:?}"
        );
    }

    #[test]
    fn does_not_join_prose_onto_a_comment_that_opens_a_list_item() {
        let src = "- <!-- A note that is the first thing in the item. -->\n  As-built `rest.rs` omits the two count fields and more prose here.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("- <!-- A note that is the first thing in the item. -->\n  As-built"),
            "the closing line must stay free of prose: {out:?}"
        );
    }

    #[test]
    fn does_not_join_prose_onto_a_comment_in_a_nested_list_item() {
        let src = "- outer\n  - A nested item whose prose runs on for a while before the note.\n    <!-- A single line note. -->\n    As-built `rest.rs` omits the two count fields.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("    <!-- A single line note. -->\n    As-built `rest.rs`"),
            "continuation keeps the nested indent: {out:?}"
        );
    }

    #[test]
    fn leaves_an_author_written_join_alone() {
        // The author put the prose after the `-->` themselves. That already
        // renders as raw HTML; re-breaking it would change the document just as
        // much as introducing the join does.
        let src = "- A list item.\n  <!-- A note. --> Prose the author put on the comment line.\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("<!-- A note. --> Prose the author put on the comment line."),
            "author's own line kept: {out:?}"
        );
    }

    #[test]
    fn comment_like_text_in_a_fenced_block_is_untouched() {
        let src = "- item\n\n  ```html\n  <!-- fenced --> trailing text\n  ```\n";
        let out = format(src, &Style::default()).unwrap();
        assert!(
            out.contains("<!-- fenced --> trailing text"),
            "fenced content verbatim: {out:?}"
        );
    }

    #[test]
    fn is_idempotent_with_a_comment_in_a_list_item() {
        let src = "- A list item whose prose runs on for a while before the note.\n  <!-- A correction note that spans\n  more than one line and ends here. -->\n  As-built `rest.rs` omits the two count fields.\n";
        let once = format(src, &Style::default()).unwrap();
        let twice = format(&once, &Style::default()).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn is_idempotent() {
        let src = "#  Heading\n\nA  paragraph   with   odd spacing that goes on and on and on past the wrap width here.\n\n- item\n- item\n";
        let once = format(src, &Style::default()).unwrap();
        let twice = format(&once, &Style::default()).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn is_idempotent_with_a_markdown_tagged_fence() {
        let src = "#  Heading\n\n```markdown\nThis single line is deliberately much longer than eighty columns so that the formatter would want to wrap it.\n```\n";
        let once = format(src, &Style::default()).unwrap();
        let twice = format(&once, &Style::default()).unwrap();
        assert_eq!(once, twice);
    }
}
