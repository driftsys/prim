# AD-0022 — An inline link keeps its brackets and escapes

## Status

Superseded by the upgrade of the plugin to 0.31 (AD-0006), which keeps the
brackets and escapes of these links. White space at the end of a title is
dropped. A file with white space at the start of a title is refused (AD-0023).
The guard described here was removed before a release contained it. Closed #243.
Breaking by the AGENTS.md rule: prim's canonical output changes for a file that
holds an inline link which `dprint-plugin-markdown` 0.22 would write in a form
that may not be the same link.

## Context

`dprint-plugin-markdown` 0.22 writes the parsed destination and title of an
inline link, without the angle brackets and escapes that they need:

| Source          | dprint 0.22   |
| --------------- | ------------- |
| `[a](<b c.md>)` | `[a](b c.md)` |
| `[a](<b(c.md>)` | `[a](b(c.md)` |
| `[a](b\(c.md)`  | `[a](b(c.md)` |

None of the results is a link.

## Options

1. **Hide the text between the parentheses before dprint runs, and restore it
   afterwards.** dprint computes the layout with the final width.
2. **Repair the links after dprint ran.** Rejected: the layout was computed for
   another width, and a broken link in the output cannot be matched with its
   source.
3. **Upgrade the plugin.** Release 0.23.0 and later keep the brackets. Rejected
   for this fix: with prim's configuration, 0.31.1 changes 42 of the 63 Markdown
   files of this repository, because it also wraps text in other places.

## Decision

Option 1, in `crates/prim-fmt/src/markdown/inline_link.rs`. Each special
character and each white-space character between the parentheses is replaced by
a private-use character that the source neither contains nor names by number
(`&#57344;`). One character stands for one character, so the wrapping is the
same as for the visible link. The text comes back exactly as the author wrote
it.

Links are found with `pulldown-cmark` 0.11, the parser that the plugin uses. The
plugin drops a byte-order mark, so every leading one is removed first. Both then
parse the same text.

A link is hidden only when all of these hold:

- dprint would write it differently from the source, and the parsed values can
  need brackets, quotes or escapes: a special character or white space in the
  destination, a special character in the title, white space at an end of the
  title, or a title without a destination. Every other link is written by dprint
  as before: `[a](<b.md>)` and `[a](b\.md)` become `[a](b.md)`.
- Its parentheses are on one line.
- It does not stand in text that starts with a label and a colon (`[foo]:`), and
  it does not hold a `|` in text that holds another `|`, except in a table cell.
  There, hiding could turn the text into a link reference definition or a table.
  Text here is a paragraph, a heading or the text of a list item, and display
  math or a task marker divides it.

After the replacement, the text is parsed again. If anything but the
destinations and titles differs from the source, no link of the file is hidden.

## Consequences

- A link outside these conditions can still lose its brackets. When that changes
  the meaning, prim leaves the file unchanged and reports it (AD-0023).
- A spelling whose parsed value holds a special character is kept as written,
  even where dprint's form would be the same link, for example `[a](b&amp;c)`.
- Images do not use this guard.
- In a table, a delimiter cell can be one column too narrow for each ideographic
  space (U+3000) in a hidden link, because the placeholder is one column wide.
  The next run can correct the width.
- A file is refused (AD-0023) when a footnote reference stands on the line after
  a link, because the space before it is lost on the second run: `[t](<b c>)`,
  line break, `[^1]`.
- In each run of the formatter, a file that holds an inline link is parsed one
  more time, and a file with a hidden link three more times.
- The guard is temporary. Remove it when the plugin is upgraded, because later
  releases use another parser. Release 0.23.0 still writes `[a](<> "t")` without
  the brackets, so run the tests of the guard against the new release first.
  Keep the `pulldown-cmark` dependency: the check of the result uses it
  (AD-0023).
