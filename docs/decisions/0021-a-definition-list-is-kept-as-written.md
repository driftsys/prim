# AD-0021 — A definition list is kept as written

## Status

Accepted. Closes #229. Breaking by the AGENTS.md rule: prim's canonical output
changes for a file that holds a definition list: the definition-list paragraph
used to be rewrapped into one paragraph and is now kept as written. The rest of
the file is formatted as before.

## Context

`markspec fmt` keeps a definition list in an entry body
(driftsys/markspec#1010):

```markdown
Term
: first line
second line.
```

CommonMark has no definition lists, so `dprint-plugin-markdown` parses that text
as one paragraph and rewraps it to `Term : first line second line.`. The `:`
marker is lost, and a file that `markspec fmt` formatted fails
`prim fmt --check`.

## Options

1. **Rewrap after dprint, then split at each `:` marker.** Keeps the wrap width.
   Rejected: the split has to guess where a marker was, and a term that contains
   `:`, or a rewrap that puts `:` at a line start by chance, gives a wrong
   result.
2. **Guard the paragraph before dprint runs, and restore it afterwards.** The
   lines are never rewrapped.
3. **Add definition-list support to dprint.** Out of reach for prim: it is an
   upstream change, and the plugin follows CommonMark.

## Decision

Option 2, in `crates/prim-fmt/src/markdown/definition_list.rs`. A paragraph
whose first line does not itself start with a colon and a space, and that holds
a later line starting with a colon and a space, is replaced by a one-word
sentinel paragraph before dprint runs. The original lines come back afterwards,
re-indented to the container prefix dprint gave the sentinel line. A two-space
hard break inside the paragraph is written back as a trailing backslash, as
dprint does for prose, because whitespace hygiene would strip the spaces.

The paragraph ends where a block ends it: at a blank line, a fence, an ATX
heading, a thematic break, a deeper blockquote, or a list item. A line with
fewer quote markers is a lazy continuation and stays in the paragraph. A bullet
or an ordered item numbered 1 ends it at any position. A marker to the left of
the paragraph's content column is a sibling or enclosing item and ends it
whatever its number. A setext underline (`---` or `===`) makes the paragraph a
heading, so the guard leaves it to dprint. Fenced code and indented code are
never inspected; a line indented four columns past the innermost list item is
code. The sentinel carries a nonce, as the fence-language guard does, so it
cannot match text the author wrote.

## Consequences

- Definition text is not wrapped to the line width. The author's line breaks
  stay, which matches how prim already treats an HTML comment that ends a line.
- A definition line longer than the width is therefore not shortened by
  `prim fmt`. With `prim_mdlint_report_line_length` on, `prim lint` reports
  MD013 on it, so a repository that formats with prim can still see that finding
  there. This is the second exception beside headings.
- The guarded text is one list item, one quote run or one plain paragraph. The
  items and paragraphs around it are formatted as before.
- A definition line after a blank line is a separate paragraph and is wrapped as
  prose.
- The result is stable under repeated formatting.

## Pinned edge cases

`crates/prim-fmt/tests/definition_list_edge_cases.rs` pins these cases, each
followed by a line that dprint rewrites. That line makes dprint return changed
text, so the test covers the branch where the guard restores the paragraph in
dprint's rewritten document. The restore step also runs when dprint changes
nothing.

- A definition line indented with a tab is kept as written, also with CRLF line
  endings.
- A tab-indented continuation line after a definition is kept as written.
- A tab counts as four columns, so a tab-indented `- not a list` after a
  definition is a continuation, as is the same line with four spaces.
- `Term` followed by `:def`, with no space after the colon, is not a definition
  and is joined as prose: `Term :def`. A colon followed by a tab is not a
  definition either: `Term :<tab>def`.
- A term that starts with a list marker keeps its lazy definition on a separate
  line and indents it into the item: `- Term` then `: def`. A tab-indented
  definition under such a term is indented the same way.
- A term that starts with a quote marker keeps its lazy definition on a separate
  line and quotes it: `> Term` then `> : def`. A tab after the quote marker
  becomes a space.
- An HTML block between the term and the definition (`<div>` or an HTML comment)
  is kept as written while the term, the HTML lines and the definition line are
  in one paragraph with no blank line. dprint itself lets an HTML block
  interrupt a paragraph. The guard does not stop at an HTML block, so the HTML
  lines join the guarded paragraph, the sentinel replaces the whole paragraph,
  and dprint never parses them.
- A blank line inside the HTML block ends the guarded paragraph. That paragraph
  then holds no definition line, so dprint formats the text as it does without
  the guard and puts a blank line between the term and the HTML block.

`prim lint` reports MD013 on a long definition line when
`prim_mdlint_report_line_length` is on, and `prim fmt --check` still passes on
that file, so a long definition line is never format drift.

The fixture `check_passes_on_a_definition_list` in
`crates/prim-cli/tests/markdown.rs` is written by hand. Replacing it with real
`markspec fmt` output is deferred until the installed `markspec` keeps
definition lists (driftsys/markspec#1010).
