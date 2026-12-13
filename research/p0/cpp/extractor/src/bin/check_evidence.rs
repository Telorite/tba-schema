// SPDX-License-Identifier: MIT
//! Independent evidence checker (Stage 1.2, semantic upgrade).
//!
//! Re-validates typed evidence WITHOUT sharing comparator logic:
//! the rule matrix, semantic predicates and inventory model below
//! are duplicated from the comparator's emission sites on purpose
//! (drift is caught by fixture/mutation tests, never by sharing).
//!
//! Checks per argument property:
//! - evidence {rule, class, refs} present; verdict in the known
//!   set; (property, rule, verdict, class) in the reachable
//!   matrix derived from comparator code;
//! - semantic predicates for proven rules, re-derived from the
//!   documented + observed IRs (presence/strong-reject/default/
//!   bounds/sentinel/string-bounds/tdlib/definitional-NA);
//! - refs resolve: read refs (parseable @line) in diff reads AND
//!   observed reads for the same method+field; attestation refs
//!   vs observed attestation; tdlib refs vs per-rule fact filters
//!   in observed tdlib_validation; dep refs rebuilt from observed
//!   dependency facts and bound to this field (condition_field
//!   or conditioned_fields - the comparator's OR semantics);
//! - definitional rules only with NotApplicable + empty refs;
//!   Equal/Different require non-empty refs.
//!
//! Completeness: the expected (method, field) inventory is
//! rebuilt from documented+observed (norm(method) + exact(field),
//! dynamic query-file-arg exclusion); missing, extra, duplicated
//! or property-less field entries are violations. Field-less
//! entries are legitimate exactly for methods in the symmetric
//! difference of documented/observed norms (doc-only/cpp-only).
//!
//! Scope: argument properties. Method assessments do not carry
//! evidence yet (follow-up); bounds min/max sub-verdicts ARE
//! re-derived here from observed operands (tri-state replication).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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

fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(t) => t.parse::<i64>().ok(),
        _ => None,
    }
}

/// Replicated operand parsing (comparator observed_int): strips
/// "int:", takes leading digits/'-'. "unbounded*" handled by caller.
fn observed_int(repr: &str) -> Option<i64> {
    if repr.starts_with("unbounded") {
        return None;
    }
    let digits: String = repr
        .trim_start_matches("int:")
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse::<i64>().ok()
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Op {
    Finite(i64),
    Unbounded,
    Unknown,
}

fn unbounded_dir(repr: &str) -> Option<&'static str> {
    // Strict replicated parsing: only `unbounded-(min|max):<integral>`
    // is a proven-unbounded operand. Bare/garbage/wrong-direction
    // suffixes are Unknown, never Unbounded.
    let rest = repr.strip_prefix("unbounded-")?;
    let (dir, ty) = rest.split_once(':')?;
    if dir != "min" && dir != "max" {
        return None;
    }
    let base = ty.rsplit("::").next()?;
    const INTEGRAL: &[&str] = &[
        "char", "signed char", "unsigned char", "wchar_t", "char16_t", "char32_t",
        "short", "short int", "signed short", "signed short int", "unsigned short",
        "unsigned short int", "int", "signed int", "int32_t", "int32", "unsigned",
        "unsigned int", "uint32_t", "uint32", "long", "long int", "signed long",
        "signed long int", "unsigned long", "unsigned long int", "long long",
        "long long int", "signed long long", "signed long long int", "int64_t",
        "int64", "unsigned long long", "unsigned long long int", "uint64_t", "uint64",
        "size_t",
    ];
    if !INTEGRAL.contains(&base) {
        return None;
    }
    Some(if dir == "min" { "min" } else { "max" })
}

fn operand(repr: &str, want_dir: &str) -> Op {
    if unbounded_dir(repr) == Some(want_dir) {
        Op::Unbounded
    } else if repr.starts_with("unbounded") {
        Op::Unknown
    } else if let Some(v) = observed_int(repr) {
        Op::Finite(v)
    } else {
        Op::Unknown
    }
}

/// Reachable (verdict, class) pairs per rule, derived from the
/// comparator's emission sites (NOT from corpus census: rules
/// with zero corpus emissions must stay in the matrix).
fn matrix(prop: &str, rule: &str) -> Option<&'static [(&'static str, &'static str)]> {
    let t: &[(&str, &str)] = match (prop, rule) {
        ("presence", "presence.direct") => &[("Equal", "proven")],
        ("presence", "presence.downstream-only") => &[("Unknown", "unknown")],
        ("presence", "presence.absent") => &[("Unknown", "unknown")],
        ("presence", "presence.undocumented") => &[("Different", "proven")],
        ("presence", "presence.undocumented-downstream") => &[("Unknown", "unknown")],
        ("required", "required.strong-reject") => &[("Equal", "proven")],
        ("required", "required.reject-kind") => &[("Unknown", "unknown")],
        ("required", "required.lenient-only") => &[("Unknown", "heuristic")],
        ("required", "required.no-reject-read") => &[("Unknown", "unknown")],
        ("required", "required.mixed") => &[("Unknown", "unknown")],
        ("required", "required.no-read") => &[("Unknown", "unknown")],
        ("required", "required.incomplete-traversal") => &[("Unknown", "unknown")],
        ("required", "required.complete-absence") => &[("Unknown", "heuristic"), ("Equal", "proven")],
        ("type", "type.heuristic-family") => &[("Unknown", "heuristic")],
        ("type", "type.no-family") => &[("Unknown", "unknown")],
        ("default", "default.integer-match") => &[("Equal", "proven")],
        ("default", "default.integer-mismatch") => &[("Different", "proven")],
        ("default", "default.bool-to-bool") => &[("Unknown", "heuristic")],
        ("default", "default.unevidenced") => &[("Unknown", "unknown")],
        ("default", "default.na") => &[("NotApplicable", "proven")],
        ("bounds", "bounds.compared") => &[("Equal", "proven"), ("Different", "proven")],
        ("bounds", "bounds.unevidenced") => &[("Unknown", "unknown")],
        ("bounds", "bounds.na-kind") => &[("NotApplicable", "proven")],
        ("string_bounds", "string-bounds.reject-if-empty") => {
            &[("Equal", "proven"), ("Different", "proven")]
        }
        ("string_bounds", "string-bounds.unevidenced") => &[("Unknown", "unknown")],
        ("string_bounds", "string-bounds.na") => &[("NotApplicable", "proven")],
        ("sentinel", "sentinel.convert-to-documented") => &[("Equal", "proven")],
        ("sentinel", "sentinel.convert-outside") => &[("Different", "proven")],
        ("sentinel", "sentinel.unevidenced") => &[("Unknown", "unknown")],
        ("sentinel", "sentinel.na") => &[("NotApplicable", "proven")],
        ("operational", "operational.reject-present") => &[("Equal", "proven")],
        ("operational", "operational.complete-absence") => &[("Unknown", "heuristic"), ("Equal", "proven")],
        ("operational", "operational.contradiction") => &[("Unknown", "heuristic")],
        ("operational", "operational.unevidenced") => &[("Unknown", "unknown")],
        ("operational", "operational.tdlib-dialog") => &[("Unknown", "heuristic")],
        ("operational", "operational.tdlib-amount") => &[("Unknown", "heuristic")],
        ("serialization_condition", "sercond.arg-level") => &[("NotApplicable", "proven")],
        ("dependencies", "deps.none-unevidenced") => &[("Unknown", "unknown")],
        ("dependencies", "deps.present") => &[("Unknown", "unknown")],
        ("multipart", "multipart.file-evidence") => &[("Equal", "proven"), ("Different", "proven")],
        ("multipart", "multipart.no-evidence") => &[("Unknown", "unknown")],
        ("multipart", "multipart.heuristic-only") => &[("Unknown", "heuristic")],
        ("multipart", "multipart.negative-attested") => &[("Unknown", "heuristic"), ("Equal", "proven")],
        ("multipart", "multipart.untraced") => &[("Unknown", "unknown")],
        ("multipart", "multipart.incomplete") => &[("Unknown", "unknown")],
        ("return_type", "return.scalar-answer") => &[("Equal", "proven")],
        ("return_type", "return.scalar-unevidenced") => &[("Unknown", "unknown")],
        ("return_type", "return.anytrue-superset") => &[("Unknown", "heuristic")],
        ("return_type", "return.field-set-only") => &[("Unknown", "heuristic")],
        ("return_type", "return.disjoint-fields") => &[("Different", "proven")],
        ("return_type", "return.unevidenced") => &[("Unknown", "unknown")],
        ("return_type", "return.array-tl-vector") => &[("Equal", "proven")],
        ("return_type", "return.array-ser-shape") => &[("Unknown", "heuristic")],
        ("return_type", "return.array-unevidenced") => &[("Unknown", "unknown")],
        ("return_type", "return.or-accounted") => &[("Equal", "proven")],
        ("return_type", "return.or-unaccounted") => &[("Unknown", "unknown")],
        ("tl_schema", "tl-schema.covered") => &[("Equal", "proven")],
        ("tl_schema", "tl-schema.uncovered") => &[("Unknown", "unknown")],
        ("tl_schema", "tl-schema.na-no-candidate") => &[("NotApplicable", "proven")],
        ("tl_field_types", "tl-fields.compared") => &[("Equal", "proven")],
        ("tl_field_types", "tl-fields.mismatch") => &[("Different", "proven")],
        ("tl_field_types", "tl-fields.partial") => &[("Unknown", "unknown")],
        ("tl_field_types", "tl-fields.na-local-consumed") => &[("NotApplicable", "proven")],
        ("tl_field_types", "tl-fields.na-no-candidate") => &[("NotApplicable", "proven")],
        ("tl_field_types", "tl-fields.na-zero-args") => &[("NotApplicable", "proven")],
        ("required", "na.no-documented-arg")
        | ("type", "na.no-documented-arg")
        | ("default", "na.no-documented-arg")
        | ("bounds", "na.no-documented-arg")
        | ("string_bounds", "na.no-documented-arg")
        | ("sentinel", "na.no-documented-arg")
        | ("operational", "na.no-documented-arg")
        | ("serialization_condition", "na.no-documented-arg") => {
            &[("NotApplicable", "proven")]
        }
        _ => return None,
    };
    Some(t)
}

const DEFINITIONAL_RULES: &[&str] = &[
    "na.no-documented-arg",
    "default.na",
    "bounds.na-kind",
    "string-bounds.na",
    "sentinel.na",
    "sercond.arg-level",
    "tl-schema.na-no-candidate",
    "tl-fields.na-no-candidate",
    "tl-fields.na-zero-args",
];

/// Provenance-only tdlib facts (duplicated from comparator
/// emission; classification is not derivable from message text).
const PROVENANCE_ONLY_CTORS: &[&str] = &[
    "pinChatMessage",
    "unpinChatMessage",
    "unpinAllChatMessages",
    "unpinAllForumTopicMessages",
    "createChatInviteLink",
    "createChatSubscriptionInviteLink",
    "replacePrimaryChatInviteLink",
    "editChatInviteLink",
    "editChatSubscriptionInviteLink",
    "revokeChatInviteLink",
    "answerCallbackQuery",
    "answerShippingQuery",
    "answerPreCheckoutQuery",
    "sendGift",
    "refundStarPayment",
    "editUserStarSubscription",
    "giftPremiumWithStars",
    "setBusinessAccountName",
    "setBusinessAccountBio",
    "setBusinessAccountUsername",
    "setBusinessAccountGiftSettings",
    "getBusinessAccountStarAmount",
    "transferBusinessAccountStars",
    "readBusinessMessage",
    "deleteBusinessMessages",
];

/// Ref kinds each rule may cite. A witness of the wrong kind
/// does not entail the verdict even if it resolves.
fn allowed_ref_prefixes(rule: &str) -> &'static [&'static str] {
    match rule {
        "multipart.negative-attested" => &["read:", "attestation:"],
        "multipart.incomplete" => &["attestation:"],
        "multipart.no-evidence" | "multipart.untraced" => &[],
        "return.scalar-answer" | "return.scalar-unevidenced" => &["answer:"],
        "return.anytrue-superset" | "return.field-set-only" | "return.disjoint-fields"
        | "return.array-ser-shape" => &["ser:"],
        "return.array-tl-vector" => &["tlctor:"],
        "return.or-accounted" => &["answer:", "tlctor:"],
        "return.unevidenced" | "return.array-unevidenced" | "return.or-unaccounted" => &[],
        "tl-schema.covered" | "tl-schema.uncovered" | "tl-fields.compared"
        | "tl-fields.mismatch" | "tl-fields.partial" | "tl-fields.na-local-consumed" => &["ctor:"],
        "operational.tdlib-dialog" | "operational.tdlib-amount" => &["tdlib:"],
        "deps.present" => &["dep:"],
        "required.complete-absence" | "operational.complete-absence" => &["read:", "attestation:"],
        "required.incomplete-traversal" => &["attestation:"],
        "presence.absent" | "required.no-read" | "deps.none-unevidenced" => &[],
        _ if DEFINITIONAL_RULES.contains(&rule) => &[],
        _ => &["read:"],
    }
}

fn dialog_relevant(m: &str) -> bool {
    let l = m.to_ascii_lowercase();
    l.contains("chat") || l.contains("member") || l.contains("dialog") || l.contains("rights")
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

fn verdict3(has_diff: bool, has_unknown: bool) -> &'static str {
    if has_diff {
        "Different"
    } else if has_unknown {
        "Unknown"
    } else {
        "Equal"
    }
}

/// Comparator bound_verdict replication (tri-state operands).
fn bound_verdict(doc_b: Option<i64>, cpp_bs: &[Op]) -> &'static str {
    if cpp_bs.is_empty() {
        return "Unknown";
    }
    if cpp_bs.iter().any(|b| *b == Op::Unknown) {
        return "Unknown";
    }
    if doc_b.is_none() && cpp_bs.iter().all(|b| *b == Op::Unbounded) {
        return "NotApplicable";
    }
    if doc_b.is_none() {
        return "Unknown";
    }
    let doc = doc_b.unwrap();
    if cpp_bs.iter().all(|b| *b == Op::Finite(doc)) {
        return "Equal";
    }
    "Different"
}

struct Ctx {
    doc_methods: BTreeMap<String, Value>,
    obs_methods: BTreeMap<String, Value>,
    helper_kind: BTreeMap<String, String>,
    closed: bool,
}

impl Ctx {
    fn doc_arg(&self, method_norm: &str, field: &str) -> Option<Value> {
        self.doc_methods
            .get(method_norm)?
            .get("args")
            .and_then(|v| v.as_array())
            .and_then(|a| a.iter().find(|x| s(x, "name") == field).cloned())
    }
    fn obs_reads(&self, method_norm: &str, field: &str) -> Vec<Value> {
        let Some(m) = self.obs_methods.get(method_norm) else {
            return vec![];
        };
        let mut out = Vec::new();
        for layer in ["arg_reads", "downstream_arg_reads"] {
            for r in m.get(layer).and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                if s(r, "field") == field {
                    out.push(r.clone());
                }
            }
        }
        out
    }
    fn has_direct_read(&self, method_norm: &str, field: &str) -> bool {
        self.obs_reads(method_norm, field)
            .iter()
            .any(|r| s(r, "via").is_empty())
    }
    fn has_helper_read(&self, method_norm: &str, field: &str, helper: &str) -> bool {
        self.obs_reads(method_norm, field)
            .iter()
            .any(|r| s(r, "helper") == helper)
    }
    /// get_integer_arg default operand reprs (args[2] strings).
    fn int_default_reprs(&self, method_norm: &str, field: &str) -> Vec<String> {
        self.obs_reads(method_norm, field)
            .iter()
            .filter(|r| s(r, "helper") == "get_integer_arg")
            .filter_map(|r| {
                let a = r.get("args").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                if a.len() > 2 {
                    a[2].as_str().map(|t| t.to_string())
                } else {
                    None
                }
            })
            .collect()
    }
    fn td_dialog_messages(&self, method_norm: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let Some(m) = self.obs_methods.get(method_norm) else { return out };
        for f in m.get("tdlib_validation").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
            if PROVENANCE_ONLY_CTORS.contains(&s(f, "tl_ctor").as_str()) {
                continue;
            }
            for r in f.get("rejects").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                let msg = s(r, "message");
                if dialog_relevant(&msg) { out.insert(msg); }
            }
            for d2 in f.get("deeper").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                for r in d2.get("rejects").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                    let msg = s(r, "message");
                    if dialog_relevant(&msg) { out.insert(msg); }
                }
            }
        }
        out
    }
    fn td_amount_messages(&self, method_norm: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let Some(m) = self.obs_methods.get(method_norm) else { return out };
        for f in m.get("tdlib_validation").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
            if s(f, "tl_ctor") != "giftPremiumWithStars" {
                continue;
            }
            for d2 in f.get("deeper").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                for r in d2.get("rejects").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
                    let msg = s(r, "message");
                    if msg.to_ascii_lowercase().contains("amount") { out.insert(msg); }
                }
            }
        }
        out
    }
}

/// Semantic predicate for proven rules. Returns None when the
/// rule carries no predicate obligation (Unknown outcomes and
/// rules whose facts are entirely in refs).
/// TL results produced by a handler-dispatched primary edge:
/// exists edge (ctor in primary_request_types, origin == "")
/// whose TL ctor result == rn. The SAME ctor must satisfy both
/// primaries membership and dispatch (independent existentials
/// were fooled by cross-wired downstream edges - review B P5/P6).
fn dispatched_primary_results(
    om: Option<&Value>,
    tl_by_norm: &BTreeMap<String, Value>,
) -> std::collections::HashSet<String> {
    let Some(m) = om else { return std::collections::HashSet::new() };
    let primaries: std::collections::HashSet<String> = m
        .get("primary_request_types")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(norm_name)).collect())
        .unwrap_or_default();
    m.get("dispatch_edges")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter(|e| s(e, "origin").is_empty())
                .filter_map(|e| {
                    let cn = norm_name(&s(e, "ctor"));
                    if primaries.contains(&cn) {
                        tl_by_norm.get(&cn).map(|c| norm_name(&s(c, "result")))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn predicate_holds(ctx: &Ctx, method_norm: &str, field: &str, prop: &str, rule: &str, verdict: &str, refs: &[String]) -> bool {
    let doc_arg = ctx.doc_arg(method_norm, field);
    let doc_required = doc_arg.as_ref().and_then(|a| a.get("required")).and_then(|v| v.as_bool()).unwrap_or(false);
    let dtype = doc_arg.as_ref().and_then(|a| a.get("type")).cloned().unwrap_or(Value::Null);
    let dkind = dtype.get("kind").and_then(|v| v.as_str()).unwrap_or("?").to_string();
    match (prop, rule) {
        ("required", "required.complete-absence") | ("operational", "operational.complete-absence") => {
            verdict == "Equal"
                && ctx.obs_methods.get(method_norm).is_some_and(|m| {
                    m.get("closure_closed").and_then(|v| v.as_bool()) == Some(true)
                        && m.get("handler_dump_ok").and_then(|v| v.as_bool()) == Some(true)
                        && m.get("unresolved_delegates")
                            .and_then(|v| v.as_array())
                            .map(|a| a.is_empty())
                            .unwrap_or(false)
                })
                && refs.iter().any(|r| r == "attestation:method-closed")
        }
        ("presence", "presence.direct") => {
            doc_arg.is_some()
                && ctx.has_direct_read(method_norm, field)
                && refs.iter().all(|r| {
                    // Cited refs must themselves be direct reads
                    // (comparator emits direct-read refs only).
                    let Some(rest) = r.strip_prefix("read:") else { return false };
                    let Some((helper, line_s)) = rest.split_once('@') else { return false };
                    let Ok(line) = line_s.parse::<u64>() else { return false };
                    ctx.obs_reads(method_norm, field).iter().any(|x| {
                        s(x, "helper") == helper
                            && x.get("line").and_then(|v| v.as_u64()) == Some(line)
                            && s(x, "via").is_empty()
                    })
                })
        }
        ("presence", "presence.undocumented") => {
            doc_arg.is_none() && ctx.has_direct_read(method_norm, field)
        }
        ("required", "required.strong-reject") => {
            doc_required && ctx.has_helper_read(method_norm, field, "get_required_string_arg")
        }
        ("operational", "operational.reject-present") => {
            doc_required
                && ctx.obs_reads(method_norm, field).iter().any(|r| {
                    matches!(
                        ctx.helper_kind.get(&s(r, "helper")).map(|k| k.as_str()),
                        Some("reject") | Some("reject-if-empty")
                    )
                })
        }
        ("operational", "operational.tdlib-dialog") => {
            !refs.is_empty()
                && doc_required
                && matches!(field, "chat_id" | "sender_chat_id")
                && refs.iter().all(|r| {
                    r.strip_prefix("tdlib:")
                        .map(|t| ctx.td_dialog_messages(method_norm).contains(t))
                        .unwrap_or(false)
                })
        }
        ("operational", "operational.tdlib-amount") => {
            !refs.is_empty()
                && doc_required
                && field == "star_count"
                && refs.iter().all(|r| {
                    r.strip_prefix("tdlib:")
                        .map(|t| ctx.td_amount_messages(method_norm).contains(t))
                        .unwrap_or(false)
                })
        }
        ("default", "default.integer-match") | ("default", "default.integer-mismatch") => {
            let doc_d = dtype.get("default").and_then(as_int);
            let Some(doc_d) = doc_d else { return false };
            let reprs = ctx.int_default_reprs(method_norm, field);
            if reprs.is_empty() {
                return false;
            }
            let ops: Vec<Option<i64>> = reprs.iter().map(|t| observed_int(t)).collect();
            if ops.iter().any(|o| o.is_none()) {
                return false;
            }
            if rule == "default.integer-match" {
                verdict == "Equal" && ops.iter().all(|o| *o == Some(doc_d))
            } else {
                verdict == "Different" && ops.iter().any(|o| *o != Some(doc_d))
            }
        }
        ("string_bounds", "string-bounds.reject-if-empty") => {
            let strong = ctx.has_helper_read(method_norm, field, "get_required_string_arg");
            let min_len = dtype.get("min_len").and_then(|v| v.as_u64());
            let max_len = dtype.get("max_len").and_then(|v| v.as_u64());
            strong
                && ((verdict == "Equal" && min_len == Some(1) && max_len.is_none())
                    || (verdict == "Different" && min_len == Some(0)))
        }
        ("sentinel", "sentinel.convert-to-documented") | ("sentinel", "sentinel.convert-outside") => {
            if doc_required || dkind != "integer" {
                return false;
            }
            let ints: Vec<i64> = dtype
                .get("one_of")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(as_int).collect())
                .unwrap_or_default();
            let sentinels: Vec<i64> = ctx
                .obs_reads(method_norm, field)
                .iter()
                .filter(|r| s(r, "helper") == "get_integer_arg")
                .filter_map(|r| {
                    let a = r.get("args").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    if a.len() == 3 {
                        a[2].as_str().and_then(observed_int)
                    } else {
                        None
                    }
                })
                .collect();
            !sentinels.is_empty()
                && ints.contains(&0)
                && if rule == "sentinel.convert-to-documented" {
                    verdict == "Equal" && sentinels.iter().all(|v| ints.contains(v))
                } else {
                    verdict == "Different" && sentinels.iter().any(|v| !ints.contains(v))
                }
        }
        ("bounds", "bounds.compared") | ("bounds", "bounds.unevidenced") => {
            doc_arg.is_some() && dkind == "integer"
        }
        // Definitional NA predicates (documented IR conditions).
        (_, "na.no-documented-arg") => doc_arg.is_none(),
        ("default", "default.na")
        | ("bounds", "bounds.na-kind")
        | ("string_bounds", "string-bounds.na")
        | ("sentinel", "sentinel.na") => {
            doc_arg.is_some()
                && match rule {
                    "default.na" => match dkind.as_str() {
                        "integer" => {
                            dtype.get("default").and_then(as_int).is_none()
                                && ctx.int_default_reprs(method_norm, field).is_empty()
                        }
                        "bool" => dtype.get("default").and_then(|v| v.as_bool()).is_none(),
                        "string" => dtype.get("default").map(|v| v.is_null()).unwrap_or(true),
                        _ => true,
                    },
                    "bounds.na-kind" => dkind != "integer",
                    "string-bounds.na" => {
                        !(dkind == "string"
                            && (dtype.get("min_len").and_then(|v| v.as_u64()).is_some()
                                || dtype.get("max_len").and_then(|v| v.as_u64()).is_some()))
                    }
                    _ => {
                        let ints: Vec<i64> = dtype
                            .get("one_of")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(as_int).collect())
                            .unwrap_or_default();
                        !(dkind == "integer" && ints.contains(&0))
                    }
                }
        }
        ("serialization_condition", "sercond.arg-level") => doc_arg.is_some(),
        ("multipart", "multipart.negative-attested") => {
            // No qualifying file read in observed, at least one
            // traced read, attestation ref present.
            let doc_fields: BTreeSet<String> = ctx
                .doc_methods
                .get(method_norm)
                .and_then(|m| m.get("args"))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|x| s(x, "name")).collect())
                .unwrap_or_default();
            let om = ctx.obs_methods.get(method_norm);
            let any_read = om.map(|m| {
                !m.get("arg_reads").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true)
                    || !m.get("downstream_arg_reads").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true)
            }).unwrap_or(false);
            let has_file_read = om.map(|m| {
                ["arg_reads", "downstream_arg_reads"].iter().any(|layer| {
                    m.get(*layer)
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter().any(|r| {
                                let h = s(r, "helper");
                                (h == "query-file-arg" && doc_fields.contains(&s(r, "field")))
                                    || (h.contains("get_input_file") && doc_fields.contains(&s(r, "field")))
                            })
                        })
                        .unwrap_or(false)
                })
            }).unwrap_or(false);
            any_read && !has_file_read && refs.iter().any(|r| r == "attestation:closed")
        }
        _ => true,
    }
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
    let documented_path = get("--documented");
    let diff_path = get("--diff");
    if observed_path.is_empty() || documented_path.is_empty() || diff_path.is_empty() {
        eprintln!("usage: check_evidence --documented <documented-ir.json> --observed <observed-ir.json> --diff <semantic-diff.json>");
        exit(2);
    }
    let observed: Value = serde_json::from_str(
        &std::fs::read_to_string(&observed_path).expect("read observed IR"),
    )
    .expect("parse observed IR");
    let documented: Value = serde_json::from_str(
        &std::fs::read_to_string(&documented_path).expect("read documented IR"),
    )
    .expect("parse documented IR");
    let diff: Value =
        serde_json::from_str(&std::fs::read_to_string(&diff_path).expect("read diff"))
            .expect("parse diff");

    let mut violations: Vec<String> = Vec::new();

    // Documented/observed indexes with collision detection.
    let mut doc_methods: BTreeMap<String, Value> = BTreeMap::new();
    for m in documented.get("methods").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
        let key = norm_name(&s(m, "name"));
        if doc_methods.insert(key.clone(), m.clone()).is_some() {
            violations.push(format!("documented normalized-name collision: {key}"));
        }
    }
    let mut obs_methods: BTreeMap<String, Value> = BTreeMap::new();
    for m in observed.get("methods").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
        let key = norm_name(&s(m, "registered_name"));
        if obs_methods.insert(key.clone(), m.clone()).is_some() {
            violations.push(format!("observed normalized-name collision: {key}"));
        }
    }
    let mut helper_kind: BTreeMap<String, String> = BTreeMap::new();
    for h in observed.get("helpers").and_then(|v| v.as_array()).map(|a| a.iter()).into_iter().flatten() {
        let name = s(h, "name");
        let kind = s(h, "kind");
        if let Some(prev) = helper_kind.insert(name.clone(), kind.clone()) {
            if prev != kind {
                // Same helper name, different kinds: overload
                // identity is lost by name-keyed classification
                // (S1.4 package: signature-keyed helper kinds).
                violations.push(format!("helper overload kind collision: {name} ({prev} vs {kind})"));
            }
        }
    }
    let ctx = Ctx {
        doc_methods: doc_methods.clone(),
        obs_methods: obs_methods.clone(),
        helper_kind,
        closed: attestation_closed(&observed),
    };

    // Per-method observed read sets (helper+line, all fields and per-field).
    let mut obs_reads: HashMap<String, HashSet<(String, u64)>> = HashMap::new();
    let mut obs_reads_by_field: HashMap<(String, String), HashSet<(String, u64)>> = HashMap::new();
    let mut obs_dep_objects: HashMap<String, Vec<Value>> = HashMap::new();
    for (key, m) in &obs_methods {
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
        obs_dep_objects.insert(
            key.clone(),
            m.get("dependencies").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
        );
    }

    let Some(entries) = diff.get("method_arg_diffs").and_then(|v| v.as_array()) else {
        eprintln!("evidence-check FAILED: diff has no method_arg_diffs");
        exit(1);
    };

    // ---- Completeness inventory (multiset) ----
    let mut expected: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (key, dm) in &doc_methods {
        if obs_methods.contains_key(key) {
            let mut fields: BTreeSet<String> = BTreeSet::new();
            for a in dm.get("args").and_then(|v| v.as_array()).map(|x| x.iter()).into_iter().flatten() {
                fields.insert(s(a, "name"));
            }
            let om2 = &obs_methods[key];
            for layer in ["arg_reads", "downstream_arg_reads"] {
                for r in om2.get(layer).and_then(|v| v.as_array()).map(|x| x.iter()).into_iter().flatten() {
                    if s(r, "helper") == "query-file-arg" && s(r, "field") == "<dynamic>" {
                        continue;
                    }
                    let f = s(r, "field");
                    if !f.is_empty() {
                        fields.insert(f);
                    }
                }
            }
            for f in fields {
                *expected.entry((key.clone(), f)).or_default() += 1;
            }
        }
    }
    let mut actual: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut propertyless: BTreeMap<String, usize> = BTreeMap::new();
    for e in entries {
        let mk = norm_name(&s(e, "method"));
        let f = s(e, "field");
        if f.is_empty() {
            *propertyless.entry(mk).or_default() += 1;
        } else {
            *actual.entry((mk, f)).or_default() += 1;
        }
    }
    for (k, cnt) in &expected {
        match actual.get(k) {
            None => violations.push(format!("inventory: missing entry {}|{}", k.0, k.1)),
            Some(n) if *n != *cnt => {
                violations.push(format!("inventory: entry {}|{} appears {}x, expected {}", k.0, k.1, n, cnt));
            }
            _ => {}
        }
    }
    for (k, cnt) in &actual {
        if !expected.contains_key(k) {
            violations.push(format!("inventory: unexpected entry {}|{} ({}x)", k.0, k.1, cnt));
        }
    }
    // Property-less entries: exactly one per method-norm in the
    // symmetric difference, none for both-present methods.
    let mut all_norms: BTreeSet<String> = BTreeSet::new();
    all_norms.extend(doc_methods.keys().cloned());
    all_norms.extend(obs_methods.keys().cloned());
    for key in propertyless.keys() {
        if !all_norms.contains(key) {
            violations.push(format!("inventory: property-less entry for unknown method-norm {key}"));
        }
    }
    for key in &all_norms {
        let in_doc = doc_methods.contains_key(key);
        let in_obs = obs_methods.contains_key(key);
        let n = propertyless.get(key).copied().unwrap_or(0);
        if in_doc && in_obs {
            if n != 0 {
                violations.push(format!("inventory: property-less entry for both-present method {key}"));
            }
        } else if n != 1 {
            violations.push(format!("inventory: expected exactly 1 property-less entry for {key} (doc={in_doc} obs={in_obs}), found {n}"));
        }
    }

    // ---- Per-property evidence checks ----
    let mut checked = 0usize;
    const EXPECTED_PROPS: &[&str] = &[
        "presence", "required", "type", "default", "bounds", "string_bounds",
        "sentinel", "operational", "serialization_condition", "dependencies",
    ];
    for e in entries {
        let method = s(e, "method");
        let field = s(e, "field");
        let mkey = norm_name(&method);
        let ctx0 = format!("{method}|{field}");
        let Some(props) = e.get("properties").and_then(|v| v.as_object()) else {
            if !field.is_empty() {
                violations.push(format!("{ctx0}: field-bearing entry without properties object"));
            }
            continue; // property-less entries handled by inventory
        };
        if !field.is_empty() {
            for expected_prop in EXPECTED_PROPS {
                if !props.contains_key(*expected_prop) {
                    violations.push(format!("{ctx0}: missing property {expected_prop}"));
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
                    .map(|r| (s(r, "helper"), r.get("line").and_then(|v| v.as_u64())))
                    .collect()
            })
            .unwrap_or_default();
        let empty_set: HashSet<(String, u64)> = HashSet::new();
        let o_set = obs_reads.get(&mkey).unwrap_or(&empty_set);
        for (pname, pval) in props {
            checked += 1;
            let verdict = s(pval, "verdict");
            let lbl = format!("{method}|{field}:{pname}={verdict}");
            if !matches!(verdict.as_str(), "Equal" | "Unknown" | "Different" | "NotApplicable") {
                violations.push(format!("{lbl}: invalid verdict {verdict:?}"));
                continue;
            }
            let Some(ev) = pval.get("evidence") else {
                violations.push(format!("{lbl}: missing evidence"));
                continue;
            };
            let rule = s(ev, "rule");
            let class = s(ev, "class");
            let detail = s(pval, "detail");
            // Matrix: exact reachable (verdict, class) for this rule.
            match matrix(pname, &rule) {
                None => violations.push(format!("{lbl}: rule {rule:?} not allowed for property {pname}")),
                Some(allowed) => {
                    if !allowed.contains(&(verdict.as_str(), class.as_str())) {
                        violations.push(format!("{lbl}: (verdict={verdict}, class={class}) not reachable for rule {rule}"));
                    }
                }
            }
            let definitional = DEFINITIONAL_RULES.contains(&rule.as_str());
            if definitional && verdict != "NotApplicable" {
                violations.push(format!("{lbl}: definitional rule {rule} on non-NotApplicable verdict {verdict}"));
            }
            let refs = ev
                .get("refs")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let mut ref_strs: Vec<String> = Vec::new();
            for r in &refs {
                match r.as_str() {
                    Some(rt) => ref_strs.push(rt.to_string()),
                    None => violations.push(format!("{lbl}: non-string ref {r}")),
                }
            }
            let allowed_prefixes = allowed_ref_prefixes(&rule);
            for rt in &ref_strs {
                if !allowed_prefixes.iter().any(|p| rt.starts_with(p)) {
                    violations.push(format!("{lbl}: ref kind {rt:?} not allowed for rule {rule}"));
                }
            }
            let proven_required = matches!(verdict.as_str(), "Equal" | "Different" | "NotApplicable");
            if proven_required && !definitional && ref_strs.is_empty() {
                violations.push(format!("{lbl}: proven verdict with empty refs (rule={rule})"));
            }
            if definitional && !ref_strs.is_empty() {
                violations.push(format!("{lbl}: definitional rule {rule} carries refs (must be empty)"));
            }
            // Shape requirement for bounds rules regardless of
            // class: bounds.compared/unevidenced are only emitted
            // for documented integer arguments (undocumented gets
            // na.no-documented-arg, non-integer gets bounds.na-kind).
            // bounds.unevidenced is Unknown-class, so the proven
            // predicate gate below never reaches its arm.
            if (rule == "bounds.compared" || rule == "bounds.unevidenced")
                && !matches!(ctx.doc_arg(&mkey, &field).as_ref().and_then(|a| a.get("type")).and_then(|t| t.get("kind")).and_then(|v| v.as_str()), Some("integer"))
            {
                violations.push(format!("{lbl}: rule {rule} requires a documented integer argument"));
            }
            // Semantic predicate for proven rules. Tdlib rules
            // also run their predicate as heuristic: their refs
            // must still be per-rule facts bound to this field
            // (witnessless/mis-fielded tdlib evidence rejected),
            // even though the verdict itself is only heuristic.
            if (class == "proven" || rule.starts_with("operational.tdlib") || rule == "multipart.negative-attested")
                && !predicate_holds(&ctx, &mkey, &field, pname, &rule, &verdict, &ref_strs) {
                violations.push(format!("{lbl}: semantic predicate for rule {rule} does not hold"));
            }
            // Bounds sub-verdict derivation.
            if pname == "bounds" {
                if let Some(da) = ctx.doc_arg(&mkey, &field) {
                    let dtype = da.get("type").cloned().unwrap_or(Value::Null);
                    if dtype.get("kind").and_then(|v| v.as_str()) == Some("integer") {
                        let dmin = dtype.get("min").and_then(as_int);
                        let dmax = dtype.get("max").and_then(as_int);
                        let mut pairs: Vec<(Op, Op)> = Vec::new();
                        for r in ctx.obs_reads(&mkey, &field) {
                            if s(&r, "helper") == "get_integer_arg" {
                                if let Some(a) = r.get("args").and_then(|v| v.as_array()) {
                                    if a.len() > 4 {
                                        pairs.push((
                                            a[3].as_str().map(|s| operand(s, "min")).unwrap_or(Op::Unknown),
                                            a[4].as_str().map(|s| operand(s, "max")).unwrap_or(Op::Unknown),
                                        ));
                                    }
                                }
                            }
                        }
                        let mins: Vec<Op> = pairs.iter().map(|p| p.0).collect();
                        let maxs: Vec<Op> = pairs.iter().map(|p| p.1).collect();
                        let vmin = bound_verdict(dmin, &mins);
                        let vmax = bound_verdict(dmax, &maxs);
                        let overall_b = verdict3(vmin == "Different" || vmax == "Different", vmin == "Unknown" || vmax == "Unknown");
                        let sub_min = pval.get("min").and_then(|v| v.get("verdict")).and_then(|v| v.as_str()).unwrap_or("");
                        let sub_max = pval.get("max").and_then(|v| v.get("verdict")).and_then(|v| v.as_str()).unwrap_or("");
                        if sub_min != vmin || sub_max != vmax || verdict != overall_b {
                            violations.push(format!("{lbl}: bounds derivation mismatch (expected top={overall_b} min={vmin} max={vmax})"));
                        }
                    }
                }
            }
            for rt in &ref_strs {
                if let Some(rest) = rt.strip_prefix("read:") {
                    let Some((helper, line_s)) = rest.split_once('@') else {
                        violations.push(format!("{lbl}: read ref without @line {rt:?}"));
                        continue;
                    };
                    let Ok(line) = line_s.parse::<u64>() else {
                        violations.push(format!("{lbl}: read ref with unparseable line {rt:?}"));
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
                        violations.push(format!("{lbl}: read ref not in diff reads {rt:?}"));
                    }
                    if !in_obs {
                        violations.push(format!("{lbl}: read ref not in observed IR {rt:?}"));
                    }
                    if !in_obs_field {
                        violations.push(format!("{lbl}: read ref not observed for this field {rt:?}"));
                    }
                } else if rt == "attestation:closed" {
                    if !ctx.closed {
                        violations.push(format!("{lbl}: attestation:closed but observed IR not closed"));
                    }
                } else if rt == "attestation:incomplete" {
                    if ctx.closed {
                        violations.push(format!("{lbl}: attestation:incomplete but observed IR is closed"));
                    }
                } else if rt == "attestation:method-closed" {
                    let ok = obs_methods.get(&mkey).is_some_and(|m| {
                        m.get("closure_closed").and_then(|v| v.as_bool()) == Some(true)
                            && m.get("handler_dump_ok").and_then(|v| v.as_bool()) == Some(true)
                            && m.get("unresolved_delegates")
                                .and_then(|v| v.as_array())
                                .map(|a| a.is_empty())
                                .unwrap_or(false)
                    });
                    if !ok {
                        violations.push(format!("{lbl}: attestation:method-closed but method closure not attested in observed IR"));
                    }
                } else if let Some(text) = rt.strip_prefix("tdlib:") {
                    let resolved = match rule.as_str() {
                        "operational.tdlib-dialog" => ctx.td_dialog_messages(&mkey).contains(text),
                        "operational.tdlib-amount" => ctx.td_amount_messages(&mkey).contains(text),
                        _ => false,
                    };
                    if !resolved {
                        violations.push(format!("{lbl}: tdlib ref not in per-rule observed facts {rt:?}"));
                    }
                } else if let Some(text) = rt.strip_prefix("dep:") {
                    let in_detail = detail.contains(text);
                    // Per-object binding: rebuilt note must come from
                    // an observed dep whose condition_field == field
                    // OR conditioned_fields contains field.
                    let deps = obs_dep_objects.get(&mkey).cloned().unwrap_or_default();
                    let in_obs = deps.iter().any(|d2| {
                        let rebuilt = format!(
                            "condition on {} via {} guards {}",
                            s(d2, "condition_field"),
                            s(d2, "condition_kind"),
                            d2.get("conditioned_fields")
                                .and_then(|v| v.as_array())
                                .map(|arr2| arr2.iter().filter_map(|f| f.as_str()).collect::<Vec<_>>().join(","))
                                .unwrap_or_default()
                        );
                        rebuilt == text
                            && (s(d2, "condition_field") == field
                                || d2.get("conditioned_fields")
                                    .and_then(|v| v.as_array())
                                    .map(|arr2| arr2.iter().any(|f| f.as_str() == Some(field.as_str())))
                                    .unwrap_or(false))
                    });
                    if !in_detail {
                        violations.push(format!("{lbl}: dep ref not in detail {rt:?}"));
                    }
                    if !in_obs {
                        violations.push(format!("{lbl}: dep ref not bound to this field in observed dependencies {rt:?}"));
                    }
                } else {
                    violations.push(format!("{lbl}: unrecognized ref prefix {rt:?}"));
                }
            }
        }
    }
    // ---- Method assessments (multipart/return_type/tl_schema/tl_field_types) ----
    // Semantic predicates are enforced for multipart and scalar/
    // array-tl return rules; tl_schema/tl_field_types carry
    // matrix + ref-existence only (selection/compat semantics
    // deferred to S1.5 dispatch-bound facts - recorded limitation).
    let assessments = diff
        .get("method_assessments")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    {
        let mut assessed: BTreeMap<String, usize> = BTreeMap::new();
        for a in &assessments {
            *assessed.entry(norm_name(&s(a, "method"))).or_default() += 1;
        }
        let both: BTreeSet<String> = doc_methods
            .keys()
            .filter(|k| obs_methods.contains_key(*k))
            .cloned()
            .collect();
        for key in &both {
            match assessed.get(key) {
                None => violations.push(format!("assessments: missing assessment for {key}")),
                Some(1) => {}
                Some(n) => violations.push(format!("assessments: method {key} assessed {n}x")),
            }
        }
        for key in assessed.keys() {
            if !both.contains(key) {
                violations.push(format!("assessments: unexpected assessment for {key}"));
            }
        }
        // Observed indexes for assessment refs.
        let tl_by_norm: BTreeMap<String, Value> = observed
            .get("tl_constructors")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|c| (norm_name(&s(c, "name")), c.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let tl_by_result: BTreeMap<String, Value> = observed
            .get("tl_constructors")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|c| (norm_name(&s(c, "result")), c.clone()))
                    .collect()
            })
            .unwrap_or_default();
        for a in &assessments {
            let method = s(a, "method");
            let mkey = norm_name(&method);
            let Some(props) = a.get("properties").and_then(|v| v.as_object()) else {
                violations.push(format!("{method}: assessment without properties"));
                continue;
            };
            for expected_prop in ["multipart", "return_type", "tl_schema", "tl_field_types"] {
                if !props.contains_key(expected_prop) {
                    violations.push(format!("{method}: assessment missing property {expected_prop}"));
                }
            }
            let om = obs_methods.get(&mkey);
            let dm = doc_methods.get(&mkey);
            for (pname, pval) in props {
                if !matches!(pname.as_str(), "multipart" | "return_type" | "tl_schema" | "tl_field_types") {
                    violations.push(format!("{method}:{pname}: unknown assessment property"));
                    continue;
                }
                checked += 1;
                let verdict = s(pval, "verdict");
                let lbl = format!("{method}:{pname}={verdict}");
                if !matches!(verdict.as_str(), "Equal" | "Unknown" | "Different" | "NotApplicable") {
                    violations.push(format!("{lbl}: invalid verdict {verdict:?}"));
                    continue;
                }
                let Some(ev) = pval.get("evidence") else {
                    violations.push(format!("{lbl}: missing evidence"));
                    continue;
                };
                let rule = s(ev, "rule");
                let class = s(ev, "class");
                match matrix(pname, &rule) {
                    None => violations.push(format!("{lbl}: rule {rule:?} not allowed for property {pname}")),
                    Some(allowed) => {
                        if !allowed.contains(&(verdict.as_str(), class.as_str())) {
                            violations.push(format!("{lbl}: (verdict={verdict}, class={class}) not reachable for rule {rule}"));
                        }
                    }
                }
                let definitional = DEFINITIONAL_RULES.contains(&rule.as_str());
                if definitional && verdict != "NotApplicable" {
                    violations.push(format!("{lbl}: definitional rule {rule} on non-NotApplicable verdict {verdict}"));
                }
                let refs = ev.get("refs").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                let mut ref_strs: Vec<String> = Vec::new();
                for r in &refs {
                    match r.as_str() {
                        Some(rt) => ref_strs.push(rt.to_string()),
                        None => violations.push(format!("{lbl}: non-string ref {r}")),
                    }
                }
                let proven_required = matches!(verdict.as_str(), "Equal" | "Different" | "NotApplicable");
                if proven_required && !definitional && ref_strs.is_empty() {
                    violations.push(format!("{lbl}: proven verdict with empty refs (rule={rule})"));
                }
                if definitional && !ref_strs.is_empty() {
                    violations.push(format!("{lbl}: definitional rule {rule} carries refs (must be empty)"));
                }
                let allowed_prefixes = allowed_ref_prefixes(&rule);
                for rt in &ref_strs {
                    if !allowed_prefixes.iter().any(|px| rt.starts_with(px)) {
                        violations.push(format!("{lbl}: ref kind {rt:?} not allowed for rule {rule}"));
                    }
                }
                // Assessment-specific predicates.
                let doc_ret_kind = dm
                    .and_then(|m| m.get("return_type"))
                    .and_then(|t| t.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                match (pname.as_str(), rule.as_str()) {
                    ("multipart", "multipart.file-evidence") => {
                        // At least one cited read must be a file read:
                        // query-file-arg (documented or dynamic field)
                        // or get_input_file on a documented field.
                        let doc_fields: BTreeSet<String> = dm
                            .and_then(|m| m.get("args"))
                            .and_then(|v| v.as_array())
                            .map(|arr2| arr2.iter().map(|x| s(x, "name")).collect())
                            .unwrap_or_default();
                        let ok = ref_strs.iter().any(|rt| {
                            let Some(rest) = rt.strip_prefix("read:") else { return false };
                            let Some((helper, line_s)) = rest.split_once('@') else { return false };
                            let Ok(line) = line_s.parse::<u64>() else { return false };
                            om.map_or(false, |m| {
                                ["arg_reads", "downstream_arg_reads"].iter().any(|layer| {
                                    m.get(*layer)
                                        .and_then(|v| v.as_array())
                                        .map(|arr2| {
                                            arr2.iter().any(|r| {
                                                s(r, "helper") == helper
                                                    && r.get("line").and_then(|v| v.as_u64()) == Some(line)
                                                    && ((helper == "query-file-arg"
                                                        && (doc_fields.contains(&s(r, "field"))
                                                            || s(r, "field") == "<dynamic>"))
                                                        || (helper.contains("get_input_file")
                                                            && doc_fields.contains(&s(r, "field"))))
                                            })
                                        })
                                        .unwrap_or(false)
                                })
                            })
                        });
                        if !ok {
                            violations.push(format!("{lbl}: multipart.file-evidence predicate does not hold"));
                        }
                    }
                    ("return_type", "return.scalar-answer") => {
                        let mapped = match doc_ret_kind.as_str() {
                            "bool" => "true",
                            "string" => "string",
                            "integer" => "int",
                            _ => "",
                        };
                        let aks: Vec<String> = om
                            .and_then(|m| m.get("answer_kinds"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|y| y.to_string())).collect())
                            .unwrap_or_default();
                        if mapped.is_empty() || !aks.iter().any(|k| k == mapped) {
                            violations.push(format!("{lbl}: scalar-answer kind mismatch (doc kind {doc_ret_kind})"));
                        }
                    }
                    ("return_type", "return.array-tl-vector") => {
                        let elem = dm
                            .and_then(|m| m.get("return_type"))
                            .and_then(|t| t.get("items"))
                            .and_then(|it| it.get("name"))
                            .and_then(|v| v.as_str())
                            .map(norm_name)
                            .unwrap_or_default();
                        let primaries: BTreeSet<String> = om
                            .and_then(|m| m.get("primary_request_types"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(norm_name)).collect())
                            .unwrap_or_default();
                        let edge_results = dispatched_primary_results(om, &tl_by_norm);
                        let ok = !elem.is_empty()
                            && ref_strs.iter().any(|rt| {
                                let Some(rn) = rt.strip_prefix("tlctor:") else { return false };
                                tl_by_norm.get(rn).is_some_and(|t| {
                                    t.get("fields")
                                        .and_then(|v| v.as_array())
                                        .map(|fa| {
                                            fa.iter().any(|f| {
                                                norm_name(&s(f, "ty")) == format!("vector{elem}")
                                            })
                                        })
                                        .unwrap_or(false)
                                }) && edge_results.contains(rn) && tl_by_result.get(rn).is_some_and(|t| {
                                    // dispatched: some primary ctor's result is rn
                                    primaries.iter().any(|pn| {
                                        tl_by_norm.get(pn).map(|c| norm_name(&s(c, "result")) == *rn).unwrap_or(false)
                                    }) || {
                                        let _ = t;
                                        false
                                    }
                                })
                            });
                        if !ok {
                            violations.push(format!("{lbl}: array-tl-vector predicate does not hold"));
                        }
                    }
                    ("multipart", "multipart.negative-attested") => {
                        let doc_fields: BTreeSet<String> = dm
                            .and_then(|m| m.get("args"))
                            .and_then(|v| v.as_array())
                            .map(|arr2| arr2.iter().map(|x| s(x, "name")).collect())
                            .unwrap_or_default();
                        let any_read = om.map(|m| {
                            !m.get("arg_reads").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true)
                                || !m.get("downstream_arg_reads").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true)
                        }).unwrap_or(false);
                        let has_file_read = om.map(|m| {
                            ["arg_reads", "downstream_arg_reads"].iter().any(|layer| {
                                m.get(*layer)
                                    .and_then(|v| v.as_array())
                                    .map(|a| {
                                        a.iter().any(|r| {
                                            let h = s(r, "helper");
                                            (h == "query-file-arg" && doc_fields.contains(&s(r, "field")))
                                                || (h.contains("get_input_file") && doc_fields.contains(&s(r, "field")))
                                        })
                                    })
                                    .unwrap_or(false)
                            })
                        }).unwrap_or(false);
                        let method_closed_ok = om.is_some_and(|m| {
                            m.get("closure_closed").and_then(|v| v.as_bool()) == Some(true)
                                && m.get("handler_dump_ok").and_then(|v| v.as_bool()) == Some(true)
                                && m.get("unresolved_delegates")
                                    .and_then(|v| v.as_array())
                                    .map(|a| a.is_empty())
                                    .unwrap_or(false)
                        });
                        let att_ok = if verdict == "Equal" {
                            method_closed_ok
                                && ref_strs.iter().any(|r| r == "attestation:method-closed")
                        } else {
                            ref_strs.iter().any(|r| r == "attestation:closed")
                                || (method_closed_ok
                                    && ref_strs.iter().any(|r| r == "attestation:method-closed"))
                        };
                        if !(any_read && !has_file_read && att_ok) {
                            violations.push(format!("{lbl}: multipart.negative-attested predicate does not hold"));
                        }
                    }
                    ("return_type", "return.anytrue-superset") => {
                        let full: BTreeSet<String> = om
                            .and_then(|m| m.get("full_mode_serializers"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|y| y.to_string())).collect())
                            .unwrap_or_default();
                        let ok = ref_strs.iter().any(|rt| {
                            rt.strip_prefix("ser:")
                                .map(|ser| full.contains(&format!("Json{ser}")))
                                .unwrap_or(false)
                        });
                        if !ok {
                            violations.push(format!("{lbl}: anytrue-superset ser not in full_mode_serializers"));
                        }
                    }
                    _ => {}
                }
                // Ref resolution (assessment kinds).
                for rt in &ref_strs {
                    if let Some(rest) = rt.strip_prefix("read:") {
                        let Some((helper, line_s)) = rest.split_once('@') else {
                            violations.push(format!("{lbl}: read ref without @line {rt:?}"));
                            continue;
                        };
                        let Ok(line) = line_s.parse::<u64>() else {
                            violations.push(format!("{lbl}: read ref with unparseable line {rt:?}"));
                            continue;
                        };
                        let mset = obs_reads.get(&mkey);
                        let in_obs = mset.map(|set| set.contains(&(helper.to_string(), line))).unwrap_or(false);
                        if !in_obs {
                            violations.push(format!("{lbl}: read ref not in observed IR {rt:?}"));
                        }
                    } else if rt == "attestation:closed" {
                        if !ctx.closed {
                            violations.push(format!("{lbl}: attestation:closed but observed IR not closed"));
                        }
                    } else if rt == "attestation:incomplete" {
                        if ctx.closed {
                            violations.push(format!("{lbl}: attestation:incomplete but observed IR is closed"));
                        }
                    } else if rt == "attestation:method-closed" {
                        let ok = obs_methods.get(&mkey).is_some_and(|m| {
                            m.get("closure_closed").and_then(|v| v.as_bool()) == Some(true)
                                && m.get("handler_dump_ok").and_then(|v| v.as_bool()) == Some(true)
                                && m.get("unresolved_delegates")
                                    .and_then(|v| v.as_array())
                                    .map(|a| a.is_empty())
                                    .unwrap_or(false)
                        });
                        if !ok {
                            violations.push(format!("{lbl}: attestation:method-closed but method closure not attested in observed IR"));
                        }
                    } else if let Some(kind) = rt.strip_prefix("answer:") {
                        let aks: Vec<String> = om
                            .and_then(|m| m.get("answer_kinds"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|y| y.to_string())).collect())
                            .unwrap_or_default();
                        if !aks.iter().any(|k| k == kind) {
                            violations.push(format!("{lbl}: answer ref not in observed answer_kinds {rt:?}"));
                        }
                    } else if let Some(ser) = rt.strip_prefix("ser:") {
                        let sers: Vec<String> = om
                            .and_then(|m| m.get("response_serializers"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|y| y.to_string())).collect())
                            .unwrap_or_default();
                        if !sers.iter().any(|x| x == &format!("Json{ser}")) {
                            violations.push(format!("{lbl}: ser ref not in observed response_serializers {rt:?}"));
                        }
                    } else if let Some(rn) = rt.strip_prefix("tlctor:") {
                        if !tl_by_result.contains_key(rn) {
                            violations.push(format!("{lbl}: tlctor ref not an observed TL result {rt:?}"));
                        }
                        let edge_results = dispatched_primary_results(om, &tl_by_norm);
                        if !edge_results.contains(rn) {
                            violations.push(format!("{lbl}: tlctor ref not produced by any dispatch edge {rt:?}"));
                        }
                    } else if let Some(cn) = rt.strip_prefix("ctor:") {
                        if !tl_by_norm.contains_key(&norm_name(cn)) {
                            violations.push(format!("{lbl}: ctor ref not an observed TL ctor {rt:?}"));
                        }
                    }
                }
            }
        }
    }
    if checked == 0 {
        violations.push("no argument properties checked (evasion by omission?)".into());
    }
    if violations.is_empty() {
        println!("evidence OK: {checked} properties checked");
    } else {
        for v in &violations {
            eprintln!("VIOLATION: {v}");
        }
        eprintln!("evidence-check FAILED: {} violation(s) over {checked} properties", violations.len());
        exit(1);
    }
}
