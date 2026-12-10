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

/// Extract integer literal from documented default / observed arg repr.
fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(t) => t.parse::<i64>().ok(),
        _ => None,
    }
}

fn observed_int(repr: &str) -> Option<i64> {
    // reprs: "int:100", "50/*LONG_POLL_MAX_TIMEOUT*/", "unbounded-min/max"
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
    let manual: Value = manual_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}));

    let manual_class = |key: &str| -> Option<Value> { manual.get(key).cloned() };

    // Observed registrations by normalized name.
    let mut obs_by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for m in arr(&observed, "methods") {
        obs_by_name.insert(norm_name(&s(m, "registered_name")), m);
    }
    // Documented methods by normalized name.
    let mut doc_by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for m in arr(&documented, "methods") {
        doc_by_name.insert(norm_name(&s(m, "name")), m);
    }
    // Helper kinds from observed IR.
    let mut helper_kind: BTreeMap<String, String> = BTreeMap::new();
    for h in arr(&observed, "helpers") {
        helper_kind.insert(s(h, "name"), s(h, "kind"));
    }

    let mut diffs: Vec<Value> = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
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
                let mut obs_args: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
                for a in arr(o, "arg_reads") {
                    obs_args.entry(s(a, "field")).or_default().push(a);
                }
                let mut downstream_args: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
                for a in arr(o, "downstream_arg_reads") {
                    downstream_args.entry(s(a, "field")).or_default().push(a);
                }
                let mut doc_args: BTreeMap<String, &Value> = BTreeMap::new();
                for a in arr(d, "args") {
                    doc_args.insert(s(a, "name"), a);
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

    // Objects: documented objects vs Json* serializers.
    let mut serializers: BTreeMap<String, &Value> = BTreeMap::new();
    for ser in arr(&observed, "serializers") {
        let class = s(ser, "class");
        let obj_name = class.strip_prefix("Json").unwrap_or(&class).to_string();
        serializers.insert(norm_name(&obj_name), ser);
    }
    let mut object_diffs: Vec<Value> = Vec::new();
    for o in arr(&documented, "objects") {
        let oname = s(o, "name");
        let key = norm_name(&oname);
        let ser = serializers.get(&key);
        let data = get(o, "data").cloned().unwrap_or(json!({}));
        let doc_fields: Vec<String> = if data.get("kind").and_then(|k| k.as_str()) == Some("fields") {
            arr(&data, "fields").iter().map(|f| s(f, "name")).collect()
        } else {
            vec![]
        };
        match ser {
            Some(ser) => {
                bump(&mut counts, "object-serializer-found");
                let ser_keys: BTreeSet<String> =
                    arr(ser, "fields").iter().map(|f| s(f, "key")).collect();
                let doc_set: BTreeSet<String> = doc_fields.iter().cloned().collect();
                for f in doc_set.difference(&ser_keys) {
                    object_diffs.push(json!({
                        "object": oname, "field": f,
                        "status": "doc-field-not-in-serializer",
                        "classification": "insufficient-evidence",
                        "detail": "documented field not written by matching Json* serializer (may be inherited/generic/delegated)",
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
                        "manual_classification": manual_class(&format!("{oname}|{f}")),
                    }));
                    bump(&mut counts, "object-serializer-field-undocumented");
                }
            }
            None => {
                bump(&mut counts, "object-no-serializer");
                object_diffs.push(json!({
                    "object": oname,
                    "status": "no-cpp-serializer-found",
                    "classification": "insufficient-evidence",
                    "detail": "no Json* serializer class matched this documented object; serialization may be generic/delegated to TDLib JSON",
                    "manual_classification": manual_class(&oname),
                }));
            }
        }
    }

    let report = json!({
        "documented_source": documented_path,
        "observed_source": observed_path,
        "counts": counts,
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

fn compare_arg(
    _fname: &str,
    da: Option<&Value>,
    oa_list: Option<&[&Value]>,
    helper_kind: &BTreeMap<String, String>,
) -> Value {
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
                    {"field": "offset", "helper": "get_integer_arg", "args": ["ref:query","str:offset","int:0","unbounded-min","unbounded-max"]},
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
    }
}
