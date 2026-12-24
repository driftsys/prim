# AD-0006 — Markdown via `dprint-plugin-markdown`, and retiring dprint

## Context

FR-1.1/1.1a/1.6 require canonical Markdown with hard-wrapped prose, guardrails
(never break inline code, split links, or wrap tables/fenced code; preserve hard
breaks), and verbatim fenced code. This is the last per-format pass. The repo
already formatted its Markdown with **dprint** (the `markdown` wasm plugin,
`lineWidth 80`, `textWrap always`), gated by a required CI job — so prim taking
over Markdown overlaps and, per the issue, should replace it.

## Decision: `dprint-plugin-markdown` as a library

`dprint-plugin-markdown` — the same engine the repo already used, now a Rust
dependency of `prim-fmt`, in a `markdown` module. `prim_fmt::format` dispatches
`FileKind::Markdown` to it.

- `format_text(text, &Configuration, &ArenaPool, code_block_cb)` returns the
  formatted text, or `None` when nothing changes.
- Config from `Style`: `line_width = max_line_length.unwrap_or(80)`,
  `text_wrap = TextWrap::Always` (FR-1.1 hard wrap). EOL/final newline stay with
  `hygiene`.
- **FR-1.6 via the callback:** `format_code_block_text` returns `Ok(None)`, so
  dprint never reformats embedded code — fenced blocks pass through verbatim.
- dprint's defaults give FR-1.1 canonical output (ATX headings, dash list
  markers, padded tables, normalized blank lines) and its wrapper honors the
  FR-1.1a guardrails (inline code atomic, links not split, tables/code not
  wrapped, hard breaks preserved).
- CommonMark accepts any input, and no example of its specification gives an
  error, so the `FormatError::Parse` arm is defensive.

Because prim used the same engine and config as the repo's dprint setup, prim's
output then **matched the existing Markdown byte-for-byte** — the migration
produced zero reformatting churn.

## Decision: use `dprint-plugin-markdown` 0.31

Release 0.31.1 replaces 0.22.1. It has its own CommonMark parser.

Each of the 652 examples of the CommonMark specification 0.31.2 is formatted by
`crates/prim-fmt/tests/commonmark.rs`:

| Examples                        | 0.22.1 | 0.31.1 |
| ------------------------------- | -----: | -----: |
| Refused with an error           |      9 |      0 |
| Meaning or code content changes |     64 |      5 |
| A second run changes the result |     14 |      0 |

The five examples are trailing white space in code (112, 118 and 129), a link
title that spans lines (196) and white space in an HTML tag (642).

Settings that differ from the defaults of the plugin:

| Setting                           | Value   | Reason                                                                                                                                                                 |
| --------------------------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `wrap_code_spans`                 | `false` | FR-1.1a: inline code is not broken. It also keeps a line that ends in code on fewer lines than before, because 0.22.1 kept a line break that stood inside a code span. |
| `code_block_preserve_indentation` | `true`  | FR-1.6                                                                                                                                                                 |
| `code_block_preserve_blank_lines` | `true`  | FR-1.6                                                                                                                                                                 |
| `html_skip_format`                | `true`  | prim does not format HTML                                                                                                                                              |
| `front_matter_skip_format`        | `true`  | prim does not format front matter                                                                                                                                      |

The upgrade is breaking by the AGENTS.md rule, because the layout of existing
files changes. Most changes are a code span that moves to one line and the text
around it.

These workarounds are removed, because the plugin no longer needs them:

- the inline link guard (AD-0022)
- the pass that moved text off the closing line of an HTML comment (#99)
- the profile overrides that disabled the debug assertions of `dprint-core` and
  `dprint-plugin-markdown`. The assertions stopped on a code span with a line
  break and on white space inside a word. The regression tests stay:
  `inline_code_spanning_a_newline_does_not_panic` and
  `whitespace_inside_a_word_does_not_panic`.

A code span that is longer than the line width now makes a long line.
`prim lint` does not report it, but another linter can: markdownlint reports it
as MD013.

Two guards stay: the one for definition lists (AD-0021), and the one for code
fences tagged `markdown` or `md`, which the plugin formats without a call to the
callback.

## Decision: retire dprint

dprint existed in this repo solely to format Markdown. With prim owning it:

- `dprint.json` is deleted.
- `justfile` `fmt`/`lint` call `prim` instead of `dprint fmt`/`dprint check`.
- The CI `Dprint` job is replaced by a `prim self-check` job
  (`cargo run -p prim-cli -- --check .`); the gate's `needs` is updated.
- `markdownlint` stays as an independent lint (it checks content rules prim does
  not). prim and markdownlint agree on the repo's Markdown.

prim now formats all of its own connective tissue — its stated purpose.

## Consequences

`dprint-plugin-markdown` (and the shared `dprint-core`/`jsonc-parser` stack from
AD-0003) are `prim-fmt` dependencies. With Markdown done, **all per-format
passes (FR-1.1–1.6) are implemented**; Milestone 3 is complete. The
`.md`-as-hygiene- vehicle behavioural tests were retargeted to `.txt` orphans,
completing the migration of those tests off owned-but-now-structured file types.

---

Satisfies: FR-1.1 (Markdown canonical + prose wrap), FR-1.1a (wrap guardrails),
FR-1.6 (fenced code verbatim), FR-3.4/6.2 (no reorder / data unchanged).\
Related: AD-0003 (JSON via dprint-plugin-json; the fallible `format` API and the
shared dprint-core stack), `docs/design/system.md`,
`crates/prim-fmt/src/markdown.rs`.
