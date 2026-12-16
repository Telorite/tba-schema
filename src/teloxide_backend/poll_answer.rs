// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `PollAnswer` generation for the teloxide backend (P3): the
//! contract's mutually exclusive `voter_chat`/`user` fields are
//! modelled as one flattened `MaybeAnonymousUser` voter with a
//! custom deserializer (exactly one source required, chat wins),
//! and a wire helper struct for serialization with the poll
//! actor context. Data comes from
//! `tests/fixtures/teloxide-poll-answer-profile.json` (extracted
//! by `research/p3_extract_poll_answer.py`); helper bodies are
//! fixed scaffolding with profile-derived docs/constants. The
//! handwritten `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PollAnswerProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    #[serde(default)]
    pub voter_de_doc: String,
    #[serde(default)]
    pub voter_de_fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub voter_de_field_order: Vec<String>,
    pub wire_fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub wire_field_order: Vec<String>,
    #[serde(default)]
    pub wire_attrs: Vec<String>,
    pub actor_context: String,
    pub error_message: String,
}

// `struct` is a Rust keyword; the profile key is "struct".
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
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
    #[serde(default)]
    pub is_pub: bool,
}

pub fn parse_poll_answer_profile(text: &str) -> Result<PollAnswerProfile, String> {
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

fn validate(contract: &Contract, profile: &PollAnswerProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("PollAnswer: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "PollAnswer: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // Exact key sets (no orphans, no panic paths).
    for (label, keys, order) in [
        (
            "struct",
            profile.r#struct.fields.keys(),
            &profile.r#struct.field_order,
        ),
        (
            "voter_de",
            profile.voter_de_fields.keys(),
            &profile.voter_de_field_order,
        ),
        (
            "wire",
            profile.wire_fields.keys(),
            &profile.wire_field_order,
        ),
    ] {
        let key_set: std::collections::BTreeSet<&str> = keys.map(|s| s.as_str()).collect();
        let order_set: std::collections::BTreeSet<&str> =
            order.iter().map(|s| s.as_str()).collect();
        if key_set != order_set || order.len() != key_set.len() {
            return Err(format!(
                "PollAnswer {label}: field keys {key_set:?} != field_order set {order_set:?}"
            ));
        }
    }
    // Derive pins.
    if !profile
        .r#struct
        .struct_attrs
        .iter()
        .any(|a| a.contains("Deserialize"))
    {
        return Err("PollAnswer: struct_attrs missing Deserialize derive".into());
    }
    if !profile.wire_attrs.iter().any(|a| a.contains("Serialize")) {
        return Err("PollAnswerWire: wire_attrs missing Serialize derive".into());
    }
    // Wire pins assumed by the fixed Serialize template.
    for (fname, expect_ty) in [
        ("poll_id", "&'a PollId"),
        ("voter", "MaybeAnonymousUserWire<'a>"),
        ("option_ids", "&'a [u8]"),
        ("option_persistent_ids", "&'a [String]"),
    ] {
        if profile.wire_fields[fname].ty != expect_ty {
            return Err(format!(
                "PollAnswerWire.{fname}: type pinned to {expect_ty}"
            ));
        }
    }
    if profile.wire_fields["voter"].attrs != ["#[serde(flatten)]"] {
        return Err("PollAnswerWire.voter: attrs pinned exactly to #[serde(flatten)]".into());
    }
    if !profile.wire_fields["option_persistent_ids"]
        .attrs
        .iter()
        .any(|a| a.contains("<[String]>::is_empty"))
    {
        return Err("PollAnswerWire.option_persistent_ids: missing skip attr".into());
    }
    // Main struct option_persistent_ids default pin.
    if !profile.r#struct.fields["option_persistent_ids"]
        .attrs
        .iter()
        .any(|a| a.contains("default") && a.contains("Vec::is_empty"))
    {
        return Err("PollAnswer.option_persistent_ids: missing default+Vec::is_empty attr".into());
    }
    // Visibility pins.
    for f in profile.voter_de_fields.values() {
        if !f.is_pub {
            return Err("PollAnswer VoterDe: fields must be pub".into());
        }
    }
    for f in profile.r#struct.fields.values() {
        if !f.is_pub {
            return Err("PollAnswer: main fields must be pub".into());
        }
    }
    for f in profile.wire_fields.values() {
        if f.is_pub {
            return Err("PollAnswerWire: fields must not be pub".into());
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "PollAnswer")
        .ok_or_else(|| "contract has no object PollAnswer".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("PollAnswer is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "PollAnswer",
        cfields,
        &[
            ("poll_id", "string", true),
            ("voter_chat", "ref:Chat", false),
            ("user", "ref:User", false),
            ("option_ids", "array:int", true),
            ("option_persistent_ids", "array:string", true),
        ],
    )?;
    super::pin_unbounded("PollAnswer", cfields, &["option_ids"])?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != [
            "poll_id",
            "voter_chat",
            "user",
            "option_ids",
            "option_persistent_ids",
        ]
        .into_iter()
        .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "PollAnswer: contract fields {contract_names:?} != expected voter_chat/user shape"
        ));
    }
    // VoterDe fields are exactly the contract alternatives.
    if profile.voter_de_field_order != ["voter_chat", "user"] {
        return Err(format!(
            "PollAnswer: voter_de field order {:?} != [voter_chat, user]",
            profile.voter_de_field_order
        ));
    }
    if profile
        .voter_de_fields
        .get("voter_chat")
        .map(|f| f.ty.as_str())
        != Some("Option<Chat>")
        || profile.voter_de_fields.get("user").map(|f| f.ty.as_str()) != Some("Option<User>")
    {
        return Err("PollAnswer VoterDe: field types pinned (Option<Chat>/Option<User>)".into());
    }
    // Main struct fields.
    let st = &profile.r#struct;
    if st.field_order != ["poll_id", "voter", "option_ids", "option_persistent_ids"] {
        return Err(format!(
            "PollAnswer: field order {:?} != [poll_id, voter, option_ids, option_persistent_ids]",
            st.field_order
        ));
    }
    let voter = st
        .fields
        .get("voter")
        .ok_or_else(|| "PollAnswer: no voter field".to_string())?;
    if voter.ty != "MaybeAnonymousUser"
        || voter.attrs != ["#[serde(deserialize_with = \"deserialize_voter\", flatten)]"]
    {
        return Err(
            "PollAnswer.voter: must be MaybeAnonymousUser with deserialize_with+flatten (wire-critical)"
                .into(),
        );
    }
    if st.fields["poll_id"].ty != "PollId"
        || st.fields["option_ids"].ty != "Vec<u8>"
        || st.fields["option_persistent_ids"].ty != "Vec<String>"
    {
        return Err("PollAnswer: poll_id/option_ids/option_persistent_ids types pinned".into());
    }
    // Wire struct mirrors fields with reference types.
    if profile.wire_field_order != st.field_order {
        return Err("PollAnswerWire: field order must mirror PollAnswer".into());
    }
    if profile.actor_context != "Poll" {
        return Err(format!(
            "PollAnswer: actor context {:?} != Poll (dedicated module)",
            profile.actor_context
        ));
    }
    if profile.error_message.is_empty() || profile.error_message.contains('"') {
        return Err("PollAnswer: error_message missing or escapable".into());
    }
    Ok(())
}

pub fn generate_poll_answer_file(
    contract: &Contract,
    profile: &PollAnswerProfile,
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

    // main struct
    let st = &profile.r#struct;
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct PollAnswer {\n");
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

    // VoterDe + deserialize_voter (fixed scaffolding)
    doc_lines(&mut out, "", &profile.voter_de_doc);
    out.push_str("#[derive(Deserialize)]\nstruct VoterDe {\n");
    for (i, fname) in profile.voter_de_field_order.iter().enumerate() {
        let f = &profile.voter_de_fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        let vis = if f.is_pub { "pub " } else { "" };
        out.push_str(&format!("    {vis}{fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");
    out.push_str(&format!(
        "fn deserialize_voter<'d, D: Deserializer<'d>>(d: D) -> Result<MaybeAnonymousUser, D::Error> {{\n    let VoterDe {{ voter_chat, user }} = VoterDe::deserialize(d)?;\n    MaybeAnonymousUser::from_options(user, voter_chat)\n        .ok_or_else(|| D::Error::custom({:?}))\n}}\n\n",
        profile.error_message
    ));

    // Wire struct + Serialize impl (fixed scaffolding)
    for a in &profile.wire_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("struct PollAnswerWire<'a> {\n");
    for fname in &profile.wire_field_order {
        let f = &profile.wire_fields[fname];
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");
    out.push_str("impl Serialize for PollAnswer {\n    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n    where\n        S: serde::Serializer,\n    {\n");
    out.push_str("        PollAnswerWire {\n");
    out.push_str("            poll_id: &self.poll_id,\n");
    out.push_str(&format!(
        "            voter: MaybeAnonymousUserWire::new(&self.voter, ActorContext::{}),\n",
        profile.actor_context
    ));
    out.push_str("            option_ids: &self.option_ids,\n");
    out.push_str("            option_persistent_ids: &self.option_persistent_ids,\n");
    out.push_str("        }\n        .serialize(serializer)\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
