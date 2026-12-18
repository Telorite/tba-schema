// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InaccessibleMessage` generation for the teloxide backend
//! (P3 flatten-kind): teloxide drops the contract's constant
//! `date` field from the struct (message_id flattened), and its
//! custom `Serialize` re-emits `date` from a policy constant via a
//! wire helper struct. The current Rust layout additionally allows
//! legacy omission only on direct deserialization. Data comes from
//! `tests/fixtures/teloxide-inaccessible-profile.json` (extracted
//! by `research/p3_extract_inaccessible.py`). Codec scaffolding uses
//! the profile's fields and policy. The
//! handwritten `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InaccessibleProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    #[serde(default)]
    pub wire_doc: String,
    #[serde(default)]
    pub wire_attrs: Vec<String>,
    pub wire_fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub wire_field_order: Vec<String>,
    pub date_const_path: String,
    pub date_const_name: String,
    #[serde(default)]
    pub current_direct_date_decode: Option<DirectDateDecode>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectDateDecode {
    AllowMissingValidateZero,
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
}

pub fn parse_inaccessible_profile(text: &str) -> Result<InaccessibleProfile, String> {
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

fn validate(
    contract: &Contract,
    profile: &InaccessibleProfile,
    current_types: bool,
) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("InaccessibleMessage: header_uses must be non-empty".into());
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "InaccessibleMessage")
        .ok_or_else(|| "contract has no object InaccessibleMessage".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("InaccessibleMessage is not a struct object in the contract".into());
    };
    // Field pins include the required Integer and its exact zero/no-default
    // facets. The Rust reader's legacy omission rule is not a wire default.
    super::pin_field_kinds(
        "InaccessibleMessage",
        cfields,
        &[
            ("chat", "ref:Chat", true),
            ("message_id", "int", true),
            ("date", "int", true),
        ],
    )?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != ["chat", "message_id", "date"]
            .into_iter()
            .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "InaccessibleMessage: contract fields {contract_names:?} != [chat, message_id, date]"
        ));
    }
    // date must be the documented always-0 discriminator.
    let date_f = cfields.iter().find(|f| f.name == "date").unwrap();
    if !matches!(&date_f.ty, Ty::Int { .. }) || !date_f.description.starts_with("Always 0") {
        return Err(format!(
            "InaccessibleMessage.date: contract must document the always-0 discriminator, got description {:?}",
            date_f.description
        ));
    }
    if current_types {
        if !matches!(
            profile.current_direct_date_decode,
            Some(DirectDateDecode::AllowMissingValidateZero)
        ) {
            return Err("InaccessibleMessage: no reviewed current direct date policy".into());
        }
        if !profile
            .header_uses
            .iter()
            .any(|line| line == "use serde::{Deserialize, Serialize, Serializer};")
            || !profile
                .struct_attrs
                .iter()
                .any(|attr| attr == "#[derive(Clone, Debug, PartialEq, Deserialize)]")
        {
            return Err("InaccessibleMessage: unexpected archived derives or imports".into());
        }
    }
    // Key sets exact (no stale/orphan entries).
    let field_keys: BTreeSet<&str> = profile.fields.keys().map(|s| s.as_str()).collect();
    if field_keys != ["chat", "message_id"].into_iter().collect::<BTreeSet<_>>() {
        return Err(format!(
            "InaccessibleMessage: profile field keys {field_keys:?} != [chat, message_id]"
        ));
    }
    let wire_keys: BTreeSet<&str> = profile.wire_fields.keys().map(|s| s.as_str()).collect();
    if wire_keys
        != ["chat", "message_id", "date"]
            .into_iter()
            .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "InaccessibleMessageWire: field keys {wire_keys:?} != [chat, message_id, date]"
        ));
    }
    // Wire-critical derives.
    if !profile
        .struct_attrs
        .iter()
        .any(|a| a.contains("Deserialize"))
    {
        return Err("InaccessibleMessage: struct_attrs missing Deserialize derive".into());
    }
    if !profile.wire_attrs.iter().any(|a| a.contains("Serialize")) {
        return Err("InaccessibleMessageWire: wire_attrs missing Serialize derive".into());
    }
    // Wire field pins (the fixed Serialize template assumes them).
    if profile.wire_fields["chat"].ty != "&'a Chat"
        || profile.wire_fields["message_id"].ty != "MessageId"
        || profile.wire_fields["message_id"].attrs != ["#[serde(flatten)]"]
    {
        return Err(
            "InaccessibleMessageWire: chat/message_id types+flatten pinned (template assumption)"
                .into(),
        );
    }
    if profile.date_const_path != "inaccessible_message_policy" {
        return Err(format!(
            "InaccessibleMessage: date const path {:?} != inaccessible_message_policy",
            profile.date_const_path
        ));
    }
    // header_blank_after: strictly increasing, in range.
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "InaccessibleMessage: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // Teloxide struct: chat + flattened message_id; wire adds date.
    if profile.field_order != ["chat", "message_id"]
        || profile.wire_field_order != ["chat", "message_id", "date"]
    {
        return Err(format!(
            "InaccessibleMessage: field orders {:?} / {:?} != [chat, message_id] / [+date]",
            profile.field_order, profile.wire_field_order
        ));
    }
    let mid = profile
        .fields
        .get("message_id")
        .ok_or_else(|| "InaccessibleMessage: no message_id field".to_string())?;
    if mid.ty != "MessageId" || mid.attrs != ["#[serde(flatten)]"] {
        return Err(
            "InaccessibleMessage.message_id: must be flattened MessageId (wire-critical)".into(),
        );
    }
    let chat_f = profile
        .fields
        .get("chat")
        .ok_or_else(|| "InaccessibleMessage: no chat field".to_string())?;
    if chat_f.ty != "Chat" {
        return Err("InaccessibleMessage.chat: type must be Chat".into());
    }
    if profile.wire_fields.get("date").map(|f| f.ty.as_str()) != Some("i64") {
        return Err("InaccessibleMessageWire.date: type must be i64".into());
    }
    if profile.date_const_name != "INACCESSIBLE_DATE" {
        return Err(format!(
            "InaccessibleMessage: date const name {:?} != INACCESSIBLE_DATE",
            profile.date_const_name
        ));
    }
    Ok(())
}

pub fn generate_inaccessible_file(
    contract: &Contract,
    profile: &InaccessibleProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_inaccessible_file_for_layout(contract, profile, rustfmt, rustfmt_toml, false)
}

pub fn generate_inaccessible_file_for_layout(
    contract: &Contract,
    profile: &InaccessibleProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    current_types: bool,
) -> Result<String, String> {
    validate(contract, profile, current_types)?;
    let mut out = String::new();
    for (i, line) in profile.header_uses.iter().enumerate() {
        if current_types && line == "use serde::{Deserialize, Serialize, Serializer};" {
            out.push_str("use serde::{de, Deserialize, Deserializer, Serialize, Serializer};");
        } else {
            out.push_str(line);
        }
        out.push('\n');
        if profile.header_blank_after.contains(&i) {
            out.push('\n');
        }
    }
    out.push('\n');

    doc_lines(&mut out, "", &profile.struct_doc);
    if current_types {
        doc_lines(
            &mut out,
            "",
            concat!(
                "\nOlder archives may omit the `date` discriminator. If present, it must be\n",
                "the integer zero; serialization always writes it.",
            ),
        );
    }
    for a in &profile.struct_attrs {
        if current_types && a == "#[derive(Clone, Debug, PartialEq, Deserialize)]" {
            out.push_str("#[derive(Clone, Debug, PartialEq)]\n");
        } else {
            out.push_str(&format!("{a}\n"));
        }
    }
    out.push_str("pub struct InaccessibleMessage {\n");
    for fname in &profile.field_order {
        let f = &profile.fields[fname];
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &f.attrs {
            if current_types && a == "#[serde(flatten)]" {
                out.push_str("    #[cfg_attr(test, serde(flatten))]\n");
            } else {
                out.push_str(&format!("    {a}\n"));
            }
        }
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    if current_types {
        render_direct_date_decode(&mut out, profile);
    }

    doc_lines(&mut out, "", &profile.wire_doc);
    for a in &profile.wire_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("struct InaccessibleMessageWire<'a> {\n");
    for fname in &profile.wire_field_order {
        let f = &profile.wire_fields[fname];
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    out.push_str("impl Serialize for InaccessibleMessage {\n");
    out.push_str("    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n");
    out.push_str("    where\n        S: Serializer,\n    {\n");
    out.push_str("        InaccessibleMessageWire {\n");
    out.push_str("            chat: &self.chat,\n");
    out.push_str("            message_id: self.message_id,\n");
    out.push_str(&format!(
        "            date: {}::{},\n",
        profile.date_const_path, profile.date_const_name
    ));
    out.push_str("        }\n        .serialize(serializer)\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

/// Render the reviewed Rust-only direct decode policy. The archive policy
/// permits missing the field, not defaulting a present non-integer value.
fn render_direct_date_decode(out: &mut String, profile: &InaccessibleProfile) {
    out.push_str(
        r"impl<'de> Deserialize<'de> for InaccessibleMessage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wire {
",
    );
    for name in &profile.field_order {
        let field = &profile.fields[name];
        for attr in &field.attrs {
            out.push_str(&format!("            {attr}\n"));
        }
        out.push_str(&format!("            {name}: {},\n", field.ty));
    }
    out.push_str(
        r#"            #[serde(default, deserialize_with = "deserialize_inaccessible_date")]
            date: (),
        }

"#,
    );
    let names = profile.field_order.join(", ");
    out.push_str(&format!(
        r"        let Wire {{ {names}, date: () }} = Wire::deserialize(deserializer)?;
        Ok(Self {{ {names} }})
    }}
}}

"
    ));
    out.push_str(&format!(
        r#"fn deserialize_inaccessible_date<'de, D>(deserializer: D) -> Result<(), D::Error>
where
    D: Deserializer<'de>,
{{
    let date = {}::deserialize(deserializer)?;
    if {}::is_inaccessible(date) {{
        Ok(())
    }} else {{
        Err(de::Error::custom("inaccessible message date must be zero"))
    }}
}}

"#,
        profile.wire_fields["date"].ty, profile.date_const_path,
    ));
}
