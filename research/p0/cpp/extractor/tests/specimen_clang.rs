//! Specimen round-trip: hand-written fake Client TU -> real Clang
//! AST dump -> extractor binary -> Observed IR facts checked
//! against hand-written expectations derived independently by
//! reading the specimen source (never from extractor output).
//!
//! Skipped visibly when no clang++ is available (local
//! development); set TBA_CPP_SKIP_CLANG_SPECIMENS=1 to skip too,
//! or TBA_CPP_REQUIRE_CLANG=1 in CI to fail loudly instead.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn clang() -> Option<PathBuf> {
    if std::env::var_os("TBA_CPP_REQUIRE_CLANG").is_some() {
        // CI gate mode: a missing clang must fail loudly
        // instead of silently skipping the specimen checks.
        let found = std::env::var_os("CLANGXX")
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .or_else(|| PathBuf::from("/usr/bin/clang++").exists().then(|| PathBuf::from("/usr/bin/clang++")));
        assert!(found.is_some(), "TBA_CPP_REQUIRE_CLANG set but no clang++ found (CLANGXX or /usr/bin/clang++)");
        return found;
    }
    if std::env::var_os("TBA_CPP_SKIP_CLANG_SPECIMENS").is_some() {
        return None;
    }
    if let Some(p) = std::env::var_os("CLANGXX") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    let pb = PathBuf::from("/usr/bin/clang++");
    pb.exists().then_some(pb)
}

static OBSERVED: OnceLock<Value> = OnceLock::new();

fn observed() -> &'static Value {
    OBSERVED.get_or_init(|| {
        let Some(clang) = clang() else {
            eprintln!("skipping specimen: no clang++ available");
            return Value::Null;
        };
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let pid = std::process::id();
        let root = manifest.join(format!("target/test-tmp/specimen-{pid}"));
        let src_dir = root.join("telegram-bot-api/telegram-bot-api");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(root.join("build-server")).unwrap();
        std::fs::write(src_dir.join("Client.h"), include_str!("specimen/Client.h")).unwrap();
        std::fs::write(src_dir.join("Client.cpp"), include_str!("specimen/Client.cpp")).unwrap();
        let cpp = src_dir.join("Client.cpp");
        let compile_db = serde_json::json!([{
            "directory": src_dir.to_string_lossy(),
            "file": cpp.to_string_lossy(),
            "arguments": [clang.to_string_lossy(), "-std=c++17", "-fsyntax-only",
                          "-I", src_dir.to_string_lossy(), cpp.to_string_lossy()]
        }]);
        std::fs::write(
            root.join("build-server/compile_commands.json"),
            serde_json::to_string(&compile_db).unwrap(),
        )
        .unwrap();
        let out = root.join("observed-ir.json");
        let status = Command::new(env!("CARGO_BIN_EXE_tba-cpp-extractor"))
            .args(["--root", &root.to_string_lossy(), "--out", &out.to_string_lossy(), "--refresh"])
            .current_dir(manifest)
            .status()
            .expect("run extractor binary");
        assert!(status.success(), "extractor failed on specimen root");
        serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap()
    })
}

fn method<'a>(obs: &'a Value, name: &str) -> &'a Value {
    obs["methods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["registered_name"] == name)
        .unwrap_or_else(|| panic!("method {name} missing"))
}

fn source_line_of(anchor: &str) -> u64 {
    // Independently derive expected line from specimen source text.
    include_str!("specimen/Client.cpp")
        .lines()
        .position(|l| l.contains(anchor))
        .map(|i| i as u64 + 1)
        .unwrap_or_else(|| panic!("anchor {anchor} not in specimen"))
}

#[test]
fn specimen_all() {
    let obs = observed();
    if obs.is_null() {
        return; // skipped: no clang
    }
    // Helper classification from real bodies.
    let helpers: Vec<&Value> = obs["helpers"].as_array().unwrap().iter().collect();
    let kind = |n: &str| {
        helpers
            .iter()
            .find(|h| h["name"] == n)
            .map(|h| h["kind"].as_str().unwrap_or(""))
            .unwrap_or("?")
    };
    assert_eq!(kind("get_integer_arg"), "clamp");
    assert_eq!(kind("get_required_string_arg"), "reject-if-empty");

    // Inventory: first registration wins for duplicates; aliases share handler.
    let getme = method(obs, "getme");
    assert_eq!(getme["handler"], "process_get_me_query");
    assert_eq!(method(obs, "getchatmembercount")["handler"], "process_alias_query");
    assert_eq!(method(obs, "getchatmemberscount")["handler"], "process_alias_query");
    // on_cmd textual special case.
    assert_eq!(method(obs, "close")["handler"], "on_cmd-special-case:close");

    // process_fake_query facts.
    let fake = method(obs, "fake");
    let read = |f: &str| {
        fake["arg_reads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["field"] == f)
            .unwrap_or_else(|| panic!("read {f} missing in {:?}", fake["arg_reads"]))
    };
    let limit = read("limit");
    assert_eq!(limit["helper"], "get_integer_arg");
    assert_eq!(limit["line"], source_line_of("\"limit\", 100"));
    assert!(limit["args"].as_array().unwrap().iter().any(|a| a == "int:100"));
    assert!(limit["args"].as_array().unwrap().iter().any(|a| a == "int:50"));
    let position = read("position");
    assert!(position["args"].as_array().unwrap().iter().any(|a| a == "int:-1"), "{position}");
    let timeout = read("timeout");
    assert!(
        timeout["args"].as_array().unwrap().iter().any(|a| a == "32/*LONG_POLL_MAX_TIMEOUT*/"),
        "{timeout}"
    );
    // Direct chat_id read (in .empty() check) and macro read resolve
    // to their own call-site lines.
    let chat_direct = fake["arg_reads"].as_array().unwrap().iter()
        .find(|a| a["field"] == "chat_id" && a["helper"] == "direct-query-arg")
        .expect("direct chat_id read");
    assert_eq!(chat_direct["line"], source_line_of("query->arg(\"chat_id\").empty()"));
    let chat_macro = fake["arg_reads"].as_array().unwrap().iter()
        .find(|a| a["field"] == "chat_id" && a["helper"] == "get_user_id")
        .expect("macro chat_id read");
    assert_eq!(chat_macro["line"], source_line_of("TRY_RESULT_ASSIGN(uid, get_user_id"));
    // Dependency: has_arg("text") guards caption read.
    let deps = fake["dependencies"].as_array().unwrap();
    assert!(
        deps.iter().any(|d| d["condition_field"] == "text"
            && d["conditioned_fields"].as_array().unwrap().iter().any(|f| f == "caption")),
        "{deps:?}"
    );
    // Lambda-body read is walked (via unattributed).
    assert!(fake["arg_reads"].as_array().unwrap().iter().any(|a| a["field"] == "in_lambda"));
    // Handler direct reject.
    assert!(fake["rejects"].as_array().unwrap().iter().any(|r| {
        r["error_code"] == "400"
            && r["messages"].as_array().unwrap().iter().any(|m| m == "bad")
    }));

    // Delegate chain depth >= 2 (fixpoint): process_a -> do_b -> do_c.
    let a = method(obs, "a");
    let downstream_fields: Vec<&str> = a["downstream_arg_reads"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["field"].as_str())
        .collect();
    assert!(downstream_fields.contains(&"deep_field"), "{downstream_fields:?}");
    assert!(downstream_fields.contains(&"too_deep"), "fixpoint: {downstream_fields:?}");
    assert!(a["request_types"].as_array().unwrap().iter().any(|t| t == "sendMessage"));

    // Serializer JsonPhoto: discriminator consts + conditions.
    let ser = obs["serializers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["class"] == "JsonPhoto")
        .expect("JsonPhoto serializer");
    let field = |k: &str| {
        ser["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["key"] == k)
            .unwrap_or_else(|| panic!("serializer field {k} missing"))
    };
    assert_eq!(field("type")["const_value"], "photo");
    assert_eq!(field("verified")["const_value"], "true");
    assert_eq!(field("kind")["const_value"], "freeform|solid");
    assert!(field("id")["const_value"].is_null());
    assert_eq!(field("legacy_id")["conditions"].as_array().unwrap().len(), 1);
    assert_eq!(field("name")["conditions"].as_array().unwrap().len(), 0);
}
