// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `ResponseParameters` generation for the teloxide backend (P3):
//! teloxide models the two optional contract fields as one
//! externally-tagged enum (`{"migrate_to_chat_id": …}` /
//! `{"retry_after": …}`). Validated against the contract field
//! set. Data comes from
//! `tests/fixtures/teloxide-response-params-profile.json`
//! (extracted by `research/p3_extract_response_params.py`).

use serde::Deserialize;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ResponseParamsProfile {
    pub enum_name: String,
    #[serde(default)]
    pub enum_doc: String,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    pub variants: Vec<VariantEntry>,
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    pub payload: String,
    #[serde(default)]
    pub doc: Option<String>,
}

pub fn parse_response_params_profile(text: &str) -> Result<ResponseParamsProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn snake_case(name: &str) -> String {
    let mut s = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            s.push('_');
        }
        s.push(c.to_ascii_lowercase());
    }
    s
}

fn validate(contract: &Contract, profile: &ResponseParamsProfile) -> Result<(), String> {
    if profile.enum_name != "ResponseParameters" {
        return Err(format!(
            "response params module is dedicated to ResponseParameters, got {:?}",
            profile.enum_name
        ));
    }
    if profile.header_uses.is_empty() {
        return Err("ResponseParameters: header_uses must be non-empty".into());
    }
    if !profile
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("ResponseParameters: missing rename_all snake_case (wire-critical)".into());
    }
    {
        let names: std::collections::BTreeSet<&str> = profile
            .variants
            .iter()
            .map(|v| v.variant.as_str())
            .collect();
        if names.len() != profile.variants.len() || profile.variants.is_empty() {
            return Err("ResponseParameters: variants empty or duplicated".into());
        }
    }
    for (expect_var, expect_payload) in [("MigrateToChatId", "ChatId"), ("RetryAfter", "Seconds")] {
        let v = profile
            .variants
            .iter()
            .find(|v| v.variant == expect_var)
            .ok_or_else(|| format!("ResponseParameters: variant {expect_var} missing"))?;
        if v.payload != expect_payload {
            return Err(format!(
                "ResponseParameters.{expect_var}: payload pinned to {expect_payload}"
            ));
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "ResponseParameters")
        .ok_or_else(|| "contract has no object ResponseParameters".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("ResponseParameters is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "ResponseParameters",
        cfields,
        &[
            ("migrate_to_chat_id", "int", false),
            ("retry_after", "int", false),
        ],
    )?;
    super::pin_unbounded(
        "ResponseParameters",
        cfields,
        &["migrate_to_chat_id", "retry_after"],
    )?;
    let contract_names: std::collections::BTreeSet<&str> =
        cfields.iter().map(|f| f.name.as_str()).collect();
    let variant_names: std::collections::BTreeSet<String> = profile
        .variants
        .iter()
        .map(|v| snake_case(&v.variant))
        .collect();
    let variant_refs: std::collections::BTreeSet<&str> =
        variant_names.iter().map(|s| s.as_str()).collect();
    if contract_names != variant_refs {
        return Err(format!(
            "ResponseParameters: contract fields {contract_names:?} != variant snake names {variant_refs:?}"
        ));
    }
    if cfields.iter().any(|f| f.required) {
        return Err("ResponseParameters: contract fields must all be optional".into());
    }
    Ok(())
}

pub fn generate_response_params_file(
    contract: &Contract,
    profile: &ResponseParamsProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    for (i, line) in profile.header_uses.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if profile.header_blank_after.contains(&i) {
            out.push('\n');
        }
    }
    out.push('\n');
    for line in profile.enum_doc.lines() {
        if line.is_empty() {
            out.push_str("///\n");
        } else {
            out.push_str(&format!("/// {line}\n"));
        }
    }
    if !profile.official_link.is_empty() && !profile.enum_doc.contains("[The official docs](") {
        if !profile.enum_doc.is_empty() {
            out.push_str("///\n");
        }
        out.push_str(&format!(
            "/// [The official docs]({}).\n",
            profile.official_link
        ));
    }
    for a in &profile.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub enum {} {{\n", profile.enum_name));
    for (i, v) in profile.variants.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(doc) = &v.doc {
            for line in doc.lines() {
                if line.is_empty() {
                    out.push_str("    ///\n");
                } else {
                    out.push_str(&format!("    /// {line}\n"));
                }
            }
        }
        out.push_str(&format!("    {}({}),\n", v.variant, v.payload));
    }
    out.push_str("}\n");
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
