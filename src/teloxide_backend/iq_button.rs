// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InlineQueryResultsButton` generation for the teloxide
//! backend (P3): `text` plus a flattened kind enum over the
//! contract's mutually exclusive `web_app`/`start_parameter`
//! fields. Data comes from
//! `tests/fixtures/teloxide-iq-button-profile.json` (extracted
//! by `research/p3_extract_iq_button.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct IqButtonProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    pub kind_enum: KindEnumEntry,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub official_period: bool,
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
pub struct KindEnumEntry {
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    pub payload: String,
    #[serde(default)]
    pub doc: Option<String>,
}

pub fn parse_iq_button_profile(text: &str) -> Result<IqButtonProfile, String> {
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

fn validate(contract: &Contract, profile: &IqButtonProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("InlineQueryResultsButton: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "InlineQueryResultsButton: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "InlineQueryResultsButton")
        .ok_or_else(|| "contract has no object InlineQueryResultsButton".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("InlineQueryResultsButton is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "InlineQueryResultsButton",
        cfields,
        &[
            ("text", "string", true),
            ("web_app", "ref:WebAppInfo", false),
            ("start_parameter", "string", false),
        ],
    )?;
    super::pin_string_len(
        "InlineQueryResultsButton",
        cfields,
        "start_parameter",
        Some(1),
        Some(64),
    )?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != ["text", "web_app", "start_parameter"]
            .into_iter()
            .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "InlineQueryResultsButton: contract fields {contract_names:?} != expected shape"
        ));
    }
    let st = &profile.r#struct;
    {
        let keys: BTreeSet<&str> = st.fields.keys().map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = st.field_order.iter().map(|s| s.as_str()).collect();
        if keys != order_set || st.field_order.len() != keys.len() {
            return Err(format!(
                "InlineQueryResultsButton: fields {keys:?} != field_order set {order_set:?}"
            ));
        }
    }
    if st.field_order != ["text", "kind"] {
        return Err(format!(
            "InlineQueryResultsButton: field order {:?} != [text, kind]",
            st.field_order
        ));
    }
    let kind_f = st
        .fields
        .get("kind")
        .ok_or_else(|| "InlineQueryResultsButton: no kind field".to_string())?;
    if kind_f.ty != "InlineQueryResultsButtonKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "InlineQueryResultsButton.kind: must be flattened InlineQueryResultsButtonKind (wire-critical)"
                .into(),
        );
    }
    if st.fields["text"].ty != "String" {
        return Err("InlineQueryResultsButton.text: type pinned to String".into());
    }
    if !profile
        .kind_enum
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("InlineQueryResultsButtonKind: missing rename_all snake_case".into());
    }
    let variant_snakes: Vec<String> = profile
        .kind_enum
        .variants
        .iter()
        .map(|v| snake_case(&v.variant))
        .collect();
    if variant_snakes != ["web_app", "start_parameter"] {
        return Err(format!(
            "InlineQueryResultsButtonKind: variant snake names {variant_snakes:?} != contract alternatives"
        ));
    }
    for (expect_var, expect_payload) in [("WebApp", "WebAppInfo"), ("StartParameter", "String")] {
        let v = profile
            .kind_enum
            .variants
            .iter()
            .find(|v| v.variant == expect_var)
            .ok_or_else(|| format!("InlineQueryResultsButtonKind: variant {expect_var} missing"))?;
        if v.payload != expect_payload {
            return Err(format!(
                "InlineQueryResultsButtonKind.{expect_var}: payload pinned to {expect_payload}"
            ));
        }
    }
    Ok(())
}

pub fn generate_iq_button_file(
    contract: &Contract,
    profile: &IqButtonProfile,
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

    let st = &profile.r#struct;
    doc_lines(&mut out, "", &st.struct_doc);
    if !st.official_link.is_empty() && !st.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        let dot = if st.official_period { "." } else { "" };
        out.push_str(&format!(
            "/// [The official docs]({}){dot}\n",
            st.official_link
        ));
    }
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct InlineQueryResultsButton {\n");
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

    for a in &profile.kind_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum InlineQueryResultsButtonKind {\n");
    for (i, v) in profile.kind_enum.variants.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!("    {}({}),\n", v.variant, v.payload));
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
