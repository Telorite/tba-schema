// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `MessageId` generation for the teloxide backend (P3): teloxide
//! models it as a transparent-ish newtype over `i32` whose wire
//! form is the single-field object `{"message_id": n}` (via a raw
//! helper struct and `serde(from/into)`). Doc/attrs/inner type
//! come from the compatibility profile
//! (`tests/fixtures/teloxide-message-id-profile.json`, extracted
//! by `research/p3_extract_message_id.py`); the raw struct, the
//! N.B. comment and the `From` impls are fixed scaffolding with
//! profile-derived names. The handwritten `#[cfg(test)]` module
//! is excluded from byte comparison by the harness.

use serde::Deserialize;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MessageIdProfile {
    pub name: String,
    pub inner_type: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub raw_name: String,
    pub raw_field: String,
    pub raw_field_type: String,
    #[serde(default)]
    pub nb_comment: String,
}

pub fn parse_message_id_profile(text: &str) -> Result<MessageIdProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn validate(contract: &Contract, profile: &MessageIdProfile) -> Result<(), String> {
    // This module is dedicated to teloxide's MessageId newtype:
    // width (i32) is a teloxide API decision pinned here.
    if profile.name != "MessageId" || profile.inner_type != "i32" {
        return Err(format!(
            "message_id module is dedicated to MessageId(i32), got {}({})",
            profile.name, profile.inner_type
        ));
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == profile.name)
        .ok_or_else(|| format!("contract has no object {}", profile.name))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!(
            "{} is not a struct object in the contract",
            profile.name
        ));
    };
    if fields.len() != 1 || fields[0].name != profile.raw_field || !fields[0].required {
        return Err(format!(
            "{}: expected single required {} field in contract, got {:?}",
            profile.name,
            profile.raw_field,
            fields
                .iter()
                .map(|f| (&f.name, f.required))
                .collect::<Vec<_>>()
        ));
    }
    super::pin_field_kinds("MessageId", fields, &[("message_id", "int", true)])?;
    super::pin_unbounded("MessageId", fields, &["message_id"])?;
    if !matches!(&fields[0].ty, Ty::Int { .. }) {
        return Err(format!(
            "{}.{}: contract field must be integer for the newtype template",
            profile.name, profile.raw_field
        ));
    }
    // Wire-critical serde routing attrs must reference the raw type.
    let expect = format!(
        "#[serde(from = \"{}\", into = \"{}\")]",
        profile.raw_name, profile.raw_name
    );
    if !profile.struct_attrs.iter().any(|a| a == &expect) {
        return Err(format!(
            "{}: struct_attrs missing wire-critical {expect}",
            profile.name
        ));
    }
    if profile.inner_type != profile.raw_field_type {
        return Err(format!(
            "{}: inner type {:?} != raw field type {:?}",
            profile.name, profile.inner_type, profile.raw_field_type
        ));
    }
    if profile.name == profile.raw_name || !profile.raw_name.ends_with("Raw") {
        return Err(format!(
            "{}: raw_name {:?} must be a distinct *Raw helper type",
            profile.name, profile.raw_name
        ));
    }
    Ok(())
}

pub fn generate_message_id_file(
    contract: &Contract,
    profile: &MessageIdProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    out.push_str("use serde::{Deserialize, Serialize};\n\n");
    for line in profile.struct_doc.lines() {
        if line.is_empty() {
            out.push_str("///\n");
        } else {
            out.push_str(&format!("/// {line}\n"));
        }
    }
    for a in &profile.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!(
        "pub struct {}(pub {});\n\n",
        profile.name, profile.inner_type
    ));
    for line in profile.nb_comment.lines() {
        out.push_str(&format!("// {line}\n"));
    }
    if !profile.nb_comment.is_empty() {
        out.push('\n');
    }
    out.push_str("#[derive(Serialize, Deserialize)]\n");
    out.push_str("#[cfg_attr(test, derive(schemars::JsonSchema))]\n");
    out.push_str(&format!(
        "struct {} {{\n    {}: {},\n}}\n\n",
        profile.raw_name, profile.raw_field, profile.raw_field_type
    ));
    out.push_str(&format!(
        "impl From<{}> for {} {{\n    fn from({} {{ {} }}: {}) -> Self {{\n        {}({})\n    }}\n}}\n\n",
        profile.raw_name,
        profile.name,
        profile.raw_name,
        profile.raw_field,
        profile.raw_name,
        profile.name,
        profile.raw_field
    ));
    out.push_str(&format!(
        "impl From<{}> for {} {{\n    fn from({}({}): {}) -> Self {{\n        {} {{ {} }}\n    }}\n}}\n",
        profile.name,
        profile.raw_name,
        profile.name,
        profile.raw_field,
        profile.name,
        profile.raw_name,
        profile.raw_field
    ));
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
