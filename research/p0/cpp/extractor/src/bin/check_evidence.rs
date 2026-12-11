// SPDX-License-Identifier: MIT
//! Independent evidence checker (Stage 1.2).
//!
//! Re-validates the typed evidence attached by the comparator to
//! every argument property verdict, WITHOUT sharing comparator
//! logic: the rule allowlist, rule-by-property matrix and class
//! invariant are duplicated here on purpose, so a comparator bug
//! that mints Equal on heuristic evidence is caught by an
//! independent reader.
//!
//! Invariants checked per property entry:
//! - evidence {rule, class, refs} present; verdict in the known
//!   set; evidence present on every field-bearing entry;
//! - verdict in {Equal, Different, NotApplicable} => class=proven;
//!   verdict Unknown => class in {heuristic, unknown};
//! - rule is in the known allowlist AND allowed for this property;
//! - refs "read:<helper>@<line>" resolve against BOTH the diff
//!   entry's reads and the observed IR's reads for the method
//!   (fabricated-but-consistent reads are caught);
//! - "attestation:closed/incomplete" resolve against the
//!   observed IR's analysis_attestation;
//! - "tdlib:<text>" equals a rejects[].message in the method's
//!   observed tdlib_validation; "dep:<text>" appears in the
//!   property detail;
//! - Equal/Different require non-empty refs; NotApplicable may
//!   have empty refs only for definitional rules.
//!
//! Scope: argument properties only (method assessments do not
//! carry evidence yet; bounds min/max sub-verdicts share the
//! top-level bounds evidence and are not separately checked).

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::process::exit;

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn norm_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

const ARG_RULES: &[&str] = &[
    "presence.direct",
    "presence.downstream-only",
    "presence.absent",
    "presence.undocumented",
    "presence.undocumented-downstream",
    "na.no-documented-arg",
    "deps.none-unevidenced",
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

/// Rules allowed to carry empty refs with a proven verdict
/// (definitional NotApplicable only).
const DEFINITIONAL_RULES: &[&str] = &[
    "na.no-documented-arg",
    "default.na",
    "bounds.na-kind",
    "string-bounds.na",
    "sentinel.na",
    "sercond.arg-level",
];

fn rule_allowed_for(prop: &str, rule: &str) -> bool {
    if rule == "na.no-documented-arg" {
        return prop != "presence" && prop != "dependencies";
    }
    let prefix = match prop {
        "presence" => "presence.",
        "required" => "required.",
        "type" => "type.",
        "default" => "default.",
        "bounds" => "bounds.",
        "string_bounds" => "string-bounds.",
        "sentinel" => "sentinel.",
        "operational" => "operational.",
        "dependencies" => "deps.",
        "serialization_condition" => "sercond.",
        _ => return false,
    };
    rule.starts_with(prefix)
}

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
    let definitional: HashSet<&str> = DEFINITIONAL_RULES.iter().copied().collect();

    // Observed cross-resolution indexes.
    let mut obs_reads: HashMap<String, HashSet<(String, u64)>> = HashMap::new();
    let mut obs_td_rejects: HashMap<String, HashSet<String>> = HashMap::new();
    let collect_td = |m: &Value, out: &mut HashSet<String>| {
        for f in m.get("tdlib_validation").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
            for r in f.get("rejects").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                let msg = s(r, "message");
                if !msg.is_empty() { out.insert(msg); }
            }
            for d2 in f.get("deeper").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                for r in d2.get("rejects").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                    let msg = s(r, "message");
                    if !msg.is_empty() { out.insert(msg); }
                }
            }
        }
    };
    let mut obs_reads_by_field: HashMap<(String, String), HashSet<(String, u64)>> = HashMap::new();
    let mut obs_dep_texts: HashMap<String, Vec<String>> = HashMap::new();
    for m in observed.get("methods").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
        let key = norm_name(&s(m, "registered_name"));
        let mut set: HashSet<(String, u64)> = HashSet::new();
        for field in ["arg_reads", "downstream_arg_reads"] {
            for r in m.get(field).and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                if let Some(ln) = r.get("line").and_then(|v| v.as_u64()) {
                    set.insert((s(r, "helper"), ln));
                    obs_reads_by_field
                        .entry((key.clone(), s(r, "field")))
                        .or_default()
                        .insert((s(r, "helper"), ln));
                }
            }
        }
        obs_reads.insert(key.clone(), set);
        // Rebuild the comparator's dependency note strings from
        // the observed facts independently (same format):
        // "condition on {condition_field} via {condition_kind}
        //  guards {conditioned_fields.join(",")}"
        let dep_texts: Vec<String> = m
            .get("dependencies")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|d2| {
                        format!(
                            "condition on {} via {} guards {}",
                            s(d2, "condition_field"),
                            s(d2, "condition_kind"),
                            d2.get("conditioned_fields")
                                .and_then(|v| v.as_array())
                                .map(|arr2| arr2.iter().filter_map(|f| f.as_str()).collect::<Vec<_>>().join(","))
                                .unwrap_or_default()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        obs_dep_texts.insert(key.clone(), dep_texts);
        let mut tds = HashSet::new();
        collect_td(m, &mut tds);
        obs_td_rejects.insert(key, tds);
    }

    let mut violations: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let Some(entries) = diff.get("method_arg_diffs").and_then(|v| v.as_array()) else {
        eprintln!("evidence-check FAILED: diff has no method_arg_diffs");
        exit(1);
    };
    if entries.is_empty() {
        eprintln!("evidence-check FAILED: method_arg_diffs empty");
        exit(1);
    }
    for e in entries {
        let method = s(e, "method");
        let field = s(e, "field");
        let ctx0 = format!("{method}|{field}");
        let Some(props) = e.get("properties").and_then(|v| v.as_object()) else {
            if !field.is_empty() {
                violations.push(format!("{ctx0}: field-bearing entry without properties"));
            }
            continue;
        };
        if props.is_empty() && !field.is_empty() {
            violations.push(format!("{ctx0}: empty properties object"));
            continue;
        }
        if !field.is_empty() {
            const EXPECTED_PROPS: &[&str] = &[
                "presence", "required", "type", "default", "bounds", "string_bounds",
                "sentinel", "operational", "serialization_condition", "dependencies",
            ];
            for expected in EXPECTED_PROPS {
                if !props.contains_key(*expected) {
                    violations.push(format!("{ctx0}: missing property {expected}"));
                }
            }
            for pname in props.keys() {
                if !EXPECTED_PROPS.contains(&pname.as_str()) {
                    violations.push(format!("{ctx0}: unknown property {pname}"));
                }
            }
        }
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
        let mkey = norm_name(&method);
        let empty_set: HashSet<(String, u64)> = HashSet::new();
        let o_set = obs_reads.get(&mkey).unwrap_or(&empty_set);
        let empty_td: HashSet<String> = HashSet::new();
        let td_set = obs_td_rejects.get(&mkey).unwrap_or(&empty_td);
        for (pname, pval) in props {
            checked += 1;
            let verdict = s(pval, "verdict");
            let ctx = format!("{method}|{field}:{pname}={verdict}");
            if !matches!(verdict.as_str(), "Equal" | "Unknown" | "Different" | "NotApplicable") {
                violations.push(format!("{ctx}: invalid verdict {verdict:?}"));
                continue;
            }
            let Some(ev) = pval.get("evidence") else {
                violations.push(format!("{ctx}: missing evidence"));
                continue;
            };
            let rule = s(ev, "rule");
            let class = s(ev, "class");
            let detail = s(pval, "detail");
            if !rules.contains(rule.as_str()) {
                violations.push(format!("{ctx}: unknown rule {rule:?}"));
            }
            if !rule_allowed_for(pname, &rule) {
                violations.push(format!("{ctx}: rule {rule:?} not allowed for property {pname}"));
            }
            if definitional.contains(rule.as_str()) && verdict != "NotApplicable" {
                violations.push(format!("{ctx}: definitional rule {rule} on non-NotApplicable verdict {verdict}"));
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
            if refs.is_empty() && proven_required && !definitional.contains(rule.as_str()) {
                violations.push(format!("{ctx}: proven verdict with empty refs (rule={rule})"));
            }
            for r in &refs {
                let Some(rt) = r.as_str() else {
                    violations.push(format!("{ctx}: non-string ref"));
                    continue;
                };
                if let Some(rest) = rt.strip_prefix("read:") {
                    let Some((helper, line_s)) = rest.split_once('@') else {
                        violations.push(format!("{ctx}: read ref without @line {rt:?}"));
                        continue;
                    };
                    let Ok(line) = line_s.parse::<u64>() else {
                        violations.push(format!("{ctx}: read ref with unparseable line {rt:?}"));
                        continue;
                    };
                    let in_diff = reads.iter().any(|(h, ln)| h == helper && *ln == Some(line));
                    let in_obs = o_set.contains(&(helper.to_string(), line));
                    let fkey = (mkey.clone(), field.clone());
                    let in_obs_field = obs_reads_by_field
                        .get(&fkey)
                        .map(|set| set.contains(&(helper.to_string(), line)))
                        .unwrap_or(false);
                    if !in_diff {
                        violations.push(format!("{ctx}: read ref not in diff reads {rt:?}"));
                    }
                    if !in_obs {
                        violations.push(format!("{ctx}: read ref not in observed IR {rt:?}"));
                    }
                    if !in_obs_field {
                        violations.push(format!("{ctx}: read ref not observed for this field {rt:?}"));
                    }
                } else if rt == "attestation:closed" {
                    if !closed {
                        violations.push(format!("{ctx}: attestation:closed but observed IR not closed"));
                    }
                } else if rt == "attestation:incomplete" {
                    if closed {
                        violations.push(format!("{ctx}: attestation:incomplete but observed IR is closed"));
                    }
                } else if let Some(text) = rt.strip_prefix("tdlib:") {
                    if !td_set.contains(text) {
                        violations.push(format!("{ctx}: tdlib ref not in observed tdlib_validation {rt:?}"));
                    }
                } else if let Some(text) = rt.strip_prefix("dep:") {
                    let in_detail = detail.contains(text);
                    let in_obs = obs_dep_texts
                        .get(&mkey)
                        .map(|texts| texts.iter().any(|t| t == text))
                        .unwrap_or(false);
                    if !in_detail {
                        violations.push(format!("{ctx}: dep ref not in detail {rt:?}"));
                    }
                    if !in_obs {
                        violations.push(format!("{ctx}: dep ref not in observed dependencies {rt:?}"));
                    }
                } else {
                    violations.push(format!("{ctx}: unrecognized ref prefix {rt:?}"));
                }
            }
        }
    }
    if checked == 0 {
        violations.push("no argument properties checked (evasion by omission?)".into());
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
