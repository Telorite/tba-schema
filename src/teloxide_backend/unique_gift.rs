// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `UniqueGiftInfo` generation for the teloxide backend (P3):
//! plain struct plus the `UniqueGiftOrigin` string enum. Teloxide
//! diverges from the documented contract by one fork-only field
//! (`last_resale_star_count`, absent from the documented IR) and
//! by deriving `origin` as a typed enum over the documented
//! string `one_of`. Both divergences are validated against the
//! contract/profile. Data comes from
//! `tests/fixtures/teloxide-unique-gift-profile.json` (extracted
//! by `research/p3_extract_unique_gift.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UniqueGiftProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    pub r#struct: StructEntry,
    pub origin_enum: OriginEnumEntry,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub blank_before: bool,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct OriginEnumEntry {
    pub name: String,
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<String>,
}

pub fn parse_unique_gift_profile(text: &str) -> Result<UniqueGiftProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn doc_lines(out: &mut String, indent: &str, doc: &str) {
    for line in doc.lines() {
        if line.is_empty() {
            out.push_str(&format!("{indent}///\n"));
        } else {
            out.push_str(&format!("{indent}/// {line}\n"));
        }
    }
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

/// Teloxide-only field absent from the documented IR (evidence:
/// `types/unique_gift_info.rs` in the pinned teloxide tree).
const FORK_ONLY_FIELDS: &[&str] = &["last_resale_star_count"];

fn validate(contract: &Contract, profile: &UniqueGiftProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() || !profile.header_uses[0].starts_with("use crate::types::") {
        return Err(
            "UniqueGiftInfo: header_uses must be non-empty and start with the crate::types import"
                .into(),
        );
    }
    if profile.origin_enum.name != "UniqueGiftOrigin" {
        return Err(format!(
            "UniqueGiftInfo: origin enum name {:?} != UniqueGiftOrigin (dedicated module)",
            profile.origin_enum.name
        ));
    }
    if profile.origin_enum.variants.is_empty() {
        return Err("UniqueGiftOrigin: no variants in profile".into());
    }
    {
        let uniq: BTreeSet<&str> = profile
            .origin_enum
            .variants
            .iter()
            .map(|s| s.as_str())
            .collect();
        if uniq.len() != profile.origin_enum.variants.len() {
            return Err("UniqueGiftOrigin: duplicate variants".into());
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "UniqueGiftInfo")
        .ok_or_else(|| "contract has no object UniqueGiftInfo".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("UniqueGiftInfo is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "UniqueGiftInfo",
        cfields,
        &[
            ("gift", "ref:UniqueGift", true),
            ("origin", "string", true),
            ("text", "string", false),
            ("entities", "array:ref:MessageEntity", false),
            ("is_private", "bool:true", false),
            ("last_resale_currency", "string", false),
            ("last_resale_amount", "int", false),
            ("owned_gift_id", "string", false),
            ("transfer_star_count", "int", false),
            ("next_transfer_date", "int", false),
        ],
    )?;
    super::pin_string_one_of(
        "UniqueGiftInfo",
        cfields,
        "last_resale_currency",
        &["XTR", "TON"],
    )?;
    super::pin_unbounded(
        "UniqueGiftInfo",
        cfields,
        &[
            "last_resale_amount",
            "transfer_star_count",
            "next_transfer_date",
        ],
    )?;
    let profile_fields: BTreeSet<&str> =
        profile.r#struct.fields.keys().map(|s| s.as_str()).collect();
    let mut want: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    for extra in FORK_ONLY_FIELDS {
        if want.contains(extra) {
            return Err(format!(
                "UniqueGiftInfo: fork-only field {extra} is now in the contract (stale classification)"
            ));
        }
        want.insert(extra);
    }
    if profile_fields != want {
        return Err(format!(
            "UniqueGiftInfo: profile fields {profile_fields:?} != contract + fork-only {want:?}"
        ));
    }
    let order_set: BTreeSet<&str> = profile
        .r#struct
        .field_order
        .iter()
        .map(|s| s.as_str())
        .collect();
    if order_set != profile_fields || profile.r#struct.field_order.len() != profile_fields.len() {
        return Err("UniqueGiftInfo: field_order is not a permutation of profile fields".into());
    }
    // origin: contract string one_of == snake_case(enum variants).
    let origin_cf = cfields
        .iter()
        .find(|f| f.name == "origin")
        .ok_or_else(|| "UniqueGiftInfo.origin missing in contract".to_string())?;
    let one_of: &[String] = match &origin_cf.ty {
        Ty::Str { one_of, .. } => one_of,
        other => {
            return Err(format!(
                "UniqueGiftInfo.origin: contract type must be string enum, got {other:?}"
            ));
        }
    };
    let expect: Vec<String> = profile
        .origin_enum
        .variants
        .iter()
        .map(|v| snake_case(v))
        .collect();
    if expect != one_of {
        return Err(format!(
            "UniqueGiftInfo.origin: enum snake names {expect:?} != contract one_of {one_of:?}"
        ));
    }
    if !profile
        .origin_enum
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("UniqueGiftOrigin: missing rename_all snake_case (wire-critical)".into());
    }
    if profile.r#struct.fields["origin"].ty != profile.origin_enum.name {
        return Err(format!(
            "UniqueGiftInfo.origin: profile type {:?} != enum {}",
            profile.r#struct.fields["origin"].ty, profile.origin_enum.name
        ));
    }
    Ok(())
}

pub fn generate_unique_gift_file(
    contract: &Contract,
    profile: &UniqueGiftProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    for line in &profile.header_uses {
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');

    let st = &profile.r#struct;
    doc_lines(&mut out, "", &st.struct_doc);
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct UniqueGiftInfo {\n");
    for (i, fname) in st.field_order.iter().enumerate() {
        let f = &st.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    doc_lines(&mut out, "", &profile.origin_enum.doc);
    for a in &profile.origin_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub enum {} {{\n", profile.origin_enum.name));
    for v in &profile.origin_enum.variants {
        out.push_str(&format!("    {v},\n"));
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
