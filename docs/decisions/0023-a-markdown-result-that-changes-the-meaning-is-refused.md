# AD-0023 — A Markdown result that changes the meaning is refused

## Status

Accepted. Part of #247. Breaking by the AGENTS.md rule: prim formatted some
files before that it now leaves unchanged and reports.

## Context

`dprint-plugin-markdown` parses a document and writes it again. For some input
the new text says something else: a link reference definition is deleted, a code
block becomes a paragraph, or a list is divided. prim corrected such cases one
at a time with a guard before or after the plugin (AD-0021, AD-0022). A case
without a guard damaged the file without a message.

## Options

1. **Add a guard for each known case.** Rejected as the only protection: it does
   not help with a case that nobody has found.
2. **Compare the source and the result, and refuse a result that differs.**
3. **Write the formatted file and print a warning.** Rejected: the damage is
   already on disk, and `prim fmt` often runs in a hook, where nobody reads the
   warning.

## Decision

Option 2, in `crates/prim-fmt/src/markdown/meaning.rs`. `format` runs the
formatter until the result is stable, at most three runs, and then parses the
source and the result with `pulldown-cmark`. The two must have the same elements
in the same order, with the same text, link destinations, titles and link
reference definitions. These differences do not count, because prim makes them
on purpose:

- a run of white space in text or in a code span equals one space, unless the
  run holds only other characters than ASCII white space, such as U+00A0
- white space at the end of a line, except a hard line break
- empty lines at the end of a code block, an HTML block or front matter, except
  front matter with a block scalar that keeps them (`|+`)
- the indentation of an HTML block; when the block holds `<pre>`, `<textarea>`,
  `<script>` or `white-space`, only the indentation of its first line
- the case of the letter in a task marker, `[X]`
- the line ending

The check does not use the task list option of the parser. With it, the parser
drops the marker of an item that does not start with a paragraph. The plugin
uses the same parser, so the check would not see that loss.

A file that fails is reported under FR-6.3's grading: an error for a named file,
a warning in a directory walk. A walk therefore still formats the other files.

## Consequences

- `prim lint` does not format a Markdown file, so it also reports the findings
  of a file that `prim fmt` refuses.
- A file can stay unformatted until its cause has a guard or its author rewrites
  the passage.
- The check can refuse a correct result, because it compares the elements and
  not the rendered page.
- The check cannot see a change that `pulldown-cmark` does not see, for example
  in a definition list or in math.
- A file that is already formatted is not parsed again. Other files take about
  twice as long.
