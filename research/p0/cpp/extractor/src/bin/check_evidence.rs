// SPDX-License-Identifier: MIT
//! Independent evidence checker (Stage 1.2).
//!
//! Re-validates the typed evidence attached by the comparator to
//! every argument property verdict, WITHOUT sharing comparator
//! logic: the rule allowlist and class invariant are duplicated
//! here on purpose, so a comparator bug that mints Equal on
//! heuristic evidence is caught by an independent reader.
//!
//! Invariants checked per property entry:
//! - evidence {rule, class, refs} present;
//! - verdict in {Equal, Different, NotApplicable} => class=proven;
//!   verdict Unknown => class in {heuristic, unknown};
//! - rule is in the known allowlist;
//! - refs "read:<helper>@<line>" resolve against the diff entry's
//!   own reads; "attestation:closed/incomplete" resolve against
//!   the observed IR's analysis_attestation.
//!
//! Scope: argument properties only (method assessments gain
//! evidence in a follow-up; entries without evidence in
//! assessments are ignored here, never silently passed as arg
//! evidence).

use serde_json::Value;
use std::collections::HashSet;
use std::process::exit;

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

const ARG_RULES: &[&str] = &[
    "presence.direct",
    "presence.downstream-only",
    "presence.absent",
    "presence.undocumented",
    "na.no-documented-arg",
    "deps.none",
    "deps.present",
    "required.strong-reject",
    "required.reject-kind",
    "required.lenient-only",
    "required.no-reject-read",
    "required.mixed",
    "required.no-read",
    "required.incomplete-traversal",
    "required.complete-absence",
    "type.heuristic-family",
    "type.no-family",
    "default.integer-match",
    "default.integer-mismatch",
    "default.bool-to-bool",
    "default.unevidenced",
    "default.na",
    "bounds.compared",
    "bounds.unevidenced",
    "bounds.na-kind",
    "string-bounds.reject-if-empty",
    "string-bounds.unevidenced",
    "string-bounds.na",
    "sentinel.convert-to-documented",
    "sentinel.convert-outside",
    "sentinel.unevidenced",
    "sentinel.na",
    "operational.reject-present",
    "operational.complete-absence",
    "operational.contradiction",
    "operational.unevidenced",
    "operational.tdlib-dialog",
    "operational.tdlib-amount",
    "sercond.arg-level",
];

fn attestation_closed(observed: &Value) -> bool {
    let att = observed
        .get("source")
        .and_then(|src| src.get("analysis_attestation"))
        .and_then(|v| v.as_str())
        .and_then(|t| serde_json::from_str::<Value>(t).ok());
    att.is_some_and(|a| {
        a.get("downstream_fixpoint").and_then(|v| v.as_str()) == Some("closed")
            && a.get("callback_bfs").and_then(|v| v.as_str()) == Some("closed")
            && a.get("pins_verified").and_then(|v| v.as_bool()) == Some(true)
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |flag: &str| -> String {
        args.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].clone())
            .unwrap_or_default()
    };
    let observed_path = get("--observed");
    let diff_path = get("--diff");
    if observed_path.is_empty() || diff_path.is_empty() {
        eprintln!("usage: check_evidence --observed <observed-ir.json> --diff <semantic-diff.json>");
        exit(2);
    }
    let observed: Value = serde_json::from_str(
        &std::fs::read_to_string(&observed_path).expect("read observed IR"),
    )
    .expect("parse observed IR");
    let diff: Value =
        serde_json::from_str(&std::fs::read_to_string(&diff_path).expect("read diff"))
            .expect("parse diff");
    let closed = attestation_closed(&observed);
    let rules: HashSet<&str> = ARG_RULES.iter().copied().collect();
    let mut violations: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let entries = diff
        .get("method_arg_diffs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for e in &entries {
        let method = s(e, "method");
        let field = s(e, "field");
        let reads: Vec<(String, Option<u64>)> = e
            .get("reads")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|r| {
                        (
                            s(r, "helper"),
                            r.get("line").and_then(|v| v.as_u64()),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(props) = e.get("properties").and_then(|v| v.as_object()) else {
            continue;
        };
        for (pname, pval) in props {
            checked += 1;
            let verdict = s(pval, "verdict");
            let ctx = format!("{method}|{field}:{pname}={verdict}");
            let Some(ev) = pval.get("evidence") else {
                violations.push(format!("{ctx}: missing evidence"));
                continue;
            };
            let rule = s(ev, "rule");
            let class = s(ev, "class");
            if !rules.contains(rule.as_str()) {
                violations.push(format!("{ctx}: unknown rule {rule:?}"));
            }
            let proven_required = matches!(verdict.as_str(), "Equal" | "Different" | "NotApplicable");
            if proven_required && class != "proven" {
                violations.push(format!("{ctx}: verdict requires proven evidence, got class={class} rule={rule}"));
            }
            if verdict == "Unknown" && class == "proven" {
                violations.push(format!("{ctx}: Unknown with proven class (rule={rule})"));
            }
            if !matches!(class.as_str(), "proven" | "heuristic" | "unknown") {
                violations.push(format!("{ctx}: invalid evidence class {class:?}"));
            }
            let refs = ev
                .get("refs")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for r in &refs {
                let Some(rt) = r.as_str() else {
                    violations.push(format!("{ctx}: non-string ref"));
                    continue;
                };
                if let Some(rest) = rt.strip_prefix("read:") {
                    let (helper, line) = match rest.split_once('@') {
                        Some((h, l)) => (h, l.parse::<u64>().ok()),
                        None => (rest, None),
                    };
                    let ok = reads.iter().any(|(h, ln)| {
                        h == helper && (line.is_none() || *ln == line)
                    });
                    if !ok {
                        violations.push(format!("{ctx}: unresolved ref {rt:?}"));
                    }
                } else if rt == "attestation:closed" {
                    if !closed {
                        violations.push(format!("{ctx}: attestation:closed but observed IR not closed"));
                    }
                } else if rt == "attestation:incomplete" {
                    if closed {
                        violations.push(format!("{ctx}: attestation:incomplete but observed IR is closed"));
                    }
                }
                // other prefixes (tdlib:, dep:) are free-form annotations
            }
        }
    }
    if violations.is_empty() {
        println!("evidence OK: {checked} argument properties checked");
    } else {
        for v in &violations {
            eprintln!("VIOLATION: {v}");
        }
        eprintln!("evidence-check FAILED: {} violation(s) over {checked} properties", violations.len());
        exit(1);
    }
}
