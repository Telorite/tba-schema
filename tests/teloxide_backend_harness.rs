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
