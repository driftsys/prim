# AD-0022 — An inline link keeps its brackets and escapes

## Status

Accepted. Closes #243. Breaking by the AGENTS.md rule: prim's canonical output
changes for a file that holds an inline link which `dprint-plugin-markdown` 0.22
would write in a form that may not be the same link. A file that prim 0.10 left
unchanged stays unchanged.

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
a private-use character that the source does not contain. One character stands
for one character, each one column wide, so the wrapping is the same as for the
visible link. The text comes back exactly as the author wrote it.

Links are found with `pulldown-cmark` 0.11, the parser that the plugin uses.

A link is hidden only when all of these hold:

- dprint would write it differently from the source, and the destination or
  title holds a character that can need brackets or an escape. Every other link
  is written by dprint as before: `[a](<b.md>)` becomes `[a](b.md)`.
- Its parentheses are on one line.
- It does not stand in text that starts like a link reference definition
  (`[foo]:`), and it does not hold a `|` in text that holds another `|`, except
  in a table cell. There, hiding could turn the text into a definition or a
  table.

After the replacement, the text is parsed again. If anything but the
destinations and titles differs from the source, no link of the file is hidden.

## Consequences

- A link outside these conditions is formatted as by prim 0.10 and can still
  lose its brackets. prim itself never writes the parentheses of a link on two
  lines.
- A harmless spelling that holds a special character is kept as written, for
  example `[a](b&amp;c)`.
- Images do not use this guard.
- A file that holds an inline link is parsed one more time, and a file with a
  hidden link three more times.
- The guard and the `pulldown-cmark` dependency are temporary. Remove both when
  the plugin is upgraded to 0.23 or later, because these releases use another
  parser.
