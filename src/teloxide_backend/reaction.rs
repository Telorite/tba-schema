// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `MessageReactionUpdated` generation for the teloxide backend
//! (P3): the contract's mutually exclusive `user`/`actor_chat`
//! alternatives collapse into one flattened `MaybeAnonymousUser`
//! actor with a custom deserializer and `chat()`/`user()`
//! delegating getters; serialization goes through a wire helper
//! with the reaction actor context. Data comes from
//! `tests/fixtures/teloxide-reaction-profile.json` (extracted by
//! `research/p3_extract_reaction.py`); helper bodies are fixed
//! scaffolding with profile-derived constants. The handwritten
//! `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ReactionProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    pub actor_de_fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub actor_de_field_order: Vec<String>,
    #[serde(default)]
    pub actor_de_attrs: Vec<String>,
    pub wire_fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub wire_field_order: Vec<String>,
    #[serde(default)]
    pub wire_attrs: Vec<String>,
    pub actor_context: String,
    pub error_message: String,
    #[serde(default)]
    pub chat_getter_doc: String,
    #[serde(default)]
    pub user_getter_doc: String,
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
    #[serde(default)]
    pub is_pub: bool,
}

pub fn parse_reaction_profile(text: &str) -> Result<ReactionProfile, String> {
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

fn validate(contract: &Contract, profile: &ReactionProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("MessageReactionUpdated: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "MessageReactionUpdated: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "MessageReactionUpdated")
        .ok_or_else(|| "contract has no object MessageReactionUpdated".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("MessageReactionUpdated is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "MessageReactionUpdated",
        cfields,
        &[
            ("chat", "ref:Chat", true),
            ("message_id", "int", true),
            ("user", "ref:User", false),
            ("actor_chat", "ref:Chat", false),
            ("date", "int", true),
            ("old_reaction", "array:ref:ReactionType", true),
            ("new_reaction", "array:ref:ReactionType", true),
        ],
    )?;
    super::pin_unbounded("MessageReactionUpdated", cfields, &["message_id", "date"])?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != [
            "chat",
            "message_id",
            "user",
            "actor_chat",
            "date",
            "old_reaction",
            "new_reaction",
        ]
        .into_iter()
        .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "MessageReactionUpdated: contract fields {contract_names:?} != expected actor shape"
        ));
    }
    if profile.actor_de_field_order != ["user", "actor_chat"] {
        return Err(format!(
            "MessageReactionUpdated: actor_de order {:?} != [user, actor_chat]",
            profile.actor_de_field_order
        ));
    }
    if profile.actor_de_fields.get("user").map(|f| f.ty.as_str()) != Some("Option<User>")
        || profile
            .actor_de_fields
            .get("actor_chat")
            .map(|f| f.ty.as_str())
            != Some("Option<Chat>")
    {
        return Err("ActorDe: field types pinned (Option<User>/Option<Chat>)".into());
    }
    let st = &profile.r#struct;
    if st.field_order
        != [
            "chat",
            "message_id",
            "actor",
            "date",
            "old_reaction",
            "new_reaction",
        ]
    {
        return Err(format!(
            "MessageReactionUpdated: field order {:?} != expected",
            st.field_order
        ));
    }
    let actor = st
        .fields
        .get("actor")
        .ok_or_else(|| "MessageReactionUpdated: no actor field".to_string())?;
    if actor.ty != "MaybeAnonymousUser"
        || actor.attrs != ["#[serde(deserialize_with = \"deserialize_actor\", flatten)]"]
    {
        return Err(
            "MessageReactionUpdated.actor: must be MaybeAnonymousUser with deserialize_with+flatten (wire-critical)"
                .into(),
        );
    }
    let mid = &st.fields["message_id"];
    if mid.ty != "MessageId" || mid.attrs != ["#[serde(flatten)]"] {
        return Err(
            "MessageReactionUpdated.message_id: must be flattened MessageId (wire-critical)".into(),
        );
    }
    for (fname, expect) in [
        ("chat", "Chat"),
        ("date", "DateTime<Utc>"),
        ("old_reaction", "Vec<ReactionType>"),
        ("new_reaction", "Vec<ReactionType>"),
    ] {
        if st.fields[fname].ty != expect {
            return Err(format!(
                "MessageReactionUpdated.{fname}: type pinned to {expect}"
            ));
        }
    }
    if profile.wire_field_order != st.field_order {
        return Err("MessageReactionUpdatedWire: field order must mirror the struct".into());
    }
    // Exact key sets (no orphans, no panic paths).
    for (label, keys, order) in [
        ("struct", st.fields.keys(), &st.field_order),
        (
            "actor_de",
            profile.actor_de_fields.keys(),
            &profile.actor_de_field_order,
        ),
        (
            "wire",
            profile.wire_fields.keys(),
            &profile.wire_field_order,
        ),
    ] {
        let key_set: BTreeSet<&str> = keys.map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = order.iter().map(|s| s.as_str()).collect();
        if key_set != order_set || order.len() != key_set.len() {
            return Err(format!(
                "MessageReactionUpdated {label}: field keys {key_set:?} != field_order set {order_set:?}"
            ));
        }
    }
    // Derive pins.
    if !st.struct_attrs.iter().any(|a| a.contains("Deserialize")) {
        return Err("MessageReactionUpdated: struct_attrs missing Deserialize derive".into());
    }
    if !profile
        .actor_de_attrs
        .iter()
        .any(|a| a.contains("Deserialize"))
    {
        return Err("ActorDe: attrs missing Deserialize derive".into());
    }
    if !profile.wire_attrs.iter().any(|a| a.contains("Serialize")) {
        return Err("MessageReactionUpdatedWire: wire_attrs missing Serialize derive".into());
    }
    // Wire pins assumed by the fixed Serialize template.
    for (fname, expect_ty) in [
        ("chat", "&'a Chat"),
        ("message_id", "&'a MessageId"),
        ("actor", "MaybeAnonymousUserWire<'a>"),
        ("date", "&'a DateTime<Utc>"),
        ("old_reaction", "&'a [ReactionType]"),
        ("new_reaction", "&'a [ReactionType]"),
    ] {
        if profile.wire_fields[fname].ty != expect_ty {
            return Err(format!(
                "MessageReactionUpdatedWire.{fname}: type pinned to {expect_ty}"
            ));
        }
    }
    for fname in ["message_id", "actor"] {
        if profile.wire_fields[fname].attrs != ["#[serde(flatten)]"] {
            return Err(format!(
                "MessageReactionUpdatedWire.{fname}: attrs pinned exactly to #[serde(flatten)]"
            ));
        }
    }
    if !profile.wire_fields["date"]
        .attrs
        .iter()
        .any(|a| a.contains("serde_date_from_unix_timestamp"))
    {
        return Err(
            "MessageReactionUpdatedWire.date: missing serde_date_from_unix_timestamp attr".into(),
        );
    }
    // Main date serde(with=) pin.
    if !st.fields["date"]
        .attrs
        .iter()
        .any(|a| a.contains("serde_date_from_unix_timestamp"))
    {
        return Err(
            "MessageReactionUpdated.date: missing serde_date_from_unix_timestamp attr".into(),
        );
    }
    // Visibility pins.
    for f in st.fields.values() {
        if !f.is_pub {
            return Err("MessageReactionUpdated: main fields must be pub".into());
        }
    }
    for f in profile.actor_de_fields.values() {
        if f.is_pub {
            return Err("ActorDe: fields must not be pub".into());
        }
    }
    for f in profile.wire_fields.values() {
        if f.is_pub {
            return Err("MessageReactionUpdatedWire: fields must not be pub".into());
        }
    }
    if profile.actor_context != "Reaction" {
        return Err(format!(
            "MessageReactionUpdated: actor context {:?} != Reaction (dedicated module)",
            profile.actor_context
        ));
    }
    if profile.error_message.is_empty() || profile.error_message.contains('"') {
        return Err("MessageReactionUpdated: error_message missing or escapable".into());
    }
    Ok(())
}

pub fn generate_reaction_file(
    contract: &Contract,
    profile: &ReactionProfile,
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
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct MessageReactionUpdated {\n");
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
        let vis = if f.is_pub { "pub " } else { "" };
        out.push_str(&format!("    {vis}{fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    // delegating getters (fixed scaffolding)
    out.push_str("impl MessageReactionUpdated {\n");
    doc_lines(&mut out, "    ", &profile.chat_getter_doc);
    out.push_str("    #[must_use]\n    pub fn chat(&self) -> Option<&Chat> {\n        self.actor.chat()\n    }\n\n");
    doc_lines(&mut out, "    ", &profile.user_getter_doc);
    out.push_str("    #[must_use]\n    pub fn user(&self) -> Option<&User> {\n        self.actor.user()\n    }\n}\n\n");

    // ActorDe + deserialize_actor
    for a in &profile.actor_de_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("struct ActorDe {\n");
    for fname in &profile.actor_de_field_order {
        let f = &profile.actor_de_fields[fname];
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");
    out.push_str(&format!(
        "fn deserialize_actor<'d, D: Deserializer<'d>>(d: D) -> Result<MaybeAnonymousUser, D::Error> {{\n    let ActorDe {{ user, actor_chat }} = ActorDe::deserialize(d)?;\n\n    MaybeAnonymousUser::from_options(user, actor_chat).ok_or_else(|| {{\n        D::Error::custom({:?})\n    }})\n}}\n\n",
        profile.error_message
    ));

    // Wire struct + Serialize impl
    for a in &profile.wire_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("struct MessageReactionUpdatedWire<'a> {\n");
    for fname in &profile.wire_field_order {
        let f = &profile.wire_fields[fname];
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");
    out.push_str("impl Serialize for MessageReactionUpdated {\n    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n    where\n        S: serde::Serializer,\n    {\n");
    out.push_str("        MessageReactionUpdatedWire {\n");
    out.push_str("            chat: &self.chat,\n");
    out.push_str("            message_id: &self.message_id,\n");
    out.push_str(&format!(
        "            actor: MaybeAnonymousUserWire::new(&self.actor, ActorContext::{}),\n",
        profile.actor_context
    ));
    out.push_str("            date: &self.date,\n");
    out.push_str("            old_reaction: &self.old_reaction,\n");
    out.push_str("            new_reaction: &self.new_reaction,\n");
    out.push_str("        }\n        .serialize(serializer)\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
