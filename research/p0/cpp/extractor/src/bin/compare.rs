//! Semantic comparator: Documented IR (DOM provider summary JSON)
//! vs Observed IR (C++ extractor JSON). Emits a full machine-readable
//! diff plus a Markdown report. Missing evidence is reported as
//! `insufficient-evidence`, never as absence of a constraint.
//!
//! Manual classifications (hand-checked against frozen HTML and
//! pinned C++ sources) are merged from an optional JSON file:
//! { "<method>|<field>": {"classification": "...", "evidence": "..."} }
//! or { "<method>": {...} } for method-level overrides.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn norm_name(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key)
}

fn arr<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    v.get(key).and_then(|x| x.as_array()).map(|a| a.iter().collect()).unwrap_or_default()
}

fn s(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// A TL candidate blocks NotApplicable when it could be the
/// method's delegation target: any primary/direct pool ctor,
/// or any downstream pool ctor whose field names overlap the
/// documented args. Downstream-only notification ctors with
/// zero overlap (setBotUpdatesStatus for getUpdates,
/// setOption synced by update_allowed_update_types for
/// setWebhook) do not block: their values are
/// server-internal, not forwarded documented args.
fn pool_has_candidate(o: &Value, d: &Value, tl_by_name: &BTreeMap<String, &Value>) -> bool {
    let primary_or_direct = ["primary_request_types", "direct_request_types"]
        .iter()
        .any(|k| {
            arr(o, k).iter().any(|v| {
                v.as_str().is_some_and(|rn| tl_by_name.contains_key(&norm_name(rn)))
            })
        });
    if primary_or_direct {
        return true;
    }
    let doc_args: BTreeSet<String> = arr(d, "args").iter().map(|a| norm_name(&s(a, "name"))).collect();
    arr(o, "request_types").iter().any(|v| {
        let Some(rn) = v.as_str() else { return false };
        let Some(c) = tl_by_name.get(&norm_name(rn)) else { return false };
        arr(c, "fields").iter().any(|f| doc_args.contains(&norm_name(&s(f, "name"))))
    })
}

/// Extract integer literal from documented default / observed arg repr.
fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(t) => t.parse::<i64>().ok(),
        _ => None,
    }
}

fn unbounded_dir(repr: &str) -> Option<&'static str> {
    // Strict parsing (mirrored in check_evidence): only
    // `unbounded-(min|max):<integral>` is proven-unbounded. Bare,
    // garbage-suffixed, wrong-typed or direction-swapped forms are
    // Unknown at the operand sites, never Unbounded.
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

fn sig_family(sig0: &str) -> String {
    // Token-aware family test (mirrors extractor first_param_family):
    // substring matching would classify InputInlineQueryResult-typed
    // sig0s as query-family positional evidence, and MyJsonObjectWrapper
    // as jsonobject.
    let has_token = |name: &str| {
        sig0.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|t| t == name)
    };
    if has_token("Query") || has_token("PromisedQueryPtr") {
        "query".to_string()
    } else if has_token("JsonObject") {
        "jsonobject".to_string()
    } else {
        sig0.to_ascii_lowercase()
    }
}

fn observed_int(repr: &str) -> Option<i64> {
    // reprs: "int:100", "50/*LONG_POLL_MAX_TIMEOUT*/", "unbounded-min:int" etc.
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

/// Select the ctor with the unique maximum documented-arg
/// overlap; ties are ambiguous selection and yield None.
/// Returns (ctor, overlap).
fn pick_unique_max_ctor<'x>(pool: &[&'x Value], doc_arg_names: &[String]) -> Option<(&'x Value, usize)> {
    let mut best: Option<(&Value, usize)> = None;
    let mut tied = false;
    for &c in pool {
        let fields: BTreeSet<String> = arr(c, "fields")
            .iter()
            .map(|f| norm_name(&s(f, "name")))
            .collect();
        let overlap = doc_arg_names.iter().filter(|n| fields.contains(*n)).count();
        match &best {
            None => best = Some((c, overlap)),
            Some((_, bov)) if overlap > *bov => {
                best = Some((c, overlap));
                tied = false;
            }
            Some((_, bov)) if overlap == *bov => tied = true,
            _ => {}
        }
    }
    if tied {
        None
    } else {
        best
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
    };
    let documented_path = flag("--documented").expect("--documented <summary.json>");
    let observed_path = flag("--observed").expect("--observed <observed-ir.json>");
    let out_json = flag("--out").unwrap_or_else(|| "semantic-diff.json".into());
    let out_md = flag("--out-md").unwrap_or_else(|| "SEMANTIC-DIFF-CPP.md".into());
    let manual_path = flag("--manual");

    let documented: Value = serde_json::from_str(
        &std::fs::read_to_string(&documented_path).expect("read documented IR"),
    )
    .expect("parse documented IR");
    let observed: Value = serde_json::from_str(
        &std::fs::read_to_string(&observed_path).expect("read observed IR"),
    )
    .expect("parse observed IR");
    // Traversal-completeness model for negative claims:
    // absence of rejecting/file evidence only counts as
    // evidence of absence under a POSITIVE attestation of
    // completeness in the observed IR (downstream fixpoint
    // and callback BFS closed within budget, pins verified).
    // Missing attestation is incomplete, never complete.
    let traversal_complete = {
        let att = observed
            .get("source")
            .and_then(|src| src.get("analysis_attestation"))
            .and_then(|v| v.as_str())
            .and_then(|t| serde_json::from_str::<Value>(t).ok());
        att.as_ref().is_some_and(|a| {
            a.get("downstream_fixpoint").and_then(|v| v.as_str()) == Some("closed")
                && a.get("callback_bfs").and_then(|v| v.as_str()) == Some("closed")
                && a.get("pins_verified").and_then(|v| v.as_bool()) == Some(true)
        })
    };
    let manual: Value = manual_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}));

    let manual_class = |key: &str| -> Option<Value> { manual.get(key).cloned() };

    // Observed registrations by normalized name.
    let mut obs_by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for m in arr(&observed, "methods") {
        let key = norm_name(&s(m, "registered_name"));
        assert!(
            obs_by_name.insert(key.clone(), m).is_none(),
            "normalized-name collision in observed methods: {key}"
        );
    }
    // Documented methods by normalized name.
    let mut doc_by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for m in arr(&documented, "methods") {
        let key = norm_name(&s(m, "name"));
        assert!(
            doc_by_name.insert(key.clone(), m).is_none(),
            "normalized-name collision in documented methods: {key}"
        );
    }
    // TL constructors by normalized name (TDLib delegation layer).
    let mut tl_by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for c in arr(&observed, "tl_constructors") {
        tl_by_name.insert(norm_name(&s(c, "name")), c);
    }
    // Field-name sets: documented objects (data.fields[].name) and
    // observed Json* serializers (fields[].key), for field-level
    // return-type evidence when names differ by wrapper renaming
    // (OwnedGifts documented vs JsonReceivedGifts serializer).
    let mut doc_obj_fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for o in arr(&documented, "objects") {
        let fields: BTreeSet<String> = arr(&o.get("data").cloned().unwrap_or_else(|| o.clone()), "fields")
            .iter()
            .map(|f| s(f, "name"))
            .filter(|x| !x.is_empty())
            .collect();
        if !fields.is_empty() {
            doc_obj_fields.insert(norm_name(&s(o, "name")), fields);
        }
    }
    let mut ser_fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Serializers whose store() writes a JSON array
    // (store_kind=="array" in observed IR): structural
    // array evidence, unlike plural-name heuristics.
    let mut ser_writes_array: BTreeSet<String> = BTreeSet::new();
    for ser in arr(&observed, "serializers") {
        let fields: BTreeSet<String> = arr(ser, "fields")
            .iter()
            .map(|f| {
                let k = s(f, "key");
                if k.is_empty() { s(f, "name") } else { k }
            })
            .filter(|x| !x.is_empty())
            .collect();
        let cls = s(ser, "class");
        let stripped = cls.strip_prefix("Json").unwrap_or(&cls);
        if s(ser, "store_kind") == "array" {
            ser_writes_array.insert(norm_name(stripped));
        }
        ser_fields.insert(norm_name(stripped), fields);
    }

    // Helper kinds from observed IR.
    let mut helper_kind: BTreeMap<String, String> = BTreeMap::new();
    for h in arr(&observed, "helpers") {
        helper_kind.insert(s(h, "name"), s(h, "kind"));
    }

    let mut diffs: Vec<Value> = Vec::new();
    let mut method_assessments: Vec<Value> = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut counts_v2: BTreeMap<String, usize> = BTreeMap::new();
    let mut bump = |counts: &mut BTreeMap<String, usize>, k: &str| {
        *counts.entry(k.to_string()).or_insert(0) += 1;
    };

    let all_names: BTreeSet<String> = doc_by_name
        .keys()
        .chain(obs_by_name.keys())
        .cloned()
        .collect();
    for name in &all_names {
        let doc = doc_by_name.get(name);
        let obs = obs_by_name.get(name);
        match (doc, obs) {
            (Some(d), Some(o)) => {
                let doc_name = s(d, "name");
                bump(&mut counts, "method-both");
                // Index observed arg reads by field name (first wins,
                // duplicates kept in list form for retry inspection).
                // query-file-arg reads are primarily multipart
                // evidence facts; <dynamic>-field ones are excluded
                // from arg-diff entries (bogus field name), while
                // literal ones still witness arg presence.
                let mut obs_args: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
                for a in arr(o, "arg_reads") {
                    if s(a, "helper") == "query-file-arg" && s(a, "field") == "<dynamic>" { continue; }
                    obs_args.entry(s(a, "field")).or_default().push(a);
                }
                let mut downstream_args: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
                for a in arr(o, "downstream_arg_reads") {
                    if s(a, "helper") == "query-file-arg" && s(a, "field") == "<dynamic>" { continue; }
                    downstream_args.entry(s(a, "field")).or_default().push(a);
                }
                let mut doc_args: BTreeMap<String, &Value> = BTreeMap::new();
                for a in arr(d, "args") {
                    let fname = s(a, "name");
                    assert!(
                        doc_args.insert(fname.clone(), a).is_none(),
                        "duplicate documented arg name {fname} in {doc_name}"
                    );
                }
                let arg_names: BTreeSet<String> = doc_args
                    .keys()
                    .chain(obs_args.keys())
                    .chain(downstream_args.keys())
                    .cloned()
                    .collect();
                for fname in &arg_names {
                    let da = doc_args.get(fname);
                    let oa_list = obs_args.get(fname).or_else(|| downstream_args.get(fname));
                    let downstream = obs_args.get(fname).is_none()
                        && downstream_args.contains_key(fname);
                    let key = format!("{doc_name}|{fname}");
                    let man = manual_class(&key);
                    let mut entry =
                        compare_arg(fname, da.copied(), oa_list.map(|v| v.as_slice()), &helper_kind);
                    {
                        let mut all_reads: Vec<&Value> = Vec::new();
                        if let Some(rs) = obs_args.get(fname) { all_reads.extend(rs.iter()); }
                        if let Some(rs) = downstream_args.get(fname) { all_reads.extend(rs.iter()); }
                        let dep_notes: Vec<String> = arr(o, "dependencies")
                            .iter()
                            .filter(|dep| {
                                s(dep, "condition_field") == *fname
                                    || arr(dep, "conditioned_fields")
                                        .iter()
                                        .any(|f| f.as_str() == Some(fname.as_str()))
                            })
                            .map(|dep| format!("condition on {} via {} guards {}", s(dep, "condition_field"), s(dep, "condition_kind"), arr(dep, "conditioned_fields").iter().filter_map(|f| f.as_str()).collect::<Vec<_>>().join(",")))
                            .collect();
                        // Only dialog-relevant rejects credit
                        // operational: messages naming the chat/
                        // member/dialog validation (existence and
                        // type checks), not unrelated state such
                        // as permission or content rejects.
                        let dialog_relevant = |m: &str| {
                            let l = m.to_ascii_lowercase();
                            l.contains("chat") || l.contains("member") || l.contains("dialog") || l.contains("rights")
                        };
                        // Pin-class facts are provenance-only:
                        // pin_dialog_message's sole literal
                        // reject validates only_for_self mode,
                        // not dialog existence/type.
                        // Provenance-only facts (pin class:
                        // reject validates only_for_self mode;
                        // invite-link class: rejects validate
                        // pricing/member-limit/link text, dialog
                        // validation is non-literal; answer-query
                        // class: rejects validate shipping
                        // options / dispatch-only, query-id
                        // validation is backend-side) never credit.
                        let provenance_only_fact = |f: &Value| {
                            matches!(s(f, "tl_ctor").as_str(), "pinChatMessage" | "unpinChatMessage" | "unpinAllChatMessages" | "unpinAllForumTopicMessages" | "createChatInviteLink" | "createChatSubscriptionInviteLink" | "replacePrimaryChatInviteLink" | "editChatInviteLink" | "editChatSubscriptionInviteLink" | "revokeChatInviteLink" | "answerCallbackQuery" | "answerShippingQuery" | "answerPreCheckoutQuery" | "sendGift" | "refundStarPayment" | "editUserStarSubscription" | "giftPremiumWithStars" | "setBusinessAccountName" | "setBusinessAccountBio" | "setBusinessAccountUsername" | "setBusinessAccountGiftSettings" | "getBusinessAccountStarAmount" | "transferBusinessAccountStars" | "readBusinessMessage" | "deleteBusinessMessages")
                        };
                        let mut td_rejects: Vec<String> = Vec::new();
                        for f in arr(o, "tdlib_validation") {
                            if provenance_only_fact(f) {
                                continue;
                            }
                            for r in arr(f, "rejects") {
                                let m = s(r, "message");
                                if !m.is_empty() && dialog_relevant(&m) {
                                    td_rejects.push(m);
                                }
                            }
                            for d2 in arr(f, "deeper") {
                                for r in arr(d2, "rejects") {
                                    let m = s(r, "message");
                                    if !m.is_empty() && dialog_relevant(&m) {
                                        td_rejects.push(m);
                                    }
                                }
                            }
                        }
                        let mut td_amount_rejects: Vec<String> = Vec::new();
                        for f in arr(o, "tdlib_validation") {
                            if s(f, "tl_ctor") != "giftPremiumWithStars" {
                                continue;
                            }
                            for d2 in arr(f, "deeper") {
                                for r in arr(d2, "rejects") {
                                    let m = s(r, "message");
                                    if m.to_ascii_lowercase().contains("amount") {
                                        td_amount_rejects.push(m);
                                    }
                                }
                            }
                        }
                        let method_complete = o.get("closure_closed").and_then(|v| v.as_bool()).unwrap_or(false)
                            && o.get("handler_dump_ok").and_then(|v| v.as_bool()).unwrap_or(false);
                        let (props, overall) = arg_properties(da.copied(), &all_reads, &helper_kind, &dep_notes, &td_rejects, &td_amount_rejects, traversal_complete, method_complete);
                        entry["properties"] = props;
                        entry["overall"] = json!(overall);
                        bump(&mut counts_v2, &format!("overall:{overall}"));
                        entry["legacy_status"] = entry["status"].clone();
                        if let Some(pobj) = entry["properties"].as_object() {
                            for (pname, pval) in pobj {
                                let verdict = pval.get("verdict").and_then(|v| v.as_str()).unwrap_or("?");
                                bump(&mut counts_v2, &format!("prop:{pname}={verdict}"));
                                if pname == "bounds" {
                                    for bname in ["min", "max"] {
                                        if let Some(bv) = pval.get(bname).and_then(|b| b.get("verdict")).and_then(|v| v.as_str()) {
                                            bump(&mut counts_v2, &format!("prop:bounds.{bname}={bv}"));
                                        }
                                    }
                                }
                            }
                        }
                        {
                            let mut all: Vec<Value> = Vec::new();
                            if let Some(rs) = obs_args.get(fname) {
                                for r in rs.iter() {
                                    all.push(json!({"helper": s(r, "helper"), "helper_kind": helper_kind.get(&s(r, "helper")).cloned().unwrap_or_default(), "args": r.get("args").cloned().unwrap_or(json!([])), "line": r.get("line").cloned().unwrap_or(Value::Null), "via": s(r, "via"), "layer": "direct"}));
                                }
                            }
                            if let Some(rs) = downstream_args.get(fname) {
                                for r in rs.iter() {
                                    all.push(json!({"helper": s(r, "helper"), "helper_kind": helper_kind.get(&s(r, "helper")).cloned().unwrap_or_default(), "args": r.get("args").cloned().unwrap_or(json!([])), "line": r.get("line").cloned().unwrap_or(Value::Null), "via": s(r, "via"), "layer": "downstream"}));
                                }
                            }
                            entry["reads"] = json!(all);
                        }
                    }
                    if downstream {
                        entry["via_downstream"] = json!(true);
                        if entry["status"] == "cpp-only-arg" {
                            entry["status"] = json!("cpp-only-arg-downstream");
                            entry["classification"] =
                                json!("insufficient-evidence-shared-delegate");
                        }
                        if entry["status"] == "agree" {
                            entry["status"] = json!("agree-downstream");
                        }
                    }
                    let mut entry = entry;
                    if let Some(m) = man {
                        entry["manual_classification"] = m.clone();
                    }
                    entry["method"] = json!(doc_name);
                    bump(&mut counts, entry["status"].as_str().unwrap_or("?"));
                    diffs.push(entry);
                }
                // Method-level assessments: multipart + return type.
                {
                    let doc_mp = d.get("hasMultipart").and_then(|v| v.as_bool()).unwrap_or(false);
                    // Multipart evidence is precise: Query::file()
                    // upload reads, or get_input_file helper reads
                    // (whose body calls Query::file). A bare "file"
                    // substring would credit get_sticker_input_file
                    // (reads a file_id string only, pinned @12340).
                    // Literal Query::file("x") evidence counts only
                    // when x is a documented arg of this method
                    // (shared-handler attribution: deleteWebhook
                    // inherits setWebhook's certificate read, but
                    // certificate is not a deleteWebhook arg and
                    // the pinned branch is url-guarded). Dynamic
                    // reads (field_name params) credit via the
                    // get_input_file callsites that pass literals.
                    let doc_arg_names: BTreeSet<String> = arr(d, "args").iter().map(|a| s(a, "name")).collect();
                    let file_evidence = arr(o, "arg_reads")
                        .iter()
                        .chain(arr(o, "downstream_arg_reads").iter())
                        .any(|r| {
                            let h = s(r, "helper");
                            (h == "query-file-arg" && doc_arg_names.contains(&s(r, "field")))
                                // Substring helper matches without a
                                // documented field are heuristic and
                                // no longer credit multipart alone.
                                || (h.contains("get_input_file")
                                    && doc_arg_names.contains(&s(r, "field")))
                        });
                    // Dynamic Query::file(field_name) reads (from
                    // get_input_file's body, @11359) prove an upload
                    // call site exists in the tree but not for which
                    // documented field: credit only toward a
                    // documented multipart=true acceptance, never
                    // as sole evidence for a Different verdict.
                    let dynamic_file_evidence = arr(o, "arg_reads")
                        .iter()
                        .chain(arr(o, "downstream_arg_reads").iter())
                        .any(|r| s(r, "helper") == "query-file-arg" && s(r, "field") == "<dynamic>");
                    let file_evidence = file_evidence || (doc_mp && dynamic_file_evidence);
                    // Heuristic-only file evidence (get_input_file
                    // substring without a documented field) proves
                    // neither acceptance nor refusal: it blocks
                    // the negative Equal below into Unknown.
                    let heuristic_file_evidence = arr(o, "arg_reads")
                        .iter()
                        .chain(arr(o, "downstream_arg_reads").iter())
                        .any(|r| {
                            let h = s(r, "helper");
                            h.contains("get_input_file")
                                && !doc_arg_names.contains(&s(r, "field"))
                        });
                    let mp_read_ref = |r: &Value| -> String {
                        let h = s(r, "helper");
                        match r.get("line").and_then(|v| v.as_u64()) {
                            Some(ln) => format!("read:{h}@{ln}"),
                            None => format!("read:{h}"),
                        }
                    };
                    let mp_file_refs: Vec<String> = arr(o, "arg_reads")
                        .iter()
                        .chain(arr(o, "downstream_arg_reads").iter())
                        .filter(|r| {
                            let h = s(r, "helper");
                            (h == "query-file-arg" && doc_arg_names.contains(&s(r, "field")))
                                || (h.contains("get_input_file") && doc_arg_names.contains(&s(r, "field")))
                                || (doc_mp && h == "query-file-arg" && s(r, "field") == "<dynamic>")
                        })
                        .map(|r| mp_read_ref(r))
                        .collect();
                    let mp_heuristic_refs: Vec<String> = arr(o, "arg_reads")
                        .iter()
                        .chain(arr(o, "downstream_arg_reads").iter())
                        .filter(|r| {
                            let h = s(r, "helper");
                            h.contains("get_input_file") && !doc_arg_names.contains(&s(r, "field"))
                        })
                        .map(|r| mp_read_ref(r))
                        .collect();
                    let method_complete = o.get("closure_closed").and_then(|v| v.as_bool()).unwrap_or(false)
                        && o.get("handler_dump_ok").and_then(|v| v.as_bool()).unwrap_or(false);
                    let mp_verdict = match (doc_mp, file_evidence) {
                        (true, true) => "Equal",
                        (true, false) => "Unknown",
                        (false, true) => "Different",
                        // Absence of file evidence counts only when
                        // the method was actually traced (reads
                        // exist); an untraced method cannot prove
                        // non-acceptance of multipart uploads.
                        (false, false) => {
                            if heuristic_file_evidence
                                || (arr(o, "arg_reads").is_empty() && arr(o, "downstream_arg_reads").is_empty())
                                || !traversal_complete
                            {
                                "Unknown"
                            } else if method_complete {
                                "Equal"
                            } else {
                                // Global attestation only: heuristic.
                                "Unknown"
                            }
                        }
                    };
                    let ret = d.get("return_type").cloned().unwrap_or(json!({}));
                    fn collect_refs(t: &Value, out: &mut Vec<String>) {
                        match t.get("kind").and_then(|v| v.as_str()).unwrap_or("") {
                            "reference" => {
                                if let Some(n) = t.get("name").and_then(|v| v.as_str()) {
                                    out.push(n.to_string());
                                }
                            }
                            "array" | "or" => {
                                // items is a list for `or`, a single
                                // type object for `array`.
                                if let Some(items) = t.get("items").and_then(|v| v.as_array()) {
                                    for it in items {
                                        collect_refs(it, out);
                                    }
                                } else if let Some(item) = t.get("items") {
                                    collect_refs(item, out);
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut ret_refs: Vec<String> = Vec::new();
                    collect_refs(&ret, &mut ret_refs);
                    let ret_kind = ret.get("kind").and_then(|v| v.as_str()).unwrap_or("?").to_string();
                    let sers: Vec<String> = arr(o, "response_serializers")
                        .iter()
                        .filter_map(|v| v.as_str().map(|x| x.strip_prefix("Json").unwrap_or(x).to_string()))
                        .collect();
                    // Field-level evidence (reference returns only):
                    // a response serializer whose field set exactly
                    // equals the documented return object's fields
                    // is the same emitted shape under a wrapper
                    // name (OwnedGifts vs JsonReceivedGifts). A
                    // superset serializer (JsonChat full-mode union
                    // vs ChatFullInfo) blocks Different but proves
                    // nothing either way: Unknown.
                    let (field_exact_match, field_superset) = if ret_kind == "reference" {
                        let doc_fields_for = |r: &str| doc_obj_fields.get(&norm_name(r));
                        let exact = ret_refs.iter().any(|r| {
                            doc_fields_for(r).is_some_and(|df| {
                                !df.is_empty()
                                    && sers.iter().any(|ser| {
                                        ser_fields.get(&norm_name(ser)).is_some_and(|sf| sf == df)
                                    })
                            })
                        });
                        let superset = ret_refs.iter().any(|r| {
                            doc_fields_for(r).is_some_and(|df| {
                                sers.iter().any(|ser| {
                                    ser_fields
                                        .get(&norm_name(ser))
                                        .is_some_and(|sf| df.is_subset(sf))
                                })
                            })
                        });
                        (exact, superset)
                    } else {
                        (false, false)
                    };
                    let answer_kinds: Vec<&str> = arr(o, "answer_kinds")
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect();
                    let scalar_match = match ret_kind.as_str() {
                        "bool" => answer_kinds.contains(&"true"),
                        "string" => answer_kinds.contains(&"string"),
                        "integer" => answer_kinds.contains(&"int"),
                        _ => false,
                    };
                    // TL constructor result as secondary evidence:
                    // exact result-name match is real evidence;
                    // absence/mismatch stays Unknown (subclass
                    // transformations are unevidenced).
                    // TL result evidence is PER REFERENCE: a
                    // ctor result matching one union branch must
                    // not credit another branch, and an exact
                    // singular result does not prove an array
                    // return (plural result required there).
                    // Search every candidate ctor (by-name first,
                    // then all request_types): stopping at the
                    // first found ctor misses the dispatched one
                    // (sendMediaGroup -> sendMessageAlbum behind
                    // other types).
                    // Structural array evidence (not name
                    // plurality): a dispatched primary TL result type whose
                    // definition carries a vector<Elem> field, or
                    // a serializer whose store() writes an array.
                    // Retained (dead in production paths) as the
                    // M67 mutant anchor: reverting the Stage 1.2
                    // name downgrade reintroduces this predicate.
                    #[allow(unused_variables)]
                    let ref_name_match = |r: &str| {
                        // Exact name only: a plural serializer
                        // (JsonMessages) does not prove a singular
                        // documented reference return.
                        sers.iter().any(|ser| norm_name(ser) == norm_name(r))
                    };
                    // TL vector<Elem> result-type names that
                    // structurally credit an array return for r
                    // (dispatched primaries only).
                    let tl_vector_hits = |r: &str| -> Vec<String> {
                        let elem = norm_name(r);
                        arr(o, "primary_request_types")
                            .iter()
                            .filter_map(|v| v.as_str())
                            .filter_map(|rn| tl_by_name.get(&norm_name(rn)))
                            .map(|c| norm_name(&s(c, "result")))
                            .filter(|rn| {
                                tl_by_name.get(rn).is_some_and(|t| {
                                    arr(t, "fields").iter().any(|f| {
                                        norm_name(&s(f, "ty")) == format!("vector{elem}")
                                    })
                                })
                            })
                            .collect()
                    };
                    let (ret_verdict, ret_evidence): (&str, Value) = if ret_refs.is_empty() {
                        // Scalar documented returns: server-side
                        // answer_query scalar constructions are
                        // direct evidence; TL-only mapping stays
                        // Unknown.
                        if scalar_match {
                            let mapped = match ret_kind.as_str() {
                                "bool" => "true",
                                "string" => "string",
                                "integer" => "int",
                                _ => "",
                            };
                            (
                                "Equal",
                                ev("return.scalar-answer", "proven", vec![format!("answer:{mapped}")]),
                            )
                        } else {
                            (
                                "Unknown",
                                ev(
                                    "return.scalar-unevidenced",
                                    "unknown",
                                    answer_kinds.iter().map(|k| format!("answer:{k}")).collect(),
                                ),
                            )
                        }
                    } else if ret_kind == "reference" {
                        // Stage 1.2: name-only evidence (serializer
                        // name == ref name, callback result name,
                        // TL result name) and field-set-only matches
                        // are heuristic: they block Different but
                        // never prove Equal. The any-true superset
                        // path is likewise heuristic provenance
                        // (see below) and stays Unknown until
                        // dispatched-chain evidence exists (S1.5).
                        // Any-true superset evidence: doc fields
                        // subset of the serializer's fields, that
                        // serializer was recorded with a literal
                        // true somewhere in this method's closure
                        // (extractor heuristic - the true may be a
                        // non-mode bool such as JsonMessage
                        // need_reply; carried as Stage 1.5
                        // dispatch-binding debt, honestly labeled,
                        // never "mode proof"), AND it is the only
                        // serializer with known fields (a second
                        // exact-field serializer - e.g. copyMessage's
                        // JsonMessageId beside JsonMessage - means
                        // the any-true superset is not the dispatched
                        // answer shape).
                        let known_field_sers: Vec<&String> = sers
                            .iter()
                            .filter(|ser| {
                                ser_fields
                                    .get(&norm_name(ser))
                                    .is_some_and(|sf| !sf.is_empty())
                            })
                            .collect();
                        let full_mode_superset = known_field_sers.len() == 1
                            && ret_refs.iter().any(|r| {
                            doc_obj_fields.get(&norm_name(r)).is_some_and(|df| {
                                sers.iter().any(|ser| {
                                    ser_fields
                                        .get(&norm_name(ser))
                                        .is_some_and(|sf| df.is_subset(sf))
                                        && arr(o, "full_mode_serializers").iter().any(|v| {
                                            v.as_str() == Some(format!("Json{ser}").as_str())
                                        })
                                })
                            })
                        });
                        // Different requires positive disjoint
                        // field evidence (both field sets known,
                        // every known-field serializer disjoint);
                        // unknown fields stay Unknown.
                        let disjoint_evidence = ret_refs.iter().any(|r| {
                            doc_obj_fields.get(&norm_name(r)).is_some_and(|df| {
                                if df.is_empty() {
                                    return false;
                                }
                                let known: Vec<&BTreeSet<String>> = sers
                                    .iter()
                                    .filter_map(|ser| ser_fields.get(&norm_name(ser)))
                                    .filter(|sf| !sf.is_empty())
                                    .collect();
                                !known.is_empty()
                                    && known.iter().all(|sf| sf.is_disjoint(df))
                            })
                        });
                        if full_mode_superset {
                            (
                                "Unknown",
                                ev(
                                    "return.anytrue-superset",
                                    "heuristic",
                                    known_field_sers.iter().map(|ser| format!("ser:{ser}")).collect(),
                                ),
                            )
                        } else if field_exact_match || field_superset {
                            let mut srefs: Vec<String> = Vec::new();
                            for r in &ret_refs {
                                if let Some(df) = doc_obj_fields.get(&norm_name(r)) {
                                    for ser in &sers {
                                        if let Some(sf) = ser_fields.get(&norm_name(ser)) {
                                            if *sf == *df || df.is_subset(sf) {
                                                srefs.push(format!("ser:{ser}"));
                                            }
                                        }
                                    }
                                }
                            }
                            ("Unknown", ev("return.field-set-only", "heuristic", srefs))
                        } else if disjoint_evidence {
                            (
                                "Different",
                                ev(
                                    "return.disjoint-fields",
                                    "proven",
                                    known_field_sers.iter().map(|ser| format!("ser:{ser}")).collect(),
                                ),
                            )
                        } else {
                            ("Unknown", ev("return.unevidenced", "unknown", vec![]))
                        }
                    } else if ret_kind == "array" {
                        // Array-ness is structural, not nominal:
                        // a dispatched primary TL result type carrying a
                        // vector<Elem> field, or a serializer whose
                        // store() writes a JSON array. Element
                        // attribution for the serializer path is
                        // name-bound (heuristic); the TL vector path
                        // is structural. Name/plural matches alone
                        // stay Unknown.
                        let mut tl_hits: Vec<String> = Vec::new();
                        for r in &ret_refs {
                            for rn in tl_vector_hits(r) {
                                if !tl_hits.contains(&rn) {
                                    tl_hits.push(rn);
                                }
                            }
                        }
                        let mut ser_hits: Vec<String> = Vec::new();
                        for r in &ret_refs {
                            let elem = norm_name(r);
                            for ser in &sers {
                                let n = norm_name(ser);
                                if ser_writes_array.contains(&n)
                                    && (n == elem || n == format!("{elem}s"))
                                {
                                    let sr = format!("ser:{ser}");
                                    if !ser_hits.contains(&sr) {
                                        ser_hits.push(sr);
                                    }
                                }
                            }
                        }
                        if !tl_hits.is_empty() {
                            (
                                "Equal",
                                ev(
                                    "return.array-tl-vector",
                                    "proven",
                                    tl_hits.iter().map(|rn| format!("tlctor:{rn}")).collect(),
                                ),
                            )
                        } else if !ser_hits.is_empty() {
                            ("Unknown", ev("return.array-ser-shape", "heuristic", ser_hits))
                        } else {
                            ("Unknown", ev("return.array-unevidenced", "unknown", vec![]))
                        }
                    } else if ret_kind == "or" {
                        // Every union branch needs its own evidence.
                        // Reference branches currently have none
                        // structural (name/field/callback matches are
                        // heuristic, Stage 1.2): not accounted. Scalar
                        // branches by answer kinds, array branches by
                        // dispatched-primary TL/serializer shapes.
                        let items = arr(&ret, "items");
                        let mut or_refs: Vec<String> = Vec::new();
                        let all_accounted = !items.is_empty()
                            && items.iter().all(|it| {
                                match it.get("kind").and_then(|v| v.as_str()).unwrap_or("") {
                                    "reference" => {
                                        // Reference branches have no
                                        // structural evidence yet
                                        // (name/field-set matches are
                                        // heuristic, Stage 1.2): the
                                        // union is not accounted.
                                        let _rn = it.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                        false
                                    }
                                    "bool" => {
                                        let ok = answer_kinds.contains(&"true");
                                        if ok { or_refs.push("answer:true".to_string()); }
                                        ok
                                    }
                                    "string" => {
                                        let ok = answer_kinds.contains(&"string");
                                        if ok { or_refs.push("answer:string".to_string()); }
                                        ok
                                    }
                                    "integer" => {
                                        let ok = answer_kinds.contains(&"int");
                                        if ok { or_refs.push("answer:int".to_string()); }
                                        ok
                                    }
                                    "array" => {
                                        let mut item_refs: Vec<String> = Vec::new();
                                        collect_refs(it, &mut item_refs);
                                        let mut hits: Vec<String> = Vec::new();
                                        for r in &item_refs {
                                            for rn in tl_vector_hits(r) {
                                                hits.push(format!("tlctor:{rn}"));
                                            }
                                        }
                                        let ok = !hits.is_empty();
                                        if ok { or_refs.extend(hits); }
                                        ok
                                    }
                                    _ => false,
                                }
                            });
                        if all_accounted {
                            ("Equal", ev("return.or-accounted", "proven", or_refs))
                        } else {
                            ("Unknown", ev("return.or-unaccounted", "unknown", vec![]))
                        }
                    } else {
                        ("Unknown", ev("return.unevidenced", "unknown", vec![]))
                    };
                    let ret_ref = ret_refs.join("|");
                    // Matched TL constructor (shared by tl_schema and
                    // tl_field_types): by method name, else tiered
                    // unique-maximum documented-arg overlap over
                    // handler-body constructions, then downstream
                    // closure; ties yield no match (Unknown).
                    let matched_ctor: Option<&Value> = {
                        let by_method = tl_by_name.get(&norm_name(&doc_name)).copied();
                        // By-name ctor preempts only with real
                        // documented-arg overlap; a zero-overlap
                        // by-name match (const-branch ctor
                        // getStickerSet{set_id}) must not block the
                        // dispatched primary that actually carries
                        // the documented fields (searchStickerSet).
                        let by_name_ov: usize = by_method
                            .map(|c| {
                                let fields: BTreeSet<String> = arr(c, "fields")
                                    .iter()
                                    .map(|f| norm_name(&s(f, "name")))
                                    .collect();
                                arr(d, "args")
                                    .iter()
                                    .filter(|a| fields.contains(&norm_name(&s(a, "name"))))
                                    .count()
                            })
                            .unwrap_or(0);
                        let picked: Option<&Value> = if by_name_ov > 0 {
                            by_method
                        } else {
                            // Fallback tiers: constructions in the
                            // handler's own body first (direct), then
                            // the downstream closure. A tier selects
                            // only on a UNIQUE maximum documented-arg
                            // overlap; ties are ambiguous selection
                            // (alphabetical artifacts prove nothing).
                            let doc_arg_names: Vec<String> = arr(d, "args")
                                .iter()
                                .map(|a| norm_name(&s(a, "name")))
                                .collect();
                            let ctors_of = |key: &str| -> Vec<&Value> {
                                arr(o, key)
                                    .iter()
                                    .filter_map(|v| v.as_str())
                                    .filter_map(|rn| tl_by_name.get(&norm_name(rn)).copied())
                                    .collect()
                            };
                            // Tier 0: primary constructions actually
                            // dispatched via send_request/do_send_*
                            // (extractor evidence, breaks overlap ties
                            // among referenced types). The primary
                            // pick wins overlap ties against the
                            // direct tier, but a zero-overlap primary
                            // (envelope input* wrapper) does not block
                            // a direct ctor with real overlap.
                            let primary = ctors_of("primary_request_types");
                            let primary_pick = if primary.is_empty() {
                                None
                            } else if let Some(pick) = pick_unique_max_ctor(&primary, &doc_arg_names) {
                                Some(pick)
                            } else {
                                // Overlap tie: branch-guard selection.
                                // If exactly one tied ctor has
                                // constructions guarded by traced
                                // documented fields (live_period ->
                                // liveLocation branch), select it.
                                let overlaps: Vec<(usize, &Value)> = primary
                                    .iter()
                                    .map(|c| {
                                        let fields: BTreeSet<String> = arr(c, "fields")
                                            .iter()
                                            .map(|f| norm_name(&s(f, "name")))
                                            .collect();
                                        (
                                            doc_arg_names.iter().filter(|n| fields.contains(*n)).count(),
                                            *c,
                                        )
                                    })
                                    .collect();
                                let max_ov = overlaps.iter().map(|(v, _)| *v).max().unwrap_or(0);
                                let tied_ctors: Vec<&Value> = overlaps
                                    .iter()
                                    .filter(|(v, _)| *v == max_ov)
                                    .map(|(_, c)| *c)
                                    .collect();
                                let guarded: Vec<&Value> = tied_ctors
                                    .iter()
                                    .filter(|c| {
                                        let cn = norm_name(&s(c, "name"));
                                        arr(o, "primary_constructions").iter().any(|pc| {
                                            norm_name(&s(pc, "ctor")) == cn
                                                && !arr(pc, "guards").is_empty()
                                        })
                                    })
                                    .copied()
                                    .collect();
                                if guarded.len() == 1 {
                                    Some((guarded[0], max_ov))
                                } else {
                                    None
                                }
                            };
                            let direct = ctors_of("direct_request_types");
                            let direct_pick = if direct.is_empty() {
                                None
                            } else {
                                pick_unique_max_ctor(&direct, &doc_arg_names)
                            };
                            match (primary_pick, direct_pick) {
                                (Some((pc, pov)), Some((_, dov))) if pov >= dov => Some(pc),
                                (Some((pc, _)), None) => Some(pc),
                                (_, Some((dc, _))) => Some(dc),
                                // Downstream closure tier is consulted
                                // only when the handler body constructed
                                // nothing at all: a tied primary/direct
                                // pool is ambiguous evidence, and the
                                // downstream envelope (sendBusinessMessage
                                // generic fields) must not win by overlap.
                                _ if primary.is_empty() && direct.is_empty() => {
                                    let pool = ctors_of("request_types");
                                    pick_unique_max_ctor(&pool, &doc_arg_names).map(|(c, _)| c)
                                }
                                _ => None,
                            }
                        };
                        picked.or(by_method)
                    };
                    // Shared signature-family evidence for
                    // positional credit at every depth (top-level
                    // sig_family above).
                    let call_families: Vec<(String, String)> = arr(o, "call_sigs")
                        .iter()
                        .map(|cs| (norm_name(&s(cs, "callee")), sig_family(&s(cs, "arg0_type"))))
                        .collect();
                    // Positional construction mapping (renamed TL
                    // fields): documented field -> TL field name via
                    // primary make_object argument positions traced
                    // by the extractor (user_id -> bot_user_id,
                    // chat_id -> supergroup_id). Constructions credit
                    // only when handler-direct or their signature
                    // family matches a recorded call-site for a
                    // callee naming the ctor (same rule as depth-2).
                    let pos_map: BTreeMap<String, String> = {
                        let mut m: BTreeMap<String, String> = BTreeMap::new();
                        if let Some(c) = matched_ctor {
                            let ctor_name = norm_name(&s(c, "name"));
                            let tl_field_names: Vec<String> = arr(c, "fields")
                                .iter()
                                .map(|f| norm_name(&s(f, "name")))
                                .collect();
                            for pc in arr(o, "primary_constructions") {
                                if norm_name(&s(pc, "ctor")) == ctor_name {
                                    let pc_direct = pc.get("direct").and_then(|v| v.as_bool()).unwrap_or(false);
                                    let pc_sig0 = arr(pc, "sig").first().and_then(|v| v.as_str()).unwrap_or("");
                                    let pc_fam = sig_family(pc_sig0);
                                    let pc_origin = norm_name(&s(pc, "origin"));
                                    let group_ok = pc_direct
                                        || call_families.iter().any(|(callee, cfam)| {
                                            cfam == &pc_fam
                                                && ((!pc_origin.is_empty() && callee == &pc_origin)
                                                    || (pc_origin.is_empty()
                                                        && (callee.contains(&ctor_name)
                                                            || ctor_name.contains(callee.as_str()))))
                                        });
                                    if !group_ok {
                                        continue;
                                    }
                                    for (pos, f) in arr(pc, "fields").iter().enumerate() {
                                        if let Some(doc_field) = f.as_str().filter(|x| !x.is_empty()) {
                                            if let Some(tl_field) = tl_field_names.get(pos) {
                                                m.insert(norm_name(doc_field), tl_field.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        m
                    };
                    // Nested positional mapping (depth 2 and 3):
                    // documented fields traced into constructions of
                    // TL types nested inside the matched ctor
                    // (venue inside inputMessageVenue, location
                    // inside venue). BFS over ctor field types for
                    // two levels below the matched ctor; only
                    // unanimous (docfield -> TL ty) mappings count.
                    // Signature-grouped nested credit: constructions
                    // are grouped by (ctor, containing-function
                    // signature); a group credits only if it is
                    // handler-direct or its first-parameter family
                    // matches a call-site signature recorded for a
                    // callee naming that ctor (get_location⟶location).
                    // This separates overloads merged by name in
                    // delegate dumps (Query vs JsonObject).
                    let pos_map2: BTreeMap<String, String> = {
                        let mut cand: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                        if let Some(c) = matched_ctor {
                            let ctor_name = norm_name(&s(c, "name"));
                            let mut frontier_tys: BTreeSet<String> = arr(c, "fields")
                                .iter()
                                .map(|f| norm_name(s(f, "ty").trim_start_matches("vector<").trim_end_matches('>')))
                                .collect();
                            let mut visited: BTreeSet<String> = BTreeSet::new();
                            visited.insert(ctor_name.clone());
                            // Subtype expansion: a construction whose
                            // TL result equals a frontier field type
                            // feeds that field (messageSenderUser for
                            // the abstract MessageSender sender field).
                            let result_of_ctor: BTreeMap<String, String> = tl_by_name
                                .iter()
                                .map(|(k, v)| (k.clone(), norm_name(&s(v, "result"))))
                                .collect();
                            // (ctor, sig_family) -> direct?
                            let call_families: Vec<(String, String)> = arr(o, "call_sigs")
                                .iter()
                                .map(|cs| (norm_name(&s(cs, "callee")), sig_family(&s(cs, "arg0_type"))))
                                .collect();
                            for _level in 0..2 {
                                let mut next_frontier: BTreeSet<String> = BTreeSet::new();
                                // Group constructions by (ctor, sig).
                                let mut groups: BTreeMap<(String, String, bool), Vec<&Value>> = BTreeMap::new();
                                for pc in arr(o, "primary_constructions") {
                                    let pc_ctor_norm = norm_name(&s(pc, "ctor"));
                                    let via_subtype = result_of_ctor
                                        .get(&pc_ctor_norm)
                                        .is_some_and(|res| frontier_tys.contains(res));
                                    if visited.contains(&pc_ctor_norm) || !(frontier_tys.contains(&pc_ctor_norm) || via_subtype) {
                                        continue;
                                    }
                                    let sig0 = arr(pc, "sig").first().and_then(|v| v.as_str()).unwrap_or("");
                                    let direct = pc.get("direct").and_then(|v| v.as_bool()).unwrap_or(false);
                                    groups.entry((pc_ctor_norm, sig0.to_string(), direct)).or_default().push(pc);
                                }
                                for ((pc_ctor_norm, sig0, direct), pcs) in &groups {
                                    let Some(inner) = tl_by_name.get(pc_ctor_norm) else { continue };
                                    let inner_fields: Vec<String> = arr(inner, "fields")
                                        .iter()
                                        .map(|f| s(f, "ty"))
                                        .collect();
                                    for tl_ty in &inner_fields {
                                        next_frontier.insert(norm_name(
                                            tl_ty.trim_start_matches("vector<").trim_end_matches('>'),
                                        ));
                                    }
                                    let fam = sig_family(sig0);
                                    let origin_match = pcs.iter().any(|pc| {
                                        let origin = norm_name(&s(pc, "origin"));
                                        !origin.is_empty()
                                            && call_families.iter().any(|(callee, cfam)| cfam == &fam && callee == &origin)
                                    });
                                    let group_ok = *direct
                                        || origin_match
                                        || (pcs.iter().all(|pc| norm_name(&s(pc, "origin")).is_empty())
                                            && call_families.iter().any(|(callee, cfam)| {
                                                cfam == &fam
                                                    && (callee.contains(pc_ctor_norm.as_str())
                                                        || pc_ctor_norm.contains(callee.as_str()))
                                            }));
                                    if !group_ok {
                                        continue;
                                    }
                                    for pc in pcs {
                                        for (pos, f) in arr(pc, "fields").iter().enumerate() {
                                            if let Some(doc_field) = f.as_str().filter(|x| !x.is_empty()) {
                                                if let Some(tl_ty) = inner_fields.get(pos) {
                                                    cand.entry(norm_name(doc_field))
                                                        .or_default()
                                                        .insert(tl_ty.clone());
                                                }
                                            }
                                        }
                                    }
                                }
                                visited.extend(frontier_tys.iter().cloned());
                                frontier_tys = next_frontier;
                                if frontier_tys.is_empty() {
                                    break;
                                }
                            }
                        }
                        cand.into_iter()
                            .filter(|(_, tys)| tys.len() == 1)
                            .map(|(k, mut tys)| (k, tys.iter().next().cloned().unwrap_or_default()))
                            .collect()
                    };
                    // TL schema evidence: documented args vs the
                    // matched td_api constructor's field list.
                    let tl_verdict = {
                        match matched_ctor {
                            Some(c) => {
                                let tl_fields: BTreeSet<String> = arr(c, "fields")
                                    .iter()
                                    .map(|f| norm_name(&s(f, "name")))
                                    .collect();
                                let missing: Vec<String> = arr(d, "args")
                                    .iter()
                                    .map(|a| s(a, "name"))
                                    .filter(|n| {
                                        !tl_fields.contains(&norm_name(n))
                                            && !pos_map.contains_key(&norm_name(n))
                                            && !pos_map2.contains_key(&norm_name(n))
                                    })
                                    .collect();
                                if missing.is_empty() {
                                    ("Equal", format!("all documented args present in TL constructor {}", s(c, "name")))
                                } else {
                                    // Classify the transformation
                                    // evidence without changing the
                                    // verdict: missing args that the
                                    // server layer reads (routing/
                                    // folding into ctor fields) vs
                                    // args never read in handler/
                                    // delegate facts (potential
                                    // divergence - repostStory's
                                    // from_story_id is the pinned
                                    // instance).
                                    let unread: Vec<&String> = missing
                                        .iter()
                                        .filter(|n| !obs_args.contains_key(*n) && !downstream_args.contains_key(*n))
                                        .collect();
                                    if unread.is_empty() {
                                        ("Unknown", format!("documented args not in TL constructor {}: {:?} (all missing args read by Bot layer - transformation evidenced, ctor presence unproven)", s(c, "name"), missing))
                                    } else {
                                        ("Unknown", format!("documented args not in TL constructor {}: {:?} (missing args never read in handler/delegate facts: {:?})", s(c, "name"), missing, unread))
                                    }
                                }
                            }
                            None => {
                                // No TL candidate can be the
                                // delegation target (see
                                // pool_has_candidate): schema
                                // presence is NotApplicable,
                                // mirroring tl_field_types.
                                if pool_has_candidate(o, d, &tl_by_name) {
                                    ("Unknown", "no TL constructor matched by method name or request types".to_string())
                                } else {
                                    ("NotApplicable", "no TL constructor exists anywhere for this method (server-local handler)".to_string())
                                }
                            }
                        }
                    };
                    // Per-field TL type compatibility over fields
                    // present on both sides (presence handled above).
                    let mut tl_counts_detail = String::new();
                    let tl_field_types_verdict = {
                        fn compat(doc_ty: &Value, tl_ty: &str) -> Option<bool> {
                            let kind = doc_ty.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                            let base = tl_ty.trim_start_matches("vector<").trim_end_matches('>');
                            Some(match kind {
                                "integer" => base.starts_with("int") || base == "long",
                                "string" => base == "string",
                                "bool" => base == "Bool" || base == "bool",
                                "float" => base == "double",
                                "array" => tl_ty.starts_with("vector<"),
                                "reference" => {
                                    let rn = doc_ty.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                    // Bot input-object convention:
                                    // RichMessage -> inputRichMessage.
                                    !rn.is_empty()
                                        && (norm_name(base) == norm_name(rn)
                                            || norm_name(base) == format!("input{}", norm_name(rn)))
                                }
                                "or" => {
                                    let items = arr(doc_ty, "items");
                                    if items.is_empty() { return None; }
                                    return items.iter().map(|it| compat(it, tl_ty)).collect::<Vec<_>>().into_iter().find_map(|x| x);
                                }
                                _ => return None,
                            })
                        }
                        // Enum-like TL types (abstract result with
                        // many constructors, e.g. ChatAction) are
                        // mapped from documented strings by Bot-layer
                        // dispatch - not comparable by name.
                        let enum_like: std::collections::HashSet<String> = {
                            // Builtin TL scalars are never enum-like, even
                            // though Bool has two constructors (boolTrue/
                            // boolFalse) - bool fields must compare.
                            const BUILTIN_SCALARS: &[&str] = &["bool", "int32", "int53", "int64", "double", "string", "bytes"];
                            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                            for c in arr(&observed, "tl_constructors") {
                                *counts.entry(s(c, "result")).or_insert(0) += 1;
                            }
                            counts
                                .into_iter()
                                .filter(|(k, n)| *n > 1 && !BUILTIN_SCALARS.contains(&norm_name(k).as_str()))
                                .map(|(k, _)| norm_name(&k))
                                .collect()
                        };
                        // Field-scoped resolving-gate evidence for
                        // or-fields: only reads/via chains of THIS
                        // arg count (a get_user_id read of some other
                        // field proves nothing about chat_id).
                        let gate_for = |aname: &str| -> bool {
                            // Extractor-recorded gate dataflow:
                            // this arg's raw string is passed to a
                            // resolving gate (check_chat/check_message
                            // family) in the handler body.
                            if arr(o, "gate_fields")
                                .iter()
                                .any(|v| v.as_str() == Some(aname))
                            {
                                return true;
                            }
                            let field_scoped = arr(o, "arg_reads")
                                .iter()
                                .chain(arr(o, "downstream_arg_reads").iter())
                                .filter(|r| s(r, "field") == aname)
                                .any(|r| {
                                    let helper = s(r, "helper");
                                    helper.contains("get_chat_id")
                                        || helper.contains("get_user_id")
                                        || s(r, "via").split("->").any(|seg| {
                                            seg.starts_with("check_chat")
                                                || seg.starts_with("check_user")
                                                || seg.contains("get_chat_id")
                                                || seg.contains("get_user_id")
                                        })
                                });
                            field_scoped
                        };
                        match matched_ctor {
                            Some(c) => {
                                let tl_map: BTreeMap<String, String> = arr(c, "fields").iter()
                                    .map(|f| (norm_name(&s(f, "name")), s(f, "ty"))).collect();
                                let mut compared_count = 0usize;
                                let mut diff_count = 0usize;
                                // Fields present on both sides but
                                // not actually compared (enum-like
                                // without conversion evidence,
                                // reference mismatch, or-kind without
                                // gate, compat undecidable): these
                                // block Equal - partial comparison
                                // is not full compatibility.
                                let mut skipped_unknown = 0usize;
                                for a in arr(d, "args") {
                                    let aname = s(a, "name");
                                    let tl_ty_opt = tl_map
                                        .get(&norm_name(&aname))
                                        .or_else(|| pos_map.get(&norm_name(&aname)).and_then(|tf| tl_map.get(tf)))
                                        .or_else(|| pos_map2.get(&norm_name(&aname)));
                                    if let Some(tl_ty) = tl_ty_opt {
                                        let tl_base = tl_ty.trim_start_matches("vector<").trim_end_matches('>');
                                        // Conversion evidence recorded by the
                                        // extractor: this field's raw value is
                                        // converted in-handler (gate resolution,
                                        // to_integer parsing, TRY_RESULT get_*
                                        // converter binding). Such fields count
                                        // as compared-compatible at skip points
                                        // below instead of being skipped.
                                        // NOTE (Stage 1.2): converted_fields/
                                        // gate_fields membership and
                                        // helper-name substrings are
                                        // heuristic evidence, not proof:
                                        // they no longer count as
                                        // compared-compatible. The field
                                        // stays skipped_unknown (Unknown).
                                        let conversion_evidenced = arr(o, "converted_fields")
                                            .iter()
                                            .any(|v| v.as_str() == Some(aname.as_str()))
                                            || arr(o, "gate_fields")
                                                .iter()
                                                .any(|v| v.as_str() == Some(aname.as_str()));
                                        if enum_like.contains(&norm_name(tl_base)) {
                                            // Also credit converter reads whose
                                            // helper name embeds this field
                                            // (get_sticker_input_file for sticker).
                                            let named_converter = arr(o, "arg_reads")
                                                .iter()
                                                .chain(arr(o, "downstream_arg_reads").iter())
                                                .any(|r| {
                                                    s(r, "field") == aname
                                                        && s(r, "helper").contains(&aname)
                                                });
                                            let _ = (conversion_evidenced, named_converter);
                                            skipped_unknown += 1;
                                            continue;
                                        }
                                        let doc_kind = a["type"].get("kind").and_then(|v| v.as_str()).unwrap_or("");
                                        // Numeric-string ID conversion is an
                                        // idiomatic Bot-layer transformation
                                        // (to_integer parses), not a mismatch.
                                        let id_conversion = doc_kind == "string"
                                            && aname.ends_with("_id")
                                            && (tl_ty.starts_with("int") || tl_ty == "long");
                                        if id_conversion {
                                            // String->int ID conversion is
                                            // plausible but heuristic without
                                            // typed conversion evidence.
                                            skipped_unknown += 1;
                                            continue;
                                        }
                                        // Reference fields compare only on exact
                                        // TL base-name match; mismatches stay
                                        // unevidenced (wrapper renames are
                                        // handled by field-level return rules,
                                        // not here). Array fields compare via
                                        // element compatibility against the
                                        // vector inner type. Or-fields (and
                                        // or-kind array elements) never credit:
                                        // a compatible admitted form plus a
                                        // resolving-gate read is heuristic
                                        // transformation evidence (Stage 1.2).
                                        // Converter-read evidence: this arg is
                                        // read through a get_* converter helper
                                        // (get_caption -> formattedText,
                                        // get_new_stickers -> newSticker, ...),
                                        // so a name-level type mismatch is a
                                        // Bot-layer transformation, not a diff.
                                        let has_converter_read = arr(o, "arg_reads")
                                            .iter()
                                            .chain(arr(o, "downstream_arg_reads").iter())
                                            .any(|r| {
                                                s(r, "field") == aname
                                                    && s(r, "helper").starts_with("get_")
                                            });
                                        match doc_kind {
                                            "reference" => {
                                                if compat(&a["type"], tl_ty) == Some(true) {
                                                    compared_count += 1;
                                                } else {
                                                    skipped_unknown += 1;
                                                }
                                                continue;
                                            }
                                            "array" => {
                                                let inner_ty = tl_ty
                                                    .trim_start_matches("vector<")
                                                    .trim_end_matches('>');
                                                let elem = a["type"].get("items");
                                                let elem_kind = elem
                                                    .and_then(|it| it.get("kind"))
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("");
                                                // Or-kind elements never
                                                // credit via compat recursion
                                                // (same class as top-level or:
                                                // a compatible branch is not
                                                // proof of the transformation).
                                                if elem_kind == "or" {
                                                    skipped_unknown += 1;
                                                    continue;
                                                }
                                                match elem.and_then(|it| compat(it, inner_ty)) {
                                                    Some(true) => compared_count += 1,
                                                    Some(false) => {
                                                        // Reference/or elements: name
                                                        // mismatch is a wrapper rename
                                                        // (InputSticker vs newSticker),
                                                        // never a diff. String elements
                                                        // vs int TL inners are the
                                                        // numeric-id conversion, and
                                                        // converter reads evidence the
                                                        // transformation: all skip.
                                                        let string_id_elem = elem_kind == "string"
                                                            && (inner_ty.starts_with("int")
                                                                || inner_ty == "long");
                                                        if string_id_elem {
                                                            // Unevidenced numeric-id
                                                            // transformation: skip,
                                                            // never credit/diff.
                                                            skipped_unknown += 1;
                                                        } else if !matches!(elem_kind, "reference" | "or")
                                                            && !string_id_elem
                                                            && !has_converter_read
                                                        {
                                                            compared_count += 1;
                                                            diff_count += 1;
                                                        } else {
                                                            skipped_unknown += 1;
                                                        }
                                                    }
                                                    None => {
                                                        skipped_unknown += 1;
                                                    }
                                                }
                                                continue;
                                            }
                                            "or" => {
                                                // A compatible branch plus a
                                                // resolving-gate read is
                                                // heuristic transformation
                                                // evidence (gate_fields flat
                                                // membership / via-substring),
                                                // same class downgraded for
                                                // enum-like fields: skip.
                                                let _ = gate_for(&aname);
                                                skipped_unknown += 1;
                                                continue;
                                            }
                                            _ => {}
                                        }
                                        if compat(&a["type"], tl_ty) == Some(false) && has_converter_read {
                                            // A get_* read is heuristic
                                            // transformation evidence,
                                            // not proof: skip (Unknown),
                                            // never compared-compatible.
                                            skipped_unknown += 1;
                                            continue;
                                        }
                                        match compat(&a["type"], tl_ty) {
                                            Some(true) => {
                                                compared_count += 1;
                                            }
                                            Some(false) => {
                                                compared_count += 1;
                                                diff_count += 1;
                                            }
                                            None => {
                                                skipped_unknown += 1;
                                            }
                                        }
                                    }
                                }
                                // Zero compared fields with every
                                // documented arg consumed locally
                                // (branch selector never forwarded:
                                // getMyDefaultAdministratorRights
                                // for_channels) and the matched ctor
                                // primary-constructed -> vacuous
                                // NotApplicable, same semantics as
                                // the zero-arg override below.
                                // Latent caveat: local reads include
                                // downstream reads and do not by
                                // themselves prove non-forwarding; a
                                // forwarded-but-uncredited field
                                // (reference/enum/ID-skip paths) with
                                // a primary matched ctor would
                                // misflip Unknown->NA. No corpus
                                // instance (single-flip diff proven).
                                let all_locally_consumed = {
                                    let ctor_name = norm_name(&s(c, "name"));
                                    let in_primary = arr(o, "primary_request_types")
                                        .iter()
                                        .any(|v| v.as_str().is_some_and(|rn| norm_name(rn) == ctor_name));
                                    let doc_names: Vec<String> =
                                        arr(d, "args").iter().map(|a| s(a, "name")).collect();
                                    // Non-forwarding proof: no
                                    // primary construction of the
                                    // matched ctor traces a
                                    // documented arg (field traces
                                    // are None or unrelated names).
                                    // A forwarded-but-uncredited arg
                                    // (pos-map miss) must not NA.
                                    let mut has_construction = false;
                                    // Minting requires a handler-direct
                                    // construction at full ctor arity
                                    // whose every field is
                                    // ProvenIndependent (""). Blocking
                                    // considers ALL constructions of
                                    // the ctor (direct or downstream):
                                    // any forwarded (named) or unknown
                                    // (null) trace anywhere blocks the
                                    // NA proof - a downstream
                                    // wrong-sig construction tracing a
                                    // documented arg must not be
                                    // ignored (review A probe).
                                    let mut no_forwarded_trace = true;
                                    let ctor_arity = arr(c, "fields").len();
                                    for pc in arr(o, "primary_constructions") {
                                        if norm_name(&s(pc, "ctor")) != ctor_name {
                                            continue;
                                        }
                                        let fields = arr(pc, "fields");
                                        // Incomplete traces prove
                                        // nothing in either direction:
                                        // a same-ctor construction
                                        // whose trace does not cover
                                        // the full ctor arity could
                                        // hide forwarding in untraced
                                        // positions, so it blocks.
                                        if fields.len() != ctor_arity {
                                            no_forwarded_trace = false;
                                        }
                                        for f in &fields {
                                            if f.as_str() != Some("") {
                                                no_forwarded_trace = false;
                                            }
                                        }
                                        let direct = pc
                                            .get("direct")
                                            .and_then(|v| v.as_bool())
                                            == Some(true);
                                        if direct
                                            && fields.len() == ctor_arity
                                            && fields.iter().all(|f| f.as_str() == Some(""))
                                        {
                                            has_construction = true;
                                        }
                                    }
                                    in_primary
                                        && has_construction
                                        && no_forwarded_trace
                                        && !doc_names.is_empty()
                                        && doc_names
                                            .iter()
                                            .all(|n| obs_args.contains_key(n) || downstream_args.contains_key(n))
                                };
                                tl_counts_detail = format!(
                                    "per-field TL type compatibility over fields present on both sides (compared={} different={} skipped_unknown={})",
                                    compared_count, diff_count, skipped_unknown
                                );
                                if diff_count > 0 {
                                    "Different"
                                } else if skipped_unknown > 0 {
                                    "Unknown"
                                } else if compared_count > 0 {
                                    "Equal"
                                } else if all_locally_consumed {
                                    "NotApplicable"
                                } else {
                                    "Unknown"
                                }
                            }
                            None => {
                                // No TL candidate can be the
                                // delegation target (see
                                // pool_has_candidate): field types
                                // are NotApplicable, mirroring
                                // tl_schema.
                                if pool_has_candidate(o, d, &tl_by_name) { "Unknown" } else { "NotApplicable" }
                            }
                        }
                    };
                    // Zero documented args: nothing to compare -
                    // vacuous NotApplicable rather than Unknown.
                    let tl_field_types_verdict = if arr(d, "args").is_empty() { "NotApplicable" } else { tl_field_types_verdict };
                    let _unused_tl_block_never = ();
                    let tl_ctor_ref: Vec<String> = matched_ctor
                        .map(|c| vec![format!("ctor:{}", s(c, "name"))])
                        .unwrap_or_default();
                    let tl_schema_evidence = match tl_verdict.0 {
                        "Equal" => ev("tl-schema.covered", "proven", tl_ctor_ref.clone()),
                        "NotApplicable" => ev("tl-schema.na-no-candidate", "proven", vec![]),
                        _ => ev("tl-schema.uncovered", "unknown", tl_ctor_ref.clone()),
                    };
                    let tl_fields_evidence = match tl_field_types_verdict {
                        "Equal" => ev("tl-fields.compared", "proven", tl_ctor_ref.clone()),
                        "Different" => ev("tl-fields.mismatch", "proven", tl_ctor_ref.clone()),
                        "NotApplicable" if arr(d, "args").is_empty() => {
                            ev("tl-fields.na-zero-args", "proven", vec![])
                        }
                        "NotApplicable" if matched_ctor.is_none() => {
                            ev("tl-fields.na-no-candidate", "proven", vec![])
                        }
                        "NotApplicable" => ev("tl-fields.na-local-consumed", "proven", tl_ctor_ref.clone()),
                        _ => ev("tl-fields.partial", "unknown", tl_ctor_ref.clone()),
                    };
                    bump(&mut counts_v2, &format!("prop:tl_schema={}", tl_verdict.0));
                    bump(&mut counts_v2, &format!("prop:tl_field_types={}", tl_field_types_verdict));
                    let mp_evidence = match (doc_mp, file_evidence, mp_verdict) {
                        (true, true, "Equal") | (false, true, "Different") => {
                            ev("multipart.file-evidence", "proven", mp_file_refs.clone())
                        }
                        (false, false, "Equal") => {
                            let mut v = vec!["attestation:method-closed".to_string()];
                            v.extend(
                                arr(o, "arg_reads")
                                    .iter()
                                    .chain(arr(o, "downstream_arg_reads").iter())
                                    .map(|r| mp_read_ref(r)),
                            );
                            ev("multipart.negative-attested", "proven", v)
                        }
                        (false, false, "Unknown") if !heuristic_file_evidence
                            && !(arr(o, "arg_reads").is_empty() && arr(o, "downstream_arg_reads").is_empty())
                            && traversal_complete =>
                        {
                            let mut v = vec!["attestation:closed".to_string()];
                            v.extend(
                                arr(o, "arg_reads")
                                    .iter()
                                    .chain(arr(o, "downstream_arg_reads").iter())
                                    .map(|r| mp_read_ref(r)),
                            );
                            ev("multipart.negative-attested", "heuristic", v)
                        }
                        (_, _, "Unknown") if heuristic_file_evidence => {
                            ev("multipart.heuristic-only", "heuristic", mp_heuristic_refs.clone())
                        }
                        (_, _, "Unknown") if !traversal_complete => {
                            ev("multipart.incomplete", "unknown", vec!["attestation:incomplete".to_string()])
                        }
                        (_, _, "Unknown") if arr(o, "arg_reads").is_empty()
                            && arr(o, "downstream_arg_reads").is_empty() =>
                        {
                            ev("multipart.untraced", "unknown", vec![])
                        }
                        _ => ev("multipart.no-evidence", "unknown", vec![]),
                    };
                    method_assessments.push(json!({
                        "method": doc_name,
                        "properties": {
                            "multipart": {"verdict": mp_verdict, "detail": format!("documented hasMultipart={doc_mp}; C++ file-arg evidence={file_evidence}"), "evidence": mp_evidence},
                            "return_type": {"verdict": ret_verdict, "detail": format!("documented return kind={ret_kind} name={ret_ref}; observed response_serializers={sers:?}"), "evidence": ret_evidence},
                            "tl_schema": {"verdict": tl_verdict.0, "detail": tl_verdict.1, "evidence": tl_schema_evidence},
                            "tl_field_types": {"verdict": tl_field_types_verdict, "detail": if tl_counts_detail.is_empty() { "per-field TL type compatibility over fields present on both sides".to_string() } else { tl_counts_detail.clone() }, "evidence": tl_fields_evidence}
                        },
                        "tdlib_validation": o.get("tdlib_validation").cloned().unwrap_or(json!([]))
                    }));
                    bump(&mut counts_v2, &format!("prop:multipart={mp_verdict}"));
                    bump(&mut counts_v2, &format!("prop:return_type={ret_verdict}"));
                }
                // Method-level delegates/rejects are informational.
                if !arr(o, "delegates").is_empty() {
                    // recorded in observed IR; not a diff by itself
                }
                let _ = manual_class(&doc_name);
            }
            (Some(d), None) => {
                bump(&mut counts, "method-doc-only");
                diffs.push(json!({
                    "method": s(d, "name"),
                    "status": "doc-only-no-cpp-registration",
                    "classification": "insufficient-evidence",
                    "detail": "documented method has no C++ registration/handler in observed IR",
                    "manual_classification": manual_class(&s(d, "name")),
                }));
            }
            (None, Some(o)) => {
                bump(&mut counts, "method-cpp-only");
                diffs.push(json!({
                    "method": s(o, "registered_name"),
                    "handler": s(o, "handler"),
                    "status": "cpp-only-undocumented",
                    "classification": "undocumented-behavior-or-alias",
                    "detail": "C++ registration without documented method (alias/legacy/custom)",
                    "manual_classification": manual_class(&s(o, "registered_name")),
                }));
            }
            (None, None) => unreachable!(),
        }
    }

    // Objects: documented objects vs Json* serializers, with
    // alias mapping, Input* decoder rule, and union subtypes.
    const ALIASES: &[(&str, &str)] = &[
        ("MessageEntity", "Entity"),
        ("Voice", "VoiceNote"),
        ("BotDescription", "BotInfoDescription"),
        ("BotShortDescription", "BotInfoShortDescription"),
        ("ForumTopic", "ForumTopicInfo"),
        ("ShippingAddress", "Address"),
        ("MenuButton", "BotMenuButton"),
        ("InlineKeyboardMarkup", "ReplyMarkup"),
        ("UserProfilePhotos", "ChatPhotos"),
        ("UserChatBoosts", "ChatBoosts"),
        ("ChatPhoto", "ChatPhotoInfo"),
        ("PassportFile", "DatedFile"),
        ("MaybeInaccessibleMessage", "InaccessibleMessage"),
        ("PreparedInlineMessage", "PreparedInlineMessageId"),
        ("SuccessfulPayment", "SuccessfulPaymentBot"),
        ("CallbackGame", "EmptyObject"),
        ("ChatFullInfo", "Chat"),
        ("BotFullInfo", "User"),
        ("MessageAutoDeleteTimerChanged", "ChatSetMessageAutoDeleteTime"),
        ("VideoChatParticipantsInvited", "InviteVideoChatParticipants"),
        ("UserProfileAudios", "Audios"),
        ("BusinessIntro", "BusinessStartPage"),
        ("GiftInfo", "GiftMessage"),
        ("UniqueGiftInfo", "UniqueGiftMessage"),
        ("OwnedGifts", "ReceivedGifts"),
        ("SentWebAppMessage", "InlineMessageId"),
        ("SentGuestMessage", "InlineMessageId"),
        ("ResponseParameters", "Parameters"),
    ];
    // Union subtypes keyed by base serializer (stripped name) +
    // documented discriminator value (verified in pinned source).
    const SUBTYPE_BASE: &[(&str, &str, &str)] = &[
        ("OwnedGiftRegular", "ReceivedGift", "regular"),
        ("OwnedGiftUnique", "ReceivedGift", "unique"),
        ("TransactionPartnerUser", "StarTransactionType", "user"),
        ("TransactionPartnerChat", "StarTransactionType", "chat"),
        ("TransactionPartnerAffiliateProgram", "StarTransactionType", "affiliate_program"),
        ("TransactionPartnerFragment", "StarTransactionType", "fragment"),
        ("TransactionPartnerTelegramAds", "StarTransactionType", "telegram_ads"),
        ("TransactionPartnerTelegramApi", "StarTransactionType", "telegram_api"),
        ("TransactionPartnerOther", "StarTransactionType", "other"),
    ];
    // Request-side objects decoded by named helpers (input-only).
    const DECODER_MAP: &[(&str, &str)] = &[
        ("EphemeralMessageParameters", "get_ephemeral_message_parameters"),
        ("SuggestedPostParameters", "get_input_suggested_post_info"),
        ("ReplyKeyboardMarkup", "get_reply_markup"),
        ("ReplyKeyboardRemove", "get_reply_markup"),
        ("ForceReply", "get_reply_markup"),
        ("KeyboardButtonRequestUsers", "get_keyboard_button_type"),
        ("KeyboardButtonRequestChat", "get_keyboard_button_type"),
        ("KeyboardButtonRequestManagedBot", "get_keyboard_button_type"),
        ("KeyboardButtonPollType", "get_keyboard_button_type"),
        ("LocationAddress", "get_input_story_area_type"),
        ("StoryArea", "get_input_story_area"),
        ("StoryAreaTypeLocation", "get_input_story_area_type"),
        ("StoryAreaTypeSuggestedReaction", "get_input_story_area_type"),
        ("StoryAreaTypeLink", "get_input_story_area_type"),
        ("StoryAreaTypeWeather", "get_input_story_area_type"),
        ("StoryAreaTypeUniqueGift", "get_input_story_area_type"),
        ("ShippingOption", "get_shipping_option"),
        ("LoginUrl", "get_keyboard_button_type"),
        ("SwitchInlineQueryChosenChat", "get_keyboard_button_type"),
        ("PassportElementErrorDataField", "get_passport_element_error_source"),
        ("PassportElementErrorFrontSide", "get_passport_element_error_source"),
        ("PassportElementErrorReverseSide", "get_passport_element_error_source"),
        ("PassportElementErrorSelfie", "get_passport_element_error_source"),
        ("PassportElementErrorFile", "get_passport_element_error_source"),
        ("PassportElementErrorFiles", "get_passport_element_error_source"),
        ("PassportElementErrorTranslationFile", "get_passport_element_error_source"),
        ("PassportElementErrorTranslationFiles", "get_passport_element_error_source"),
        ("PassportElementErrorUnspecified", "get_passport_element_error_source"),
    ];
    const DECODER_ONLY: &[&str] = &["ReplyParameters", "KeyboardButton", "LabeledPrice"];
    let mut serializers_by_stripped: BTreeMap<String, &Value> = BTreeMap::new();
    for ser in arr(&observed, "serializers") {
        let class = s(ser, "class");
        let obj_name = class.strip_prefix("Json").unwrap_or(&class).to_string();
        serializers_by_stripped.insert(norm_name(&obj_name), ser);
    }
    let lookup_serializer = |oname: &str| -> Option<&Value> {
        if let Some(ser) = serializers_by_stripped.get(&norm_name(oname)) {
            return Some(ser);
        }
        for (doc, alias) in ALIASES {
            if *doc == oname {
                if let Some(ser) = serializers_by_stripped.get(&norm_name(alias)) {
                    return Some(ser);
                }
            }
        }
        None
    };
    // Union bases: documented objects with kind=elements.
    let mut union_bases: Vec<String> = Vec::new();
    for o in arr(&documented, "objects") {
        let d = get(o, "data").cloned().unwrap_or(json!({}));
        if d.get("kind").and_then(|k| k.as_str()) == Some("elements") {
            union_bases.push(s(o, "name"));
        }
    }
    let find_decoder = |oname: &str| -> Option<String> {
        // Family rules verified in pinned source: BotCommandScope*
        // subtypes decode via get_bot_command_scope; InputMedia*
        // via get_input_media overloads.
        let family_helper = if oname.starts_with("BotCommandScope") {
            Some("get_bot_command_scope")
        } else if oname.starts_with("InputMedia") {
            Some("get_input_media")
        } else if oname.starts_with("InputRichBlock") {
            Some("get_input_page_block")
        } else if oname.starts_with("InputProfilePhoto") {
            Some("get_input_file")
        } else if oname.ends_with("MessageContent") {
            Some("get_input_message_content")
        } else {
            None
        };
        if let Some(helper) = family_helper {
            if arr(&observed, "helpers").iter().any(|h| s(h, "name") == helper) {
                return Some(helper.to_string());
            }
        }
        if let Some((_, helper)) = DECODER_MAP.iter().find(|(n, _)| *n == oname) {
            // Exact named decoder from pinned-source investigation.
            let exact = arr(&observed, "helpers").iter().any(|h| s(h, "name") == *helper);
            if exact {
                return Some(helper.to_string());
            }
        }
        let core = oname.strip_prefix("Input").unwrap_or(oname);
        let core_norm = norm_name(core);
        for h in arr(&observed, "helpers") {
            let hn = s(h, "name");
            if norm_name(&hn).contains(&core_norm) {
                return Some(hn);
            }
        }
        // Reverse containment: documented subtype names extend the
        // decoder family core (InputPaidMediaPhoto -> paid media).
        let mut best: Option<(usize, String)> = None;
        for h in arr(&observed, "helpers") {
            let hn = s(h, "name");
            let hn_norm = norm_name(&hn);
            let helper_core = hn_norm
                .strip_prefix("getinput")
                .or_else(|| hn_norm.strip_prefix("get"))
                .or_else(|| hn_norm.strip_prefix("check"))
                .unwrap_or(&hn_norm);
            if helper_core.len() >= 5 && core_norm.starts_with(helper_core) {
                let cand = (helper_core.len(), hn.clone());
                if best.as_ref().is_none_or(|(l, _)| cand.0 > *l) {
                    best = Some(cand);
                }
            }
        }
        best.map(|(_, n)| n)
    };
    let mut object_diffs: Vec<Value> = Vec::new();
    for o in arr(&documented, "objects") {
        let oname = s(o, "name");
        let data = get(o, "data").cloned().unwrap_or(json!({}));
        let dkind = data.get("kind").and_then(|k| k.as_str()).unwrap_or("").to_string();
        if dkind != "fields" {
            bump(&mut counts, "object-doc-object-no-field-list");
            object_diffs.push(json!({
                "object": oname,
                "status": "doc-object-no-field-list",
                "classification": "not-applicable",
                "detail": "documented object has no field list (elements/unknown union base); per-field comparison not applicable",
                "properties": {
                    "presence": {"verdict": "NotApplicable", "detail": "no documented field list"},
                    "serialization_condition": {"verdict": "NotApplicable", "detail": "no documented field list"},
                },
                "manual_classification": manual_class(&oname),
            }));
            continue;
        }
        // Documented field details: name -> (required, const, one_of strings)
        let mut doc_field_map: BTreeMap<String, (bool, Option<String>, Vec<String>)> = BTreeMap::new();
        for f in arr(&data, "fields") {
            let ft = f.get("type").cloned().unwrap_or(json!({}));
            let cval = ft.get("const").and_then(|v| v.as_str()).map(|x| x.to_string());
            let one_of: Vec<String> = arr(&ft, "one_of").iter().filter_map(|v| v.as_str().map(|x| x.to_string())).collect();
            doc_field_map.insert(s(f, "name"), (f.get("required").and_then(|v| v.as_bool()).unwrap_or(false), cval, one_of));
        }
        let ser = lookup_serializer(&oname);
        let is_input_side = oname.starts_with("Input")
            || DECODER_ONLY.contains(&oname.as_str())
            || DECODER_MAP.iter().any(|(n, _)| *n == oname)
            || oname.starts_with("BotCommandScope")
            || oname.starts_with("InlineQueryResult");
        if ser.is_none() && is_input_side {
            let decoder = find_decoder(&oname);
            bump(&mut counts, "object-input-only-decoder");
            object_diffs.push(json!({
                "object": oname,
                "status": "input-only-decoder",
                "classification": "input-only",
                "detail": format!("request-side object; decoded by C++ helper {} (no serializer by design)", decoder.as_deref().unwrap_or("(none matched)")),
                "decoder_helper": decoder,
                "properties": {
                    "presence": {"verdict": "Unknown", "detail": "decoder-side object; serializer presence not applicable"},
                    "serialization_condition": {"verdict": "NotApplicable", "detail": "input-side object"},
                },
                "manual_classification": manual_class(&oname),
            }));
            continue;
        }
        match ser {
            Some(ser) => {
                bump(&mut counts, "object-serializer-found");
                let mut ser_field_map: BTreeMap<String, &Value> = BTreeMap::new();
                for f in arr(ser, "fields") {
                    ser_field_map.entry(s(f, "key")).or_insert(f);
                }
                let ser_keys: BTreeSet<String> = ser_field_map.keys().cloned().collect();
                let doc_set: BTreeSet<String> = doc_field_map.keys().cloned().collect();
                // Const sub-check on fields present on both sides.
                for fname in doc_set.intersection(&ser_keys) {
                    let (_, doc_const, doc_one_of) = doc_field_map.get(fname).unwrap();
                    let obs_const = ser_field_map[fname].get("const_value").and_then(|v| v.as_str()).map(|x| x.to_string());
                    let const_verdict = match (&doc_const, &obs_const) {
                        (Some(dc), Some(oc)) => {
                            let oc_parts: Vec<&str> = oc.split('|').collect();
                            if oc_parts.iter().all(|p| p == dc) { "Equal" } else { "Different" }
                        }
                        (Some(_), None) => "Unknown",
                        (None, Some(oc)) => {
                            if doc_one_of.is_empty() {
                                "Unknown"
                            } else if oc.split('|').all(|p| doc_one_of.iter().any(|d| d == p)) {
                                "Equal"
                            } else {
                                "Different"
                            }
                        }
                        (None, None) => "NotApplicable",
                    };
                    if const_verdict == "Different" {
                        object_diffs.push(json!({
                            "object": oname, "field": fname,
                            "status": "const-mismatch",
                            "classification": "value-mismatch",
                            "detail": format!("documented const/one_of {:?} vs serializer const {:?}", doc_const.as_deref().map(|x| x.to_string()).or_else(|| if doc_one_of.is_empty() { None } else { Some(doc_one_of.join("|")) }), obs_const),
                            "properties": {
                                "presence": {"verdict": "Equal", "detail": "field present on both sides"},
                                "serialization_condition": {"verdict": "Unknown", "detail": "see serializer conditions"},
                                "const_value": {"verdict": "Different", "detail": "documented and observed constants disagree"},
                            },
                            "manual_classification": manual_class(&format!("{oname}|{fname}")),
                        }));
                        bump(&mut counts, "object-const-mismatch");
                    }
                }
                for f in doc_set.difference(&ser_keys) {
                    let (doc_req, doc_const, _) = doc_field_map.get(f).unwrap();
                    object_diffs.push(json!({
                        "object": oname, "field": f,
                        "status": "doc-field-not-in-serializer",
                        "classification": "insufficient-evidence",
                        "detail": "documented field not written by matching Json* serializer (may be inherited/generic/delegated)",
                        "properties": {
                            "presence": {"verdict": "Unknown", "detail": "serializer walk found no write (nested/delegated writes may exist)"},
                            "serialization_condition": {"verdict": "Unknown", "detail": format!("documented required={doc_req}")},
                            "const_value": {"verdict": if doc_const.is_some() { "Unknown" } else { "NotApplicable" }, "detail": "documented const present but field not observed in serializer"},
                        },
                        "manual_classification": manual_class(&format!("{oname}|{f}")),
                    }));
                    bump(&mut counts, "object-doc-field-missing-in-serializer");
                }
                for f in ser_keys.difference(&doc_set) {
                    object_diffs.push(json!({
                        "object": oname, "field": f,
                        "status": "serializer-field-not-documented",
                        "classification": "undocumented-behavior-or-doc-gap",
                        "detail": "serializer writes a field absent from documented object fields",
                        "properties": {
                            "presence": {"verdict": "Different", "detail": "serializer writes undocumented field"},
                            "serialization_condition": {"verdict": "Unknown", "detail": "see serializer conditions"},
                            "const_value": {"verdict": "Unknown", "detail": "undocumented field"},
                        },
                        "manual_classification": manual_class(&format!("{oname}|{f}")),
                    }));
                    bump(&mut counts, "object-serializer-field-undocumented");
                }
            }
            None => {
                // Explicit subtype->base-serializer mapping first
                // (discriminator cases verified in pinned source).
                let explicit_base = SUBTYPE_BASE.iter().find(|(n, _, _)| *n == oname);
                if let Some((_, base_ser_name, discr)) = explicit_base {
                    if let Some(base_ser) = serializers_by_stripped.get(&norm_name(base_ser_name)) {
                        bump(&mut counts, "object-union-subtype-via-base");
                        object_diffs.push(json!({
                            "object": oname,
                            "status": "union-subtype-via-base-serializer",
                            "classification": "insufficient-evidence",
                            "detail": format!("union subtype serialized by {} base serializer with discriminator {:?} (Client.cpp switch case)", s(base_ser, "class"), discr),
                            "base_object": base_ser_name,
                            "discriminator": discr,
                            "properties": {
                                "presence": {"verdict": "Unknown", "detail": "variant fields are a subset of base serializer writes"},
                                "serialization_condition": {"verdict": "Unknown", "detail": "discriminator case conditions not extracted per variant"},
                            },
                            "manual_classification": manual_class(&oname),
                        }));
                        continue;
                    }
                }
                // Union subtype of a matched base?
                let base = union_bases.iter().find(|b| {
                    oname.starts_with(b.as_str()) && **b != oname && lookup_serializer(b).is_some()
                });
                if let Some(base_name) = base {
                    let base_ser = lookup_serializer(base_name).unwrap();
                    bump(&mut counts, "object-union-subtype-via-base");
                    object_diffs.push(json!({
                        "object": oname,
                        "status": "union-subtype-via-base-serializer",
                        "classification": "insufficient-evidence",
                        "detail": format!("union subtype of {base_name}; base serializer {} writes discriminator cases (per-variant field mapping not yet extracted)", s(base_ser, "class")),
                        "base_object": base_name,
                        "properties": {
                            "presence": {"verdict": "Unknown", "detail": "variant fields are a subset of base serializer writes"},
                            "serialization_condition": {"verdict": "Unknown", "detail": "discriminator case conditions not extracted per variant"},
                        },
                        "manual_classification": manual_class(&oname),
                    }));
                } else {
                    bump(&mut counts, "object-no-serializer");
                    object_diffs.push(json!({
                        "object": oname,
                        "status": "no-cpp-serializer-found",
                        "classification": "insufficient-evidence",
                        "detail": "no Json* serializer class matched this documented object; serialization may be generic/delegated to TDLib JSON",
                        "manual_classification": manual_class(&oname),
                        "properties": {
                            "presence": {"verdict": "Unknown", "detail": "no matching serializer observed"},
                            "serialization_condition": {"verdict": "Unknown", "detail": "no matching serializer observed"},
                        },
                    }));
                }
            }
        }
    }

    let report = json!({
        "documented_source": documented_path,
        "observed_source": observed_path,
        "counts": counts,
        "counts_v2": counts_v2,
        "method_assessments": method_assessments,
        "method_arg_diffs": diffs,
        "object_diffs": object_diffs,
    });
    std::fs::write(&out_json, serde_json::to_string_pretty(&report).unwrap())
        .expect("write diff json");

    // Markdown summary (full detail lives in the JSON).
    let mut md = String::new();
    md.push_str("# C++ semantic diff (documented IR vs observed IR)\n\n");
    md.push_str(&format!("Full machine-readable diff: `{out_json}` (no truncation).\n\n"));
    md.push_str("## Counts\n\n| Status | Count |\n|---|---|\n");
    for (k, v) in &counts {
        md.push_str(&format!("| {k} | {v} |\n"));
    }
    md.push_str("\n## Method / arg discrepancies\n\n");
    for d in &diffs {
        if d["status"] != "agree" {
            md.push_str(&format!(
                "- `{}` field `{}`: {} — {} ({})\n",
                d["method"].as_str().unwrap_or("?"),
                d.get("field").and_then(|v| v.as_str()).unwrap_or("-"),
                d["status"],
                d.get("detail").and_then(|v| v.as_str()).unwrap_or(""),
                d.get("classification").and_then(|v| v.as_str()).unwrap_or("?")
            ));
        }
    }
    md.push_str("\n## Object discrepancies\n\n");
    for d in &object_diffs {
        md.push_str(&format!(
            "- `{}` {}: {} ({})\n",
            d["object"],
            d.get("field").and_then(|v| v.as_str()).unwrap_or("-"),
            d["status"],
            d.get("classification").and_then(|v| v.as_str()).unwrap_or("?")
        ));
    }
    std::fs::write(&out_md, md).expect("write diff md");
    println!("diff written: {} ({} status kinds)", out_json, counts.len());
    for (k, v) in &counts {
        println!("  {k}: {v}");
    }
}

fn helper_family(helper: &str) -> Option<&'static str> {
    match helper {
        "get_integer_arg" | "get_message_id" | "get_message_ids" | "get_user_id"
        | "get_user_ids" | "get_forum_topic_id" => Some("integer"),
        "get_required_string_arg" | "get_inline_message_id" => Some("string"),
        "to_bool" => Some("bool"),
        "get_strings" => Some("array"),
        _ => None,
    }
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

/// Typed evidence attached to every property verdict (Stage 1.2):
/// {rule, class: proven|heuristic|unknown, refs}. Invariant:
/// Equal/Different/NotApplicable require class=proven;
/// Unknown requires class!=proven. An independent checker binary
/// (check_evidence) re-validates this and resolves refs against
/// the diff's own reads and the observed IR attestation.
fn ev(rule: &str, class: &str, refs: Vec<String>) -> Value {
    json!({"rule": rule, "class": class, "refs": refs})
}

/// Per-property verdicts for one arg. `reads` = ALL observed reads
/// (direct + downstream). No property is Equal without evidence.
fn arg_properties(
    da: Option<&Value>,
    reads: &[&Value],
    helper_kind: &BTreeMap<String, String>,
    dep_notes: &[String],
    td_rejects: &[String],
    td_amount_rejects: &[String],
    traversal_complete: bool,
    method_complete: bool,
) -> (Value, String) {
    let mut props = serde_json::Map::new();
    let mut put = |props: &mut serde_json::Map<String, Value>, name: &str, verdict: &str, detail: String, evidence: Value| {
        let class = evidence.get("class").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            (verdict == "Unknown") == (class != "proven"),
            "evidence class invariant violated: {name} verdict={verdict} class={class}"
        );
        props.insert(name.to_string(), json!({"verdict": verdict, "detail": detail, "evidence": evidence}));
    };
    let read_ref = |r: &Value| -> String {
        let h = s(r, "helper");
        match r.get("line").and_then(|v| v.as_u64()) {
            Some(ln) => format!("read:{h}@{ln}"),
            None => format!("read:{h}"),
        }
    };
    let refs_where = |pred: &dyn Fn(&Value) -> bool| -> Vec<String> {
        reads.iter().filter(|r| pred(r)).map(|r| read_ref(r)).collect()
    };
    let all_read_refs: Vec<String> = reads.iter().map(|r| read_ref(r)).collect();
    let attestation_refs: Vec<String> = if traversal_complete {
        vec!["attestation:closed".to_string()]
    } else {
        vec!["attestation:incomplete".to_string()]
    };
    let doc_present = da.is_some();
    // presence: direct reads prove presence; downstream-only reads
    // are shared-delegate attributions (weaker evidence).
    let has_direct = reads.iter().any(|r| s(r, "via").is_empty());
    if doc_present && has_direct {
        put(&mut props, "presence", "Equal", "documented and directly observed".into(), ev("presence.direct", "proven", refs_where(&|r| s(r, "via").is_empty())));
    } else if doc_present && !reads.is_empty() {
        put(&mut props, "presence", "Unknown", "documented; observed only via downstream delegates (shared-parser attribution)".into(), ev("presence.downstream-only", "unknown", all_read_refs.clone()));
    } else if doc_present {
        put(&mut props, "presence", "Unknown", "documented; no observed read (absence of evidence is not evidence of absence)".into(), ev("presence.absent", "unknown", vec![]));
    } else {
        if has_direct {
            put(&mut props, "presence", "Different", "observed in C++ but not documented".into(), ev("presence.undocumented", "proven", refs_where(&|r| s(r, "via").is_empty())));
        } else {
            // Downstream-only attribution cannot prove an
            // undocumented presence either (mirrors the
            // documented-arg side: Unknown).
            put(&mut props, "presence", "Unknown", "observed only via downstream delegates; undocumented presence unproven".into(), ev("presence.undocumented-downstream", "unknown", all_read_refs.clone()));
        }
    }
    if !doc_present {
        for extra in ["required", "type", "default", "bounds", "string_bounds", "sentinel", "operational", "serialization_condition"] {
            put(&mut props, extra, "NotApplicable", "no documented arg".into(), ev("na.no-documented-arg", "proven", vec![]));
        }
        put(&mut props, "dependencies", if dep_notes.is_empty() { "Unknown" } else { "Unknown" }, if dep_notes.is_empty() { "no inter-field dependency observed by pattern scan (absence unproven)".to_string() } else { dep_notes.join("; ") }, if dep_notes.is_empty() { ev("deps.none-unevidenced", "unknown", vec![]) } else { ev("deps.present", "unknown", dep_notes.iter().map(|n| format!("dep:{n}")).collect()) });
        let obj = Value::Object(props);
        let verdicts: Vec<&str> = obj
            .as_object()
            .unwrap()
            .values()
            .filter_map(|v| v.get("verdict").and_then(|x| x.as_str()))
            .collect();
        let overall = verdict3(
            verdicts.contains(&"Different"),
            verdicts.contains(&"Unknown"),
        )
        .to_string();
        return (obj, overall);
    }
    let d = da.unwrap();
    let doc_required = d.get("required").and_then(|v| v.as_bool()).unwrap_or(false);
    let dtype = d.get("type").cloned().unwrap_or(json!({}));
    let dkind = dtype.get("kind").and_then(|k| k.as_str()).unwrap_or("?").to_string();
    let kinds: Vec<String> = reads
        .iter()
        .map(|r| helper_kind.get(&s(r, "helper")).cloned().unwrap_or_default())
        .collect();
    let helpers: Vec<String> = reads.iter().map(|r| s(r, "helper")).collect();
    let any_reject = kinds.iter().any(|k| k == "reject" || k == "reject-if-empty");
    let all_lenient = !reads.is_empty()
        && kinds.iter().all(|k| matches!(k.as_str(), "clamp" | "default-if-empty" | "coerce-bool"));
    // required
    let any_strong_reject = helpers.iter().any(|h| h == "get_required_string_arg");
    if doc_required {
        if any_strong_reject {
            put(&mut props, "required", "Equal", format!("strong reject-if-absent read present: {:?}", helpers), ev("required.strong-reject", "proven", refs_where(&|r| s(r, "helper") == "get_required_string_arg")));
        } else if any_reject {
            put(&mut props, "required", "Unknown", format!("reject-kind reads present but none is the strong get_required_string_arg form: {:?}", helpers), ev("required.reject-kind", "unknown", refs_where(&|r| matches!(helper_kind.get(&s(r, "helper")).map(|k| k.as_str()), Some("reject") | Some("reject-if-empty")))));
        } else if all_lenient {
            // Lenient-only reads do not prove divergence: the
            // defaulted value may still be rejected downstream
            // (manual layer: 16/32 such entries are
            // insufficient-evidence). Heuristic Unknown.
            put(&mut props, "required", "Unknown", format!("only lenient reads {:?}; absent arg is defaulted/coerced server-side (downstream rejection unevidenced)", helpers), ev("required.lenient-only", "heuristic", all_read_refs.clone()));
        } else {
            put(&mut props, "required", "Unknown", format!("no rejecting read among {:?}; validation may occur downstream (unevidenced here)", helpers), ev("required.no-reject-read", "unknown", all_read_refs.clone()));
        }
    } else {
        if any_reject {
            put(&mut props, "required", "Unknown", format!("mixed reads {:?}; rejecting reads may be conditional", helpers), ev("required.mixed", "unknown", all_read_refs.clone()));
        } else if reads.is_empty() {
            // Absence of evidence is not evidence of absence:
            // with no observed read we cannot claim the arg
            // is accepted without rejection downstream.
            put(&mut props, "required", "Unknown", "no observed read; downstream validation unevidenced".into(), ev("required.no-read", "unknown", vec![]));
        } else if !traversal_complete {
            put(&mut props, "required", "Unknown", "extractor traversal incomplete (budget/pin diagnostics); absence of rejecting read is not proof".into(), ev("required.incomplete-traversal", "unknown", attestation_refs.clone()));
        } else if method_complete {
            // Per-method closure attestation (handler dump ok,
            // all transitive delegates resolved): absence of a
            // rejecting read is proven for this method.
            put(&mut props, "required", "Equal", "no rejecting read observed in complete per-method closure".into(), ev("required.complete-absence", "proven", { let mut v = vec!["attestation:method-closed".to_string()]; v.extend(all_read_refs.iter().cloned()); v }));
        } else {
            // Global attestation is not per-method closure proof:
            // absence claims stay heuristic Unknown.
            put(&mut props, "required", "Unknown", "no rejecting read observed; global attestation only (per-method closure unproven)".into(), ev("required.complete-absence", "heuristic", { let mut v = attestation_refs.clone(); v.extend(all_read_refs.iter().cloned()); v }));
        }
    }
    // type
    {
        let fams: Vec<Option<&str>> = helpers.iter().map(|h| helper_family(h)).collect();
        let mut verdict = "Unknown";
        let mut detail = format!("helper families {:?} vs documented kind {}", fams, dkind);
        // The helper-family name table is heuristic in BOTH
        // directions: matching families do not prove the type
        // (get_required_string_arg is a wire fetch feeding
        // downstream parsers), and mismatching/conflicting
        // families do not prove a mismatch either (dual reads
        // via shared delegates are a normal superset pattern).
        // All family-table outcomes are Unknown until typed
        // evidence exists.
        if fams.iter().any(|f| f.is_some()) {
            verdict = "Unknown";
            detail = format!("heuristic helper-family evidence {:?} vs documented {} (typed evidence pending)", fams, dkind);
        }
        put(&mut props, "type", verdict, detail, if fams.iter().any(|f| f.is_some()) { ev("type.heuristic-family", "heuristic", all_read_refs.clone()) } else { ev("type.no-family", "unknown", all_read_refs.clone()) });
    }
    // default (integer/bool/string)
    {
        let ddefault = dtype.get("default").cloned().unwrap_or(Value::Null);
        let mut verdict = "NotApplicable";
        let mut detail = "no documented default property for this kind".to_string();
        if dkind == "integer" {
            let mut cpp_defaults: Vec<Option<i64>> = Vec::new();
            for r in reads {
                if s(r, "helper") == "get_integer_arg" {
                    let a = arr(r, "args");
                    if a.len() > 2 {
                        cpp_defaults.push(observed_int(&s(&a[2], "" ).to_string()).or_else(|| a[2].as_str().and_then(observed_int)));
                    }
                }
            }
            // args are strings in observed IR (reprs); re-read raw:
            let mut strs: Vec<String> = Vec::new();
            for r in reads {
                if s(r, "helper") == "get_integer_arg" {
                    let a = arr(r, "args");
                    if a.len() > 2 {
                        if let Some(t) = a[2].as_str() { strs.push(t.to_string()); }
                    }
                }
            }
            let cpp_defaults: Vec<Option<i64>> = strs.iter().map(|t| observed_int(t)).collect();
            let doc_d = as_int(&ddefault);
            if doc_d.is_some() || !cpp_defaults.is_empty() {
                if doc_d.is_none() && !cpp_defaults.is_empty() {
                    verdict = "Unknown";
                    detail = format!("no documented default; C++ operational defaults {:?} (plausibility is not equality)", cpp_defaults);
                } else if cpp_defaults.iter().all(|c| *c == doc_d) && !cpp_defaults.is_empty() {
                    verdict = "Equal";
                    detail = format!("defaults match {:?}", doc_d);
                } else if cpp_defaults.iter().any(|c| c.is_none()) {
                    verdict = "Unknown";
                    detail = format!("documented default {:?}; unparseable C++ default operand(s) {:?}", doc_d, cpp_defaults);
                } else if cpp_defaults.iter().any(|c| *c != doc_d) {
                    verdict = "Different";
                    detail = format!("documented default {:?} vs C++ defaults {:?}", doc_d, cpp_defaults);
                } else {
                    verdict = "Unknown";
                    detail = "no integer-default read observed".into();
                }
            }
        } else if dkind == "bool" {
            let doc_d = ddefault.as_bool();
            let has_bool_read = helpers.iter().any(|h| h == "to_bool");
            if let Some(dd) = doc_d {
                if has_bool_read {
                    // to_bool coercion semantics are hardcoded
                    // from pinned source, not recorded evidence:
                    // heuristic outcome (Unknown) either way.
                    if dd { verdict = "Unknown"; detail = "documented default true; to_bool read observed (absent-value semantics heuristic)".into(); }
                    else { verdict = "Unknown"; detail = "documented default false matches to_bool(absent)=false heuristically".into(); }
                } else {
                    verdict = "Unknown";
                    detail = "no bool read observed".into();
                }
            }
        } else if dkind == "string" && !ddefault.is_null() {
            verdict = "Unknown";
            detail = format!("documented string default {:?}; extractor does not record string-literal defaults of downstream parsers", ddefault);
        }
        let default_ev = match verdict {
            "Equal" => ev("default.integer-match", "proven", all_read_refs.clone()),
            "Different" => ev("default.integer-mismatch", "proven", all_read_refs.clone()),
            "NotApplicable" => ev("default.na", "proven", vec![]),
            _ => ev(if dkind == "bool" && verdict == "Unknown" && dtype.get("default").and_then(|v| v.as_bool()).is_some() { "default.bool-to-bool" } else { "default.unevidenced" }, if dkind == "bool" { "heuristic" } else { "unknown" }, all_read_refs.clone()),
        };
        put(&mut props, "default", verdict, detail, default_ev);
    }
    // bounds (integer min/max, per-bound verdicts)
    {
        let dmin = as_int(&dtype.get("min").cloned().unwrap_or(Value::Null));
        let dmax = as_int(&dtype.get("max").cloned().unwrap_or(Value::Null));
        if dkind == "integer" {
            // Tri-state operands: unparseable refs (ref:...) must
            // not conflate with proven-unbounded (unbounded-*).
            #[derive(PartialEq, Clone, Copy, Debug)]
            enum Op { Finite(i64), Unbounded, Unknown }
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
            let mut pairs: Vec<(Op, Op)> = Vec::new();
            for r in reads {
                if s(r, "helper") == "get_integer_arg" {
                    let a = arr(r, "args");
                    if a.len() > 4 {
                        pairs.push((
                            a[3].as_str().map(|s| operand(s, "min")).unwrap_or(Op::Unknown),
                            a[4].as_str().map(|s| operand(s, "max")).unwrap_or(Op::Unknown),
                        ));
                    }
                }
            }
            let bound_verdict = |doc_b: Option<i64>, cpp_bs: Vec<Op>| -> (&'static str, String) {
                if cpp_bs.is_empty() {
                    return ("Unknown", "no clamp read observed".into());
                }
                if cpp_bs.iter().any(|b| *b == Op::Unknown) {
                    return ("Unknown", format!("unparseable clamp operand(s) in {:?}", cpp_bs.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()));
                }
                if doc_b.is_none() && cpp_bs.iter().all(|b| *b == Op::Unbounded) {
                    return ("NotApplicable", "neither side asserts a finite bound".into());
                }
                if doc_b.is_none() {
                    return ("Unknown", format!("undocumented finite C++ bound(s) {:?}; documented bound absent (may be stated only in description text)", cpp_bs.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()));
                }
                let doc = doc_b.unwrap();
                if cpp_bs.iter().all(|b| *b == Op::Finite(doc)) {
                    return ("Equal", format!("bound matches {:?}", doc_b));
                }
                if cpp_bs.iter().any(|b| *b == Op::Unbounded) && cpp_bs.iter().all(|b| *b == Op::Unbounded || *b == Op::Finite(doc)) {
                    return ("Different", format!("documented bound {:?} but some C++ reads are unbounded {:?}", doc_b, cpp_bs.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()));
                }
                ("Different", format!("documented bound {:?} vs C++ bounds {:?}", doc_b, cpp_bs.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()))
            };
            let mins: Vec<Op> = pairs.iter().map(|p| p.0).collect();
            let maxs: Vec<Op> = pairs.iter().map(|p| p.1).collect();
            let (vmin, dmin_detail) = bound_verdict(dmin, mins);
            let (vmax, dmax_detail) = bound_verdict(dmax, maxs);
            let overall_b = verdict3(vmin == "Different" || vmax == "Different", vmin == "Unknown" || vmax == "Unknown");
            let bounds_ev = if overall_b == "Unknown" {
                ev("bounds.unevidenced", "unknown", all_read_refs.clone())
            } else {
                ev("bounds.compared", "proven", refs_where(&|r| s(r, "helper") == "get_integer_arg"))
            };
            props.insert("bounds".to_string(), json!({
                "verdict": overall_b,
                "evidence": bounds_ev,
                "min": {"verdict": vmin, "doc": dmin, "detail": dmin_detail},
                "max": {"verdict": vmax, "doc": dmax, "detail": dmax_detail},
            }));
        } else {
            put(&mut props, "bounds", "NotApplicable", "non-integer kind".into(), ev("bounds.na-kind", "proven", vec![]));
        }
    }
    // string_bounds
    {
        let dminlen = dtype.get("min_len").and_then(|v| v.as_u64());
        let dmaxlen = dtype.get("max_len").and_then(|v| v.as_u64());
        if dkind == "string" && (dminlen.is_some() || dmaxlen.is_some()) {
            let strong_reject = helpers.iter().any(|h| h == "get_required_string_arg");
            if dminlen == Some(1) && strong_reject && dmaxlen.is_none() {
                put(&mut props, "string_bounds", "Equal", "min_len=1 operationally matches reject-if-empty read".into(), ev("string-bounds.reject-if-empty", "proven", refs_where(&|r| s(r, "helper") == "get_required_string_arg")));
            } else if dminlen == Some(0) && strong_reject {
                put(&mut props, "string_bounds", "Different", "documented min_len=0 (empty allowed) but strong reject-if-empty read rejects empty".into(), ev("string-bounds.reject-if-empty", "proven", refs_where(&|r| s(r, "helper") == "get_required_string_arg")));
            } else {
                put(&mut props, "string_bounds", "Unknown", format!("documented length bounds [{:?},{:?}]; extractor does not yet extract downstream length validation", dminlen, dmaxlen), ev("string-bounds.unevidenced", "unknown", all_read_refs.clone()));
            }
        } else {
            put(&mut props, "string_bounds", "NotApplicable", "no documented length bounds".into(), ev("string-bounds.na", "proven", vec![]));
        }
    }
    // sentinel
    {
        let one_of = arr(&dtype, "one_of");
        let ints: Vec<i64> = one_of.iter().filter_map(|v| as_int(v)).collect();
        if dkind == "integer" && ints.contains(&0) {
            // Only clamp-free parseable get_integer_arg defaults
            // count: clamp operands (a[3]/a[4]) change the absent
            // value, and default-if-empty kind is an empty-check
            // pattern, not a sentinel record.
            let mut sentinels: Vec<i64> = Vec::new();
            for r in reads {
                if s(r, "helper") == "get_integer_arg" {
                    let a = arr(r, "args");
                    if a.len() == 3 {
                        if let Some(t) = a[2].as_str() {
                            if let Some(v) = observed_int(t) {
                                sentinels.push(v);
                            }
                        }
                    }
                }
            }
            if !doc_required && !sentinels.is_empty() && sentinels.iter().all(|v| ints.contains(v)) {
                put(&mut props, "sentinel", "Equal", format!("absent converts to documented sentinel(s) {:?}", sentinels), ev("sentinel.convert-to-documented", "proven", all_read_refs.clone()));
            } else if !doc_required && !sentinels.is_empty() {
                put(&mut props, "sentinel", "Different", format!("absent converts to {:?} outside documented one_of {:?}", sentinels, ints), ev("sentinel.convert-outside", "proven", all_read_refs.clone()));
            } else {
                put(&mut props, "sentinel", "Unknown", "documented one_of contains 0; sentinel rejection downstream unevidenced".into(), ev("sentinel.unevidenced", "unknown", all_read_refs.clone()));
            }
        } else {
            put(&mut props, "sentinel", "NotApplicable", "no documented 0 sentinel".into(), ev("sentinel.na", "proven", vec![]));
        }
    }
    // operational semantics
    {
        let expected_reject = doc_required;
        // Bounded TDLib integration (ban class only): when
        // the method's tdlib_validation facts record literal
        // DialogParticipantManager rejects, dialog arguments
        // (chat_id/sender_chat_id) are proven validated
        // downstream (existence/type checks), crediting the
        // operational property. The `required` property is
        // NOT credited: tdlib rejects do not prove
        // presence-requiredness of the argument itself.
        let aname = s(d, "name");
        let td_dialog_validated = expected_reject
            && !td_rejects.is_empty()
            && matches!(aname.as_str(), "chat_id" | "sender_chat_id");
        // Amount validation via check_payment_amount deeper
        // hop (giftPremiumWithStars only, by construction of
        // td_amount_rejects at the callsite).
        let td_amount_validated = expected_reject
            && aname == "star_count"
            && !td_amount_rejects.is_empty();
        let verdict = if expected_reject {
            if any_reject {
                "Equal"
            } else if all_lenient {
                // Lenient-only reads: downstream validation of
                // the defaulted value is unevidenced here.
                "Unknown"
            } else if td_dialog_validated || td_amount_validated {
                "Equal"
            } else {
                "Unknown"
            }
        } else if any_reject && kinds.iter().all(|k| k == "reject" || k == "reject-if-empty") {
            // Rejecting reads may be conditional (manual layer:
            // all 35 such branch-A entries are
            // conditional-call-either-or): heuristic Unknown.
            "Unknown"
        } else if any_reject {
            "Unknown"
        } else if reads.is_empty() {
            // No observed read: absence of rejecting evidence
            // is not proof of acceptance (extractor traversal
            // completeness is diagnosed, not proven).
            "Unknown"
        } else if !traversal_complete {
            "Unknown"
        } else if method_complete {
            "Equal"
        } else {
            // Global attestation only - heuristic (see put below).
            "Unknown"
        };
        // TDLib reject messages are text-matched facts, not
        // dataflow proof of argument->dispatch->guard binding:
        // heuristic Unknown until provenance binding exists (S1.4).
        if td_amount_validated && verdict == "Equal" && !any_reject && !td_dialog_validated {
            put(&mut props, "operational", "Unknown", format!("expected_reject={} observed_kinds={:?}; tdlib check_payment_amount rejects prove downstream amount validation: {:?}", expected_reject, kinds, td_amount_rejects), ev("operational.tdlib-amount", "heuristic", td_amount_rejects.iter().map(|t| format!("tdlib:{t}")).collect()));
        } else if td_dialog_validated && verdict == "Equal" && !any_reject {
            put(&mut props, "operational", "Unknown", format!("expected_reject={} observed_kinds={:?}; tdlib rejects prove downstream dialog validation: {:?}", expected_reject, kinds, td_rejects), ev("operational.tdlib-dialog", "heuristic", td_rejects.iter().map(|t| format!("tdlib:{t}")).collect()));
        } else {
            let (op_rule, op_class, op_refs): (&str, &str, Vec<String>) = if verdict == "Equal" && expected_reject {
                ("operational.reject-present", "proven", refs_where(&|r| matches!(helper_kind.get(&s(r, "helper")).map(|k| k.as_str()), Some("reject") | Some("reject-if-empty"))))
            } else if verdict == "Equal" && !expected_reject {
                ("operational.complete-absence", "proven", { let mut v = vec!["attestation:method-closed".to_string()]; v.extend(all_read_refs.iter().cloned()); v })
            } else if verdict == "Unknown" && !expected_reject && !reads.is_empty() && traversal_complete && !any_reject {
                ("operational.complete-absence", "heuristic", { let mut v = attestation_refs.clone(); v.extend(all_read_refs.iter().cloned()); v })
            } else if verdict == "Unknown" && (all_lenient || (any_reject && !expected_reject)) {
                ("operational.contradiction", "heuristic", all_read_refs.clone())
            } else if verdict == "Different" {
                ("operational.contradiction", "heuristic", all_read_refs.clone())
            } else {
                ("operational.unevidenced", "unknown", all_read_refs.clone())
            };
            put(&mut props, "operational", verdict, format!("expected_reject={} observed_kinds={:?}", expected_reject, kinds), ev(op_rule, op_class, op_refs));
        }
    }
    put(&mut props, "serialization_condition", "NotApplicable", "argument-level property (see object entries)".into(), ev("sercond.arg-level", "proven", vec![]));
    // dependencies
    if dep_notes.is_empty() {
        put(&mut props, "dependencies", "Unknown", "no inter-field dependency observed by pattern scan (absence unproven)".into(), ev("deps.none-unevidenced", "unknown", vec![]));
    } else {
        put(&mut props, "dependencies", "Unknown", dep_notes.join("; "), ev("deps.present", "unknown", dep_notes.iter().map(|n| format!("dep:{n}")).collect()));
    }
    let obj = Value::Object(props);
    let verdicts: Vec<&str> = obj
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| v.get("verdict").and_then(|x| x.as_str()))
        .collect();
    let overall = verdict3(
        verdicts.contains(&"Different"),
        verdicts.contains(&"Unknown"),
    )
    .to_string();
    (obj, overall)
}


fn compare_arg(
    _fname: &str,
    da: Option<&Value>,
    oa_list: Option<&[&Value]>,
    helper_kind: &BTreeMap<String, String>,
) -> Value {
    // Empty read list is no evidence, never a panic (regression).
    let oa_list = oa_list.filter(|l| !l.is_empty());
    match (da, oa_list) {
        (Some(d), Some(list)) => {
            let doc_required = d.get("required").and_then(|v| v.as_bool()).unwrap_or(false);
            let dtype = d.get("type").cloned().unwrap_or(json!({}));
            let dkind = dtype.get("kind").and_then(|k| k.as_str()).unwrap_or("?").to_string();
            let ddefault = dtype.get("default").cloned().unwrap_or(Value::Null);
            let dmin = dtype.get("min").cloned().unwrap_or(Value::Null);
            let dmax = dtype.get("max").cloned().unwrap_or(Value::Null);
            // Use the first observed read for scalar comparison; all reads listed.
            let o = list[0];
            let helper = s(o, "helper");
            let hkind = helper_kind.get(&helper).cloned().unwrap_or_default();
            let oargs: Vec<String> = arr(o, "args")
                .iter()
                .map(|a| a.as_str().unwrap_or("").to_string())
                .collect();
            let mut notes: Vec<String> = Vec::new();
            let mut status = "agree";
            let mut classification = "agree";

            // Required semantics.
            let cpp_rejects_absent = hkind == "reject-if-empty" || hkind == "reject";
            if doc_required && !cpp_rejects_absent && !helper.starts_with("get_input") {
                status = "required-mismatch";
                classification = "doc-required-vs-cpp-optional-or-unobserved";
                notes.push(format!(
                    "documented required=true but C++ helper {helper} ({hkind}) does not reject absent"
                ));
            }
            if !doc_required && cpp_rejects_absent {
                // required-string helper on an optional documented arg:
                // handler may only call it conditionally; flag for manual review.
                status = "optional-vs-reject-helper";
                classification = "insufficient-evidence";
                notes.push(format!(
                    "documented required=false but C++ helper {helper} ({hkind}) rejects absent; may be conditional call"
                ));
            }
            // Integer default/clamp via get_integer_arg positional args:
            // [query, name, default, min, max]
            if helper == "get_integer_arg" && oargs.len() >= 5 {
                let cpp_default = observed_int(&oargs[2]);
                let cpp_min = observed_int(&oargs[3]);
                let cpp_max = observed_int(&oargs[4]);
                if let Some(dd) = as_int(&ddefault) {
                    if let Some(cd) = cpp_default {
                        if dd != cd && status == "agree" {
                            status = "default-mismatch";
                            classification = "value-mismatch";
                            notes.push(format!("documented default {dd} vs C++ default {cd}"));
                        }
                    }
                }
                let dmin_i = as_int(&dmin);
                let dmax_i = as_int(&dmax);
                if dmin_i.is_some() || dmax_i.is_some() {
                    if cpp_min != dmin_i || cpp_max != dmax_i {
                        if status == "agree" {
                            status = "range-mismatch";
                            classification = "value-mismatch";
                        }
                        notes.push(format!(
                            "documented range [{:?},{:?}] vs C++ clamp [{:?},{:?}]",
                            dmin_i, dmax_i, cpp_min, cpp_max
                        ));
                    }
                }
            }
            // Type family sanity.
            let cpp_family_ok = match (dkind.as_str(), helper.as_str()) {
                ("integer", "get_integer_arg") => true,
                ("string", "get_required_string_arg") => true,
                ("string", "direct-query-arg") => true,
                ("bool", _) => helper.contains("bool"),
                _ => !(helper == "get_integer_arg" && dkind == "string")
                    && !(helper == "get_required_string_arg" && dkind == "integer"),
            };
            if !cpp_family_ok && status == "agree" {
                status = "type-family-mismatch";
                classification = "value-mismatch";
                notes.push(format!("documented kind {dkind} vs C++ helper {helper}"));
            }
            json!({
                "field": _fname,
                "status": status,
                "classification": classification,
                "detail": notes.join("; "),
                "documented": {"required": doc_required, "kind": dkind, "default": ddefault, "min": dmin, "max": dmax},
                "observed": {"helper": helper, "helper_kind": hkind, "args": oargs, "reads": list.len()},
            })
        }
        (Some(_d), None) => json!({
            "field": _fname,
            "status": "doc-arg-not-observed-in-handler",
            "classification": "insufficient-evidence",
            "detail": "documented arg not read in handler body (may be read downstream via do_*/get_input_* delegation)",
        }),
        (None, Some(list)) => {
            let helpers: Vec<String> = list.iter().map(|o| s(o, "helper")).collect();
            json!({
                "field": _fname,
                "status": "cpp-only-arg",
                "classification": "legacy-or-undocumented",
                "detail": format!("C++ reads arg not in documented args (helpers: {})", helpers.join(",")),
                "observed_helpers": helpers,
            })
        }
        (None, None) => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Value, Value) {
        let documented = json!({
            "methods": [{
                "name": "getUpdates",
                "args": [
                    {"name": "offset", "required": false, "type": {"kind": "integer", "default": 0}},
                    {"name": "limit", "required": false, "type": {"kind": "integer", "default": 100, "min": 1, "max": 100}},
                    {"name": "chat_id", "required": true, "type": {"kind": "integer", "default": null}}
                ]
            }],
            "objects": [
                {"name": "User", "data": {"kind": "fields", "fields": [{"name": "id"}, {"name": "is_bot"}]}}
            ]
        });
        let observed = json!({
            "helpers": [{"name": "get_integer_arg", "kind": "clamp"}],
            "methods": [{
                "registered_name": "getupdates", "handler": "process_get_updates_query",
                "arg_reads": [
                    {"field": "offset", "helper": "get_integer_arg", "args": ["ref:query","str:offset","int:0","unbounded-min:int","unbounded-max:int"]},
                    {"field": "limit", "helper": "get_integer_arg", "args": ["ref:query","str:limit","int:100","int:1","int:100"]},
                    {"field": "legacy_x", "helper": "direct-query-arg", "args": ["str:legacy_x"]}
                ]
            }],
            "serializers": [{"class": "JsonUser", "fields": [{"key": "id"}, {"key": "is_bot"}, {"key": "extra"}]}]
        });
        (documented, observed)
    }

    #[test]
    fn synthetic_agree_and_cpp_only_arg_detected() {
        let (documented, observed) = fixture();
        let mut obs_by_name: BTreeMap<String, &Value> = BTreeMap::new();
        for m in arr(&observed, "methods") {
            obs_by_name.insert(norm_name(&s(m, "registered_name")), m);
        }
        let d = &documented["methods"][0];
        let o = obs_by_name.get("getupdates").unwrap();
        let mut obs_args: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
        for a in arr(o, "arg_reads") {
            obs_args.entry(s(a, "field")).or_default().push(a);
        }
        let hk: BTreeMap<String, String> =
            arr(&observed, "helpers").iter().map(|h| (s(h, "name"), s(h, "kind"))).collect();
        let limit = compare_arg("limit", Some(&d["args"][1]), obs_args.get("limit").map(|v| v.as_slice()), &hk);
        assert_eq!(limit["status"], "agree");
        let legacy = compare_arg("legacy_x", None, obs_args.get("legacy_x").map(|v| v.as_slice()), &hk);
        assert_eq!(legacy["status"], "cpp-only-arg");
        let missing = compare_arg("chat_id", Some(&d["args"][2]), None, &hk);
        assert_eq!(missing["status"], "doc-arg-not-observed-in-handler");
    }

    #[test]
    fn sig_family_is_token_aware() {
        assert_eq!(sig_family("const Query *"), "query");
        assert_eq!(sig_family("PromisedQueryPtr &"), "query");
        assert_eq!(sig_family("td::JsonObject"), "jsonobject");
        assert_eq!(
            sig_family("td::vector<object_ptr<td_api::InputInlineQueryResult>>"),
            "td::vector<object_ptr<td_api::inputinlinequeryresult>>",
            "substring lookalikes must not claim query family"
        );
        assert_eq!(sig_family("PromisedQueryPtrFoo &"), "promisedqueryptrfoo &");
        assert_eq!(sig_family("MyJsonObjectWrapper"), "myjsonobjectwrapper");
    }

    #[test]
    fn empty_read_list_degrades_without_panic() {
        let (documented, _observed) = fixture();
        let hk: BTreeMap<String, String> = BTreeMap::new();
        let e = compare_arg("limit", Some(&documented["methods"][0]["args"][1]), Some(&[]), &hk);
        assert_eq!(e["status"], "doc-arg-not-observed-in-handler");
    }

    #[test]
    fn multi_read_first_wins_legacy_but_properties_catch_inconsistency() {
        let (documented, observed) = fixture();
        let hk: BTreeMap<String, String> =
            arr(&observed, "helpers").iter().map(|h| (s(h, "name"), s(h, "kind"))).collect();
        let d = &documented["methods"][0];
        let r1 = json!({"field":"limit","helper":"get_integer_arg","args":["ref:query","str:limit","int:100","int:1","int:100"]});
        let r2 = json!({"field":"limit","helper":"get_integer_arg","args":["ref:query","str:limit","int:20","int:1","int:100"]});
        let e = compare_arg("limit", Some(&d["args"][1]), Some(&[&r1, &r2]), &hk);
        assert_eq!(e["status"], "agree", "legacy scalar compare uses first read: {e}");
        let (_props, overall) = arg_properties(Some(&d["args"][1]), &[&r1, &r2], &hk, &[], &[], &[], true, false);
        assert_eq!(overall, "Different", "v2 properties must catch inconsistent defaults");
    }

    #[test]
    fn required_string_via_reject_helper_agrees() {
        let hk: BTreeMap<String, String> = BTreeMap::from([("get_required_string_arg".to_string(), "reject-if-empty".to_string())]);
        let darg = json!({"name":"caption","required":true,"type":{"kind":"string","default":null}});
        let oarg = json!({"field":"caption","helper":"get_required_string_arg","args":["ref:query","str:caption"]});
        let e = compare_arg("caption", Some(&darg), Some(&[&oarg]), &hk);
        assert_eq!(e["status"], "agree", "{e}");
        let (props, overall) = arg_properties(Some(&darg), &[&oarg], &hk, &[], &[], &[], true, false);
        assert_eq!(props["required"]["verdict"], "Equal");
        // Stage 1.2: helper-family type match is heuristic, so
        // overall is Unknown even though required is proven.
        assert_eq!(props["type"]["verdict"], "Unknown");
        assert_eq!(overall, "Unknown");
    }

    #[test]
    fn undocumented_downstream_only_presence_is_unknown_not_different() {
        let hk: BTreeMap<String, String> = BTreeMap::new();
        let read = json!({"field":"ghost","helper":"get_integer_arg","args":["ref:query","str:ghost"],"line":5,"via":"do_send_message"});
        let (props, _) = arg_properties(None, &[&read], &hk, &[], &[], &[], true, false);
        assert_eq!(props["presence"]["verdict"], "Unknown", "{props}");
        assert_eq!(props["presence"]["evidence"]["rule"], "presence.undocumented-downstream");
    }

    #[test]
    fn incomplete_traversal_blocks_negative_equal() {
        // Non-required arg with reads but incomplete traversal:
        // absence of rejecting reads is not proof of acceptance.
        let hk: BTreeMap<String, String> = BTreeMap::new();
        let darg = json!({"name":"mode_flag","required":false,"type":{"kind":"bool"}});
        let read = json!({"field":"mode_flag","helper":"direct-query-arg","args":["ref:query","str:mode_flag"]});
        let (props, _o) = arg_properties(Some(&darg), &[&read], &hk, &[], &[], &[], false, false);
        assert_eq!(props["required"]["verdict"], "Unknown", "{props}");
        assert_eq!(props["operational"]["verdict"], "Unknown", "{props}");
        let (props2, _o2) = arg_properties(Some(&darg), &[&read], &hk, &[], &[], &[], true, false);
        // Global attestation alone is heuristic (per-method
        // closure is Stage 1.3): complete-absence stays Unknown.
        assert_eq!(props2["required"]["verdict"], "Unknown", "{props2}");
        assert_eq!(props2["required"]["evidence"]["class"], "heuristic", "{props2}");
        assert_eq!(props2["operational"]["verdict"], "Unknown", "{props2}");
        // Per-method closure attested: complete-absence proven.
        let (props3, _o3) = arg_properties(Some(&darg), &[&read], &hk, &[], &[], &[], true, true);
        assert_eq!(props3["required"]["verdict"], "Equal", "{props3}");
        assert_eq!(props3["required"]["evidence"]["class"], "proven", "{props3}");
        assert_eq!(props3["operational"]["verdict"], "Equal", "{props3}");
    }

    #[test]
    fn tdlib_dialog_rejects_credit_operational_not_required() {
        // Ban-class integration: tdlib DialogParticipantManager
        // rejects are text-matched facts, not dataflow proof of
        // argument->dispatch->guard binding: heuristic Unknown
        // for operational (S1.4 pending), and never required.
        let hk: BTreeMap<String, String> = BTreeMap::new();
        let td = vec!["Chat not found".to_string(), "Can't ban members in private chats".to_string()];
        let read = json!({"field":"chat_id","helper":"direct-query-arg","args":["ref:query","str:chat_id"]});
        let darg = json!({"name":"chat_id","required":true,"type":{"kind":"or","items":[{"kind":"integer"},{"kind":"string"}]}});
        let (props, _overall) = arg_properties(Some(&darg), &[&read], &hk, &[], &td, &[], true, false);
        assert_eq!(props["operational"]["verdict"], "Unknown", "{props}");
        assert_eq!(props["operational"]["evidence"]["class"], "heuristic", "{props}");
        assert_eq!(props["required"]["verdict"], "Unknown", "tdlib rejects do not prove strong-form requiredness: {props}");
        let darg2 = json!({"name":"user_id","required":true,"type":{"kind":"integer"}});
        let read2 = json!({"field":"user_id","helper":"direct-query-arg","args":["ref:query","str:user_id"]});
        let (props2, _o2) = arg_properties(Some(&darg2), &[&read2], &hk, &[], &td, &[], true, false);
        assert_eq!(props2["operational"]["verdict"], "Unknown", "non-dialog arg not credited: {props2}");
        // No td rejects: operational stays Unknown for chat_id.
        let (props3, _o3) = arg_properties(Some(&darg), &[&read], &hk, &[], &[], &[], true, false);
        assert_eq!(props3["operational"]["verdict"], "Unknown", "{props3}");
        // Amount validation: star_count credited only via
        // check_payment_amount deeper-hop rejects.
        let darg3 = json!({"name":"star_count","required":true,"type":{"kind":"integer"}});
        let read3 = json!({"field":"star_count","helper":"direct-query-arg","args":["ref:query","str:star_count"]});
        let amt = vec!["Invalid amount of the currency specified".to_string()];
        let (props4, _o4) = arg_properties(Some(&darg3), &[&read3], &hk, &[], &[], &amt, true, false);
        assert_eq!(props4["operational"]["verdict"], "Unknown", "amount rejects are heuristic until dataflow-bound: {props4}");
        assert_eq!(props4["required"]["verdict"], "Unknown", "required still not credited: {props4}");
        let (props5, _o5) = arg_properties(Some(&darg3), &[&read3], &hk, &[], &[], &[], true, false);
        assert_eq!(props5["operational"]["verdict"], "Unknown", "no amount rejects: {props5}");
    }

    #[test]
    fn downstream_only_read_is_unknown_presence_not_equal() {
        let hk: BTreeMap<String, String> = BTreeMap::from([("get_integer_arg".to_string(), "clamp".to_string())]);
        let darg = json!({"name":"limit","required":false,"type":{"kind":"integer","default":100,"min":1,"max":100}});
        let oarg = json!({"field":"limit","helper":"get_integer_arg","args":["ref:query","str:limit","int:100","int:1","int:100"],"via":"do_x","line":42});
        let (props, overall) = arg_properties(Some(&darg), &[&oarg], &hk, &[], &[], &[], true, false);
        assert_eq!(props["presence"]["verdict"], "Unknown", "{props}");
        assert_eq!(overall, "Unknown", "{props}");
    }

    #[test]
    fn synthetic_default_and_range_mutations_detected() {
        let (documented, observed) = fixture();
        let hk: BTreeMap<String, String> =
            arr(&observed, "helpers").iter().map(|h| (s(h, "name"), s(h, "kind"))).collect();
        let d = &documented["methods"][0];
        // Mutate documented limit default 100 -> 50 in the doc copy.
        let mut doc2 = documented.clone();
        doc2["methods"][0]["args"][1]["type"]["default"] = json!(50);
        let oarg = json!({"field":"limit","helper":"get_integer_arg","args":["ref:query","str:limit","int:100","int:1","int:100"]});
        let e = compare_arg("limit", Some(&doc2["methods"][0]["args"][1]), Some(&[&oarg]), &hk);
        assert_eq!(e["status"], "default-mismatch", "{e}");
        // Mutate observed clamp max 100 -> 999.
        let oarg2 = json!({"field":"limit","helper":"get_integer_arg","args":["ref:query","str:limit","int:100","int:1","int:999"]});
        let e2 = compare_arg("limit", Some(&d["args"][1]), Some(&[&oarg2]), &hk);
        assert_eq!(e2["status"], "range-mismatch", "{e2}");
        assert_eq!(norm_name("getUpdates"), norm_name("getupdates"));
        assert_eq!(observed_int("50/*LONG_POLL_MAX_TIMEOUT*/"), Some(50));
        assert_eq!(observed_int("unbounded-min"), None);
        // Strict unbounded parsing: only direction-shaped integral
        // suffixes are proven-unbounded; everything else is not.
        assert_eq!(unbounded_dir("unbounded-min:int"), Some("min"));
        assert_eq!(unbounded_dir("unbounded-max:long"), Some("max"));
        assert_eq!(unbounded_dir("unbounded-min:td::int32"), Some("min"));
        assert_eq!(unbounded_dir("unbounded-min"), None, "bare legacy form is not proven-unbounded");
        assert_eq!(unbounded_dir("unbounded-min:double"), None, "floating suffix is not unbounded");
        assert_eq!(unbounded_dir("unbounded-zzz:int"), None);
        assert_eq!(unbounded_dir("unboundedXYZ"), None);
    }
    #[test]
    fn pool_candidate_overlap_rules() {
        let ctors = json!([
            {"name": "setBotUpdatesStatus", "fields": [{"name": "pending_update_count"}, {"name": "error_message"}]},
            {"name": "getThing", "fields": [{"name": "offset"}]}
        ]);
        let mut tl_by_name: BTreeMap<String, &Value> = BTreeMap::new();
        for c in ctors.as_array().unwrap() {
            tl_by_name.insert(norm_name(&s(c, "name")), c);
        }
        let d = json!({"args": [{"name": "offset"}, {"name": "limit"}]});
        // Downstream notification ctor with zero overlap: no candidate.
        let o1 = json!({"primary_request_types": [], "direct_request_types": [], "request_types": ["setBotUpdatesStatus", "error"]});
        assert!(!pool_has_candidate(&o1, &d, &tl_by_name), "zero-overlap downstream must not block NA");
        // Downstream ctor overlapping a documented arg: candidate.
        let o2 = json!({"primary_request_types": [], "direct_request_types": [], "request_types": ["getThing"]});
        assert!(pool_has_candidate(&o2, &d, &tl_by_name), "overlapping downstream ctor blocks NA");
        // Primary pool membership blocks regardless of overlap.
        let o3 = json!({"primary_request_types": ["setBotUpdatesStatus"], "direct_request_types": [], "request_types": []});
        assert!(pool_has_candidate(&o3, &d, &tl_by_name), "primary pool blocks NA");
        // Empty pools: no candidate.
        let o4 = json!({"primary_request_types": [], "direct_request_types": [], "request_types": []});
        assert!(!pool_has_candidate(&o4, &d, &tl_by_name));
    }

}
