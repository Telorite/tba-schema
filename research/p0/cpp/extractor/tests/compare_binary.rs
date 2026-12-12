//! Binary-level comparator test: downstream-only reads must not be
//! reported as missing, and must not claim full-strength agree.

#![recursion_limit = "256"]
use serde_json::json;
use std::path::Path;
use std::process::Command;

#[test]
fn downstream_only_read_is_not_reported_missing() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = manifest.join(format!("target/test-tmp/compare-bin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let documented = json!({
        "methods": [{"name": "fakeMethod", "hasMultipart": false,
            "return_type": {"kind": "bool", "default": null},
            "args": [{"name": "limit", "required": false,
                      "type": {"kind": "integer", "default": 100, "min": 1, "max": 100}}]}],
        "objects": []
    });
    let observed = json!({
        "helpers": [{"name": "get_integer_arg", "kind": "clamp", "patterns": ["clamp"]}],
        "methods": [{"registered_name": "fakemethod", "handler": "process_fake_method_query",
            "arg_reads": [],
            "downstream_arg_reads": [{"field": "limit", "helper": "get_integer_arg",
                "args": ["ref:query", "str:limit", "int:100", "int:1", "int:100"],
                "line": 42, "via": "do_fake"}],
            "rejects": [], "delegates": ["do_fake"],
            "request_types": [], "response_serializers": [], "dependencies": []}],
        "serializers": [], "diagnostics": [], "consts": {}, "source": {"analysis_attestation": "{\"downstream_fixpoint\": \"closed\", \"callback_bfs\": \"closed\", \"pins_verified\": true}"}
    });
    let doc_path = dir.join("documented.json");
    let obs_path = dir.join("observed.json");
    let out_path = dir.join("diff.json");
    std::fs::write(&doc_path, serde_json::to_string(&documented).unwrap()).unwrap();
    std::fs::write(&obs_path, serde_json::to_string(&observed).unwrap()).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_compare"))
        .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(),
               "--out", &out_path.to_string_lossy(), "--out-md", &dir.join("diff.md").to_string_lossy()])
        .status()
        .expect("run compare binary");
    assert!(status.success());
    let diff: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let entry = diff["method_arg_diffs"].as_array().unwrap()
        .iter().find(|e| e["field"] == "limit")
        .expect("limit entry");
    assert_eq!(entry["status"], "agree-downstream", "{entry}");
    assert_eq!(entry["via_downstream"], true, "{entry}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scalar_bool_return_equal_only_with_answer_evidence() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = manifest.join(format!("target/test-tmp/compare-bool-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let m = |name: &str| {
        json!({"name": name, "hasMultipart": false,
            "return_type": {"kind": "bool", "default": null}, "args": []})
    };
    let documented = json!({
        "methods": [m("fakeBoolOk"), m("fakeBoolUnknown")],
        "objects": []
    });
    let om = |reg: &str, aks: serde_json::Value| {
        json!({"registered_name": reg, "handler": "process_fake_query",
            "arg_reads": [], "downstream_arg_reads": [], "rejects": [],
            "delegates": [], "request_types": [], "response_serializers": [],
            "dependencies": [], "answer_kinds": aks, "callbacks": [],
            "callback_result_types": []})
    };
    let observed = json!({
        "helpers": [],
        "methods": [om("fakeboolok", json!(["true"])), om("fakeboolunknown", json!([]))],
        "serializers": [], "diagnostics": [], "consts": {}, "source": {"analysis_attestation": "{\"downstream_fixpoint\": \"closed\", \"callback_bfs\": \"closed\", \"pins_verified\": true}"}
    });
    let doc_path = dir.join("documented.json");
    let obs_path = dir.join("observed.json");
    let out_path = dir.join("diff.json");
    std::fs::write(&doc_path, serde_json::to_string(&documented).unwrap()).unwrap();
    std::fs::write(&obs_path, serde_json::to_string(&observed).unwrap()).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_compare"))
        .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(),
               "--out", &out_path.to_string_lossy(), "--out-md", &dir.join("diff.md").to_string_lossy()])
        .status()
        .expect("run compare binary");
    assert!(status.success());
    let diff: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let verdict = |name: &str| {
        diff["method_assessments"].as_array().unwrap()
            .iter().find(|a| a["method"] == name)
            .map(|a| a["properties"]["return_type"]["verdict"].as_str().unwrap_or("?").to_string())
            .unwrap_or_else(|| "missing".into())
    };
    assert_eq!(verdict("fakeBoolOk"), "Equal");
    assert_eq!(verdict("fakeBoolUnknown"), "Unknown");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn field_exact_serializer_match_and_superset_guard() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = manifest.join(format!("target/test-tmp/compare-fields-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let m = |name: &str, ret: &str| {
        json!({"name": name, "hasMultipart": false,
            "return_type": {"kind": "reference", "name": ret}, "args": []})
    };
    let documented = json!({
        "methods": [m("fakeFullWrongSer", "OwnedFake"), m("fakeExact", "OwnedFake"), m("fakeSuperset", "OwnedFake"), m("fakeDisjoint", "OwnedFake"), m("fakeFull", "FullFakeInfo"), m("fakeFullOff", "FullFakeInfo"), m("fakeNameOnly", "OwnedFake"), m("fakeCbOnly", "OwnedFake"), m("fakeTlOnly", "OwnedFake"),
            {"name": "fakeOrRefName", "hasMultipart": false,
             "return_type": {"kind": "or", "items": [{"kind": "reference", "name": "OwnedFake"}, {"kind": "bool"}]}, "args": []}],
        "objects": [{"name": "OwnedFake", "data": {"fields": [
            {"name": "total_count"}, {"name": "gifts"}]}},
            {"name": "FullFakeInfo", "data": {"fields": [
                {"name": "id"}, {"name": "name"}]}}]
    });
    let ser = |cls: &str, keys: &[&str]| {
        json!({"class": cls, "store_kind": "object",
            "fields": keys.iter().map(|k| json!({"key": k})).collect::<Vec<_>>()})
    };
    let om = |reg: &str, sers: serde_json::Value| {
        json!({"registered_name": reg, "handler": "process_fake_query",
            "arg_reads": [], "downstream_arg_reads": [], "rejects": [],
            "delegates": [], "request_types": [], "response_serializers": sers,
            "dependencies": [], "answer_kinds": [], "callbacks": [],
            "callback_result_types": []})
    };
    let fake_full_wrong_ser = {
        // copyMessage shape: any-true superset ser beside the
        // exact-field dispatched serializer -> no credit.
        let mut m = om("fakefullwrongser", json!(["JsonBigFake", "JsonReceivedFake"]));
        m["full_mode_serializers"] = json!(["JsonBigFake"]);
        m
    };
    let fake_cb_only = {
        let mut m = om("fakecbonly", json!([]));
        m["callback_result_types"] = json!(["OwnedFake"]);
        m
    };
    let fake_tl_only = {
        let mut m = om("faketlonly", json!([]));
        m["request_types"] = json!(["fakeTlOnly"]);
        m
    };
    let fake_or_ref_name = {
        let mut m = om("fakeorrefname", json!(["JsonOwnedFake"]));
        m["answer_kinds"] = json!(["true"]);
        m
    };
    let fake_full = {
        let mut m = om("fakefull", json!(["JsonFullFakeInfo"]));
        m["full_mode_serializers"] = json!(["JsonFullFakeInfo"]);
        m
    };
    let observed = json!({
        "helpers": [],
        "methods": [
            om("fakeexact", json!(["JsonReceivedFake"])),
            om("fakesuperset", json!(["JsonBigFake"])),
            om("fakedisjoint", json!(["JsonOtherFake"])),
            fake_full,
            fake_full_wrong_ser,
            fake_cb_only,
            fake_tl_only,
            fake_or_ref_name,
            om("fakefulloff", json!(["JsonFullFakeInfo"])),
            om("fakenameonly", json!(["JsonOwnedFake"]))
        ],
        "tl_constructors": [{"name": "fakeTlOnly", "result": "OwnedFake", "fields": [{"name": "x", "ty": "int53"}]}],
        "serializers": [
            ser("JsonReceivedFake", &["total_count", "gifts"]),
            ser("JsonBigFake", &["total_count", "gifts", "extra_full_only"]),
            ser("JsonOtherFake", &["unrelated"]),
            ser("JsonFullFakeInfo", &["id", "name", "extra_full"])
        ],
        "diagnostics": [], "consts": {}, "source": {"analysis_attestation": "{\"downstream_fixpoint\": \"closed\", \"callback_bfs\": \"closed\", \"pins_verified\": true}"}
    });
    let doc_path = dir.join("documented.json");
    let obs_path = dir.join("observed.json");
    let out_path = dir.join("diff.json");
    std::fs::write(&doc_path, serde_json::to_string(&documented).unwrap()).unwrap();
    std::fs::write(&obs_path, serde_json::to_string(&observed).unwrap()).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_compare"))
        .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(),
               "--out", &out_path.to_string_lossy(), "--out-md", &dir.join("diff.md").to_string_lossy()])
        .status()
        .expect("run compare binary");
    assert!(status.success());
    let diff: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let verdict = |name: &str| {
        diff["method_assessments"].as_array().unwrap()
            .iter().find(|a| a["method"] == name)
            .map(|a| a["properties"]["return_type"]["verdict"].as_str().unwrap_or("?").to_string())
            .unwrap_or_else(|| "missing".into())
    };
    assert_eq!(verdict("fakeExact"), "Unknown", "field-set-only match blocks Different but does not prove Equal (Stage 1.2)");
    assert_eq!(verdict("fakeSuperset"), "Unknown", "superset serializer must not claim Different");
    assert_eq!(verdict("fakeDisjoint"), "Different", "disjoint serializer is a name-level signal");
    assert_eq!(verdict("fakeFull"), "Unknown", "any-true superset is heuristic provenance - Unknown until dispatch-bound (S1.5)");
    {
        let ev_rule = |name: &str| {
            diff["method_assessments"].as_array().unwrap()
                .iter().find(|a| a["method"] == name)
                .and_then(|a| a["properties"]["return_type"]["evidence"]["rule"].as_str())
                .unwrap_or("missing").to_string()
        };
        assert_eq!(ev_rule("fakeFull"), "return.anytrue-superset", "full-mode evidence rule must be anytrue-superset");
        assert_eq!(ev_rule("fakeExact"), "return.field-set-only");
        assert_eq!(ev_rule("fakeNameOnly"), "return.unevidenced", "name-only match must not credit any evidence rule");
    }
    assert_eq!(verdict("fakeFullWrongSer"), "Unknown", "full-mode superset beside exact-field serializer must not credit");
    assert_eq!(verdict("fakeFullOff"), "Unknown", "superset without full-mode evidence stays Unknown");
    assert_eq!(verdict("fakeNameOnly"), "Unknown", "serializer name match alone must not prove reference return");
    assert_eq!(verdict("fakeCbOnly"), "Unknown", "callback result name alone must not prove reference return");
    assert_eq!(verdict("fakeTlOnly"), "Unknown", "TL result name alone must not prove reference return");
    assert_eq!(verdict("fakeOrRefName"), "Unknown", "or reference branch by name alone must not account the union");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tl_field_types_array_or_gate_and_ctor_selection() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = manifest.join(format!("target/test-tmp/compare-tlfield-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arg = |name: &str, ty: serde_json::Value| json!({"name": name, "required": true, "type": ty});
    let int_ty = json!({"kind": "integer"});
    let documented = json!({
        "methods": [
            {"name": "fakeArr", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("ids", json!({"kind": "array", "items": {"kind": "integer"}}))]},
            {"name": "fakeOrGate", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("chat_id", json!({"kind": "or", "items": [{"kind": "integer"}, {"kind": "string"}]}))]},
            {"name": "fakeOrNoGate", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("chat_id", json!({"kind": "or", "items": [{"kind": "integer"}, {"kind": "string"}]}))]},
            {"name": "fakeOrDelegateGate", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("chat_id", json!({"kind": "or", "items": [{"kind": "integer"}, {"kind": "string"}]}))]},
            {"name": "fakeFold", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("from_chat_id", int_ty.clone()), arg("message_id", int_ty.clone())]},
            {"name": "fakePrimary", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("chat_id", json!({"kind": "or", "items": [{"kind": "integer"}, {"kind": "string"}]}))]},
            {"name": "fakeRename", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone())]},
            {"name": "fakeConverted", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("file_id", json!({"kind": "string"}))]},
            {"name": "fakeUnconverted", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("file_id", json!({"kind": "string"}))]},
            {"name": "fakeRenameDown", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone())]},
            {"name": "fakeRenameDownOk", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone())]},
            {"name": "fakeNested", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("latitude", json!({"kind": "float"})), arg("longitude", json!({"kind": "float"}))]},
            {"name": "fakeDeep", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("latitude", json!({"kind": "float"})), arg("title", json!({"kind": "string"}))]},
            {"name": "fakeWrongSig", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("latitude", json!({"kind": "float"}))]},
            {"name": "fakeZeroArg", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": []},
            {"name": "fakeNoCtor", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("file_id", json!({"kind": "string"}))]},
            {"name": "fakeRich", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("rich_message", json!({"kind": "reference", "name": "RichMessage"}))]},
            {"name": "fakeRichNoPos", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("rich_message", json!({"kind": "reference", "name": "RichMessage"}))]},
            {"name": "fakeBranch", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("name", json!({"kind": "string"}))]},
            {"name": "fakeSigToken", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone())]},
            {"name": "fakeSchemaLocal", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone()), arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeSchemaUnread", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", int_ty.clone()), arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeUnionTl", "hasMultipart": false,
             "return_type": {"kind": "or", "items": [{"kind": "reference", "name": "FakeA"}, {"kind": "reference", "name": "FakeB"}]},
             "args": []},
            {"name": "fakeArraySingular", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThing"}},
             "args": []},
            {"name": "fakeArrayGlobalLeak", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThing"}},
             "args": []},
            {"name": "fakeArrayPlural", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThing"}},
             "args": []},
            {"name": "fakeLocalForwarded", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalForwardedDown", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalShortCompanion", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalArityZero", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalShortTrace", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalDownBlocks", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeStemTl", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThingId"}},
             "args": []},
            {"name": "fakeLocalEmptyFields", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalForwardedDirect", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalWrongSigProven", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeStemArray", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "MessageId"}},
             "args": []},
            {"name": "fakeLocalOnly", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeLocalUnread", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("mode_flag", json!({"kind": "bool"}))]},
            {"name": "fakeEnumConv", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("sticker", json!({"kind": "reference", "name": "FakeEnum"}))]},
            {"name": "fakeIdConv", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("user_id", json!({"kind": "string"}))]},
            {"name": "fakeScalarConv", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("count", int_ty.clone())]},
            {"name": "fakeTlClosureLeak", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThing"}},
             "args": []},
            {"name": "fakeArrayOr", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("values", json!({"kind": "array", "items": {"kind": "or", "items": [{"kind": "integer"}, {"kind": "string"}]}}))]},
            {"name": "fakeArrayStrId", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("ids", json!({"kind": "array", "items": {"kind": "string"}}))]},
            {"name": "fakeTypeConflict", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("amount", int_ty.clone())]},
            {"name": "fakeTypeFam", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("amount", int_ty.clone())]},
            {"name": "fakeMpSubstring", "hasMultipart": true, "return_type": {"kind": "bool"},
             "args": [arg("photo", json!({"kind": "string"}))]},
            {"name": "fakeGuardTie", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("latitude", json!({"kind": "float"})), arg("live_period", int_ty.clone())]},
            {"name": "fakeGuardTieBoth", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [arg("latitude", json!({"kind": "float"})), arg("live_period", int_ty.clone())]}
        ],
        "objects": []
    });
    let om = |reg: &str, delegates: serde_json::Value, reqs: serde_json::Value| {
        json!({"registered_name": reg, "handler": "process_fake_query",
            "arg_reads": [], "downstream_arg_reads": [], "rejects": [],
            "delegates": delegates, "request_types": reqs, "response_serializers": [],
            "dependencies": [], "answer_kinds": ["true"], "callbacks": [],
            "callback_result_types": []})
    };
    let om_with_read = |reg: &str, delegates: serde_json::Value| {
        let mut m = om(reg, delegates, json!([]));
        m["arg_reads"] = json!([{"field": "chat_id", "helper": "direct-query-arg",
            "args": ["ref:query", "str:chat_id"], "line": 3, "via": ""}]);
        // Extractor-recorded gate dataflow (chat_id var passed to
        // check_chat in the handler body).
        m["gate_fields"] = json!(["chat_id"]);
        m
    };
    let om_gated = |reg: &str| {
        let mut m = om(reg, json!([]), json!([]));
        m["downstream_arg_reads"] = json!([{"field": "chat_id", "helper": "direct-query-arg",
            "args": [], "line": 7, "via": "do_send_message->check_chat"}]);
        m
    };
    let fake_schema_local = {
        let mut m = om("fakeschemalocal", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [null]}]);
        m
    };
    let fake_schema_unread = {
        let mut m = om("fakeschemaunread", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [null]}]);
        m
    };
    let fake_union_tl = {
        let mut m = om("fakeuniontl", json!([]), json!(["fakeUnionTl"]));
        m["response_serializers"] = json!(["JsonFakeA"]);
        m["answer_kinds"] = json!([]);
        m
    };
    let fake_array_singular = {
        let mut m = om("fakearraysingular", json!([]), json!(["fakeArraySingular"]));
        m["response_serializers"] = json!(["JsonFakeThing"]);
        m
    };
    let fake_array_global_leak = {
        let mut m = om("fakearraygloballeak", json!([]), json!([]));
        m["response_serializers"] = json!(["JsonFakeThing"]);
        m
    };
    let fake_array_plural = {
        let mut m = om("fakearrayplural", json!([]), json!(["fakeArrayPlural"]));
        m["primary_request_types"] = json!(["fakeArrayPlural"]);
        m["response_serializers"] = json!(["JsonFakeThing"]);
        m
    };
    let fake_local_forwarded_down = {
        let mut m = om("fakelocalforwardeddown", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Downstream wrong-sig construction traces mode_flag but
        // positional credit is refused (sig mismatch): the arg
        // IS forwarded, so vacuous local-consumption NA must
        // not fire.
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": false, "sig": ["JsonObject&"], "fields": ["mode_flag"]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeLocalInfo", "arg0_type": "Query*"}]);
        m
    };
    let fake_local_wrong_sig_proven = {
        let mut m = om("fakelocalwrongsigproven", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Review B counterexample: downstream wrong-sig
        // construction with proven-independent fields must not
        // mint the local-consumption NA (direct=false).
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": false, "sig": ["JsonObject&"], "fields": [""]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeLocalInfo", "arg0_type": "Query*"}]);
        m
    };
    let fake_stem_array = {
        let mut m = om("fakestemarray", json!([]), json!([]));
        m["response_serializers"] = json!(["JsonMessages"]);
        m
    };
    let fake_local_short_companion = {
        let mut m = om("fakelocalshortcompanion", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Full direct proven construction PLUS a downstream
        // short (empty-trace) companion of the same ctor:
        // incomplete trace blocks the mint (M60 discriminator).
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [""]},
            {"ctor": "fakeLocalInfo", "line": 5, "direct": false, "sig": ["JsonObject&"], "fields": []}]);
        m["call_sigs"] = json!([{"callee": "get_fakeLocalInfo", "arg0_type": "Query*"}]);
        m
    };
    let fake_local_arity_zero = {
        let mut m = om("fakelocalarityzero", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeZeroCtor"]);
        // Zero-field ctor: direct [] trace is a complete trace.
        m["primary_constructions"] = json!([
            {"ctor": "fakeZeroCtor", "line": 4, "direct": true, "sig": [], "fields": []}]);
        m
    };
    let fake_enum_conv = {
        let mut m = om("fakeenumconv", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeEnumInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeEnumInfo", "line": 4, "direct": true, "sig": [], "fields": ["sticker"]}]);
        m["arg_reads"] = json!([{"field": "sticker", "helper": "get_sticker_input_file",
            "args": ["ref:query", "str:sticker"], "line": 3, "via": ""}]);
        m
    };
    let fake_id_conv = {
        let mut m = om("fakeidconv", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeIdInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeIdInfo", "line": 4, "direct": true, "sig": [], "fields": ["user_id"]}]);
        m["converted_fields"] = json!(["user_id"]);
        m
    };
    let fake_scalar_conv = {
        let mut m = om("fakescalarconv", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeCountInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeCountInfo", "line": 4, "direct": true, "sig": [], "fields": ["count"]}]);
        m["arg_reads"] = json!([{"field": "count", "helper": "get_count_text",
            "args": ["ref:query", "str:count"], "line": 3, "via": ""}]);
        m
    };
    let fake_tl_closure_leak = {
        let mut m = om("faketlclosureleak", json!([]), json!(["fakeArrSingular2", "fakeListHolder"]));
        m["primary_request_types"] = json!(["fakeArrSingular2"]);
        m["response_serializers"] = json!([]);
        m["answer_kinds"] = json!([]);
        m
    };
    let fake_array_or = {
        let mut m = om("fakearrayor", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeIdsInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeIdsInfo", "line": 4, "direct": true, "sig": [], "fields": ["values"]}]);
        m
    };
    let fake_array_str_id = {
        let mut m = om("fakearraystrid", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeIdsInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeIdsInfo", "line": 4, "direct": true, "sig": [], "fields": ["ids"]}]);
        m["converted_fields"] = json!(["ids"]);
        m
    };
    let fake_type_conflict = {
        let mut m = om("faketypeconflict", json!([]), json!([]));
        m["arg_reads"] = json!([
            {"field": "amount", "helper": "get_integer_arg",
             "args": ["ref:query", "str:amount"], "line": 3, "via": ""},
            {"field": "amount", "helper": "get_required_string_arg",
             "args": ["ref:query", "str:amount"], "line": 4, "via": ""}]);
        m
    };
    let fake_type_fam = {
        let mut m = om("faketypefam", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "amount", "helper": "get_integer_arg",
            "args": ["ref:query", "str:amount"], "line": 3, "via": ""}]);
        m
    };
    let fake_mp_substring = {
        let mut m = om("fakempsubstring", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "certificate", "helper": "get_input_file",
            "args": ["ref:query", "str:certificate"], "line": 3, "via": ""}]);
        m
    };
    let fake_local_short_trace = {
        let mut m = om("fakelocalshorttrace", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["banFake"]);
        // banFake has arity 2; a 1-field proven trace proves
        // nothing about the untraced field (M59 discriminator).
        m["primary_constructions"] = json!([
            {"ctor": "banFake", "line": 4, "direct": true, "sig": [], "fields": [""]}]);
        m
    };
    let fake_local_down_blocks = {
        let mut m = om("fakelocaldownblocks", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Direct proven construction PLUS a downstream forwarded
        // trace of the same ctor: blocking considers ALL
        // constructions (review A probe).
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [""]},
            {"ctor": "fakeLocalInfo", "line": 5, "direct": false, "sig": ["JsonObject&"], "fields": ["mode_flag"]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeLocalInfo", "arg0_type": "Query*"}]);
        m
    };
    let fake_stem_tl = {
        let mut m = om("fakestemtl", json!([]), json!(["fakeArrayPlural"]));
        m["response_serializers"] = json!([]);
        m
    };
    let fake_local_empty_fields = {
        let mut m = om("fakelocalemptyfields", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Direct construction with an empty trace proves
        // nothing about the ctor fields: no vacuous NA.
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": []}]);
        m
    };
    let fake_local_forwarded_direct = {
        let mut m = om("fakelocalforwardeddirect", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        // Direct construction whose traced field is a named
        // (non-proven-independent) origin: forwarding check is
        // the ONLY blocker of the local-consumption NA here
        // (compared=0). Discriminates mutant M55.
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": ["other_origin"]}]);
        m
    };
    let fake_local_forwarded = {
        let mut m = om("fakelocalforwarded", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": ["mode_flag"]}]);
        m
    };
    let fake_local_only = {
        let mut m = om("fakelocalonly", json!([]), json!([]));
        m["arg_reads"] = json!([{"field": "mode_flag", "helper": "to_bool",
            "args": ["ref:query", "str:mode_flag"], "line": 3, "via": ""}]);
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [""]}]);
        m
    };
    let fake_local_unread = {
        let mut m = om("fakelocalunread", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeLocalInfo"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocalInfo", "line": 4, "direct": true, "sig": [], "fields": [null]}]);
        m
    };
    let fake_nested = {
        let mut m = om("fakenested", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeEnvelope"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeEnvelope", "line": 3, "direct": true, "sig": [], "fields": [null]},
            {"ctor": "fakeVenue", "line": 4, "direct": true, "sig": [], "fields": ["latitude", "longitude", "title"]}
        ]);
        m
    };
    let fake_deep = {
        let mut m = om("fakedeep", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeEnvelope2"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeEnvelope2", "line": 3, "direct": true, "sig": [], "fields": [null]},
            {"ctor": "fakeVenue2", "line": 4, "direct": true, "sig": [], "fields": [null, "title"]},
            {"ctor": "fakeLocation2", "line": 5, "direct": true, "sig": [], "fields": ["latitude"]}
        ]);
        m
    };
    let fake_wrong_sig = {
        let mut m = om("fakewrongsig", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeEnvelope3"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeEnvelope3", "line": 3, "direct": true, "sig": [], "fields": [null]},
            {"ctor": "fakeVenue3", "line": 4, "direct": false, "sig": ["JsonObject&"], "fields": ["latitude"]}
        ]);
        // Handler calls the Query overload only - the JsonObject
        // construction merged downstream must NOT credit.
        m["call_sigs"] = json!([{"callee": "get_fakeVenue3", "arg0_type": "Query*"}]);
        m
    };
    let fake_rename_down = {
        let mut m = om("fakerenamedown", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRename2"]);
        // Downstream-merged construction from the WRONG overload
        // (JsonObject sig; handler calls only the Query overload):
        // depth-1 positional credit must be refused.
        m["primary_constructions"] = json!([{"ctor": "fakeRename2", "line": 5, "direct": false, "sig": ["JsonObject&"], "fields": ["user_id", null]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeRename2", "arg0_type": "Query*"}]);
        m
    };
    let fake_rename_down_ok = {
        let mut m = om("fakerenamedownok", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRename3"]);
        m["primary_constructions"] = json!([{"ctor": "fakeRename3", "line": 5, "direct": false, "sig": ["Query*"], "fields": ["user_id", null]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeRename3", "arg0_type": "Query*"}]);
        m
    };
    let fake_sig_token = {
        let mut m = om("fakesigtoken", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRename4"]);
        // Construction sig0 is genuinely Query-typed, but the
        // callsite's first-arg type merely contains the
        // substring "Query" (InputInlineQueryResult vector):
        // token-aware family must refuse positional credit.
        m["primary_constructions"] = json!([{"ctor": "fakeRename4", "line": 5, "direct": false, "sig": ["Query*"], "fields": ["user_id", null]}]);
        m["call_sigs"] = json!([{"callee": "get_fakeRename4", "arg0_type": "td::vector<object_ptr<td_api::InputInlineQueryResult>>"}]);
        m
    };
    let fake_guard_tie = {
        let mut m = om("fakeguardtie", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeLocA", "fakeLocB"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocA", "line": 3, "direct": true, "sig": [], "guards": [], "fields": ["latitude"]},
            {"ctor": "fakeLocB", "line": 4, "direct": true, "sig": [], "guards": ["live_period"], "fields": ["live_period"]}
        ]);
        m
    };
    let fake_guard_tie_both = {
        let mut m = om("fakeguardtieboth", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeLocA", "fakeLocB"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeLocA", "line": 3, "direct": true, "sig": [], "guards": ["latitude"], "fields": ["latitude"]},
            {"ctor": "fakeLocB", "line": 4, "direct": true, "sig": [], "guards": ["live_period"], "fields": ["live_period"]}
        ]);
        m
    };
    let fake_branch = {
        let mut m = om("fakebranch", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeBranch", "fakeSearch"]);
        m["primary_constructions"] = json!([
            {"ctor": "fakeBranch", "line": 3, "direct": true, "sig": [], "fields": [null]},
            {"ctor": "fakeSearch", "line": 4, "direct": true, "sig": [], "fields": ["name", null]}
        ]);
        m
    };
    let fake_rich = {
        let mut m = om("fakerich", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRichSend"]);
        m["primary_constructions"] = json!([{"ctor": "fakeRichSend", "line": 4, "direct": true, "sig": [], "fields": ["rich_message"]}]);
        m
    };
    let fake_rich_no_pos = {
        let mut m = om("fakerichnopos", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRichSend"]);
        m
    };
    let fake_converted = {
        let mut m = om("fakeconverted", json!([]), json!([]));
        m["converted_fields"] = json!(["file_id"]);
        m
    };
    let fake_rename = {
        let mut m = om("fakerename", json!([]), json!([]));
        m["primary_request_types"] = json!(["fakeRename"]);
        m["primary_constructions"] = json!([{"ctor": "fakeRename", "line": 5, "direct": true, "sig": [], "fields": ["user_id", null]}]);
        m
    };
    let ctor = |name: &str, fields: serde_json::Value| {
        json!({"name": name, "result": format!("{name}Result"), "fields": fields})
    };
    // Direct pool ties at overlap 1 (getChat vs banFake);
    // primary_request_types breaks it toward banFake.
    let fake_primary = {
        let mut m = om("fakeprimary", json!([]), json!(["getChat", "banFake"]));
        m["direct_request_types"] = json!(["getChat", "banFake"]);
        m["primary_request_types"] = json!(["banFake"]);
        m["downstream_arg_reads"] = json!([{"field": "chat_id", "helper": "direct-query-arg",
            "args": [], "line": 9, "via": "check_chat"}]);
        m
    };
    let observed = json!({
        "helpers": [],
        "methods": [
            om("fakearr", json!([]), json!([])),
            om_gated("fakeorgate"),
            // Method-wide check_chat delegate but no chat_id-scoped
            // read evidence: gate must NOT fire (field-scoped rule).
            om("fakeornogate", json!(["check_chat"]), json!([])),
            // Delegate-positive twin: check_chat delegate AND a
            // chat_id read (handler binds the raw arg and delegates
            // resolution to the gate) -> Equal via delegate path.
            om_with_read("fakeordelegategate", json!(["check_chat"])),
            om("fakefold", json!([]), json!(["formattedText", "inputMessageForwarded"])),
            fake_primary,
            fake_rename,
            fake_converted,
            om("fakeunconverted", json!([]), json!([])),
            om("fakezeroarg", json!([]), json!([])),
            om("fakenoctor", json!([]), json!([])),
            fake_nested,
            fake_deep,
            fake_wrong_sig,
            fake_rename_down,
            fake_rename_down_ok,
            fake_guard_tie,
            fake_guard_tie_both,
            fake_branch,
            fake_rich,
            fake_rich_no_pos,
            fake_local_only,
            fake_local_unread,
            fake_sig_token,
            fake_schema_local,
            fake_schema_unread,
            fake_union_tl,
            fake_array_singular,
            fake_array_plural,
            fake_array_global_leak,
            fake_local_forwarded,
            fake_local_forwarded_down,
            fake_local_wrong_sig_proven,
            fake_local_forwarded_direct,
            fake_local_empty_fields,
            fake_local_short_trace,
            fake_local_short_companion,
            fake_enum_conv,
            fake_id_conv,
            fake_scalar_conv,
            fake_array_str_id,
            fake_array_or,
            fake_tl_closure_leak,
            fake_type_fam,
            fake_type_conflict,
            fake_mp_substring,
            fake_local_arity_zero,
            fake_local_down_blocks,
            fake_stem_tl,
            fake_stem_array
        ],
        "serializers": [{"class": "JsonFakeThings", "store_kind": "array", "fields": []}, {"class": "JsonMessages", "store_kind": "array", "fields": []}],
        "tl_constructors": [
            ctor("fakeZeroCtor", json!([])),
            {"name": "fakeArrSingular2", "result": "FakeThing", "fields": [{"name": "id", "ty": "int53"}]},
            {"name": "fakeListHolder", "result": "FakeThings", "fields": [{"name": "items", "ty": "vector<FakeThing>"}]},
            ctor("fakeEnumInfo", json!([{"name": "sticker", "ty": "FakeEnum"}])),
            {"name": "FakeEnumA", "result": "FakeEnum", "fields": [{"name": "a", "ty": "int53"}]},
            {"name": "FakeEnumB", "result": "FakeEnum", "fields": [{"name": "b", "ty": "int53"}]},
            ctor("fakeIdInfo", json!([{"name": "user_id", "ty": "int53"}])),
            ctor("fakeCountInfo", json!([{"name": "count", "ty": "string"}])),
            ctor("fakeIdsInfo", json!([{"name": "ids", "ty": "vector<int53>"}])),
            ctor("fakeArr", json!([{"name": "ids", "ty": "vector<int53>"}])),
            ctor("fakeOrGate", json!([{"name": "chat_id", "ty": "int53"}])),
            ctor("fakeOrNoGate", json!([{"name": "chat_id", "ty": "int53"}])),
            ctor("fakeOrDelegateGate", json!([{"name": "chat_id", "ty": "int53"}])),
            ctor("formattedText", json!([{"name": "text", "ty": "string"}])),
            ctor("inputMessageForwarded", json!([
                {"name": "from_chat_id", "ty": "int53"},
                {"name": "message_id", "ty": "int53"}])),
            ctor("getChat", json!([{"name": "chat_id", "ty": "int53"}])),
            ctor("banFake", json!([{"name": "chat_id", "ty": "int53"}, {"name": "until_date", "ty": "int32"}])),
            ctor("fakeRename", json!([{"name": "bot_user_id", "ty": "int53"}, {"name": "revoke", "ty": "Bool"}])),
            ctor("fakeConverted", json!([{"name": "file_id", "ty": "int32"}])),
            ctor("fakeUnconverted", json!([{"name": "file_id", "ty": "int32"}])),
            ctor("fakeRename2", json!([{"name": "bot_user_id", "ty": "int53"}, {"name": "revoke", "ty": "Bool"}])),
            ctor("fakeRename3", json!([{"name": "bot_user_id", "ty": "int53"}, {"name": "revoke", "ty": "Bool"}])),
            ctor("fakeLocA", json!([{"name": "latitude", "ty": "double"}])),
            ctor("fakeLocB", json!([{"name": "live_period", "ty": "int32"}])),
            ctor("fakeEnvelope", json!([{"name": "venue", "ty": "fakeVenue"}])),
            ctor("fakeVenue", json!([{"name": "latitude", "ty": "double"}, {"name": "longitude", "ty": "double"}, {"name": "title", "ty": "string"}])),
            ctor("fakeEnvelope2", json!([{"name": "venue", "ty": "fakeVenue2"}])),
            ctor("fakeVenue2", json!([{"name": "location", "ty": "fakeLocation2"}, {"name": "title", "ty": "string"}])),
            ctor("fakeLocation2", json!([{"name": "latitude", "ty": "double"}])),
            ctor("fakeEnvelope3", json!([{"name": "venue", "ty": "fakeVenue3"}])),
            ctor("fakeVenue3", json!([{"name": "latitude", "ty": "double"}])),
            ctor("fakeBranch", json!([{"name": "set_id", "ty": "int64"}])),
            ctor("fakeRichSend", json!([{"name": "message", "ty": "inputRichMessage"}])),
            ctor("inputRichMessage", json!([{"name": "blocks", "ty": "vector<richMessageBlock>"}])),
            ctor("fakeSearch", json!([{"name": "name", "ty": "string"}, {"name": "exclude_archived", "ty": "Bool"}])),
            ctor("fakeLocalInfo", json!([{"name": "user_id", "ty": "int53"}])),
            {"name": "fakeUnionTl", "result": "FakeA", "fields": [{"name": "id", "ty": "int53"}]},
            {"name": "fakeArraySingular", "result": "FakeThing", "fields": [{"name": "id", "ty": "int53"}]},
            {"name": "fakeArrayPlural", "result": "FakeThings", "fields": [{"name": "id", "ty": "int53"}]},
            {"name": "FakeThings", "result": "FakeThings", "fields": [{"name": "items", "ty": "vector<FakeThing>"}]},
            ctor("fakeRename4", json!([{"name": "bot_user_id", "ty": "int53"}, {"name": "revoke", "ty": "Bool"}]))
        ],
        "diagnostics": [], "consts": {}, "source": {"analysis_attestation": "{\"downstream_fixpoint\": \"closed\", \"callback_bfs\": \"closed\", \"pins_verified\": true}"}
    });
    let doc_path = dir.join("documented.json");
    let obs_path = dir.join("observed.json");
    let out_path = dir.join("diff.json");
    std::fs::write(&doc_path, serde_json::to_string(&documented).unwrap()).unwrap();
    std::fs::write(&obs_path, serde_json::to_string(&observed).unwrap()).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_compare"))
        .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(),
               "--out", &out_path.to_string_lossy(), "--out-md", &dir.join("diff.md").to_string_lossy()])
        .status()
        .expect("run compare binary");
    assert!(status.success());
    let diff: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let verdict = |name: &str, prop: &str| {
        diff["method_assessments"].as_array().unwrap()
            .iter().find(|a| a["method"] == name)
            .map(|a| a["properties"][prop]["verdict"].as_str().unwrap_or("?").to_string())
            .unwrap_or_else(|| "missing".into())
    };
    assert_eq!(verdict("fakeArr", "tl_field_types"), "Equal", "array element compatibility");
    assert_eq!(verdict("fakeOrGate", "tl_field_types"), "Unknown", "or-field gate credit downgraded (Stage 1.2)");
    assert_eq!(verdict("fakeOrNoGate", "tl_field_types"), "Unknown", "or-field without gate evidence");
    assert_eq!(verdict("fakeOrDelegateGate", "tl_field_types"), "Unknown", "or-field delegate-gate credit downgraded (Stage 1.2)");
    assert_eq!(verdict("fakeFold", "tl_field_types"), "Equal", "max-overlap ctor selection");
    assert_eq!(verdict("fakeFold", "tl_schema"), "Equal", "max-overlap ctor selection (schema)");
    assert_eq!(verdict("fakePrimary", "tl_field_types"), "Unknown", "primary tier selects banFake (schema Equal below); or-field credit downgraded");
    assert_eq!(verdict("fakePrimary", "tl_schema"), "Equal", "primary tier breaks direct overlap tie (schema)");
    assert_eq!(verdict("fakeRename", "tl_field_types"), "Equal", "positional rename user_id->bot_user_id");
    assert_eq!(verdict("fakeRename", "tl_schema"), "Equal", "positional rename counts as present (schema)");
    assert_eq!(verdict("fakeConverted", "tl_field_types"), "Unknown", "idconv heuristic credit downgraded (Stage 1.2)");
    assert_eq!(verdict("fakeUnconverted", "tl_field_types"), "Unknown", "idconv field without conversion evidence stays skipped");
    assert_eq!(verdict("fakeNested", "tl_field_types"), "Equal", "depth-2 nested positional latitude/longitude");
    assert_eq!(verdict("fakeNested", "tl_schema"), "Equal", "depth-2 nested positional presence (schema)");
    assert_eq!(verdict("fakeDeep", "tl_field_types"), "Equal", "depth-3 nested positional latitude via location");
    assert_eq!(verdict("fakeDeep", "tl_schema"), "Equal", "depth-3 nested positional presence (schema)");
    assert_eq!(verdict("fakeWrongSig", "tl_field_types"), "Unknown", "wrong-overload downstream construction must not credit");
    assert_eq!(verdict("fakeZeroArg", "tl_field_types"), "NotApplicable", "zero documented args: vacuous");
    assert_eq!(verdict("fakeNoCtor", "tl_field_types"), "NotApplicable", "no TL ctor exists anywhere: server-local");
    assert_eq!(verdict("fakeLocalOnly", "tl_field_types"), "NotApplicable", "all doc args consumed locally, zero compared: vacuous NA");
    assert_eq!(verdict("fakeLocalUnread", "tl_field_types"), "Unknown", "unread doc arg: no local-consumption evidence, stays Unknown");
    assert_eq!(verdict("fakeSigToken", "tl_field_types"), "Unknown", "InputInlineQueryResult arg0 must not family-match Query* construction sig");
    assert_eq!(verdict("fakeUnionTl", "return_type"), "Unknown", "TL result for branch A must not credit branch B");
    assert_eq!(verdict("fakeArraySingular", "return_type"), "Unknown", "singular TL result does not prove array return");
    assert_eq!(verdict("fakeArrayPlural", "return_type"), "Equal", "plural TL result proves array return");
    assert_eq!(verdict("fakeArrayGlobalLeak", "return_type"), "Unknown", "another method's array serializer must not credit this method");
    // Forwarded trace maps mode_flag onto user_id (bool vs int53):
    // a real comparison happens (and mismatches) - the vacuous
    // local-consumption NA must not fire for forwarded args.
    assert_eq!(verdict("fakeLocalForwarded", "tl_field_types"), "Different", "forwarded arg compares instead of vacuous NA");
    assert_eq!(verdict("fakeLocalForwardedDown", "tl_field_types"), "Unknown", "forwarded downstream trace blocks local-consumption NA");
    assert_eq!(verdict("fakeLocalForwardedDirect", "tl_field_types"), "Unknown", "direct construction with named-origin field blocks local-consumption NA");
    assert_eq!(verdict("fakeLocalEmptyFields", "tl_field_types"), "Unknown", "empty construction trace must not mint vacuous NA");
    assert_eq!(verdict("fakeLocalShortTrace", "tl_field_types"), "Unknown", "short construction trace (len<arity) must not mint NA");
    assert_eq!(verdict("fakeLocalShortCompanion", "tl_field_types"), "Unknown", "short companion construction must block local-consumption NA");
    assert_eq!(verdict("fakeLocalArityZero", "tl_field_types"), "NotApplicable", "zero-field ctor with complete direct empty trace mints NA");
    // Stage 1.2 heuristic downgrades: name/flat-list evidence
    // must not count as compared-compatible.
    assert_eq!(verdict("fakeEnumConv", "tl_field_types"), "Unknown", "named-converter substring must not credit enum-like field");
    assert_eq!(verdict("fakeIdConv", "tl_field_types"), "Unknown", "converted_fields membership must not credit id conversion");
    assert_eq!(verdict("fakeScalarConv", "tl_field_types"), "Unknown", "any-get_* read must not credit scalar mismatch");
    assert_eq!(verdict("fakeArrayStrId", "tl_field_types"), "Unknown", "string-id array elem credit downgraded");
    assert_eq!(verdict("fakeArrayOr", "tl_field_types"), "Unknown", "or-kind array element must not credit via compat recursion");
    assert_eq!(verdict("fakeTlClosureLeak", "return_type"), "Unknown", "closure ctor vector field must not credit undispatched array return");
    {
        let arg_verdict = |name: &str, field: &str, prop: &str| {
            diff["method_arg_diffs"].as_array().unwrap()
                .iter().find(|a| a["method"] == name && a["field"] == field)
                .map(|a| a["properties"][prop]["verdict"].as_str().unwrap_or("?").to_string())
                .unwrap_or_else(|| "missing".into())
        };
        assert_eq!(arg_verdict("fakeTypeFam", "amount", "type"), "Unknown", "helper-family name match is heuristic, not Equal");
        assert_eq!(arg_verdict("fakeTypeConflict", "amount", "type"), "Unknown", "conflicting helper families are heuristic, not Different");
    }
    assert_eq!(verdict("fakeMpSubstring", "multipart"), "Unknown", "get_input_file substring without documented field must not credit");
    assert_eq!(verdict("fakeLocalDownBlocks", "tl_field_types"), "Unknown", "downstream forwarded trace blocks local-consumption NA even with direct proven construction");
    assert_eq!(verdict("fakeStemTl", "return_type"), "Unknown", "vector<FakeThing> must not credit array[FakeThingId] via TL stem rule");
    assert_eq!(verdict("fakeLocalWrongSigProven", "tl_field_types"), "Unknown", "wrong-sig downstream construction (direct=false) must not mint local-consumption NA");
    assert_eq!(verdict("fakeStemArray", "return_type"), "Unknown", "JsonMessages must not credit array[MessageId] via stem rule");
    {
        let ev_rule = |name: &str, prop: &str| {
            diff["method_assessments"].as_array().unwrap()
                .iter().find(|a| a["method"] == name)
                .and_then(|a| a["properties"][prop]["evidence"]["rule"].as_str())
                .unwrap_or("missing").to_string()
        };
        assert_eq!(ev_rule("fakeStemArray", "return_type"), "return.array-unevidenced", "stem rule must not credit array element");
        assert_eq!(ev_rule("fakeArrayGlobalLeak", "return_type"), "return.array-unevidenced", "global ser leak must not credit");
    }
    let detail = |name: &str, prop: &str| {
        diff["method_assessments"].as_array().unwrap()
            .iter().find(|a| a["method"] == name)
            .and_then(|a| a["properties"][prop]["detail"].as_str())
            .unwrap_or("missing").to_string()
    };
    assert_eq!(verdict("fakeSchemaLocal", "tl_schema"), "Unknown", "missing arg stays schema Unknown");
    assert!(detail("fakeSchemaLocal", "tl_schema").contains("all missing args read by Bot layer"), "{}", detail("fakeSchemaLocal", "tl_schema"));
    assert_eq!(verdict("fakeSchemaUnread", "tl_schema"), "Unknown");
    assert!(detail("fakeSchemaUnread", "tl_schema").contains("never read in handler/delegate facts"), "{}", detail("fakeSchemaUnread", "tl_schema"));
    assert_eq!(verdict("fakeNoCtor", "tl_schema"), "NotApplicable", "no TL ctor exists anywhere: schema NA too");
    assert_eq!(verdict("fakeBranch", "tl_field_types"), "Equal", "zero-overlap by-name ctor must not block primary search ctor");
    assert_eq!(verdict("fakeBranch", "tl_schema"), "Equal", "zero-overlap by-name ctor must not block primary (schema)");
    assert_eq!(verdict("fakeRich", "tl_field_types"), "Equal", "positional RichMessage->inputRichMessage reference credit");
    assert_eq!(verdict("fakeRichNoPos", "tl_field_types"), "Unknown", "no positional trace: reference rename not credited");
    assert_eq!(verdict("fakeRenameDown", "tl_field_types"), "Unknown", "depth-1 downstream wrong-sig construction must not credit");
    assert_eq!(verdict("fakeRenameDownOk", "tl_field_types"), "Equal", "depth-1 downstream Query-sig construction credits via call-site match");
    assert_eq!(verdict("fakeGuardTie", "tl_field_types"), "Equal", "guard-selected primary on overlap tie");
    assert_eq!(verdict("fakeGuardTieBoth", "tl_field_types"), "Unknown", "both tied primaries guarded: ambiguous");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn evidence_checker_validates_and_rejects_mutations() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = manifest.join(format!("target/test-tmp/compare-evidence-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let documented = json!({
        "methods": [
            {"name": "fakeEv", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [{"name": "caption", "required": true, "type": {"kind": "string"}}]},
            {"name": "fakeSentinel", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [{"name": "code", "required": false, "type": {"kind": "integer", "one_of": [0, 1, 2]}}]},
            {"name": "fakeStrBounds", "hasMultipart": false, "return_type": {"kind": "bool"},
             "args": [{"name": "text", "required": true, "type": {"kind": "string", "min_len": 1}}]},
            {"name": "fakeArrEv", "hasMultipart": false,
             "return_type": {"kind": "array", "items": {"kind": "reference", "name": "FakeThing"}},
             "args": []}
        ],
        "objects": []
    });
    let observed = json!({
        "helpers": [{"name": "process_fake_ev_query", "kind": "reject-if-empty"}],
        "methods": [
            {"registered_name": "fakeev", "handler": "process_fake_ev_query",
             "arg_reads": [{"field": "caption", "helper": "get_required_string_arg",
                 "args": ["ref:query", "str:caption"], "line": 7, "via": ""}],
             "downstream_arg_reads": [], "rejects": [], "delegates": [],
             "request_types": [], "response_serializers": [], "dependencies": [],
             "answer_kinds": [], "callbacks": [], "callback_result_types": []},
            {"registered_name": "fakesentinel", "handler": "process_fake_sentinel_query",
             "arg_reads": [{"field": "code", "helper": "get_integer_arg",
                 "args": ["ref:query", "str:code", "int:0"], "line": 9, "via": ""}],
             "downstream_arg_reads": [], "rejects": [], "delegates": [],
             "request_types": [], "response_serializers": [], "dependencies": [],
             "answer_kinds": [], "callbacks": [], "callback_result_types": []},
            {"registered_name": "fakearrev", "handler": "process_fake_arr_ev_query",
             "arg_reads": [], "downstream_arg_reads": [], "rejects": [], "delegates": [],
             "request_types": ["getFakeThings"], "primary_request_types": ["getFakeThings"],
             "dispatch_edges": [{"ctor": "getFakeThings", "callback": "TdOnGetFakeThingsCallback", "line": 21, "origin": ""}],
             "response_serializers": [], "dependencies": [],
             "answer_kinds": [], "callbacks": ["TdOnGetFakeThingsCallback"], "callback_result_types": ["FakeThings"]},
            {"registered_name": "fakestrbounds", "handler": "process_fake_str_bounds_query",
             "arg_reads": [{"field": "text", "helper": "get_required_string_arg",
                 "args": ["ref:query", "str:text"], "line": 11, "via": ""}],
             "downstream_arg_reads": [], "rejects": [], "delegates": [],
             "request_types": [], "response_serializers": [], "dependencies": [],
             "answer_kinds": [], "callbacks": [], "callback_result_types": []}
        ],
        "tl_constructors": [
            {"name": "getFakeThings", "result": "FakeThings", "fields": [{"name": "x", "ty": "int53"}]},
            {"name": "FakeThings", "result": "FakeThings", "fields": [{"name": "items", "ty": "vector<FakeThing>"}]}
        ],
        "serializers": [], "diagnostics": [], "consts": {},
        "source": {"analysis_attestation": "{\"downstream_fixpoint\": \"closed\", \"callback_bfs\": \"closed\", \"pins_verified\": true}"}
    });
    let doc_path = dir.join("documented.json");
    let obs_path = dir.join("observed.json");
    let out_path = dir.join("diff.json");
    std::fs::write(&doc_path, serde_json::to_string(&documented).unwrap()).unwrap();
    std::fs::write(&obs_path, serde_json::to_string(&observed).unwrap()).unwrap();
    let st = Command::new(env!("CARGO_BIN_EXE_compare"))
        .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(),
               "--out", &out_path.to_string_lossy(), "--out-md", &dir.join("diff.md").to_string_lossy()])
        .status().expect("run compare");
    assert!(st.success());
    let run_checker = |diff: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_check_evidence"))
            .args(["--documented", &doc_path.to_string_lossy(), "--observed", &obs_path.to_string_lossy(), "--diff", &diff.to_string_lossy()])
            .status().expect("run check_evidence")
    };
    // Valid diff passes (required=Equal on proven strong-reject evidence).
    assert!(run_checker(&out_path).success(), "valid evidence diff must pass checker");
    let diff: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let first_arg = |d: &serde_json::Value| {
        d["method_arg_diffs"].as_array().unwrap().iter()
            .find(|e| e["properties"]["required"]["verdict"] == "Equal")
            .expect("an Equal required entry").clone()
    };
    // Mutation 1: downgrade class proven->heuristic on an Equal verdict.
    let mut m1 = diff.clone();
    for e in m1["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["required"]["verdict"] == "Equal" {
            e["properties"]["required"]["evidence"]["class"] = json!("heuristic");
        }
    }
    let p1 = dir.join("diff-m1.json");
    std::fs::write(&p1, serde_json::to_string(&m1).unwrap()).unwrap();
    assert!(!run_checker(&p1).success(), "heuristic class on Equal must fail checker");
    // Mutation 2: delete a read ref from an Equal entry.
    let mut m2 = diff.clone();
    for e in m2["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["required"]["verdict"] == "Equal" {
            e["properties"]["required"]["evidence"]["refs"] = json!(["read:get_required_string_arg@99999"]);
        }
    }
    let p2 = dir.join("diff-m2.json");
    std::fs::write(&p2, serde_json::to_string(&m2).unwrap()).unwrap();
    assert!(!run_checker(&p2).success(), "unresolvable ref must fail checker");
    // Mutation 3: unknown rule id.
    let mut m3 = diff.clone();
    for e in m3["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["required"]["verdict"] == "Equal" {
            e["properties"]["required"]["evidence"]["rule"] = json!("required.fake-rule");
        }
    }
    let p3 = dir.join("diff-m3.json");
    std::fs::write(&p3, serde_json::to_string(&m3).unwrap()).unwrap();
    assert!(!run_checker(&p3).success(), "unknown rule must fail checker");
    // Mutation 4: verdict outside the known set.
    let mut m4 = diff.clone();
    for e in m4["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["required"]["verdict"] == "Equal" {
            e["properties"]["required"]["verdict"] = json!("Banana");
        }
    }
    let p4 = dir.join("diff-m4.json");
    std::fs::write(&p4, serde_json::to_string(&m4).unwrap()).unwrap();
    assert!(!run_checker(&p4).success(), "invalid verdict must fail checker");
    // Mutation 5: delete properties object from a field-bearing entry.
    let mut m5 = diff.clone();
    for e in m5["method_arg_diffs"].as_array_mut().unwrap() {
        e.as_object_mut().unwrap().remove("properties");
    }
    let p5 = dir.join("diff-m5.json");
    std::fs::write(&p5, serde_json::to_string(&m5).unwrap()).unwrap();
    assert!(!run_checker(&p5).success(), "omitted properties must fail checker");
    // Mutation 6: malformed @line in a read ref.
    let mut m6 = diff.clone();
    for e in m6["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["required"]["verdict"] == "Equal" {
            e["properties"]["required"]["evidence"]["refs"] = json!(["read:get_required_string_arg@garbage"]);
        }
    }
    let p6 = dir.join("diff-m6.json");
    std::fs::write(&p6, serde_json::to_string(&m6).unwrap()).unwrap();
    assert!(!run_checker(&p6).success(), "unparseable @line must fail checker");
    // Mutation 7: sentinel verdict swapped under convert-to-documented rule.
    let mut m7 = diff.clone();
    for e in m7["method_arg_diffs"].as_array_mut().unwrap() {
        if e["properties"]["sentinel"]["verdict"] == "Equal" {
            e["properties"]["sentinel"]["verdict"] = json!("Different");
        }
    }
    let p7 = dir.join("diff-m7.json");
    std::fs::write(&p7, serde_json::to_string(&m7).unwrap()).unwrap();
    assert!(!run_checker(&p7).success(), "matrix verdict swap on sentinel must fail checker");
    // Mutation 8: delete the whole sentinel arg entry (inventory omission).
    let mut m8 = diff.clone();
    m8["method_arg_diffs"].as_array_mut().unwrap().retain(|e| e["field"] != "code");
    let p8 = dir.join("diff-m8.json");
    std::fs::write(&p8, serde_json::to_string(&m8).unwrap()).unwrap();
    assert!(!run_checker(&p8).success(), "deleted arg entry must fail inventory");
    // Mutation 9: delete properties from exactly one field-bearing entry.
    let mut m9 = diff.clone();
    for e in m9["method_arg_diffs"].as_array_mut().unwrap() {
        if e["field"] == "caption" {
            e.as_object_mut().unwrap().remove("properties");
        }
    }
    let p9 = dir.join("diff-m9.json");
    std::fs::write(&p9, serde_json::to_string(&m9).unwrap()).unwrap();
    assert!(!run_checker(&p9).success(), "single-entry properties omission must fail checker");
    // Mutation 10: non-string ref.
    let mut m10 = diff.clone();
    for e in m10["method_arg_diffs"].as_array_mut().unwrap() {
        if e["field"] == "caption" {
            e["properties"]["required"]["evidence"]["refs"] = json!([42]);
        }
    }
    let p10 = dir.join("diff-m10.json");
    std::fs::write(&p10, serde_json::to_string(&m10).unwrap()).unwrap();
    assert!(!run_checker(&p10).success(), "non-string ref must fail checker");
    // Mutation 11: wrong-kind ref for the rule (attestation ref on presence.direct).
    let mut m11 = diff.clone();
    for e in m11["method_arg_diffs"].as_array_mut().unwrap() {
        if e["field"] == "caption" {
            e["properties"]["presence"]["evidence"]["refs"] = json!(["attestation:closed"]);
        }
    }
    let p11 = dir.join("diff-m11.json");
    std::fs::write(&p11, serde_json::to_string(&m11).unwrap()).unwrap();
    assert!(!run_checker(&p11).success(), "wrong-kind ref for rule must fail checker");
    // Mutation 12: strip dispatch_edges from observed - tlctor ref loses dispatch binding.
    {
        let mut obs2 = observed.clone();
        for m in obs2["methods"].as_array_mut().unwrap() {
            if m["registered_name"] == "fakearrev" {
                m["dispatch_edges"] = json!([]);
            }
        }
        let p12o = dir.join("observed-noedges.json");
        std::fs::write(&p12o, serde_json::to_string(&obs2).unwrap()).unwrap();
        let st = Command::new(env!("CARGO_BIN_EXE_check_evidence"))
            .args(["--documented", &doc_path.to_string_lossy(), "--observed", &p12o.to_string_lossy(), "--diff", &out_path.to_string_lossy()])
            .status().expect("run check_evidence noedges");
        assert!(!st.success(), "tlctor ref without dispatch edge must fail checker");
    }
    let _ = first_arg(&diff);
    let _ = std::fs::remove_dir_all(&dir);
}
