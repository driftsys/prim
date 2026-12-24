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

CommonMark has no definition lists. `dprint-plugin-markdown` 0.22 parsed that
text as one paragraph and rewrapped it to `Term : first line second line.`. The
`:` marker was lost, and a file that `markspec fmt` formatted failed
`prim fmt --check`.

Release 0.31 (AD-0006) parses definition lists itself, but reads more as a
definition than CommonMark and markspec do:

- An indented code block after a definition becomes text of the definition, and
  its lines are joined. The trailer of a markspec entry is such a block, so
  `Id: 01ABC` and `Type: Req` ended on one line, and `markspec fmt` and
  `prim fmt` changed the file in turn without end.
- `Term`, `: x`, `===` is no heading any more.

## Options

1. **Rewrap after dprint, then split at each `:` marker.** Keeps the wrap width.
   Rejected: the split has to guess where a marker was, and a term that contains
   `:`, or a rewrap that puts `:` at a line start by chance, gives a wrong
   result.
2. **Guard the paragraph before dprint runs, and restore it afterwards.** The
   lines are never rewrapped.
3. **Let the plugin format definition lists.** Rejected because of the two
   differences above. It also rewraps the text of a definition, which
   `markspec fmt` keeps.

## Decision

Option 2, in `crates/prim-fmt/src/markdown/definition_list.rs`. A paragraph
whose first line does not itself start with a definition marker, and that holds
a later line starting with one, is replaced by a one-word sentinel paragraph
before dprint runs. A definition marker is what the plugin reads as one: a colon
before a space, a tab or the end of the line. The original lines come back
afterwards, re-indented to the container prefix dprint gave the sentinel line. A
two-space hard break inside the paragraph is written back as a trailing
backslash, as dprint does for prose, because whitespace hygiene would strip the
spaces.

`pulldown-cmark` finds the paragraphs, so the guard does not decide itself where
a paragraph, a fence or a list item starts and ends. The sentinel carries a
nonce, so it cannot match text the author wrote. A line that ends with the
sentinel is replaced, and the text before the sentinel is its container prefix.

A paragraph is kept as written only when its lines, at their new indentation,
are still one paragraph. An indented `- a` in a definition is text, but at the
start of a line it would be a list. Such a paragraph, one that starts with a
marker, and a heading are formatted as prose. There, a private-use character
that the source does not contain stands for the colon of each marker while
dprint runs. dprint then sees the prose or the heading that CommonMark sees. The
character is one column wide, so the wrapping is the same.

A source can hold all 6,400 private-use characters, and dprint can join a
sentinel with other text. The check of the result (AD-0023) then refuses the
file when its meaning would change.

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
- The result is stable under repeated formatting (FR-6.2a).
