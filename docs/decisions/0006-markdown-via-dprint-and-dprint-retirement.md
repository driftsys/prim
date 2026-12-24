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
- **FR-1.6:** `code_block_skip_format` keeps the content of each fence, also one
  tagged `markdown` or `md`.
- dprint's defaults give FR-1.1 canonical output (ATX headings, dash list
  markers, padded tables, normalized blank lines) and its wrapper honors the
  FR-1.1a guardrails (links not split, tables/code not wrapped, hard breaks
  preserved). Inline code stays atomic with the `wrap_code_spans` setting below.
- CommonMark accepts any input, but the plugin refuses 64 or more nested blocks
  with `FormatError::Parse`. prim also refuses a result that changes the meaning
  or is not stable (AD-0023).

Because prim used the same engine and config as the repo's dprint setup, prim's
output then **matched the existing Markdown byte-for-byte** — the migration
produced zero reformatting churn.

## Decision: use `dprint-plugin-markdown` 0.31

Release 0.31.1 replaces 0.22.1. It has its own CommonMark parser.

Each of the 652 examples of the CommonMark specification 0.31.2 is formatted by
`crates/prim-fmt/tests/commonmark.rs`:

| Examples                     | 0.22.1 | 0.31.1 |
| ---------------------------- | -----: | -----: |
| Refused                      |     65 |      1 |
| White space in code or a tag |      8 |      4 |

Both columns include the guards of prim and the check of AD-0023, which refuses
a result that changes the meaning. The refused example is a link title that
spans lines (196). The four others lose white space at a line end in code (112,
118 and 129) or in an HTML tag (642), which FR-2.1 asks for.

Settings that differ from the defaults of the plugin:

| Setting                           | Value   | Reason                                                                                                                                                                 |
| --------------------------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `wrap_code_spans`                 | `false` | FR-1.1a: inline code is not broken. It also keeps a line that ends in code on fewer lines than before, because 0.22.1 kept a line break that stood inside a code span. |
| `code_block_skip_format`          | `true`  | FR-1.6                                                                                                                                                                 |
| `code_block_preserve_indentation` | `true`  | FR-1.6                                                                                                                                                                 |
| `code_block_preserve_blank_lines` | `true`  | FR-1.6                                                                                                                                                                 |
| `html_skip_format`                | `true`  | prim does not format HTML                                                                                                                                              |

The upgrade is breaking by the AGENTS.md rule, because the layout of existing
files changes. Most changes are a code span that moves to one line and the text
around it.

These workarounds are removed, because the plugin no longer needs them:

- the inline link guard (AD-0022)
- the pass that moved text off the closing line of an HTML comment (#99)
- the guard for code fences tagged `markdown` or `md`, which
  `code_block_skip_format` replaces
- the profile override that disabled the debug assertions of
  `dprint-plugin-markdown`. They stopped on white space inside a word; the
  regression test `whitespace_inside_a_word_does_not_panic` stays.

The profile override for `dprint-core` stays: a debug build still stops on a
code span with a tab (`a_tab_in_a_code_span_does_not_panic`).

A code span that is longer than the line width now makes a long line.
`prim lint` does not report it, but another linter can: markdownlint reports it
as MD013.

Two guards stay. One keeps definition lists (AD-0021). The other removes the own
indentation of the first line of an HTML block: the plugin keeps it while it
indents the list around the block again, so the block would move into or out of
a list item.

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
