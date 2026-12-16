// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `StickerSet` generation for the teloxide backend (P3): the
//! contract's `sticker_type` discriminator plus kind flags are
//! modelled as one flattened `StickerType` enum field, with
//! `Deref` to it. Data comes from
//! `tests/fixtures/teloxide-sticker-set-profile.json` (extracted
//! by `research/p3_extract_sticker_set.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StickerSetProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    #[serde(default)]
    pub deref_doc: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub official_link: String,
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

pub fn parse_sticker_set_profile(text: &str) -> Result<StickerSetProfile, String> {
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

fn validate(contract: &Contract, profile: &StickerSetProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("StickerSet: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "StickerSet: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "StickerSet")
        .ok_or_else(|| "contract has no object StickerSet".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("StickerSet is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "StickerSet",
        cfields,
        &[
            ("name", "string", true),
            ("title", "string", true),
            ("sticker_type", "string", true),
            ("stickers", "array:ref:Sticker", true),
            ("thumbnail", "ref:PhotoSize", false),
        ],
    )?;
    super::pin_string_one_of(
        "StickerSet",
        cfields,
        "sticker_type",
        &["regular", "mask", "custom_emoji"],
    )?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != ["name", "title", "sticker_type", "stickers", "thumbnail"]
            .into_iter()
            .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "StickerSet: contract fields {contract_names:?} != expected shape"
        ));
    }
    let st = &profile.r#struct;
    if st.field_order != ["name", "title", "kind", "stickers", "thumbnail"] {
        return Err(format!(
            "StickerSet: field order {:?} != [name, title, kind, stickers, thumbnail]",
            st.field_order
        ));
    }
    let keys: BTreeSet<&str> = st.fields.keys().map(|s| s.as_str()).collect();
    if keys
        != st
            .field_order
            .iter()
            .map(|s| s.as_str())
            .collect::<BTreeSet<_>>()
    {
        return Err("StickerSet: fields keys != field_order set".into());
    }
    let kind_f = st
        .fields
        .get("kind")
        .ok_or_else(|| "StickerSet: no kind field".to_string())?;
    if kind_f.ty != "StickerType" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err("StickerSet.kind: must be flattened StickerType (wire-critical)".into());
    }
    for (fname, expect) in [
        ("name", "String"),
        ("title", "String"),
        ("stickers", "Vec<Sticker>"),
        ("thumbnail", "Option<PhotoSize>"),
    ] {
        if st.fields[fname].ty != expect {
            return Err(format!("StickerSet.{fname}: type pinned to {expect}"));
        }
    }
    Ok(())
}

pub fn generate_sticker_set_file(
    contract: &Contract,
    profile: &StickerSetProfile,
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
        out.push_str(&format!("/// [The official docs]({}).\n", st.official_link));
    }
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct StickerSet {\n");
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

    doc_lines(&mut out, "", &profile.deref_doc);
    out.push_str("impl Deref for StickerSet {\n    type Target = StickerType;\n\n    fn deref(&self) -> &Self::Target {\n        &self.kind\n    }\n}\n");
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
