//! Markdown content linting via the `rumdl` crate — **lint-only**.
//!
//! prim owns Markdown *formatting* through `dprint-plugin-markdown` (see
//! [`crate::markdown`]). This module adds a *content* linter on top: it reports
//! issues a formatter cannot and **never rewrites** — prim never invokes rumdl's
//! formatter, LSP, or file walker, only [`rumdl_lib::lint`].
//!
//! Story G3 (#59) splits rumdl's rules into two bands. The floor tier is
//! always on and runs the defect rules — rules that report something
//! objectively broken. `.editorconfig` `prim_mdlint_strict = true` adds the
//! convention tier on top. Every rule prim runs is an error: there is no
//! warning severity, so a finding's presence is its severity.
//!
//! Story G5 (#61) adds the surgical override surface on top: a standalone
//! `<!-- prim-mdlint-strict: true|false -->` line anywhere in the file
//! overrides the `.editorconfig`-resolved strict tier for that file only.
//! rumdl's own inline directives (`rumdl-disable`/`markdownlint-disable` +
//! line/next-line/file scoping) need no wiring here — `rumdl_lib::lint`
//! already applies them internally regardless of prim's `source_file: None`.
//!
//! Key guarantees:
//!
//! - `rumdl = "=0.2.69"` links with `default-features = false` (no
//!   tokio/tower-lsp/notify/rayon), so the engine stays pure and small.
//! - only the rules the tier selects are built, by name through
//!   `create_rule_by_name`, so off / formatter-territory rules never run and
//!   prim constructs none of them. A document's own inline configure-file
//!   directive cannot make `lint` report a rule outside the tier, but it can
//!   revert the options `prim_config` pins for a rule the tier selects; both
//!   are pinned by `tests::inline_directive` (#195, AD-0014).
//! - `rumdl_lib::lint` returns 1-indexed `line`/`column` diagnostics — the
//!   line:col that stories B1/D2 want (and which serde-based formats lack, per
//!   spike #42).

use std::collections::{BTreeMap, BTreeSet};

use rumdl_lib::config::{Config, MarkdownFlavor, RuleConfig};
use rumdl_lib::rule::Rule;
use rumdl_lib::rules::create_rule_by_name;
use rumdl_lib::types::LineLength;

/// A single Markdown content-lint finding, mapped out of rumdl's `LintWarning`
/// so callers never touch a rumdl type. Positions are 1-indexed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdDiagnostic {
    /// The rumdl rule code, e.g. `"MD034"`.
    pub rule: String,
    /// 1-indexed line of the finding.
    pub line: usize,
    /// 1-indexed column of the finding.
    pub column: usize,
    /// Always `true`: every rule prim runs is an error, so a reported
    /// finding's presence is its severity. There is no warning severity.
    pub is_error: bool,
    /// Human-readable message from rumdl.
    pub message: String,
}

/// One rule prim runs, and the tier at which it starts running.
///
/// There is no severity column: every rule prim runs is an error. prim reports
/// nothing it will not fail on, so a finding's presence is its severity. The
/// tier chooses *which* rules run, never how loudly they speak.
#[derive(Debug, Clone, Copy)]
struct RulePolicy {
    code: &'static str,
    tier: MarkdownTier,
}

/// The policy tier that selects a Markdown diagnostic rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownTier {
    /// Always-on rules for objectively broken Markdown.
    Floor,
    /// Convention rules enabled by `prim_mdlint_strict`.
    Strict,
    /// MD013, enabled independently by `prim_mdlint_report_line_length`.
    LineLength,
}

/// Static metadata for one Markdown rule prim can emit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkdownRuleDefinition {
    /// Stable rumdl-compatible rule identifier.
    pub code: &'static str,
    /// Description supplied by the pinned rumdl rule implementation.
    pub description: &'static str,
    /// Policy tier that selects the rule.
    pub tier: MarkdownTier,
}

/// A rule that reports something objectively broken: a dead link, a dangling
/// reference, a malformed table. Runs in both tiers.
const fn defect(rule: &'static str) -> RulePolicy {
    RulePolicy {
        code: rule,
        tier: MarkdownTier::Floor,
    }
}

/// A rule that reports a documentation convention — decidable, but it fires on
/// documents that are otherwise fine. Runs only under `prim_mdlint_strict`.
const fn convention(rule: &'static str) -> RulePolicy {
    RulePolicy {
        code: rule,
        tier: MarkdownTier::Strict,
    }
}

/// The one rule outside the tier model. `prim_mdlint_report_line_length`
/// selects MD013 into whichever tier the path already runs, so it is absent
/// from [`ACTIVE_RULES`] and gated on the resolved line length instead.
///
/// prim pins the five of its options that decide what it reports (see
/// [`prim_config`]) because MD013 is the only rule whose behaviour must track
/// the formatter's own line width. MD013 has many more options than that;
/// the rest keep rumdl's defaults.
const LINE_LENGTH_RULE: &str = "MD013";
const LINE_LENGTH_POLICY: RulePolicy = RulePolicy {
    code: LINE_LENGTH_RULE,
    tier: MarkdownTier::LineLength,
};

/// The flavor rumdl parses every document under. `Standard` is also GitHub's
/// anchor rules, which MD051 and MD080 resolve a heading against (MD073 uses
/// GitHub's slug whatever the flavor). Pinned by `tests::anchors`: `MkDocs`
/// would exempt a `#fn:` fragment from MD051, and `Quarto` or `MyST` would
/// exempt a directive fence from MD040.
const FLAVOR: MarkdownFlavor = MarkdownFlavor::Standard;

const ACTIVE_RULES: &[RulePolicy] = &[
    defect("MD042"),
    defect("MD011"),
    defect("MD052"),
    defect("MD056"),
    defect("MD062"),
    defect("MD034"),
    defect("MD051"),
    defect("MD045"),
    defect("MD075"),
    defect("MD066"),
    defect("MD068"),
    defect("MD070"),
    convention("MD040"),
    convention("MD041"),
    convention("MD080"),
    convention("MD024"),
    convention("MD036"),
    convention("MD025"),
    convention("MD001"),
    convention("MD026"),
    convention("MD053"),
    convention("MD033"),
    convention("MD059"),
    convention("MD073"),
    convention("MD067"),
];

/// Whether `rule` runs for a file at this tier.
///
/// `line_length` carries the resolved `max_line_length` when
/// `prim_mdlint_report_line_length` selected [`LINE_LENGTH_RULE`], and `None`
/// when it did not. That rule is gated on it alone: the tier chooses one of its
/// options, not whether it runs.
fn is_active(rule: &str, strict: bool, line_length: Option<usize>) -> bool {
    if rule == LINE_LENGTH_RULE {
        return line_length.is_some();
    }
    ACTIVE_RULES
        .iter()
        .any(|policy| policy.code == rule && (policy.tier == MarkdownTier::Floor || strict))
}

/// Whether `rule` names a rule prim can run in either tier. Callers validating
/// user-supplied rule ids use this so a typo can be reported rather than
/// silently matching nothing.
pub fn is_known_rule(rule: &str) -> bool {
    rule.eq_ignore_ascii_case(LINE_LENGTH_RULE)
        || ACTIVE_RULES
            .iter()
            .any(|policy| policy.code.eq_ignore_ascii_case(rule))
}

/// Every Markdown diagnostic definition prim can emit.
///
/// The policy table is the same one used by runtime selection and
/// [`is_known_rule`]. Descriptions come directly from the pinned rumdl rule
/// objects so prim carries no second rule inventory.
pub fn markdown_rule_definitions() -> Vec<MarkdownRuleDefinition> {
    let config = Config::default();
    ACTIVE_RULES
        .iter()
        .chain(std::iter::once(&LINE_LENGTH_POLICY))
        .map(|policy| {
            let rule = build_rule(policy.code, &config);
            MarkdownRuleDefinition {
                code: policy.code,
                description: rule.description(),
                tier: policy.tier,
            }
        })
        .collect()
}

/// Whether `rule` was excluded for this file by `prim_mdlint_disable`.
fn is_disabled(rule: &str, disabled: &[String]) -> bool {
    disabled
        .iter()
        .any(|excluded| excluded.eq_ignore_ascii_case(rule))
}

/// prim's canonical rumdl configuration.
///
/// MD025 counts a front-matter `title:` as a top-level heading by default, so a
/// page written the way Docusaurus and VitePress expect — front-matter title for
/// the sidebar, one body H1 for the rendered heading — reports a duplicate
/// title. Measured across six documentation sites, 123 of 139 MD025 findings
/// were that shape and only 16 were two real H1s. An empty `front-matter-title`
/// stops the rule counting page metadata as a heading.
///
/// When `line_length` is `Some`, MD013 runs, and prim sets all five of its
/// options. Four are constants that follow from what the formatter does:
/// `code-blocks` and `code-spans` are off because prim preserves fenced content
/// verbatim (FR-1.6) and keeps an unbreakable inline span on one line
/// (FR-1.1a); `tables` is off because a table row cannot carry a line break,
/// pinned rather than inherited so a future rumdl default cannot change prim's
/// output. `headings` is the fifth and the only one that varies: prim cannot
/// wrap a heading — a line break would end it and turn the remainder into a
/// paragraph — but an author can shorten the wording, which is the strict
/// tier's definition of a finding.
///
/// The limit is written to both `global.line_length` and MD013's own
/// `line-length`. rumdl decides between them with a sentinel check — it
/// overwrites the rule value with the global one whenever the rule value still
/// equals the default 80 — so an explicit 80 beside a different global would
/// silently resolve to the global. Writing the same value to both makes every
/// branch of that check produce the same answer, and keeps prim correct if
/// rumdl's precedence ever changes.
///
/// This is prim choosing its canonical defaults, not a user-facing surface:
/// there is still no way for a repository to configure a rule's options. The
/// one value a repository supplies is `max_line_length`, which prim already
/// wraps to, so the formatter and the linter cannot disagree.
fn prim_config(strict: bool, line_length: Option<usize>) -> Config {
    let mut config = Config::default();
    config.rules.insert(
        "MD025".to_string(),
        RuleConfig {
            severity: None,
            values: BTreeMap::from([(
                "front-matter-title".to_string(),
                toml::Value::String(String::new()),
            )]),
        },
    );
    if let Some(limit) = line_length {
        // `max_line_length` is a repository-supplied `usize`, and two values
        // need bounding before they reach rumdl. Zero means "no limit" to
        // `LineLength`, so the key would be a silent no-op; clamping to 1 at
        // least keeps the rule running. Neither end reports anything at zero —
        // the formatter emits one word per line and rumdl forgives a line that
        // is a single unbreakable token — so this is about keeping the config
        // well-formed, not about the two agreeing. A value above `i64::MAX` wraps
        // negative in the TOML conversion below, and rumdl rejects the whole
        // rule config and falls back to its own defaults — unpinning every
        // option set here, with `code-blocks` and `headings` back on, behind
        // three lines of rumdl's own stderr output, not a prim diagnostic.
        let limit = limit.clamp(1, i64::MAX as usize);
        config.global.line_length = LineLength::new(limit);
        config.rules.insert(
            LINE_LENGTH_RULE.to_string(),
            RuleConfig {
                severity: None,
                values: BTreeMap::from([
                    (
                        "line-length".to_string(),
                        toml::Value::Integer(limit as i64),
                    ),
                    // rumdl evaluates the table, code-block and heading skips
                    // inside `if !strict`, so those pins hold only while
                    // MD013's own `strict` is false (the code-span skip is
                    // evaluated outside it). Pinning `strict`, and `stern` with
                    // it, keeps them from becoming no-ops if rumdl's default
                    // moves.
                    ("strict".to_string(), toml::Value::Boolean(false)),
                    ("stern".to_string(), toml::Value::Boolean(false)),
                    ("code-blocks".to_string(), toml::Value::Boolean(false)),
                    ("code-spans".to_string(), toml::Value::Boolean(false)),
                    ("tables".to_string(), toml::Value::Boolean(false)),
                    ("headings".to_string(), toml::Value::Boolean(strict)),
                ]),
            },
        );
    }
    config
}

/// The rule objects the tier selects for one document, built by name.
///
/// prim builds the selected rules rather than constructing rumdl's whole set
/// and keeping the selected names: `lint` runs once per file and once per LSP
/// diagnostics request, and at rumdl 0.2.66 the whole set costs hundreds of
/// times what these names do, most of it one rule prim never runs compiling
/// a regex in its constructor (measured in #192). A name rumdl cannot
/// construct is an invariant violation of the exact pin, not a condition:
/// `tests::selection` and the rule fixtures fail the build on it, and at run
/// time [`build_rule`] panics rather than silently dropping a rule from a
/// gate. The selection is `is_active` and `is_disabled`, the same predicate
/// everything else in this module uses, applied to every name the tier table
/// and the width key can put forward.
fn selected_rules(
    cfg: &Config,
    strict: bool,
    disabled: &[String],
    line_length: Option<usize>,
) -> Vec<Box<dyn Rule>> {
    ACTIVE_RULES
        .iter()
        .map(|policy| policy.code)
        .chain([LINE_LENGTH_RULE])
        .filter(|name| is_active(name, strict, line_length) && !is_disabled(name, disabled))
        .map(|name| build_rule(name, cfg))
        .collect()
}

/// One rule object by name, from the pinned rumdl. A name it cannot build is
/// a defect in the tier table or the pin, and a gate that silently lost a
/// rule is the worse failure, so this panics; `tests::selection` pins that.
fn build_rule(name: &str, cfg: &Config) -> Box<dyn Rule> {
    create_rule_by_name(name, cfg).unwrap_or_else(|| {
        panic!("{name} is in prim's tier table but the pinned rumdl cannot build it")
    })
}

/// Lint `source` as Markdown content, returning prim's own diagnostics.
///
/// `strict = false` runs the always-on floor tier (defect rules only);
/// `strict = true` adds the convention tier on top. The tier chooses which
/// rules run — except `LINE_LENGTH_RULE` (`MD013`), where `line_length`
/// decides that and the tier chooses only whether headings are examined.
/// Every rule that runs reports an error.
///
/// `line_length` carries the resolved `max_line_length` when
/// `prim_mdlint_report_line_length` selected MD013, and `None` when it did
/// not. `None` is the previous behaviour: MD013 does not run. `disabled` subtracts
/// rule ids (case-insensitive) from whichever tier is selected — it can only
/// narrow the active set, never add to it. A file-level
/// `<!-- prim-mdlint-strict: true|false -->` directive (story G5, #61)
/// overrides `strict` for this file only — a surgical, per-file escape hatch
/// on top of the `.editorconfig`-resolved default, matching the same
/// precedence rumdl's own `rumdl-disable`/`markdownlint-disable` inline
/// directives already get (rumdl applies those inside `rumdl_lib::lint`
/// itself, independent of prim's tier table). Lint-only: `source` is
/// never modified. Only the rules the tier selects are built, by name, so
/// off/formatter-territory rules never run.
///
/// # Panics
///
/// If prim's own tier table names a rule the pinned rumdl cannot build. No
/// input reaches that: it is a defect in the table or the pin, and the test
/// suite fails on it before a release; `prim-cli` contains a panic per file
/// (AD-0017) should one ship.
pub fn lint(
    source: &str,
    strict: bool,
    disabled: &[String],
    line_length: Option<usize>,
) -> Vec<MdDiagnostic> {
    let strict = file_level_strict_override(source).unwrap_or(strict);
    let cfg = prim_config(strict, line_length);
    let rules = selected_rules(&cfg, strict, disabled, line_length);
    let selected: BTreeSet<&str> = rules.iter().map(|rule| rule.name()).collect();

    // `source_file = None` keeps this pure (no path/I/O); `verbose = false`.
    let warnings = match rumdl_lib::lint(source, &rules, false, FLAVOR, None, Some(&cfg)) {
        Ok(warnings) => warnings,
        // A linter failure must never corrupt a format run: report nothing and
        // let formatting proceed. Real error surfacing is G2's contract.
        Err(_) => return Vec::new(),
    };

    let mut diagnostics: Vec<MdDiagnostic> = warnings
        .into_iter()
        .filter_map(|warning| {
            let rule = warning.rule_name?;
            // The names of the rules `lint` handed rumdl, checked against
            // what came back. It guards the subtract-only guarantee: a rule
            // outside the selected tier, or one `prim_mdlint_disable`
            // removed, must never reach a caller as a finding.
            //
            // Under the pinned `rumdl = "=0.2.69"` this re-check is
            // unexercised, because `rumdl_lib::lint` only ever names a rule
            // from the slice it was handed. That is an assumption about a
            // dependency, not a property prim controls, and no test can reach
            // the branch: `lint` is the only entry point and builds that
            // slice itself, so no input can make the two disagree. The check
            // stays as the guarantee's last line of defence if a future rumdl
            // reports a finding under a related rule's name.
            if !selected.contains(rule.as_str()) {
                return None;
            }
            Some(MdDiagnostic {
                rule,
                line: warning.line,
                column: warning.column,
                is_error: true,
                message: warning.message,
            })
        })
        .collect();
    // rumdl returns each rule's findings as a block in the order the rules
    // were handed to it. File order is what a reader wants and what the
    // hygiene diagnostics already use, and it makes the output independent
    // of how the tier table is written.
    diagnostics.sort_by(|a, b| {
        (a.line, a.column, a.rule.as_str()).cmp(&(b.line, b.column, b.rule.as_str()))
    });
    diagnostics
}

/// Scan `source` for a standalone `<!-- prim-mdlint-strict: true|false -->`
/// line (the whole line, once trimmed, must be exactly that comment) and
/// return its boolean, or `None` if no such line is present. When several
/// occurrences exist, the last one wins — consistent with a flat, top-to-
/// bottom read of the file rather than a cascade. An unparseable value (e.g.
/// `yes`) is ignored so a typo silently falls back to the caller's `strict`
/// rather than erroring the whole lint run.
fn file_level_strict_override(source: &str) -> Option<bool> {
    source
        .lines()
        .filter_map(|line| directive_value(line.trim()))
        .next_back()
}

/// Parse one standalone `<!-- prim-mdlint-strict: <value> -->` line into its
/// boolean, or `None` if `line` isn't exactly that directive (wrong key,
/// missing comment delimiters, or an unrecognized value).
fn directive_value(line: &str) -> Option<bool> {
    let inner = line.strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let (key, value) = inner.split_once(':')?;
    if key.trim() != "prim-mdlint-strict" {
        return None;
    }
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
