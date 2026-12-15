// SPDX-License-Identifier: MIT
//! Byte-parity harness for the teloxide backend skeleton: lowering
//! the shared Contract (from teloxide's own pinned IR) plus the
//! typed compatibility profile must reproduce teloxide's `Schema`
//! exactly (parsed-JSON equality; object key order is not semantic
//! for `tg_categories`/`md_links` maps).
//!
//! Ignored by default because the full teloxide inputs are large
//! and live in the teloxide repo; run locally with:
//!   TBA_TELOXIDE_IR=/path/bot_api_ir.json \
//!   TBA_TELOXIDE_OVERRIDES=/path/schema_overrides.json \
//!   TBA_TELOXIDE_SCHEMA_GOLDEN=/path/schema-golden.json \
//!   cargo test --test teloxide_backend_harness -- --ignored

use std::fs;

#[test]
#[ignore = "requires teloxide IR/overrides/golden via env (see file doc)"]
fn teloxide_backend_schema_matches_teloxide_golden() {
    let ir_text = fs::read_to_string(std::env::var("TBA_TELOXIDE_IR").unwrap()).unwrap();
    let overrides_text =
        fs::read_to_string(std::env::var("TBA_TELOXIDE_OVERRIDES").unwrap()).unwrap();
    let golden_text =
        fs::read_to_string(std::env::var("TBA_TELOXIDE_SCHEMA_GOLDEN").unwrap()).unwrap();

    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let profile = tba_schema::teloxide_backend::parse_profile(&overrides_text)
        .expect("overrides parse into typed profile");
    let (schema, fallbacks) =
        tba_schema::teloxide_backend::get_schema(&contract, &profile).expect("schema builds");
    eprintln!("teloxide-backend fallback diagnostics: {}", fallbacks.len());

    let ours: serde_json::Value = serde_json::to_value(&schema).expect("schema serializes");
    let golden: serde_json::Value = serde_json::from_str(&golden_text).expect("golden parses");
    assert_eq!(ours, golden, "teloxide Schema mismatch vs teloxide golden");
}

#[test]
#[ignore = "requires teloxide checkout via env (see file doc)"]
fn teloxide_generated_files_match_tree() {
    // TBA_TELOXIDE_TREE: teloxide checkout whose generated files are
    // the oracle (origin/next tree). TBA_RUSTFMT: pinned rustfmt
    // binary (teloxide CI uses nightly-2026-04-01's rustfmt).
    let tree = std::path::PathBuf::from(std::env::var("TBA_TELOXIDE_TREE").unwrap());
    let rustfmt = std::env::var("TBA_RUSTFMT").unwrap_or_else(|_| "rustfmt".to_string());
    let toml = tree.join("rustfmt.toml");
    let ir_text = fs::read_to_string(std::env::var("TBA_TELOXIDE_IR").unwrap()).unwrap();
    let overrides_text =
        fs::read_to_string(std::env::var("TBA_TELOXIDE_OVERRIDES").unwrap()).unwrap();
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let profile = tba_schema::teloxide_backend::parse_profile(&overrides_text)
        .expect("overrides parse into typed profile");
    let (schema, _) =
        tba_schema::teloxide_backend::get_schema(&contract, &profile).expect("schema builds");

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
            &toml,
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
        &toml,
    );
    if ours_forward != existing_macros {
        diffs.push("src/local_macros.rs".to_string());
    }
    let expected_types_check = fs::read_to_string(
        tree.join("crates/teloxide-core/src/codegen/schema_check/rust_types_check_tests.rs"),
    )
    .unwrap_or_default();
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
