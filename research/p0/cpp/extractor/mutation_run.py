#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Implementation mutation runner for the C++ extractor crate.

Usage: python3 mutation_run.py <extractor-dir> <work-root>
Exit 0 iff baseline passes and every mutant is DETECTED by tests.
A mutant counts as detected only if it compiles and at least one
test fails; compile errors are reported separately (runner bug).

Mutants target walker/classifier/comparator logic verified by the
in-crate unit tests, the comparator binary test, and the real-Clang
specimen round-trip test.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

PROVIDER = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent
WORK = Path(sys.argv[2]) if len(sys.argv) > 2 else Path("/tmp/opencode/cpp-mutants")
WORK.mkdir(parents=True, exist_ok=True)

# (id, relpath, old, new, expected_replacements)
MUTANTS = [
    ("M1-clamp-classification-removed", "src/main.rs",
     'if patterns.contains(&"clamp".to_string()) {',
     'if false && patterns.contains(&"clamp".to_string()) {', 1),
    ("M2-reject-conjunct-dropped", "src/main.rs",
     'patterns.contains(&"status-error".to_string()) && patterns.contains(&"empty-check".to_string())',
     'patterns.contains(&"status-error".to_string())', 1),
    ("M3-ternary-const-removed", "src/main.rs",
     'if kind(cur) == "ConditionalOperator" {',
     'if false && kind(cur) == "ConditionalOperator" {', 1),
    ("M4-condition-stack-leak", "src/main.rs",
     'conds.pop();',
     'let _ = &conds;', 1),
    ("M5-line-offset-fallback-removed", "src/main.rs",
     'Some(offset_line(&self.line_starts, off))',
     'None', 1),
    ("M6-expansionloc-preference-removed", "src/main.rs",
     'deep_loc(range, true)',
     'deep_loc(range, false)', 1),
    ("M7-inventory-dedup-removed", "src/main.rs",
     'if seen.insert(m.clone()) {',
     'if seen.insert(m.clone()) || true {', 1),
    ("M8-downstream-fixpoint-disabled", "src/main.rs",
     'while !frontier.is_empty() && wave < 32 && fn_cache.len() < 800 {',
     'while false && !frontier.is_empty() && wave < 32 && fn_cache.len() < 800 {', 1),
    ("M9-negative-literal-sign-dropped", "src/main.rs",
     'if kind(a) == "UnaryOperator"',
     'if false && kind(a) == "UnaryOperator"', 1),
    ("M10-downstream-presence-equal", "src/bin/compare.rs",
     'put(&mut props, "presence", "Unknown", "documented; observed only via downstream delegates (shared-parser attribution)".into(), ev("presence.downstream-only", "unknown", all_read_refs.clone()));',
     'put(&mut props, "presence", "Equal", "documented; observed only via downstream delegates (shared-parser attribution)".into(), ev("presence.downstream-only", "proven", all_read_refs.clone()));', 1),
    ("M11-first-read-wins-inverted", "src/bin/compare.rs",
     'let o = list[0];',
     'let o = list[list.len() - 1];', 1),
    ("M12-reject-if-empty-not-required", "src/bin/compare.rs",
     'hkind == "reject-if-empty" || hkind == "reject"',
     'hkind == "reject"', 1),
    ("M13-downstream-fallback-removed", "src/bin/compare.rs",
     'let oa_list = obs_args.get(fname).or_else(|| downstream_args.get(fname));',
     'let oa_list = obs_args.get(fname);', 1),
    ("M14-nonquery-first-arg-accepted", "src/main.rs",
     'if helpers.contains_key(&resolved_helper) && first_is_query {',
     'if helpers.contains_key(&resolved_helper) {', 1),
    ("M15-scalar-bool-answer-evidence-dropped", "src/bin/compare.rs",
     '"bool" => answer_kinds.contains(&"true"),',
     '"bool" => false,', 1),
    ("M16-answer-kinds-scan-removed", "src/main.rs",
     'if callee_name(n).as_deref() != Some("answer_query") {',
     'if true || callee_name(n).as_deref() != Some("answer_query") {', 1),
    ("M17-dispatch-method-cmp-removed", "src/main.rs",
     'callee_name(x).as_deref() == Some("method")',
     'callee_name(x).as_deref() == Some("method_never")', 1),
    ("M19-json-store-delegates-dropped", "src/main.rs",
     'if c.starts_with("json_store_") && !out.contains(&c) {',
     'if c.starts_with("json_store_never_") && !out.contains(&c) {', 1),
    ("M20-variable-key-substitution-disabled", "src/main.rs",
     'if let Some(idx) = params.iter().position(|p| p == &rname) {',
     'if let Some(idx) = params.iter().position(|p| p == "never_param") {', 1),
    ("M23-primary-request-caller-disabled", "src/main.rs",
     '"send_request" | "do_send_request" | "do_send_message"',
     '"send_request_never" | "do_send_request" | "do_send_message"', 1),
    ("M24-gate-delegates-disabled", "src/main.rs",
     'const GATE_DELEGATES: &[&str] = &["check_chat", "check_chat_no_fail", "check_message", "check_messages", "check_remote_file_id", "check_business_connection"];',
     'const GATE_DELEGATES: &[&str] = &["check_chat_never", "check_chat_no_fail", "check_message", "check_messages", "check_remote_file_id", "check_business_connection"];', 1),
    ("M25-positional-trace-disabled", "src/main.rs",
     '                if let Some(f) = var_field.get(&rname) {\n                    // "" in var_field is an empty string literal\n                    // binding (arg("")), NOT ProvenIndependent:\n                    // the sentinel collision must stay Unknown.\n                    if f.is_empty() {\n                        return None;\n                    }\n                    return Some(f.clone());',
     '                if let Some(f) = var_field.get(&rname) {\n                    // "" in var_field is an empty string literal\n                    // binding (arg("")), NOT ProvenIndependent:\n                    // the sentinel collision must stay Unknown.\n                    if f.is_empty() {\n                        return None;\n                    }\n                    return Some("never_field".to_string());', 1),
    ("M26-to-integer-conversion-disabled", "src/main.rs",
     'if !callee.contains("to_integer") {',
     'if !callee.contains("to_integer_never") {', 1),
    ("M27-depth2-posmap-disabled", "src/bin/compare.rs",
     '.filter(|(_, tys)| tys.len() == 1)',
     '.filter(|(_, tys)| tys.len() == 999)', 1),
    ("M28-depth3-level-disabled", "src/bin/compare.rs",
     'for _level in 0..2 {',
     'for _level in 0..1 {', 1),
    ("M29-sig-family-match-inverted", "src/bin/compare.rs",
     '                                                cfam == &fam\n                                                    && (callee.contains(pc_ctor_norm.as_str())',
     '                                                cfam != &fam\n                                                    && (callee.contains(pc_ctor_norm.as_str())', 1),
    ("M30-depth1-sig-family-disabled", "src/bin/compare.rs",
     'let pc_fam = sig_family(pc_sig0);',
     'let pc_fam = "never_family".to_string();', 1),
    ("M31-guard-tie-selection-disabled", "src/bin/compare.rs",
     'if guarded.len() == 1 {',
     'if guarded.len() == 999 {', 1),
    ("M32-supergroup-member-trace-disabled", "src/main.rs",
     'member_name == "supergroup_id"',
     'member_name == "supergroup_id_never"', 1),
    ("M33-business-connection-member-trace-disabled", "src/main.rs",
     'member_name == "id_"',
     'member_name == "id_never"', 1),
    ("M34-byname-zero-overlap-preempt-disabled", "src/bin/compare.rs",
     'if by_name_ov > 0 {',
     'if by_name_ov >= 0 {', 1),
    ("M35-input-prefix-reference-disabled", "src/bin/compare.rs",
     'norm_name(base) == format!("input{}", norm_name(rn))',
     'norm_name(base) == format!("input_never{}", norm_name(rn))', 1),
    ("M36-fullmode-superset-disabled", "src/bin/compare.rs",
     'v.as_str() == Some(format!("Json{ser}").as_str())',
     'v.as_str() == Some(format!("JsonNever{ser}").as_str())', 1),
    ("M37-zeroarg-notapplicable-disabled", "src/bin/compare.rs",
     'if arr(d, "args").is_empty() { "NotApplicable" }',
     'if arr(d, "args").is_empty() { "Unknown" }', 1),
    ("M38-variable-key-conditions-dropped", "src/main.rs",
     'out.push(SerializerField { key: lit, line: line_of(n), conditions: conds.clone(), const_value: None, via: dname.to_string() });',
     'out.push(SerializerField { key: lit, line: line_of(n), conditions: Vec::new(), const_value: None, via: dname.to_string() });', 1),
    ("M39-overload-family-merge", "src/main.rs",
     'by_sig.entry((decl_name.to_string(), arity, family, typesig)).or_default().push(n.clone());',
     'by_sig.entry((decl_name.to_string(), arity, String::new(), typesig)).or_default().push(n.clone());', 1),
    ("M40-tlschema-notapplicable-disabled", "src/bin/compare.rs",
     '("NotApplicable", "no TL constructor exists anywhere for this method (server-local handler)".to_string())',
     '("Unknown", "no TL constructor exists anywhere for this method (server-local handler)".to_string())', 1),
    ("M41-query-file-evidence-renamed", "src/main.rs",
     'helper: "query-file-arg".into()',
     'helper: "query-argfile".into()', 1),
    ("M42-helper-delegate-registration-dropped", "src/main.rs",
     '// -> get_input_media -> get_input_file).\n                delegates.insert(callee.clone());',
     '// -> get_input_media -> get_input_file).\n                let _delegate_registration_mutant = callee.clone();', 1),
    ("M43-overload-exact-tier-disabled", "src/main.rs",
     'let exact = tier_ok(&|i, st| matches_exact(i, st), &|st| !st.0.is_empty());',
     'let exact = tier_ok(&|i, st| false && matches_exact(i, st), &|st| !st.0.is_empty());', 1),
    ("M44-td-validation-needle-disabled", "src/main.rs",
     '".set_error("',
     '".set_never("', 2),
    ("M45-pool-candidate-overlap-inverted", "src/bin/compare.rs",
     'arr(c, "fields").iter().any(|f| doc_args.contains(&norm_name(&s(f, "name"))))',
     'arr(c, "fields").iter().any(|f| !doc_args.contains(&norm_name(&s(f, "name"))))', 1),
    ("M46-first-arg-query-test-disabled", "src/main.rs",
     'is_query_type(&root_type) {',
     '!is_query_type(&root_type) {', 1),
    ("M47-sig-family-substring-revert", "src/bin/compare.rs",
     'if has_token("Query") || has_token("PromisedQueryPtr") {',
     'if sig0.contains("Query") || sig0.contains("PromisedQueryPtr") {', 1),
    ("M48-td-dialog-operational-credit-disabled", "src/bin/compare.rs",
     'matches!(aname.as_str(), "chat_id" | "sender_chat_id")',
     'matches!(aname.as_str(), "chat_id_never" | "sender_chat_id_never")', 1),
        ("M51-tdapi-unqualified-fallback-disabled", "src/main.rs",
     '    for c in qt.chars() {',
     '    for c in qt.chars().take(0) {', 1),
    ("M52-tlfield-skipped-gate-inverted", "src/bin/compare.rs",
     '} else if skipped_unknown > 0 {',
     '} else if skipped_unknown == 0 {', 1),
    ("M54-complete-absence-heuristic-to-proven", "src/bin/compare.rs",
     'ev("required.complete-absence", "heuristic"',
     'ev("required.complete-absence", "proven"', 1),
    ("M55-local-forwarding-check-disabled", "src/bin/compare.rs",
     '&& no_forwarded_trace',
     '&& true', 1),
    ("M56-ser-array-global-leak-revert", "src/bin/compare.rs",
     'for ser in &sers {\n                                let n = norm_name(ser);',
     'for ser in &ser_writes_array {\n                                let n = norm_name(ser);', 1),
    ("M57-local-na-direct-gate-off", "src/bin/compare.rs",
     '.and_then(|v| v.as_bool())\n                                            == Some(true);',
     '.and_then(|v| v.as_bool())\n                                            == Some(true) || true;', 1),
    ("M61-enumlike-heuristic-credit-revert", "src/bin/compare.rs",
     'let _ = (conversion_evidenced, named_converter);\n                                            skipped_unknown += 1;',
     'if conversion_evidenced || named_converter { compared_count += 1; } else { skipped_unknown += 1; }', 1),
    ("M62-scalar-converter-credit-revert", "src/bin/compare.rs",
     '                                            skipped_unknown += 1;\n                                            continue;\n                                        }\n                                        match compat(&a["type"], tl_ty) {',
     '                                            compared_count += 1;\n                                            continue;\n                                        }\n                                        match compat(&a["type"], tl_ty) {', 1),
    ("M63-type-family-equal-revert", "src/bin/compare.rs",
     'verdict = "Unknown";\n            detail = format!("heuristic helper-family evidence',
     'verdict = "Equal";\n            detail = format!("heuristic helper-family evidence', 1),
    ("M67-ref-name-credit-revert", "src/bin/compare.rs",
     'if full_mode_superset {',
     'if ret_refs.iter().any(|r| ref_name_match(r)) || full_mode_superset {', 1),
    ("M69-member-census-lookup-disabled", "src/main.rs",
     'return member_census_lookup(&member_census.stores, &member_census.poisoned, member_name, read_order);',
     'return None;', 1),
    ("M70-sig-token-substring-revert", "src/main.rs",
     'fn sig_has_token(sig: &str, name: &str) -> bool {\n    sig.split(|c: char| !c.is_ascii_alphanumeric() && c != \'_\')\n        .any(|t| t == name)\n}',
     'fn sig_has_token(sig: &str, name: &str) -> bool {\n    sig.split(|c: char| !c.is_ascii_alphanumeric() && c != \'_\')\n        .any(|t| t.contains(name))\n}', 1),
    ("M71-param-is-slice-substring-revert", "src/main.rs",
     '.is_some_and(|q| {\n                    sig_has_token(q, "Slice")\n                        || sig_has_token(q, "MutableSlice")\n                        || sig_has_token(q, "CSlice")\n                        || sig_has_token(q, "MutableCSlice")\n                })',
     '.is_some_and(|q| q.contains("Slice"))', 1),
    ("M72-unwrap-conversion-substring-revert", "src/main.rs",
     'if sig_has_token(ctype, "Slice")\n                        || sig_has_token(ctype, "MutableSlice")\n                        || sig_has_token(ctype, "CSlice")\n                        || sig_has_token(ctype, "MutableCSlice")\n                        || sig_has_token(ctype, "string")\n                        || sig_has_token(ctype, "basic_string")',
     'if ctype.contains("Slice") || ctype.contains("string")', 1),
    ("M73-scope-write-substring-revert", "src/main.rs",
     'sig_has_token(q, "JsonObjectScope")',
     'q.contains("JsonObjectScope")', 2),
    ("M74-const-value-json-substring-revert", "src/main.rs",
     'if sig_has_token(qt, "JsonTrue") {\n                return Some("true".to_string());\n            }\n            if sig_has_token(qt, "JsonBool") {',
     'if qt.contains("JsonTrue") {\n                return Some("true".to_string());\n            }\n            if qt.contains("JsonBool") {', 1),
    ("M76-unwrap-skip-constructor-decl-removed", "src/main.rs",
     '.find(|c| kind(c) != "CXXConstructorDecl")',
     '.next()', 1),
    ("M75-answer-kinds-substring-revert", "src/main.rs",
     'if sig_has_token(qt, "JsonTrue") || cn == "JsonTrue" {\n                    acc.insert("true".to_string());\n                } else if sig_has_token(qt, "VirtuallyJsonableString") || sig_has_token(qt, "JsonString") || cn == "VirtuallyJsonableString" || cn == "JsonString" {\n                    acc.insert("string".to_string());\n                } else if sig_has_token(qt, "VirtuallyJsonableInt") || sig_has_token(qt, "JsonInt") || cn == "VirtuallyJsonableInt" || cn == "JsonInt" {',
     'if qt.contains("JsonTrue") || cn == "JsonTrue" {\n                    acc.insert("true".to_string());\n                } else if qt.contains("VirtuallyJsonableString") || qt.contains("JsonString") || cn == "VirtuallyJsonableString" || cn == "JsonString" {\n                    acc.insert("string".to_string());\n                } else if qt.contains("VirtuallyJsonableInt") || qt.contains("JsonInt") || cn == "VirtuallyJsonableInt" || cn == "JsonInt" {', 1),
    ("M68-field-exact-credit-revert", "src/bin/compare.rs",
     '} else if field_exact_match || field_superset {',
     '} else if field_exact_match { ("Equal", ev("return.field-set-only", "proven", vec![])) } else if field_superset {', 1),
    ("M66-array-or-credit-revert", "src/bin/compare.rs",
     'if elem_kind == "or" {',
     'if false && elem_kind == "or" {', 1),
    ("M65-or-gate-credit-revert", "src/bin/compare.rs",
     'let _ = gate_for(&aname);\n                                                skipped_unknown += 1;',
     'if gate_for(&aname) { compared_count += 1; } else { skipped_unknown += 1; }', 1),
    ("M64-multipart-substring-revert", "src/bin/compare.rs",
     '|| (h.contains("get_input_file")\n                                    && doc_arg_names.contains(&s(r, "field")))',
     '|| h.contains("get_input_file")', 1),
    ("M60-local-na-arity-block-off", "src/bin/compare.rs",
     'if fields.len() != ctor_arity {',
     'if false && fields.len() != ctor_arity {', 1),
    ("M58-ser-array-stem-revert", "src/bin/compare.rs",
     '&& (n == elem || n == format!("{elem}s"))',
     '&& (n == elem || n == format!("{}s", elem.strip_suffix("id").unwrap_or(&elem)))', 1),
    ("M49-tlschema-unread-classification-inverted", "src/bin/compare.rs",
     '!obs_args.contains_key(*n) && !downstream_args.contains_key(*n)',
     'obs_args.contains_key(*n) && downstream_args.contains_key(*n)', 1),
]


def run_tests(dst: Path, target_dir: Path) -> subprocess.CompletedProcess:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    return subprocess.run(
        ["cargo", "+stable", "test", "--offline", "--locked"],
        cwd=dst, env=env, capture_output=True, text=True, timeout=1200,
    )


def classify(proc: subprocess.CompletedProcess) -> str:
    out = proc.stdout + proc.stderr
    if proc.returncode == 0:
        return "MISSED"
    if "could not compile" in out or "error[E" in out:
        return "COMPILE-ERROR"
    if "FAILED" in out or "failures:" in out:
        return "DETECTED"
    return "COMPILE-ERROR"


def main() -> int:
    base_target = WORK / "baseline-target"
    base = WORK / "baseline"
    if base.exists():
        shutil.rmtree(base)
    shutil.copytree(PROVIDER, base, ignore=shutil.ignore_patterns("target"))
    proc0 = run_tests(base, base_target)
    print(f"baseline: {'PASS' if proc0.returncode == 0 else 'FAIL'}")
    shutil.rmtree(base_target, ignore_errors=True)
    shutil.rmtree(base, ignore_errors=True)
    if proc0.returncode != 0:
        print("baseline broken; mutant results meaningless")
        print((proc0.stdout + proc0.stderr)[-2000:])
        return 1

    results = []
    for name, rel, old, new, expected in MUTANTS:
        dst = WORK / name
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(PROVIDER, dst, ignore=shutil.ignore_patterns("target"))
        p = dst / rel
        s = p.read_text()
        if old not in s:
            print(f"{name}: MARKER MISSING in {rel}: {old[:70]}")
            results.append((name, "SETUP-FAILED"))
            shutil.rmtree(dst, ignore_errors=True)
            continue
        count = s.count(old)
        s2 = s.replace(old, new)
        if s2 == s or count != expected:
            print(f"{name}: REPLACEMENT COUNT {count} != expected {expected}")
            results.append((name, "SETUP-FAILED"))
            shutil.rmtree(dst, ignore_errors=True)
            continue
        p.write_text(s2)
        proc = run_tests(dst, WORK / f"{name}-target")
        verdict = classify(proc)
        print(f"{name}: {verdict}")
        results.append((name, verdict))
        shutil.rmtree(WORK / f"{name}-target", ignore_errors=True)
        shutil.rmtree(dst, ignore_errors=True)

    detected = sum(1 for _, v in results if v == "DETECTED")
    print(f"summary: {detected}/{len(results)} detected")
    return 0 if detected == len(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
