// SPDX-License-Identifier: MIT
//! Byte-parity harness for the teloxide backend: lowering the
//! shared Contract (from teloxide's own pinned IR) plus the typed
//! compatibility profile must reproduce teloxide's `Schema` and
//! generated files exactly. Fixtures are committed under
//! `tests/fixtures/teloxide/` (see its README for provenance);
//! env vars `TBA_TELOXIDE_IR` / `TBA_TELOXIDE_OVERRIDES` /
//! `TBA_TELOXIDE_SCHEMA_GOLDEN` / `TBA_TELOXIDE_TREE` override the
//! fixture locations for local runs against a teloxide checkout.
//!
//! The generated-files test additionally needs teloxide's pinned
//! nightly rustfmt (`TBA_RUSTFMT`); without a nightly rustfmt it
//! skips locally, and CI sets `TBA_REQUIRE_PINNED_RUSTFMT=1` to
//! make a missing/wrong formatter a hard failure.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture_or_env(var: &str, rel: &str) -> String {
    match std::env::var(var) {
        Ok(v) => fs::read_to_string(v).unwrap(),
        Err(_) => {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        }
    }
}

fn load_schema() -> (
    tba_schema::contract::Contract,
    tba_schema::teloxide_backend::Schema,
    Vec<String>,
) {
    let ir_text = fixture_or_env("TBA_TELOXIDE_IR", "tests/fixtures/teloxide/bot_api_ir.json");
    let overrides_text = fixture_or_env(
        "TBA_TELOXIDE_OVERRIDES",
        "tests/fixtures/teloxide/schema_overrides.json",
    );
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let profile = tba_schema::teloxide_backend::parse_profile(&overrides_text)
        .expect("overrides parse into typed profile");
    let (schema, fallbacks) =
        tba_schema::teloxide_backend::get_schema(&contract, &profile).expect("schema builds");
    (contract, schema, fallbacks)
}

#[test]
fn teloxide_backend_schema_matches_teloxide_golden() {
    let (_contract, schema, fallbacks) = load_schema();
    let golden_text = fixture_or_env(
        "TBA_TELOXIDE_SCHEMA_GOLDEN",
        "tests/fixtures/teloxide/schema-golden.json",
    );
    let ours: serde_json::Value = serde_json::to_value(&schema).expect("schema serializes");
    let golden: serde_json::Value = serde_json::from_str(&golden_text).expect("golden parses");
    assert_eq!(ours, golden, "teloxide Schema mismatch vs teloxide golden");
    assert!(
        fallbacks.is_empty(),
        "no silent fallbacks expected on pinned inputs: {fallbacks:?}"
    );
}

#[test]
fn teloxide_generated_files_match_tree() {
    let tree_env = std::env::var("TBA_TELOXIDE_TREE").ok();
    let rustfmt = std::env::var("TBA_RUSTFMT").unwrap_or_else(|_| "rustfmt".to_string());
    let version = Command::new(&rustfmt)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if !version.contains("nightly") {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_REQUIRE_PINNED_RUSTFMT set but rustfmt is not nightly: {version}");
        }
        eprintln!(
            "skipping generated-files parity (rustfmt is not nightly; set TBA_RUSTFMT to teloxide's pinned nightly rustfmt)"
        );
        return;
    }
    let tree: PathBuf = match tree_env {
        Some(t) => PathBuf::from(t),
        None => {
            // Fall back to the fixture IR's sibling tree layout is not
            // available in-repo; the tree checkout is required for
            // expected generated files.
            if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
                panic!("TBA_TELOXIDE_TREE is required in this environment");
            }
            eprintln!("skipping generated-files parity (TBA_TELOXIDE_TREE unset)");
            return;
        }
    };
    let toml = tree.join("rustfmt.toml");
    let (_contract, schema, _) = load_schema();

    let mut diffs = Vec::new();
    let expected_setters =
        fs::read_to_string(tree.join("crates/teloxide-core/src/payloads/setters.rs")).unwrap();
    let ours = tba_schema::teloxide_backend::generate_setters_contents(&schema, &rustfmt, &toml);
    if ours != expected_setters {
        diffs.push("src/payloads/setters.rs".to_string());
    }
    let existing_mods =
        fs::read_to_string(tree.join("crates/teloxide-core/src/payloads.rs")).unwrap();
    let ours_mods = tba_schema::teloxide_backend::generate_payload_mods_contents(
        &schema,
        &existing_mods,
        &rustfmt,
        &toml,
    );
    if ours_mods != existing_mods {
        diffs.push("src/payloads.rs".to_string());
    }
    for (name, contents) in
        tba_schema::teloxide_backend::payloads::generate_payload_files(&schema, &rustfmt, &toml)
    {
        let expected =
            fs::read_to_string(tree.join("crates/teloxide-core/src/payloads").join(&name))
                .unwrap_or_default();
        if contents != expected {
            diffs.push(format!("src/payloads/{name}"));
        }
    }
    let existing_requester =
        fs::read_to_string(tree.join("crates/teloxide-core/src/requests/requester.rs")).unwrap();
    let ours_requester =
        tba_schema::teloxide_backend::requester::generate_requester_methods_contents(
            &schema,
            &existing_requester,
            &rustfmt,
            &Path::new(&toml),
        );
    if ours_requester != existing_requester {
        diffs.push("src/requests/requester.rs".to_string());
    }
    let existing_macros =
        fs::read_to_string(tree.join("crates/teloxide-core/src/local_macros.rs")).unwrap();
    let ours_forward = tba_schema::teloxide_backend::requester::generate_requester_forward_contents(
        &schema,
        &existing_macros,
        &rustfmt,
        &Path::new(&toml),
    );
    if ours_forward != existing_macros {
        diffs.push("src/local_macros.rs".to_string());
    }
    let expected_types_check = fs::read_to_string(
        tree.join("crates/teloxide-core/src/codegen/schema_check/rust_types_check_tests.rs"),
    )
    .unwrap_or_default();
    let (contract, _, _) = load_schema();
    let ours_types_check = tba_schema::teloxide_backend::types_check::generate_types_check_contents(
        &contract, &rustfmt, &toml,
    );
    if ours_types_check != expected_types_check {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(&path, &ours_types_check);
        }
        diffs.push("src/codegen/schema_check/rust_types_check_tests.rs".to_string());
    }
    assert!(
        diffs.is_empty(),
        "generated file diffs vs teloxide tree: {diffs:?}"
    );
}
