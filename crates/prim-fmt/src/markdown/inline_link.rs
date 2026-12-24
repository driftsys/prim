//! Inline-link guard for the Markdown pass (FR-1.1a, issue #243, AD-0022).
//!
//! `dprint-plugin-markdown` 0.22 writes the parsed destination and title of an
//! inline link without the angle brackets and escapes that they need, so
//! `[a](<b c.md>)` becomes `[a](b c.md)`, which is not a link. Guard: replace
//! the special characters between the parentheses of such a link with
//! private-use characters before dprint runs, then put the original characters
//! back. One character stands for one character, so dprint wraps the text as if
//! the link were visible.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// A guarded source plus the characters it replaced.
pub(super) struct Guarded {
    pub(super) text: String,
    /// Each placeholder with the character it stands for.
    originals: BTreeMap<char, char>,
}

impl Guarded {
    pub(super) fn restore(&self, formatted: &str) -> String {
        formatted
            .chars()
            .map(|c| self.originals.get(&c).copied().unwrap_or(c))
            .collect()
    }
}

/// Hide the text between the parentheses of every inline link that dprint would
/// write in a form that may not be the same link. A link whose parentheses span
/// lines, or whose guard could change the blocks of the document, is left to
/// dprint.
pub(super) fn guard(source: &str) -> Guarded {
    guard_where(source, |link, written| {
        written != dprint_form(link) && !is_plain(link)
    })
}

fn guard_where(source: &str, is_wanted: impl Fn(&Link, &str) -> bool) -> Guarded {
    let unguarded = || Guarded {
        text: source.to_string(),
        originals: BTreeMap::new(),
    };
    if !source.contains("](") {
        return unguarded();
    }
    let referenced = numeric_references(source);
    let mut unused =
        ('\u{e000}'..='\u{f8ff}').filter(|c| !source.contains(*c) && !referenced.contains(c));
    let mut placeholders: BTreeMap<char, char> = BTreeMap::new();
    let mut text = String::with_capacity(source.len());
    let mut copied = 0;
    for link in inline_links(source) {
        let Some(inner) = between_parentheses(source, &link) else {
            continue;
        };
        let written = &source[inner.clone()];
        if written.contains(['\n', '\r'])
            || !is_wanted(&link, written)
            || could_change_blocks(source, &link, &inner)
        {
            continue;
        }
        text.push_str(&source[copied..inner.start]);
        for c in written.chars() {
            if !(c.is_ascii() && !c.is_ascii_alphanumeric() || c.is_whitespace()) {
                text.push(c);
            } else if let Some(placeholder) = placeholders.get(&c) {
                text.push(*placeholder);
            } else if let Some(placeholder) = unused.next() {
                placeholders.insert(c, placeholder);
                text.push(placeholder);
            } else {
                return unguarded();
            }
        }
        copied = inner.end;
    }
    text.push_str(&source[copied..]);

    if placeholders.is_empty() || !is_same_apart_from_links(source, &text) {
        return unguarded();
    }
    let originals = placeholders.into_iter().map(|(c, p)| (p, c)).collect();
    Guarded { text, originals }
}

/// The characters that `source` names by number, such as `&#57344;`. dprint
/// writes the character itself in a destination or title.
fn numeric_references(source: &str) -> BTreeSet<char> {
    let number = |rest: &str| {
        let (digits, radix) = match rest.strip_prefix(['x', 'X']) {
            Some(digits) => (digits, 16),
            None => (rest, 10),
        };
        let end = digits.find(|c: char| !c.is_digit(radix));
        u32::from_str_radix(&digits[..end.unwrap_or(digits.len())], radix).ok()
    };
    source
        .split("&#")
        .skip(1)
        .filter_map(|rest| char::from_u32(number(rest)?))
        .collect()
}

/// The options that `dprint-plugin-markdown` 0.22 parses with.
fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS
        | Options::ENABLE_MATH
}

struct Link {
    range: Range<usize>,
    destination: String,
    title: String,
    /// End of the last event of the link text.
    text_end: usize,
    /// The unbroken run of inline content that holds the link: a paragraph, a
    /// heading, a table cell, or the text of a tight list item. Display math and
    /// a task marker divide it, because a definition can stand after them.
    run: Range<usize>,
    is_in_table: bool,
}

/// Every inline link of `text` that is not inside an image.
fn inline_links(text: &str) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::new();
    let mut open: Option<Link> = None;
    // Links of other kinds, such as an autolink, inside the open link.
    let mut nested = 0usize;
    let mut images = 0usize;
    let mut is_in_table = false;
    let mut run: Option<Range<usize>> = None;
    let mut first_in_run = 0;

    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        let is_break =
            matches!(event, Event::DisplayMath(_) | Event::TaskListMarker(_)) && open.is_none();
        if is_inline(&event) && !is_break {
            match run.as_mut() {
                Some(run) => run.end = run.end.max(range.end),
                None => run = Some(range.clone()),
            }
        } else {
            close_run(&mut links, &mut first_in_run, run.take());
        }
        match event {
            Event::Start(Tag::Table(_)) => is_in_table = true,
            Event::End(TagEnd::Table) => is_in_table = false,
            Event::Start(Tag::Image { .. }) => images += 1,
            Event::End(TagEnd::Image) => images -= 1,
            Event::Start(Tag::Link { .. }) if open.is_some() => nested += 1,
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                title,
                ..
            }) if images == 0 => {
                open = Some(Link {
                    text_end: range.start + 1,
                    run: range.clone(),
                    range,
                    destination: dest_url.into_string(),
                    title: title.into_string(),
                    is_in_table,
                });
                continue;
            }
            Event::End(TagEnd::Link) if nested > 0 => nested -= 1,
            Event::End(TagEnd::Link) => links.extend(open.take()),
            _ => {}
        }
        if let Some(link) = open.as_mut() {
            link.text_end = link.text_end.max(range.end);
        }
    }
    close_run(&mut links, &mut first_in_run, run);
    links
}

/// Record `run` in the links found since the previous run ended.
fn close_run(links: &mut [Link], first_in_run: &mut usize, run: Option<Range<usize>>) {
    if let Some(run) = run {
        for link in &mut links[*first_in_run..] {
            link.run = run.clone();
        }
    }
    *first_in_run = links.len();
}

fn is_inline(event: &Event) -> bool {
    match event {
        Event::Start(tag) => matches!(
            tag,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ),
        Event::End(tag) => matches!(
            tag,
            TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image
        ),
        Event::Rule => false,
        _ => true,
    }
}

/// The range between the parentheses of `link`.
fn between_parentheses(source: &str, link: &Link) -> Option<Range<usize>> {
    let rest = source.get(link.text_end..link.range.end)?;
    // White space, and the quote marker of a continuation line, can stand
    // between the link text and its closing bracket.
    let bracket = rest.trim_start_matches([' ', '\t', '\n', '\r', '>']);
    let inner = bracket.strip_prefix("](")?.strip_suffix(')')?;
    let end = link.range.end - 1;
    Some(end - inner.len()..end)
}

/// What dprint writes between the parentheses.
fn dprint_form(link: &Link) -> String {
    let destination = link.destination.trim();
    match link.title.trim() {
        "" => destination.to_string(),
        title => format!("{destination} \"{title}\""),
    }
}

/// Whether dprint's form of the parsed values is the same link wherever it
/// stands: no character needs brackets or an escape.
fn is_plain(link: &Link) -> bool {
    let is_safe = |c: char| {
        c.is_ascii_alphanumeric()
            || "-._~/:?#=%@+,;!*'()".contains(c)
            || !c.is_ascii() && !c.is_whitespace() && !c.is_control()
    };
    let title = &link.title;
    link.destination.chars().all(is_safe)
        && has_balanced_parentheses(&link.destination)
        && (title.is_empty()
            || !link.destination.is_empty()
                && title.trim() == title
                && title.chars().all(|c| c == ' ' || is_safe(c)))
}

/// Nesting deeper than three levels counts as unbalanced: a parser may limit it.
fn has_balanced_parentheses(destination: &str) -> bool {
    let mut depth = 0;
    for c in destination.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if !(0..=3).contains(&depth) {
            return false;
        }
    }
    depth == 0
}

/// Whether hiding `inner` could change the blocks of the document, now or after
/// a rewrap. Two blocks depend on text inside a line. A paragraph that starts
/// like a link reference definition becomes one when a space is hidden, and a
/// line can become a table row when a `|` is hidden. The tests ignore how the
/// run is divided into lines, so that a second pass decides the same.
fn could_change_blocks(source: &str, link: &Link, inner: &Range<usize>) -> bool {
    if link.is_in_table {
        return false;
    }
    let before = &source[link.run.start..link.range.start];
    let has_other_pipe = source[link.run.start..inner.start].contains('|')
        || source[inner.end..link.run.end.max(inner.end)].contains('|');
    starts_like_definition(before) || source[inner.clone()].contains('|') && has_other_pipe
}

/// Whether `text` starts with a label and a colon, such as `[foo]:`. A line break
/// and quote markers can stand before the label.
fn starts_like_definition(text: &str) -> bool {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '>']);
    let Some(label) = text.strip_prefix('[') else {
        return false;
    };
    let mut is_escaped = false;
    for (i, c) in label.char_indices() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '[' => return false,
            ']' => return label[i..].starts_with("]:"),
            _ => {}
        }
    }
    false
}

/// Whether both texts hold the same blocks and the same inline content, apart
/// from the destinations and titles of inline links.
fn is_same_apart_from_links(left: &str, right: &str) -> bool {
    let events = |text| {
        Parser::new_ext(text, options()).map(|event| match event {
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                ..
            }) => None,
            other => Some(other),
        })
    };
    events(left).eq(events(right))
}

#[cfg(test)]
mod tests;
