//! Named, deterministic contract-validation gates (ticket
//! `.kranz/tickets/contract-validation-gates.md`, KRZ-327 wedge).
//!
//! The contract-authoring defect class — the escapes documented in-repo by
//! the m-66aff8 a3 vacuous-filter incident (AGENTS.md anti-vacuity rule) and
//! the SUSPECT classes [`crate::contract_lint`] detects at approval — becomes
//! a set of NAMED gates registered through the first-class gate interface
//! ([`crate::gate`], KRZ-311). Each gate's name IS the defect-class name, so
//! the class travels verbatim into every verdict, approval decision, and
//! rendered report:
//!
//! - **`vacuous-filter`** — a test-gate command whose success can be vacuous:
//!   a `cargo test` (or similar test-runner) pipeline whose grep does not
//!   anchor a nonzero count (the `test result: ok. [1-9]` guard), or a filter
//!   substring that collides with an existing test name in the repo (the
//!   m-66aff8 a3 shape: `refus` matched the pre-existing
//!   `dirty_tracked_tree_is_refused_...`, gating green with zero
//!   implementation). Static and fast: it greps test files for the substring,
//!   it never compiles anything. The collision signal runs only where the
//!   work has NOT landed yet (approval) — at the final gate a well-formed
//!   filter collides with its own just-landed tests by design. This gate is
//!   also the engine's one SCORED gate (KRZ-315): its confidence score is
//!   the share of its applicable signal surface it could fully determine —
//!   see [`VacuousFilterAnalysis`].
//! - **`wrong-polarity`** — an assertion that passes BECAUSE its target is
//!   absent rather than because the property holds: a negated grep
//!   (`! grep -q pattern <path>`) or a neutralized one
//!   (`grep -q ... || true`) whose target path does not exist in the tree
//!   being checked. Deterministic: check the path's existence.
//! - **`host-shell-syntax`** — a command written in syntax the shell that
//!   will run it does not honor. Judged against the shell the mission's
//!   validation and final-gate contract commands run under
//!   ([`crate::contract_shell`]): under POSIX `sh` it always passes; under
//!   `cmd.exe` it names `$NAME` expansion, command substitution,
//!   single-quoted arguments, a leading `!` negation and `;` sequencing.
//!   The Windows field report behind it: a contract authored in POSIX
//!   syntax failed every check under `cmd` with the work already correct.
//! - **`passes-on-base`** — the existing `PassedOnBase` lint class,
//!   graduated: a command assertion that already exits zero on the untouched
//!   base tree (a correctly-scoped "the work landed" assertion must FAIL
//!   before the work lands; the m-0c885b `a6` inverted-grep did not). This
//!   gate is constructed from the approval-time lint report, so it only runs
//!   where that report exists.
//! - **`env-sensitive`** — a check whose verdict depends on the environment
//!   rather than the tree: `$HOME`/`~`/absolute user paths, wall-clock `date`
//!   comparisons, or unproxied network tools (`curl`/`wget`) in the command
//!   text.
//! - **`swallowed-output`** — an assertion shape that leaves no evidence on
//!   failure: `NAME=$(cmd 2>&1) && printf '%s' "$NAME" | grep -q …` captures
//!   `cmd`'s output into `NAME` but only ever prints it piped into the next
//!   stage, and `cmd 2>&1 | grep -qE …` sends `cmd`'s output straight into a
//!   quiet grep with nothing captured anywhere. Either way, a failing run's
//!   stdout/stderr never reaches the gate's own stdout or stderr, so the
//!   scrubbed tail the engine keeps alongside the finding (runs under
//!   `runs/contract-output/`) is the ONLY evidence a reviewer gets — and
//!   these shapes throw even that away before it is captured. The
//!   recommended visible form prints the capture unconditionally and keeps
//!   the original exit status: `out=$(cmd 2>&1); rc=$?; printf '%s\n'
//!   "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test
//!   result: ok\. [1-9]'`. KNOWN FALSE NEGATIVES (the conservative-pass
//!   posture): `export NAME=$(cmd)` (the assignment word is `export`, not
//!   `NAME=…`), a print nested inside a `$(...)` the flat lexer cannot see
//!   into, and any shape split across `;`-separated *statements* that this
//!   module's flat word/segment view cannot join back into one pipeline.
//!   KNOWN FALSE POSITIVES: a direct `grep -q pattern file` at the end of an
//!   unrelated `&&`/`;` chain reads a FILE, not a captured command's output,
//!   but is still flagged when something earlier in the command happens to
//!   pipe into it; a `tee` whose target is not actually stderr or a durable
//!   file still exempts the gate (the heuristic only checks that `tee` ran,
//!   not its target).
//!
//! A seventh gate, [`UNCOVERED_STANDARD_GATE`], lives in the sibling
//! [`crate::contract_standard_gates`] module rather than here: it is
//! approval-only (it is never registered by [`register_contract_gates`],
//! so it never runs at the final gate or in pack surfaces) and compares the
//! contract against an operator-configured list rather than inspecting
//! command shape.
//!
//! WHY the analysis is deliberately conservative: these gates run over
//! model-authored shell without a parser, so every rule only fires on a
//! shape it can fully account for — an undeterminable path (glob, variable,
//! tilde), an unparseable grep, or an unfamiliar test runner is a PASS, never
//! a guess. The regression bar is the repo's own well-formed contract
//! commands (`.kranz/merge-gates.json`, the [`crate::contract_lint`] test
//! fixtures): those must pass all gates unchanged. The vacuous-filter
//! confidence score (KRZ-315) exists to make that conservative pass VISIBLE:
//! a verdict resting partly on undetermined surface scores below 1.0, so the
//! recorded series can route it to a human instead of letting "passed
//! because we could not tell" read as "verified".
//!
//! WHY the posture is advisory: approval blocking behavior is unchanged by
//! this ticket. The gates SURFACE named verdicts — through the existing
//! `emit_decision` path at approval and at the final gate, and through the
//! lint section of plan.md — they do not refuse approval and do not add
//! findings. Recording the verdict is the deliverable; gate-refusal policy
//! is a separate operator decision.
//!
//! Like [`crate::contract_lint`], this module takes plain inputs and does
//! not depend on `MissionEngine`, so it is unit-testable in isolation.

use crate::contract_lint::{AssertionLint, AssertionLintOutcome, ContractLintReport};
use crate::contract_shell::{HostShell, ShellKind};
use crate::gate::{
    ArtefactRef, Gate, GateKind, GateOutcome, GatePipeline, GateReport, GateVerdict,
};
use crate::types::{Assertion, AssertionCheck};
use std::path::{Path, PathBuf};

/// Defect-class names — the gate identities carried into every verdict.
pub const VACUOUS_FILTER: &str = "vacuous-filter";
pub const WRONG_POLARITY: &str = "wrong-polarity";
pub const HOST_SHELL_SYNTAX: &str = "host-shell-syntax";
pub const PASSES_ON_BASE: &str = "passes-on-base";
pub const ENV_SENSITIVE: &str = "env-sensitive";
pub const SWALLOWED_OUTPUT: &str = "swallowed-output";
/// Approval-only; see [`crate::contract_standard_gates`]. Not registered by
/// [`register_contract_gates`].
pub const UNCOVERED_STANDARD_GATE: &str = "uncovered-standard-gate";

/// One command assertion reduced to what the static gates inspect.
#[derive(Debug, Clone)]
struct CommandCheck {
    id: String,
    command: String,
}

/// Collect the contract's `check: command` assertions as [`CommandCheck`]s —
/// the same filter [`crate::contract_lint`] applies before running them.
fn command_checks(contract: &[Assertion]) -> Vec<CommandCheck> {
    contract
        .iter()
        .filter(|a| a.check == AssertionCheck::Command)
        .filter_map(|a| {
            a.command.as_deref().map(|command| CommandCheck {
                id: a.id.clone(),
                command: command.to_string(),
            })
        })
        .collect()
}

/// Build and evaluate the contract-gate pipeline, returning one
/// [`GateReport`] per registered gate in ticket order (vacuous-filter,
/// wrong-polarity, host-shell-syntax, passes-on-base, env-sensitive,
/// swallowed-output).
///
/// `lint` is the approval-time base-tree lint report when it exists
/// (approve time); the `passes-on-base` gate is only registered then — at
/// the final gate the work has landed, so passing on base is expected and
/// the class is meaningless. `tree_root` is the tree the path-existence and
/// filter-collision checks run against (the repo root at approve time, the
/// active root at the final gate). `shell` is the shell the mission's
/// validation and final-gate contract commands run under — the
/// `host-shell-syntax` gate judges against it.
///
/// Returns an empty vec when the contract has no command assertions —
/// mirroring [`ContractLintReport::is_empty`], so callers surface nothing.
pub(crate) fn contract_gate_reports(
    contract: &[Assertion],
    lint: Option<&ContractLintReport>,
    tree_root: &Path,
    shell: &HostShell,
) -> Vec<GateReport> {
    let mut pipeline = GatePipeline::new();
    register_contract_gates(&mut pipeline, contract, lint, tree_root, shell);
    pipeline.evaluate()
}

/// Register the engine floor gates into `pipeline` WITHOUT evaluating —
/// the composition seam for surfaces that evaluate the floor together with
/// MORE gates (the pack contract's final-gate surface, ticket
/// `.kranz/tickets/pack-contract-gates-prompts.md`). Registration order IS
/// the evaluation order within the pipeline's deterministic section
/// (gate.rs), so a caller building a shared pipeline must call this FIRST:
/// the floor then precedes anything registered later by construction, and a
/// pack can add to the floor but never precede or displace it.
///
/// Registers nothing when the contract has no command assertions (the same
/// emptiness rule as [`contract_gate_reports`]). `lint`, `tree_root` and
/// `shell` carry the same meaning as there.
pub(crate) fn register_contract_gates(
    pipeline: &mut GatePipeline,
    contract: &[Assertion],
    lint: Option<&ContractLintReport>,
    tree_root: &Path,
    shell: &HostShell,
) {
    let checks = command_checks(contract);
    if checks.is_empty() {
        return;
    }
    pipeline
        .register(Box::new(VacuousFilterGate {
            checks: checks.clone(),
            repo_root: tree_root.to_path_buf(),
            // The filter-collision signal is only meaningful BEFORE the work
            // lands: at approval the new tests must not exist yet, while at
            // the final gate a well-formed filter collides BY DESIGN (the
            // tests it gates on just landed). `lint` exists exactly at
            // approval (passes-on-base is keyed on it the same way).
            filter_collision: lint.is_some(),
        }))
        .register(Box::new(WrongPolarityGate {
            checks: checks.clone(),
            tree_root: tree_root.to_path_buf(),
        }))
        .register(Box::new(HostShellSyntaxGate {
            checks: checks.clone(),
            shell: shell.kind,
            label: shell.label(),
        }));
    if let Some(lint) = lint {
        pipeline.register(Box::new(PassesOnBaseGate {
            results: lint.results.clone(),
        }));
    }
    pipeline
        .register(Box::new(EnvSensitiveGate {
            checks: checks.clone(),
        }))
        .register(Box::new(SwallowedOutputGate { checks }));
}

/// Names of the gates that failed, in pipeline order — the defect-class
/// names a caller folds into a headline.
pub fn failed_gate_names(reports: &[GateReport]) -> Vec<&str> {
    reports
        .iter()
        .filter(|r| !r.outcome.passed())
        .map(|r| r.name.as_str())
        .collect()
}

/// Render the named-verdict block shared by the approval-decision detail
/// and the plan.md lint section: one `- <class>: PASS|FAIL` line per gate,
/// with the failing gate's per-assertion findings indented beneath it.
pub fn render_gate_verdicts(reports: &[GateReport]) -> String {
    render_verdict_block("named contract gates (defect classes):", reports)
}

/// [`render_gate_verdicts`] with a caller-chosen header line — the pack
/// contract's final-gate surface renders the same per-gate block under its
/// own header rather than the contract-defect one.
pub fn render_verdict_block(header: &str, reports: &[GateReport]) -> String {
    let mut out = String::from(header);
    for report in reports {
        let verdict = match report.outcome.verdict {
            GateVerdict::Pass => "PASS",
            GateVerdict::Fail => "FAIL",
        };
        out.push_str(&format!("\n- {}: {verdict}", report.name));
        if let Some(detail) = &report.outcome.artefact.detail {
            for line in detail.lines() {
                out.push_str(&format!("\n  {line}"));
            }
        }
    }
    out
}

/// Shared verdict shape: any findings means the gate FAILs and the findings
/// become the artefact detail; none means PASS.
pub(crate) fn outcome_from_findings(name: &str, findings: Vec<String>) -> GateOutcome {
    let artefact = ArtefactRef::new(format!("contract gate {name}"));
    if findings.is_empty() {
        GateOutcome::pass(artefact)
    } else {
        GateOutcome::fail(artefact.with_detail(findings.join("\n")))
    }
}

// ---------------------------------------------------------------------------
// vacuous-filter
// ---------------------------------------------------------------------------

/// The `vacuous-filter` gate: static analysis of test-runner pipelines and
/// `cargo test` filter substrings (see the module docs).
struct VacuousFilterGate {
    checks: Vec<CommandCheck>,
    repo_root: PathBuf,
    /// Whether the filter-collision signal runs. It is only meaningful
    /// BEFORE the work lands (approval): a well-formed filter names the
    /// not-yet-written tests, so it must collide with nothing. At the final
    /// gate the same filter collides BY DESIGN — the tests it gates on just
    /// landed — so the signal is disabled there (the unanchored-grep signal
    /// is phase-independent and always runs).
    filter_collision: bool,
}

impl Gate for VacuousFilterGate {
    fn name(&self) -> &str {
        VACUOUS_FILTER
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        let analysis =
            vacuous_filter_analysis(&self.checks, &self.repo_root, self.filter_collision);
        // The score ATTACHES to the stated verdict — `with_score` has no
        // path back to the verdict (gate.rs), so a pass with a low score
        // stays a pass and a fail with a high one stays a fail.
        let score = analysis.score();
        let mut outcome = outcome_from_findings(VACUOUS_FILTER, analysis.findings);
        if let Some(score) = score {
            outcome = outcome.with_score(score.score, score.threshold);
        }
        outcome
    }
}

/// The threshold [`VacuousFilterGate`] judges its confidence score against
/// (KRZ-315): 1.0, full determinability. The gate's posture is that every
/// rule fires only on shapes it can fully account for (module docs), so any
/// score below 1.0 means part of the verdict rests on the conservative pass
/// rather than a verified shape — exactly the low-confidence evaluation a
/// later slice routes back to a human.
const VACUOUS_FILTER_SCORE_THRESHOLD: f64 = 1.0;

/// The vacuous-filter analysis of one contract's command assertions: the
/// per-assertion findings PLUS the analysis coverage behind the verdict
/// (KRZ-315 — this gate's honest graded measure, and the reason it is the
/// engine's scored demonstration gate). Coverage counts the signal surface
/// the gate could fully DETERMINE against the surface it could only pass
/// conservatively:
///
/// - **determined** — a test-runner pipeline's grep whose pattern parsed
///   (the `[1-9]` anchor was actually checked), and each `cargo test`
///   filter whose collision scan ran. The verdict on these surfaces rests
///   on evidence.
/// - **undetermined** — a test-runner pipeline whose grep pattern was
///   undeterminable (e.g. a `-f` pattern file). Today such a pipeline
///   PASSES without its anchor ever being checked (the conservative pass
///   the module docs promise); the coverage count is what keeps that from
///   reading as verification.
struct VacuousFilterAnalysis {
    findings: Vec<String>,
    determined: u64,
    undetermined: u64,
}

impl VacuousFilterAnalysis {
    /// The gate's confidence in its verdict: the share of the applicable
    /// signal surface it fully determined, judged against
    /// [`VACUOUS_FILTER_SCORE_THRESHOLD`]. `None` when NOTHING applied — no
    /// test-runner greps and no cargo filters: the gate examined no graded
    /// surface at all, and inventing a confidence there would be the
    /// vacuous shape this gate exists to catch (absence over invention,
    /// KRZ-315). Never consulted to compute the verdict (gate.rs).
    fn score(&self) -> Option<crate::gate::GateScore> {
        let total = self.determined + self.undetermined;
        (total > 0).then_some(crate::gate::GateScore {
            score: self.determined as f64 / total as f64,
            threshold: VACUOUS_FILTER_SCORE_THRESHOLD,
        })
    }
}

/// Analyze the contract's command assertions for the vacuous-filter class.
/// Two independent signals, both static:
///
/// 1. A test-runner invocation (`cargo test`, `cargo nextest run`,
///    `npm test`, `pytest`, `go test`) sharing a command with a grep whose
///    pattern anchors no nonzero count. Zero matching tests still print
///    `test result: ok. 0 passed` — the AGENTS.md anti-vacuity rule exists
///    because `grep -q 'test result: ok'` gates green on it. The anchor we
///    recognize is the `[1-9]` digit class the rule prescribes.
/// 2. A `cargo test <filter>` whose filter substring names an EXISTING test
///    fn in the repo — the m-66aff8 a3 collision, where the gate passes on
///    pre-existing tests with zero implementation. Checked by grepping test
///    files' `fn` names, never by compiling. Runs only when
///    `filter_collision` is set (approval — see [`VacuousFilterGate`]).
///
/// Each signal also records its coverage into the returned
/// [`VacuousFilterAnalysis`] (the gate's confidence basis, KRZ-315); the
/// findings and the coverage come from the SAME walk so they can never
/// drift.
fn vacuous_filter_analysis(
    checks: &[CommandCheck],
    repo_root: &Path,
    filter_collision: bool,
) -> VacuousFilterAnalysis {
    let mut findings = Vec::new();
    let mut determined = 0u64;
    let mut undetermined = 0u64;
    for check in checks {
        let words = lex(&check.command);
        let segments = segments(&words);

        if segments.iter().any(|s| is_test_runner(&s.words)) {
            for segment in &segments {
                let Some(args) = grep_invocation_args(&segment.words) else {
                    continue;
                };
                let Some(patterns) = grep_patterns(args) else {
                    // The anchor signal APPLIES (a test-runner pipeline
                    // greps its output) but the pattern is undeterminable:
                    // the pipeline passes without its anchor ever being
                    // checked — counted, never guessed at.
                    undetermined += 1;
                    continue;
                };
                determined += 1;
                if !patterns.iter().any(|p| p.contains("[1-9]")) {
                    findings.push(format!(
                        "[{}] test-runner pipeline's grep anchors no nonzero count \
                         (missing the `[1-9]` guard — zero matching tests still print \
                         `test result: ok.`): `{}`",
                        check.id, check.command
                    ));
                }
            }
        }

        if !filter_collision {
            continue;
        }
        for segment in &segments {
            if let Some(filter) = cargo_test_filter(&segment.words) {
                // The collision scan IS the full analysis of this surface —
                // it ran, so the surface is determined whether or not it
                // finds a collision.
                determined += 1;
                if let Some(site) = find_test_name_collision(repo_root, &filter) {
                    findings.push(format!(
                        "[{}] cargo test filter `{filter}` collides with an existing \
                         test at {site} — the gate can pass on pre-existing tests with \
                         zero implementation; the filter must match ONLY the \
                         not-yet-written tests: `{}`",
                        check.id, check.command
                    ));
                }
            }
        }
    }
    VacuousFilterAnalysis {
        findings,
        determined,
        undetermined,
    }
}

/// True when the segment invokes a recognized test runner. Conservative:
/// only the exact runner shapes count — anything else is not analyzed.
fn is_test_runner(words: &[Word]) -> bool {
    let Some(first) = words.first() else {
        return false;
    };
    match first.text.as_str() {
        "cargo" => {
            let rest: Vec<&str> = words[1..].iter().map(|w| w.text.as_str()).collect();
            rest.first() == Some(&"test")
                || (rest.first() == Some(&"nextest") && rest.get(1) == Some(&"run"))
        }
        "pytest" | "py.test" => true,
        "go" => words.get(1).is_some_and(|w| w.text == "test"),
        "npm" | "yarn" | "pnpm" => {
            let rest: Vec<&str> = words[1..].iter().map(|w| w.text.as_str()).collect();
            rest.first() == Some(&"test")
                || (rest.first() == Some(&"run") && rest.get(1) == Some(&"test"))
        }
        _ => false,
    }
}

/// Extract the `cargo test` filter substring from a segment, or None when
/// the segment is not a `cargo test` invocation or carries no filter.
/// Skips flags (and the values of flags that take one) and redirection
/// words (`2>&1`, `>out`) so none of those is mistaken for the filter.
fn cargo_test_filter(words: &[Word]) -> Option<String> {
    if words.first().map(|w| w.text.as_str()) != Some("cargo") {
        return None;
    }
    if words.get(1).map(|w| w.text.as_str()) != Some("test") {
        return None;
    }
    /// Cargo flags that consume the following word as their value.
    const VALUE_FLAGS: &[&str] = &[
        "-p",
        "--package",
        "--test",
        "--bench",
        "--bin",
        "--example",
        "--features",
        "--exclude",
        "--config",
        "--target",
        "--profile",
        "-j",
        "--jobs",
        "--manifest-path",
        "--message-format",
        "--target-dir",
    ];
    let mut iter = words[2..].iter().peekable();
    while let Some(word) = iter.next() {
        let text = word.text.as_str();
        if text == "--" {
            continue;
        }
        if text.contains('>') || text.contains('<') {
            continue;
        }
        if let Some(flag) = text.strip_prefix('-') {
            if !flag.is_empty() && !text.contains('=') && VALUE_FLAGS.contains(&text) {
                iter.next();
            }
            continue;
        }
        return Some(text.to_string());
    }
    None
}

/// First repo site where `filter` names an existing test fn: a `fn <ident>`
/// whose identifier contains `filter`, in a `.rs` file, with a
/// `#[test]`-family attribute in the lines just above it (so helper fns and
/// non-test code never collide). Returns a `path:line (fn ident)` label.
/// Dependency/build dirs (`target`, `node_modules`, hidden dirs) are
/// skipped; the walk never compiles anything.
fn find_test_name_collision(repo_root: &Path, filter: &str) -> Option<String> {
    let mut files = Vec::new();
    collect_rs_files(repo_root, &mut files);
    for file in files {
        let Ok(body) = std::fs::read_to_string(&file) else {
            continue;
        };
        let lines: Vec<&str> = body.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(ident) = fn_ident_after(line, "fn ") else {
                continue;
            };
            if !ident.contains(filter) {
                continue;
            }
            let window_start = i.saturating_sub(3);
            let is_test = lines[window_start..i].iter().any(|l| {
                let l = l.trim_start();
                l.starts_with("#[") && l.contains("test")
            });
            if is_test {
                let rel = file.strip_prefix(repo_root).unwrap_or(&file);
                return Some(format!("{}:{} (`fn {ident}`)", rel.display(), i + 1));
            }
        }
    }
    None
}

/// The identifier following the first `needle` (`fn `) in `line`, if any.
fn fn_ident_after<'a>(line: &'a str, needle: &str) -> Option<&'a str> {
    let start = line.find(needle)? + needle.len();
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Recursive `.rs` file walk, sorted per directory for determinism.
fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "target" || name == "node_modules" || name.starts_with('.') {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// wrong-polarity
// ---------------------------------------------------------------------------

/// The `wrong-polarity` gate: negated/neutralized greps whose target path
/// is absent from the tree being checked (see the module docs).
struct WrongPolarityGate {
    checks: Vec<CommandCheck>,
    tree_root: PathBuf,
}

impl Gate for WrongPolarityGate {
    fn name(&self) -> &str {
        WRONG_POLARITY
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        outcome_from_findings(
            WRONG_POLARITY,
            wrong_polarity_findings(&self.checks, &self.tree_root),
        )
    }
}

/// Per-assertion findings for the wrong-polarity class. A grep whose target
/// path does not exist exits non-zero for ABSENCE, so a negated
/// (`! grep -q pat path`) or neutralized (`grep -q pat path || true`) form
/// reports success without the property ever being examined. Positive
/// greps on missing paths fail loudly and are not this class; greps reading
/// stdin (piped) have no path to check; undeterminable paths (glob,
/// variable, tilde) are passed conservatively.
fn wrong_polarity_findings(checks: &[CommandCheck], tree_root: &Path) -> Vec<String> {
    let mut findings = Vec::new();
    for check in checks {
        let words = lex(&check.command);
        let segs = segments(&words);
        for (i, segment) in segs.iter().enumerate() {
            // Negation prefixes the command word: `! grep …` (separate word)
            // or the rarer glued `!grep …`. Strip it before parsing.
            let mut negated = false;
            let mut seg_words: Vec<Word> = segment.words.clone();
            if let Some(first) = seg_words.first() {
                if first.text == "!" {
                    negated = true;
                    seg_words.remove(0);
                } else if let Some(rest) = first.text.strip_prefix('!') {
                    if !rest.is_empty() {
                        negated = true;
                        seg_words[0] = Word {
                            text: rest.to_string(),
                            quote: first.quote.clone(),
                        };
                    }
                }
            }
            let Some(args) = grep_invocation_args(&seg_words) else {
                continue;
            };
            // `grep ... || true`: the grep's failure (including a missing
            // target) is swallowed into success.
            let or_true = segment.op_after.as_deref() == Some("||")
                && segs
                    .get(i + 1)
                    .is_some_and(|next| next.words.len() == 1 && next.words[0].text == "true");
            if !negated && !or_true {
                continue;
            }
            let Some(paths) = grep_target_paths(args) else {
                continue;
            };
            for path in paths {
                if path.chars().any(|c| "*?[]$~`(".contains(c)) {
                    continue;
                }
                let resolved = if Path::new(&path).is_absolute() {
                    PathBuf::from(&path)
                } else {
                    tree_root.join(&path)
                };
                if !resolved.exists() {
                    let form = if negated {
                        "negated"
                    } else {
                        "`|| true`-neutralized"
                    };
                    findings.push(format!(
                        "[{}] {form} grep targets missing path `{path}` — the assertion \
                         passes because the target is absent, not because the property \
                         holds: `{}`",
                        check.id, check.command
                    ));
                }
            }
        }
    }
    findings
}

// ---------------------------------------------------------------------------
// host-shell-syntax
// ---------------------------------------------------------------------------

/// The `host-shell-syntax` gate: command text the shell that will run it
/// does not honor (see the module docs). `shell` is the kind judged
/// against; `label` is its [`HostShell::label`], carried into the artefact
/// so the verdict says which shell it was judged for.
struct HostShellSyntaxGate {
    checks: Vec<CommandCheck>,
    shell: ShellKind,
    label: String,
}

impl Gate for HostShellSyntaxGate {
    fn name(&self) -> &str {
        HOST_SHELL_SYNTAX
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        let findings = match self.shell {
            // Contract commands are authored in POSIX syntax (the planner
            // prompt and the docs both use it), so `sh` honors all of it.
            ShellKind::Sh => Vec::new(),
            ShellKind::Cmd => cmd_syntax_findings(&self.checks),
        };
        let artefact = ArtefactRef::new(format!(
            "contract gate {HOST_SHELL_SYNTAX} (judged against {})",
            self.label
        ));
        if findings.is_empty() {
            GateOutcome::pass(artefact)
        } else {
            GateOutcome::fail(artefact.with_detail(findings.join("\n")))
        }
    }
}

/// Per-assertion findings for POSIX syntax `cmd.exe` does not honor. One
/// finding per (assertion, reason); each reason fires only on its exact
/// shape. Double-quoted text, `&&`, `||`, `|` and redirections mean the same
/// under `cmd` and never fire.
fn cmd_syntax_findings(checks: &[CommandCheck]) -> Vec<String> {
    let mut findings = Vec::new();
    for check in checks {
        let words = lex(&check.command);
        let mut reasons: Vec<&str> = Vec::new();
        let expanding = || words.iter().filter(|w| w.quote != Quote::Single);
        if expanding().any(|w| has_dollar_name(&w.text)) {
            reasons.push(
                "uses `$NAME` expansion (cmd.exe does not expand it; the literal text reaches the program)",
            );
        }
        if expanding().any(|w| w.text.contains("$(") || w.text.contains('`')) {
            reasons.push("uses `$(...)` or backtick command substitution (cmd.exe has none)");
        }
        if words.iter().any(|w| w.quote == Quote::Single) {
            reasons.push("single-quotes an argument (cmd.exe treats `'` as a literal character)");
        }
        if segments(&words).iter().any(|segment| {
            segment
                .words
                .first()
                .is_some_and(|w| w.quote == Quote::None && w.text.starts_with('!'))
        }) {
            reasons.push("negates with a leading `!` (cmd.exe has no command negation)");
        }
        if words
            .iter()
            .any(|w| w.quote == Quote::None && w.text == ";")
        {
            reasons.push("sequences commands with `;` (cmd.exe does not sequence on `;`)");
        }
        for reason in reasons {
            findings.push(format!("[{}] {reason}: `{}`", check.id, check.command));
        }
    }
    findings
}

/// Whether `text` contains a `$` that starts a POSIX parameter expansion:
/// `$NAME` (a letter or underscore follows) or `${`. A bare `$`, `$1`, or a
/// regex anchor like `^0$` is not one.
fn has_dollar_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(i, b)| {
        *b == b'$'
            && bytes
                .get(i + 1)
                .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_' || *next == b'{')
    })
}

// ---------------------------------------------------------------------------
// passes-on-base
// ---------------------------------------------------------------------------

/// The `passes-on-base` gate: the graduation of the lint's `PassedOnBase`
/// class into a typed verdict. Constructed from the approval-time lint
/// report; not registered at the final gate (see [`contract_gate_reports`]).
struct PassesOnBaseGate {
    results: Vec<AssertionLint>,
}

impl Gate for PassesOnBaseGate {
    fn name(&self) -> &str {
        PASSES_ON_BASE
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        let findings = self
            .results
            .iter()
            .filter(|r| r.outcome == AssertionLintOutcome::PassedOnBase)
            .map(|r| {
                format!(
                    "[{}] already exits zero on the untouched base tree — a \
                     correctly-scoped \"the work landed\" assertion must FAIL \
                     before the work lands: `{}`",
                    r.id, r.command
                )
            })
            .collect();
        outcome_from_findings(PASSES_ON_BASE, findings)
    }
}

// ---------------------------------------------------------------------------
// env-sensitive
// ---------------------------------------------------------------------------

/// The `env-sensitive` gate: command text whose verdict can depend on the
/// environment rather than the tree (see the module docs).
struct EnvSensitiveGate {
    checks: Vec<CommandCheck>,
}

impl Gate for EnvSensitiveGate {
    fn name(&self) -> &str {
        ENV_SENSITIVE
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        outcome_from_findings(ENV_SENSITIVE, env_sensitive_findings(&self.checks))
    }
}

/// Per-assertion findings for the env-sensitive class. Signals, all on the
/// command text: `$HOME`/`${HOME}` expansion (single-quoted text never
/// expands, so it is exempt), an unquoted `~`/`~user` word or `=~/`
/// assignment, an absolute user path (`/Users/…`, `/home/…`), a wall-clock
/// `date` invocation feeding a comparison (`-gt`, `==`, …), and `curl`/`wget`
/// in command position (unproxied network — verdicts must come from the
/// tree, and the egress proxy cannot see these at lint time).
fn env_sensitive_findings(checks: &[CommandCheck]) -> Vec<String> {
    const COMPARISONS: &[&str] = &["-lt", "-gt", "-le", "-ge", "-eq", "-ne", "==", "!="];
    let mut findings = Vec::new();
    for check in checks {
        let words = lex(&check.command);
        let mut reasons: Vec<&str> = Vec::new();

        if words.iter().any(|w| {
            w.quote != Quote::Single && (w.text.contains("$HOME") || w.text.contains("${HOME}"))
        }) {
            reasons.push(
                "references $HOME (a per-run scratch HOME makes the verdict environment-dependent)",
            );
        }
        if words
            .iter()
            .any(|w| w.quote == Quote::None && (w.text.starts_with('~') || w.text.contains("=~/")))
        {
            reasons.push("references `~` (tilde expands against the runner's HOME, not the tree)");
        }
        if words.iter().any(|w| {
            w.quote != Quote::Single && (w.text.contains("/Users/") || w.text.starts_with("/home/"))
        }) {
            reasons.push("references an absolute user path (/Users/… or /home/…)");
        }
        let has_date = words.iter().any(|w| invocation_word(&w.text) == "date");
        let has_comparison = words.iter().any(|w| COMPARISONS.contains(&w.text.as_str()));
        if has_date && has_comparison {
            reasons.push("compares wall-clock `date` output (verdict drifts with the clock)");
        }
        let segs = segments(&words);
        for segment in &segs {
            if let Some(first) = segment.words.first() {
                let invoked = invocation_word(&first.text);
                if invoked == "curl" || invoked == "wget" {
                    reasons.push("invokes an unproxied network tool (`curl`/`wget`) — the verdict depends on the network, not the tree");
                    break;
                }
            }
        }

        for reason in reasons {
            findings.push(format!("[{}] {reason}: `{}`", check.id, check.command));
        }
    }
    findings
}

/// Normalize a word that may carry invocation punctuation (`$(`, backticks,
/// a leading `!`) down to the bare command name it invokes.
fn invocation_word(text: &str) -> &str {
    text.trim_start_matches("$(")
        .trim_start_matches('!')
        .trim_matches('`')
}

// ---------------------------------------------------------------------------
// swallowed-output
// ---------------------------------------------------------------------------

/// The `swallowed-output` gate: command text whose own stdout/stderr never
/// surfaces a captured command's output on failure (see the module docs).
struct SwallowedOutputGate {
    checks: Vec<CommandCheck>,
}

impl Gate for SwallowedOutputGate {
    fn name(&self) -> &str {
        SWALLOWED_OUTPUT
    }
    fn kind(&self) -> GateKind {
        GateKind::Deterministic
    }
    fn evaluate(&self) -> GateOutcome {
        outcome_from_findings(SWALLOWED_OUTPUT, swallowed_output_findings(&self.checks))
    }
}

/// The visible form named in every finding — prints the capture
/// unconditionally and keeps the original exit status.
const VISIBLE_FORM: &str = "out=$(cmd 2>&1); rc=$?; printf '%s\\n' \"$out\"; \
     [ \"$rc\" -eq 0 ] && printf '%s\\n' \"$out\" | grep -qE 'test result: ok\\. [1-9]'";

/// Per-assertion findings for the swallowed-output class: (a) a variable
/// assigned from a command substitution that is never printed outside a
/// pipe, and (b) a final top-level pipeline ending in a quiet grep with no
/// earlier `tee` and no printed capture anywhere in the command. See the
/// module docs for known false positives/negatives of this heuristic.
fn swallowed_output_findings(checks: &[CommandCheck]) -> Vec<String> {
    let mut findings = Vec::new();
    for check in checks {
        let words = lex(&check.command);
        let segs = segments(&words);
        let mut reasons: Vec<String> = Vec::new();

        for seg in &segs {
            let Some(first) = seg.words.first() else {
                continue;
            };
            let Some(var) = assigned_var_from_substitution(&first.text) else {
                continue;
            };
            let printed = segs.iter().any(|s| top_level_print_references(s, var));
            if !printed {
                reasons.push(format!(
                    "captures `${var}` from a command substitution but never prints it \
                     outside a pipe — a failure leaves no evidence"
                ));
            }
        }

        if trailing_quiet_grep_swallows_output(&segs) {
            reasons.push(
                "the final pipeline ends in a quiet grep with no earlier `tee` and no \
                 printed capture of the command's output — a failure leaves no evidence"
                    .to_string(),
            );
        }

        for reason in reasons {
            findings.push(format!(
                "[{}] {reason}; use the visible form instead: `{VISIBLE_FORM}`: `{}`",
                check.id, check.command
            ));
        }
    }
    findings
}

/// If `word` is a top-level assignment from a command substitution
/// (`NAME=$(` or `` NAME=` ``), return the variable name. `export NAME=$(…)`
/// is a known false negative — the assignment word there is `export`, not
/// `NAME=…` (see the module docs).
fn assigned_var_from_substitution(word: &str) -> Option<&str> {
    let eq = word.find('=')?;
    let name = &word[..eq];
    let mut chars = name.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let rest = &word[eq + 1..];
    (rest.starts_with("$(") || rest.starts_with('`')).then_some(name)
}

/// Whether `seg` is a top-level `printf`/`echo` statement (not piped
/// onward) that names `$var`/`${var}` among its words.
fn top_level_print_references(seg: &Segment, var: &str) -> bool {
    if seg.op_after.as_deref() == Some("|") {
        return false;
    }
    let Some(first) = seg.words.first() else {
        return false;
    };
    if first.text != "printf" && first.text != "echo" {
        return false;
    }
    let dollar = format!("${var}");
    let braced = format!("${{{var}}}");
    seg.words
        .iter()
        .any(|w| w.text == dollar || w.text == braced)
}

/// Whether `seg` is a top-level (not piped onward) `printf`/`echo`
/// statement, regardless of what it prints — the generic "something was
/// printed" exemption the trailing-quiet-grep signal checks for.
fn is_top_level_print(seg: &Segment) -> bool {
    if seg.op_after.as_deref() == Some("|") {
        return false;
    }
    seg.words
        .first()
        .is_some_and(|w| w.text == "printf" || w.text == "echo")
}

/// Whether a grep invocation's arguments request quiet/silent mode:
/// `--quiet`/`--silent`, or any short-flag bundle containing `q` (`-q`,
/// `-qE`, `-Eq`, a lone `-q` alongside `-s`, …).
fn grep_is_quiet(args: &[Word]) -> bool {
    args.iter().any(|w| {
        if w.text == "--quiet" || w.text == "--silent" {
            return true;
        }
        if w.text.starts_with("--") {
            return false;
        }
        w.text.starts_with('-') && w.text.len() > 1 && w.text[1..].contains('q')
    })
}

/// Rule (b): the final top-level pipeline's last stage is a quiet grep,
/// nothing earlier `tee`s the stream to stderr/a file, and nothing earlier
/// prints the captured output at the top level.
fn trailing_quiet_grep_swallows_output(segs: &[Segment]) -> bool {
    if segs.len() < 2 {
        return false;
    }
    let last = &segs[segs.len() - 1];
    if segs[segs.len() - 2].op_after.as_deref() != Some("|") {
        return false;
    }
    let Some(args) = grep_invocation_args(&last.words) else {
        return false;
    };
    if !grep_is_quiet(args) {
        return false;
    }
    let earlier = &segs[..segs.len() - 1];
    if earlier
        .iter()
        .any(|s| s.words.first().is_some_and(|w| w.text == "tee"))
    {
        return false;
    }
    if segs.iter().any(is_top_level_print) {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// Minimal shell-word lexer
// ---------------------------------------------------------------------------
//
// WHY hand-rolled and minimal: the gates only need word boundaries, the
// pipeline/negation operators, and enough quote tracking to know whether
// `$HOME`/`~` would expand (single quotes suppress expansion; double quotes
// do not). No new dependency (AGENTS.md prefers std), no glob/var/command
// expansion — shapes the lexer cannot fully account for are passed
// conservatively by the detectors above.

/// How a word was quoted — decides whether `$VAR`/`~` would expand.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Quote {
    None,
    Single,
    Double,
}

/// One shell word: its literal text (quotes stripped) and how it was
/// quoted. Operator words (`|`, `||`, `&&`, `;`) carry `Quote::None`.
#[derive(Debug, Clone)]
struct Word {
    text: String,
    quote: Quote,
}

/// Split a command line into words. `&&`, `||`, `|`, and `;` become their
/// own words; a single `&` stays glued (so `2>&1` survives as one word).
/// Quotes are stripped and recorded on the word — the quote of the first
/// QUOTED character accumulated, since a word's opening quote closes before
/// the word does (`'$HOME'` must stay `Quote::Single`); backslash escapes
/// the next character outside single quotes.
fn lex(command: &str) -> Vec<Word> {
    let chars: Vec<char> = command.chars().collect();
    let mut words = Vec::new();
    let mut text = String::new();
    // The quote state at the current input position (toggles at quote
    // characters)…
    let mut quote = Quote::None;
    // …and the quote recorded for the word being accumulated: the state in
    // effect when its first quoted character was pushed.
    let mut word_quote = Quote::None;
    let mut i = 0;

    fn flush(words: &mut Vec<Word>, text: &mut String, word_quote: &mut Quote) {
        if !text.is_empty() {
            words.push(Word {
                text: std::mem::take(text),
                quote: std::mem::replace(word_quote, Quote::None),
            });
        }
    }

    while i < chars.len() {
        let c = chars[i];
        match c {
            '\'' if quote != Quote::Double => {
                if quote == Quote::Single {
                    quote = Quote::None;
                } else {
                    quote = Quote::Single;
                }
                i += 1;
            }
            '"' if quote != Quote::Single => {
                if quote == Quote::Double {
                    quote = Quote::None;
                } else {
                    quote = Quote::Double;
                }
                i += 1;
            }
            '\\' if quote != Quote::Single => {
                if let Some(next) = chars.get(i + 1) {
                    if word_quote == Quote::None {
                        word_quote = quote.clone();
                    }
                    text.push(*next);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            c if c.is_whitespace() && quote == Quote::None => {
                flush(&mut words, &mut text, &mut word_quote);
                i += 1;
            }
            '|' if quote == Quote::None => {
                flush(&mut words, &mut text, &mut word_quote);
                if chars.get(i + 1) == Some(&'|') {
                    words.push(Word {
                        text: "||".to_string(),
                        quote: Quote::None,
                    });
                    i += 2;
                } else {
                    words.push(Word {
                        text: "|".to_string(),
                        quote: Quote::None,
                    });
                    i += 1;
                }
            }
            '&' if quote == Quote::None && chars.get(i + 1) == Some(&'&') => {
                flush(&mut words, &mut text, &mut word_quote);
                words.push(Word {
                    text: "&&".to_string(),
                    quote: Quote::None,
                });
                i += 2;
            }
            ';' if quote == Quote::None => {
                flush(&mut words, &mut text, &mut word_quote);
                words.push(Word {
                    text: ";".to_string(),
                    quote: Quote::None,
                });
                i += 1;
            }
            c => {
                if word_quote == Quote::None {
                    word_quote = quote.clone();
                }
                text.push(c);
                i += 1;
            }
        }
    }
    flush(&mut words, &mut text, &mut word_quote);
    words
}

/// One pipeline segment: the words between operators, plus the operator
/// that follows the segment (`|`, `||`, `&&`, `;`) so detectors can
/// recognize `grep … || true`.
struct Segment {
    words: Vec<Word>,
    op_after: Option<String>,
}

/// Split lexed words into segments at the operator words.
fn segments(words: &[Word]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut current: Vec<Word> = Vec::new();
    let mut close = |current: &mut Vec<Word>, op: Option<String>| {
        if !current.is_empty() {
            out.push(Segment {
                words: std::mem::take(current),
                op_after: op,
            });
        }
    };
    for word in words {
        match word.text.as_str() {
            "|" | "||" | "&&" | ";" if word.quote == Quote::None => {
                close(&mut current, Some(word.text.clone()));
            }
            _ => current.push(word.clone()),
        }
    }
    close(&mut current, None);
    out
}

/// If the segment invokes grep (or egrep/fgrep), return its argument words
/// (everything after the command name); None otherwise.
fn grep_invocation_args(words: &[Word]) -> Option<&[Word]> {
    let first = words.first()?;
    matches!(first.text.as_str(), "grep" | "egrep" | "fgrep").then(|| &words[1..])
}

/// Grep long flags that consume the FOLLOWING word as their value (when not
/// given in `--flag=value` form) — the value must not be mistaken for the
/// pattern or a target path.
const GREP_LONG_VALUE_FLAGS: &[&str] = &[
    "--context",
    "--after-context",
    "--before-context",
    "--max-count",
    "--include",
    "--exclude",
    "--exclude-dir",
    "--label",
    "--binary-files",
];

/// The patterns a grep invocation searches for. Handles `-e <pat>` /
/// `--regexp=<pat>` / bundled `-qe <pat>` and the default first-non-flag
/// pattern; returns None when the pattern is undeterminable (e.g. `-f`
/// pattern-file), which every caller treats conservatively as a pass.
fn grep_patterns(args: &[Word]) -> Option<Vec<String>> {
    let mut patterns = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let text = args[i].text.as_str();
        if text == "-e" || text == "--regexp" {
            patterns.push(args.get(i + 1)?.text.clone());
            i += 2;
            continue;
        }
        if let Some(rest) = text.strip_prefix("--regexp=") {
            patterns.push(rest.to_string());
            i += 1;
            continue;
        }
        if text.starts_with('-') && !text.starts_with("--") && text.len() > 1 {
            let flags: Vec<char> = text[1..].chars().collect();
            // `-e` wins over a later `f`-looking letter: in a bundled
            // `-qefoo` the remainder after `e` IS the pattern (the `f`
            // belongs to "foo", not to `-f`).
            if let Some(pos) = flags.iter().position(|c| *c == 'e') {
                if pos + 1 < flags.len() {
                    patterns.push(flags[pos + 1..].iter().collect());
                    i += 1;
                } else {
                    patterns.push(args.get(i + 1)?.text.clone());
                    i += 2;
                }
                continue;
            }
            if flags.contains(&'f') {
                // -f reads patterns from a file: undeterminable statically.
                return None;
            }
            i += 1;
            continue;
        }
        if text.starts_with("--") {
            if GREP_LONG_VALUE_FLAGS.contains(&text) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        // First non-flag word is the pattern.
        patterns.push(text.to_string());
        break;
    }
    (!patterns.is_empty()).then_some(patterns)
}

/// The path arguments a grep invocation searches (everything after the
/// pattern). None when grep reads stdin (no paths — piped use) or the
/// pattern is undeterminable.
fn grep_target_paths(args: &[Word]) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    let mut i = 0;
    let mut pattern_consumed = false;
    while i < args.len() {
        let text = args[i].text.as_str();
        if text == "-e" || text == "--regexp" {
            pattern_consumed = true;
            i += 2;
            continue;
        }
        if text.starts_with("--regexp=") {
            pattern_consumed = true;
            i += 1;
            continue;
        }
        if text.starts_with('-') && !text.starts_with("--") && text.len() > 1 {
            let flags: Vec<char> = text[1..].chars().collect();
            // `-e` before `f`, as in grep_patterns: `-qefoo`'s `f` is part
            // of the bundled pattern, not the `-f` flag.
            if let Some(pos) = flags.iter().position(|c| *c == 'e') {
                pattern_consumed = true;
                if pos + 1 == flags.len() {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if flags.contains(&'f') {
                return None;
            }
            i += 1;
            continue;
        }
        if text.starts_with("--") {
            if GREP_LONG_VALUE_FLAGS.contains(&text) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if !pattern_consumed {
            pattern_consumed = true;
        } else {
            paths.push(text.to_string());
        }
        i += 1;
    }
    Some(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract_lint::AssertionLint;

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("crates/engine has a workspace root two levels up")
            .to_path_buf()
    }

    fn check(id: &str, command: &str) -> CommandCheck {
        CommandCheck {
            id: id.to_string(),
            command: command.to_string(),
        }
    }

    fn command_assertion(id: &str, command: &str) -> Assertion {
        Assertion {
            id: id.to_string(),
            statement: format!("statement for {id}"),
            check: AssertionCheck::Command,
            command: Some(command.to_string()),
            milestone: None,
            negative_control: None,
            timeout_secs: None,
            pty_script: None,
        }
    }

    fn lint_result(id: &str, command: &str, outcome: AssertionLintOutcome) -> AssertionLint {
        AssertionLint {
            id: id.to_string(),
            command: command.to_string(),
            outcome,
            output_tail: String::new(),
            shell_label: "sh".to_string(),
        }
    }

    // ---- vacuous-filter -------------------------------------------------

    /// The documented escape shape (AGENTS.md rule 5): `grep -q
    /// 'test result: ok'` passes on `0 passed` — the pipeline MUST anchor a
    /// nonzero count.
    #[test]
    fn contract_gate_vacuous_filter_catches_unanchored_test_result_grep() {
        let checks = vec![check(
            "a3",
            "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\.'",
        )];
        let findings = vacuous_filter_analysis(&checks, &workspace_root(), true).findings;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("[a3]"), "{findings:?}");
        assert!(findings[0].contains("[1-9]"), "{findings:?}");
    }

    /// The same pipeline WITH the prescribed `[1-9]` guard must pass.
    #[test]
    fn contract_gate_vacuous_filter_passes_anchored_nonzero_grep() {
        let checks = vec![check(
            "a3",
            "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let findings = vacuous_filter_analysis(&checks, &workspace_root(), true).findings;
        assert!(findings.is_empty(), "{findings:?}");
    }

    /// The m-66aff8 a3 incident: the filter substring (`refus` there) names
    /// a PRE-EXISTING test, so the gate greens with zero implementation.
    /// Here the filter names the contract_lint.rs `approval_lint_*` tests.
    #[test]
    fn contract_gate_vacuous_filter_catches_filter_colliding_with_existing_test() {
        let checks = vec![check(
            "a3",
            "cargo test --workspace approval_lint_ 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let findings = vacuous_filter_analysis(&checks, &workspace_root(), true).findings;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("collides"), "{findings:?}");
        assert!(findings[0].contains("approval_lint_"), "{findings:?}");
    }

    /// A fresh filter (no existing test names contain it) must pass the
    /// collision check even though the pipeline itself is well-formed.
    #[test]
    fn contract_gate_vacuous_filter_passes_fresh_filter() {
        let checks = vec![check(
            "a3",
            "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let findings = vacuous_filter_analysis(&checks, &workspace_root(), true).findings;
        assert!(findings.is_empty(), "{findings:?}");
    }

    /// Filter extraction must skip flags and redirections: in
    /// `cargo test --workspace approval_lint_ 2>&1 | …` the filter is
    /// `approval_lint_`, not `2>&1` or `--workspace`.
    #[test]
    fn contract_gate_vacuous_filter_extracts_filter_past_flags_and_redirects() {
        let words = lex("cargo test --workspace approval_lint_ 2>&1 | grep -q x");
        let segs = segments(&words);
        assert_eq!(
            cargo_test_filter(&segs[0].words).as_deref(),
            Some("approval_lint_")
        );
        // Bare `cargo test --workspace` (the repo's own merge gate) has no
        // filter to collide.
        let words = lex("cargo test --workspace");
        let segs = segments(&words);
        assert_eq!(cargo_test_filter(&segs[0].words), None);
    }

    /// At the final gate the work HAS landed: a well-formed filter now
    /// collides with its own (just-landed) tests by design, so the
    /// collision signal is disabled (`filter_collision: false`). The
    /// unanchored-grep signal is phase-independent and still runs there.
    #[test]
    fn contract_gate_vacuous_filter_skips_collision_at_final_gate_phase() {
        let colliding = vec![check(
            "a3",
            "cargo test --workspace approval_lint_ 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let findings = vacuous_filter_analysis(&colliding, &workspace_root(), false).findings;
        assert!(findings.is_empty(), "{findings:?}");

        // …but an unanchored grep is still caught in the final-gate phase.
        let unanchored = vec![check(
            "a3",
            "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\.'",
        )];
        let findings = vacuous_filter_analysis(&unanchored, &workspace_root(), false).findings;
        assert_eq!(findings.len(), 1, "{findings:?}");
    }

    /// KRZ-315: a fully determined verdict scores 1.0/1.0 — the anchored
    /// grep was checked and the fresh filter's collision scan ran, so the
    /// pass rests entirely on verified shapes.
    #[test]
    fn contract_gate_vacuous_filter_gate_score_series_scores_full_coverage() {
        let gate = VacuousFilterGate {
            checks: vec![check(
                "a3",
                "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
            )],
            repo_root: workspace_root(),
            filter_collision: true,
        };
        let outcome = gate.evaluate();
        assert!(outcome.passed(), "{outcome:?}");
        let score = outcome
            .score
            .expect("graded surface exists — score attached");
        assert_eq!(score.score, 1.0);
        assert_eq!(score.threshold, 1.0);
    }

    /// KRZ-315: a test-runner pipeline whose grep pattern is undeterminable
    /// (`-f` pattern file) passes WITHOUT its anchor being checked — the
    /// coverage score drops below the 1.0 threshold while the verdict stays
    /// a stated PASS: the low score never flips the verdict (gate.rs), it
    /// flags the unverified surface to a human.
    #[test]
    fn contract_gate_vacuous_filter_gate_score_series_undetermined_grep_lowers_coverage() {
        let gate = VacuousFilterGate {
            checks: vec![check(
                "a3",
                "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qf gate-score-patterns.txt",
            )],
            repo_root: workspace_root(),
            filter_collision: true,
        };
        let outcome = gate.evaluate();
        assert!(outcome.passed(), "{outcome:?}");
        let score = outcome
            .score
            .expect("graded surface exists — score attached");
        // determined: the fresh filter's collision scan (1); undetermined:
        // the `-f` grep (1) → 1/2.
        assert_eq!(score.score, 0.5);
        assert_eq!(score.threshold, 1.0);
    }

    /// KRZ-315, absence over invention: a contract with no test-runner
    /// greps and no cargo filters gives the gate NO graded surface — the
    /// outcome carries no score at all (a fabricated 1.0 would be the
    /// vacuous shape this gate exists to catch).
    #[test]
    fn contract_gate_vacuous_filter_gate_score_series_absent_without_graded_surface() {
        let gate = VacuousFilterGate {
            checks: vec![
                check("a1", "true"),
                check("a2", "grep -q marker src/lib.rs"),
            ],
            repo_root: workspace_root(),
            filter_collision: true,
        };
        let outcome = gate.evaluate();
        assert!(outcome.passed(), "{outcome:?}");
        assert_eq!(outcome.score, None);
    }

    /// Regression: the other floor gates stay boolean-only — only
    /// vacuous-filter reports a score (KRZ-315 makes ONE demonstration gate
    /// scored; every other gate emits nothing, unchanged).
    #[test]
    fn contract_gate_vacuous_filter_gate_score_series_other_floor_gates_stay_boolean() {
        let contract = vec![command_assertion(
            "a1",
            "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let lint = ContractLintReport {
            results: vec![lint_result(
                "a1",
                "cargo test …",
                AssertionLintOutcome::FailedOnBase,
            )],
            tree_clean_at_base: true,
        };
        let reports = contract_gate_reports(
            &contract,
            Some(&lint),
            &workspace_root(),
            &HostShell::bare_sh(),
        );
        assert_eq!(reports.len(), 6, "{reports:?}");
        for report in reports {
            if report.name == VACUOUS_FILTER {
                assert!(report.outcome.score.is_some(), "the scored gate scores");
            } else {
                assert_eq!(
                    report.outcome.score, None,
                    "{} stays boolean-only",
                    report.name
                );
            }
        }
    }

    // ---- wrong-polarity -------------------------------------------------

    /// `! grep -q pat <missing>` passes because grep errors on absence —
    /// the assertion never examined the property.
    #[test]
    fn contract_gate_wrong_polarity_catches_negated_grep_on_missing_path() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let checks = vec![
            check("a1", "! grep -q landed-marker no/such/file.txt"),
            check("a2", "grep -q landed-marker no/such/file.txt || true"),
        ];
        let findings = wrong_polarity_findings(&checks, dir);
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings[0].contains("[a1]"), "{findings:?}");
        assert!(findings[0].contains("negated"), "{findings:?}");
        assert!(findings[1].contains("[a2]"), "{findings:?}");
    }

    /// Well-formed negated greps must pass: the target exists (the property
    /// IS examined), the grep is positive (fails loudly on absence), the
    /// path is undeterminable (glob — conservative pass), or grep reads
    /// stdin.
    #[test]
    fn contract_gate_wrong_polarity_passes_examined_or_undeterminable_targets() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(dir.join("present.txt"), "contents\n").unwrap();
        let checks = vec![
            // Negated grep on an EXISTING path: the property is checked.
            check("a1", "! grep -q forbidden-marker present.txt"),
            // Positive grep on a missing path: fails loudly, not this class.
            check("a2", "grep -q landed-marker no/such/file.txt"),
            // Undeterminable path (glob): conservative pass.
            check("a3", "! grep -q marker no/such/*.txt"),
            // Piped grep reads stdin: no path to check.
            check("a4", "cargo build 2>&1 | grep -q warning"),
        ];
        let findings = wrong_polarity_findings(&checks, dir);
        assert!(findings.is_empty(), "{findings:?}");
    }

    // ---- passes-on-base -------------------------------------------------

    /// The graduated lint class: `PassedOnBase` fails the gate; the benign
    /// `FailedOnBase` and the separate `CouldNotVerdict` lint class pass it.
    #[test]
    fn contract_gate_passes_on_base_fails_only_on_base_pass() {
        let gate = PassesOnBaseGate {
            results: vec![
                lint_result("a1", "true", AssertionLintOutcome::PassedOnBase),
                lint_result("a2", "false", AssertionLintOutcome::FailedOnBase),
                lint_result("a3", "sleep 99", AssertionLintOutcome::CouldNotVerdict),
            ],
        };
        let outcome = gate.evaluate();
        assert!(!outcome.passed());
        let detail = outcome.artefact.detail.expect("fail carries findings");
        assert!(detail.contains("[a1]"), "{detail}");
        assert!(detail.contains("untouched base tree"), "{detail}");
        assert!(!detail.contains("[a2]"), "{detail}");
        assert!(!detail.contains("[a3]"), "{detail}");

        let clean = PassesOnBaseGate {
            results: vec![lint_result(
                "a2",
                "false",
                AssertionLintOutcome::FailedOnBase,
            )],
        };
        assert!(clean.evaluate().passed());
    }

    /// A timed-out command is not evidence of a polarity/vacuity bug, so it
    /// must pass `PassesOnBaseGate` exactly like `CouldNotVerdict` does.
    #[test]
    fn contract_timeout_lint_gate_passes_on_timed_out_result() {
        let gate = PassesOnBaseGate {
            results: vec![lint_result(
                "a1",
                "sleep 99",
                AssertionLintOutcome::TimedOut {
                    lint_limit_secs: 1,
                    gate_limit_secs: 1,
                },
            )],
        };
        assert!(gate.evaluate().passed());
    }

    // ---- env-sensitive --------------------------------------------------

    /// Each documented environment signal fails the gate with its reason.
    #[test]
    fn contract_gate_env_sensitive_catches_home_tilde_userpath_date_network() {
        let checks = vec![
            check("a1", "cat $HOME/.config/tool.toml | grep -q enabled"),
            check("a2", "grep -q marker ~/output.txt"),
            check("a3", "/Users/alice/bin/tool --check"),
            check("a4", "test $(date +%s) -gt 1700000000"),
            check("a5", "curl -fsS https://example.com/health | grep -q ok"),
        ];
        let findings = env_sensitive_findings(&checks);
        assert_eq!(findings.len(), 5, "{findings:?}");
        assert!(findings.iter().any(|f| f.contains("$HOME")), "{findings:?}");
        assert!(findings.iter().any(|f| f.contains("~")), "{findings:?}");
        assert!(
            findings.iter().any(|f| f.contains("absolute user path")),
            "{findings:?}"
        );
        assert!(
            findings.iter().any(|f| f.contains("wall-clock")),
            "{findings:?}"
        );
        assert!(
            findings.iter().any(|f| f.contains("network tool")),
            "{findings:?}"
        );
    }

    /// Well-formed commands must pass: single-quoted `$HOME` (never
    /// expands), a grep PATTERN containing `curl` (a literal, not an
    /// invocation), `date` without a comparison (no verdict drift), and
    /// ordinary tree-relative checks.
    #[test]
    fn contract_gate_env_sensitive_passes_well_formed_commands() {
        let checks = vec![
            check("a1", "grep -q '$HOME' src/config.rs"),
            check("a2", "grep -q 'curl' docs/api.md"),
            check("a3", "date"),
            check("a4", "cargo test --workspace"),
            check("a5", "test -f .kranz/merge-gates.json"),
        ];
        let findings = env_sensitive_findings(&checks);
        assert!(findings.is_empty(), "{findings:?}");
    }

    // ---- swallowed-output ------------------------------------------------

    /// The captured-but-unprinted shape: `out` is assigned from a command
    /// substitution but only ever printed INTO a pipe, so a failure leaves
    /// no evidence.
    #[test]
    fn swallowed_output_flags_captured_but_unprinted_variable() {
        let checks = vec![check(
            "a1",
            r#"out=$(cargo test 2>&1) && printf '%s' "$out" | grep -q x"#,
        )];
        let findings = swallowed_output_findings(&checks);
        assert!(findings.iter().any(|f| f.contains("[a1]")), "{findings:?}");
        assert!(
            findings.iter().any(|f| f.contains("never prints it")),
            "{findings:?}"
        );
    }

    /// The trailing quiet-grep shape: `cmd`'s output goes straight into a
    /// quiet grep with nothing captured or printed anywhere.
    #[test]
    fn swallowed_output_flags_trailing_quiet_grep() {
        let checks = vec![check(
            "a2",
            "cargo test --workspace f 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let findings = swallowed_output_findings(&checks);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("[a2]"), "{findings:?}");
        assert!(findings[0].contains("quiet grep"), "{findings:?}");
    }

    /// The documented visible form must pass: it prints the capture
    /// unconditionally (outside any pipe) before the quiet grep runs.
    #[test]
    fn swallowed_output_passes_visible_form() {
        let checks = vec![check(
            "a3",
            r#"out=$(cargo test 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'"#,
        )];
        let findings = swallowed_output_findings(&checks);
        assert!(findings.is_empty(), "{findings:?}");
    }

    /// A plain command with no capture and no grep at all must pass.
    #[test]
    fn swallowed_output_passes_plain_command() {
        let checks = vec![check("a4", "cargo fmt --all --check")];
        let findings = swallowed_output_findings(&checks);
        assert!(findings.is_empty(), "{findings:?}");
    }

    /// A `tee` to stderr before the quiet grep exempts it — the output is
    /// visible via the tee even though grep itself stays quiet.
    #[test]
    fn swallowed_output_passes_tee_before_quiet_grep() {
        let checks = vec![check("a5", "cmd 2>&1 | tee /dev/stderr | grep -q x")];
        let findings = swallowed_output_findings(&checks);
        assert!(findings.is_empty(), "{findings:?}");
    }

    /// The gate is advisory: a plan whose only issue is a flagged assertion
    /// still approves (the pipeline reports the fail, nothing more), and no
    /// `AssertionLint`-style finding is added at the final gate — the gate
    /// never does more than record its own verdict.
    #[test]
    fn swallowed_output_gate_is_advisory_only() {
        let contract = vec![command_assertion(
            "a6",
            "cargo test --workspace f 2>&1 | grep -qE 'test result: ok\\. [1-9]'",
        )];
        let reports =
            contract_gate_reports(&contract, None, &workspace_root(), &HostShell::bare_sh());
        let gate = reports
            .iter()
            .find(|r| r.name == SWALLOWED_OUTPUT)
            .expect("registered");
        assert!(!gate.outcome.passed(), "{gate:?}");
        // The outcome carries only the gate's own verdict/detail — no
        // separate finding type exists for it to add.
        assert!(gate.outcome.artefact.detail.is_some());
    }

    /// The gate name appears in the registered gate list.
    #[test]
    fn swallowed_output_name_appears_in_registered_gate_list() {
        let contract = vec![command_assertion("a7", "true")];
        let reports =
            contract_gate_reports(&contract, None, &workspace_root(), &HostShell::bare_sh());
        let names: Vec<&str> = reports.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&SWALLOWED_OUTPUT), "{names:?}");
    }

    // ---- host-shell-syntax ----------------------------------------------

    fn cmd_findings(command: &str) -> Vec<String> {
        cmd_syntax_findings(&[check("a7", command)])
    }

    #[test]
    fn host_shell_syntax_flags_dollar_name_expansion_under_cmd() {
        for command in [
            r#"test "$KRANZ_BASE_SHA" = x"#,
            "git diff --quiet ${KRANZ_BASE_SHA} -- src",
        ] {
            let findings = cmd_findings(command);
            assert_eq!(findings.len(), 1, "{command}: {findings:?}");
            assert!(findings[0].starts_with("[a7] "), "{findings:?}");
            assert!(findings[0].contains("`$NAME` expansion"), "{findings:?}");
        }
        // A regex anchor and a positional parameter are not `$NAME`.
        assert!(cmd_findings(r#"grep -q "^0$" out.txt"#).is_empty());
        assert!(cmd_findings("echo $1").is_empty());
    }

    #[test]
    fn host_shell_syntax_flags_command_substitution_under_cmd() {
        for command in [
            "test -n $(git rev-parse HEAD)",
            "test -n `git rev-parse HEAD`",
        ] {
            let findings = cmd_findings(command);
            assert!(
                findings
                    .iter()
                    .any(|f| f.starts_with("[a7] ") && f.contains("command substitution")),
                "{command}: {findings:?}"
            );
        }
    }

    #[test]
    fn host_shell_syntax_flags_single_quoted_argument_under_cmd() {
        // The anti-vacuity form itself single-quotes its pattern, so it is
        // flagged for a cmd host: exactly the report this gate exists for.
        let findings =
            cmd_findings("cargo test --workspace foo 2>&1 | grep -qE 'test result: ok\\. [1-9]'");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].starts_with("[a7] "), "{findings:?}");
        assert!(findings[0].contains("single-quotes"), "{findings:?}");
    }

    #[test]
    fn host_shell_syntax_flags_leading_negation_under_cmd() {
        for command in [
            "! grep -q foo src/lib.rs",
            "cargo build && ! grep -q foo out.txt",
        ] {
            let findings = cmd_findings(command);
            assert_eq!(findings.len(), 1, "{command}: {findings:?}");
            assert!(findings[0].starts_with("[a7] "), "{findings:?}");
            assert!(findings[0].contains("leading `!`"), "{findings:?}");
        }
    }

    #[test]
    fn host_shell_syntax_flags_semicolon_sequencing_under_cmd() {
        let findings = cmd_findings("cargo build; cargo test");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].starts_with("[a7] "), "{findings:?}");
        assert!(findings[0].contains("`;`"), "{findings:?}");
        // A quoted `;` is program text, not sequencing.
        assert!(cmd_findings(r#"node -e "a();b()""#).is_empty());
    }

    #[test]
    fn host_shell_syntax_passes_double_quoted_one_liners_and_merge_gates_under_cmd() {
        for command in [
            r#"node -e "process.stdout.write('x')""#,
            r#"node --input-type=module -e "console.log(1)""#,
            "npm test",
            "cargo build --workspace && cargo test --workspace 2>&1 | findstr ok || exit 1",
        ] {
            assert!(cmd_findings(command).is_empty(), "{command}");
        }
        let root = workspace_root();
        let bytes = std::fs::read(root.join(crate::merge_gate::MERGE_GATES_PATH))
            .expect("repo merge-gates.json readable");
        let suite = crate::merge_gate::parse_gate_suite(&bytes).expect("suite parses");
        assert!(!suite.gates.is_empty());
        for gate in &suite.gates {
            assert!(cmd_findings(&gate.command).is_empty(), "{}", gate.command);
        }
    }

    #[test]
    fn host_shell_syntax_passes_everything_under_sh_and_renders_fail_under_cmd() {
        let contract = vec![
            command_assertion("a9", r#"test "$KRANZ_BASE_SHA" = x"#),
            command_assertion("a10", "! grep -q 'x' $(pwd)/f; true"),
        ];
        let root = workspace_root();

        let reports = contract_gate_reports(&contract, None, &root, &HostShell::bare_sh());
        let gate = reports
            .iter()
            .find(|r| r.name == HOST_SHELL_SYNTAX)
            .expect("registered");
        assert!(gate.outcome.passed(), "{gate:?}");
        assert!(
            gate.outcome
                .artefact
                .reference
                .contains("judged against sh"),
            "{gate:?}"
        );

        let reports = contract_gate_reports(&contract, None, &root, &HostShell::cmd());
        let gate = reports
            .iter()
            .find(|r| r.name == HOST_SHELL_SYNTAX)
            .expect("registered");
        assert!(!gate.outcome.passed(), "{gate:?}");
        assert!(
            gate.outcome
                .artefact
                .reference
                .contains("judged against cmd"),
            "{gate:?}"
        );
        let rendered = render_gate_verdicts(&reports);
        assert!(rendered.contains("host-shell-syntax: FAIL"), "{rendered}");
        assert!(rendered.contains("[a9] "), "{rendered}");
        assert!(rendered.contains("[a10] "), "{rendered}");
    }

    // ---- pipeline + regression ------------------------------------------

    /// The pipeline registers the gates in ticket order (passes-on-base
    /// only with a lint report), each report carries its defect-class name,
    /// and the rendered verdict block names the failed classes.
    #[test]
    fn contract_gate_pipeline_names_classes_in_ticket_order() {
        let contract = vec![
            command_assertion(
                "a1",
                "cargo test --workspace zz_contract_gate_no_such_filter 2>&1 | grep -q 'test result: ok'",
            ),
            command_assertion("a2", "true"),
        ];
        let lint = ContractLintReport {
            results: vec![
                lint_result("a1", "cargo test …", AssertionLintOutcome::FailedOnBase),
                lint_result("a2", "true", AssertionLintOutcome::PassedOnBase),
            ],
            tree_clean_at_base: true,
        };
        let reports = contract_gate_reports(
            &contract,
            Some(&lint),
            &workspace_root(),
            &HostShell::bare_sh(),
        );
        let names: Vec<&str> = reports.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                VACUOUS_FILTER,
                WRONG_POLARITY,
                HOST_SHELL_SYNTAX,
                PASSES_ON_BASE,
                ENV_SENSITIVE,
                SWALLOWED_OUTPUT,
            ]
        );
        assert!(reports.iter().all(|r| r.kind == GateKind::Deterministic));

        // a1's `2>&1 | grep -q …` pipeline is also the swallowed-output
        // trailing-quiet-grep shape — both classes name the same assertion.
        let failed = failed_gate_names(&reports);
        assert_eq!(
            failed,
            vec![VACUOUS_FILTER, PASSES_ON_BASE, SWALLOWED_OUTPUT]
        );

        let rendered = render_gate_verdicts(&reports);
        assert!(rendered.contains("vacuous-filter: FAIL"), "{rendered}");
        assert!(rendered.contains("wrong-polarity: PASS"), "{rendered}");
        assert!(rendered.contains("passes-on-base: FAIL"), "{rendered}");
        assert!(rendered.contains("env-sensitive: PASS"), "{rendered}");
        assert!(rendered.contains("swallowed-output: FAIL"), "{rendered}");

        // Without a lint report (the final-gate surface) passes-on-base is
        // not registered.
        let reports =
            contract_gate_reports(&contract, None, &workspace_root(), &HostShell::bare_sh());
        let names: Vec<&str> = reports.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                VACUOUS_FILTER,
                WRONG_POLARITY,
                HOST_SHELL_SYNTAX,
                ENV_SENSITIVE,
                SWALLOWED_OUTPUT,
            ]
        );

        // No command assertions → no gates, mirroring the lint's is_empty.
        assert!(
            contract_gate_reports(&[], None, &workspace_root(), &HostShell::bare_sh()).is_empty()
        );
    }

    /// Regression: the repo's own `.kranz/merge-gates.json` commands are
    /// well-formed — every one must pass the static gates unchanged.
    #[test]
    fn contract_gate_well_formed_merge_gates_pass_all_static_gates() {
        let root = workspace_root();
        let bytes = std::fs::read(root.join(crate::merge_gate::MERGE_GATES_PATH))
            .expect("repo merge-gates.json readable");
        let suite = crate::merge_gate::parse_gate_suite(&bytes).expect("suite parses");
        let contract: Vec<Assertion> = suite
            .gates
            .iter()
            .enumerate()
            .map(|(i, g)| command_assertion(&format!("g{}", i + 1), &g.command))
            .collect();
        let reports = contract_gate_reports(&contract, None, &root, &HostShell::bare_sh());
        assert_eq!(reports.len(), 5, "{reports:?}");
        let failed = failed_gate_names(&reports);
        assert!(
            failed.is_empty(),
            "repo merge gates must pass the static contract gates: {failed:?}\n{}",
            render_gate_verdicts(&reports)
        );
    }

    /// Regression: the command fixtures the existing contract_lint tests
    /// exercise (`true`/`false`, the m-0c885b `grep -L` shape, the
    /// secret-scan probe) are all well-formed for the STATIC gates — the
    /// `grep -L` polarity bug is the passes-on-base class's job, not a
    /// static signal. `a7`'s `env | grep -c … | grep -q '^0$'` IS the
    /// swallowed-output trailing-quiet-grep shape (a genuine new finding
    /// from this ticket, not a regression in the other gates), so it is
    /// checked separately below rather than folded into the "all pass"
    /// assertion.
    #[test]
    fn contract_gate_existing_lint_fixtures_pass_static_gates() {
        let root = workspace_root();
        let contract = vec![
            command_assertion("a1", "true"),
            command_assertion("a2", "false"),
            command_assertion("a3", "sleep 5"),
            command_assertion("a6", r#"grep -L '^name = "tokio"' Cargo.lock"#),
        ];
        let reports = contract_gate_reports(&contract, None, &root, &HostShell::bare_sh());
        let failed = failed_gate_names(&reports);
        assert!(
            failed.is_empty(),
            "existing lint fixtures must pass the static gates: {failed:?}\n{}",
            render_gate_verdicts(&reports)
        );

        let a7 = vec![command_assertion(
            "a7",
            "test -z \"$GH_TOKEN\" && env | grep -c hunter2-lint | grep -q '^0$'",
        )];
        let reports = contract_gate_reports(&a7, None, &root, &HostShell::bare_sh());
        assert_eq!(
            failed_gate_names(&reports),
            vec![SWALLOWED_OUTPUT],
            "{}",
            render_gate_verdicts(&reports)
        );
    }
}
