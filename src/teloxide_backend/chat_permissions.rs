// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `ChatPermissions` generation for the teloxide backend (P3):
//! a bitflags struct over the contract's sixteen optional booleans
//! (plus the composite `SEND_MEDIA_MESSAGES` alias), with a raw
//! helper struct for (de)serialization and inheritance-aware
//! defaults for the three inheritable permissions. Data comes
//! from `tests/fixtures/teloxide-chat-permissions-profile.json`
//! (extracted by `research/p3_extract_chat_permissions.py`);
//! conversion bodies are fixed scaffolding over validated field
//! lists. The sibling `chat_permissions_inheritance.rs` module is
//! emitted from a fixed template. Handwritten tests excluded.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ChatPermissionsProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub consts: Vec<ConstEntry>,
    pub getters: Vec<GetterEntry>,
    pub raw_fields: BTreeMap<String, RawFieldEntry>,
    #[serde(default)]
    pub raw_field_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ConstEntry {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub doc: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct GetterEntry {
    pub method: String,
    #[serde(rename = "const")]
    pub const_name: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct RawFieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub leading_comments: Option<String>,
    #[serde(default)]
    pub blank_before: bool,
}

pub fn parse_chat_permissions_profile(text: &str) -> Result<ChatPermissionsProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

const INHERITANCE_FILE: &str = r#"const fn inherit(explicit: Option<bool>, parent: bool) -> bool {
    match explicit {
        Some(value) => value,
        None => parent,
    }
}

pub(crate) const fn inherit_permissions(
    pin: bool,
    send: bool,
    topics: Option<bool>,
    reactions: Option<bool>,
    edit_tag: Option<bool>,
) -> (bool, bool, bool) {
    (inherit(topics, pin), inherit(reactions, send), inherit(edit_tag, pin))
}
"#;

fn doc_lines(out: &mut String, indent: &str, doc: &str) {
    for line in doc.lines() {
        if line.is_empty() {
            out.push_str(&format!("{indent}///\n"));
        } else {
            out.push_str(&format!("{indent}/// {line}\n"));
        }
    }
}

fn upper_snake(can_name: &str) -> String {
    can_name
        .strip_prefix("can_")
        .unwrap_or(can_name)
        .to_ascii_uppercase()
}

fn validate(contract: &Contract, profile: &ChatPermissionsProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("ChatPermissions: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "ChatPermissions: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "ChatPermissions")
        .ok_or_else(|| "contract has no object ChatPermissions".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("ChatPermissions is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "ChatPermissions",
        cfields,
        &[
            ("can_send_messages", "bool:plain", false),
            ("can_send_audios", "bool:plain", false),
            ("can_send_documents", "bool:plain", false),
            ("can_send_photos", "bool:plain", false),
            ("can_send_videos", "bool:plain", false),
            ("can_send_video_notes", "bool:plain", false),
            ("can_send_voice_notes", "bool:plain", false),
            ("can_send_polls", "bool:plain", false),
            ("can_send_other_messages", "bool:plain", false),
            ("can_add_web_page_previews", "bool:plain", false),
            ("can_react_to_messages", "bool:plain", false),
            ("can_edit_tag", "bool:plain", false),
            ("can_change_info", "bool:plain", false),
            ("can_invite_users", "bool:plain", false),
            ("can_pin_messages", "bool:plain", false),
            ("can_manage_topics", "bool:plain", false),
        ],
    )?;
    if cfields.len() != 16
        || cfields
            .iter()
            .any(|f| f.required || !matches!(&f.ty, Ty::Bool { .. }))
    {
        return Err(format!(
            "ChatPermissions: contract must be 16 optional bool fields, got {:?}",
            cfields
                .iter()
                .map(|f| (&f.name, f.required))
                .collect::<Vec<_>>()
        ));
    }
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    // Raw fields == contract fields exactly.
    let raw_set: BTreeSet<&str> = profile.raw_fields.keys().map(|s| s.as_str()).collect();
    if raw_set != contract_names {
        return Err(format!(
            "ChatPermissionsRaw: fields {raw_set:?} != contract fields {contract_names:?}"
        ));
    }
    let order_set: BTreeSet<&str> = profile.raw_field_order.iter().map(|s| s.as_str()).collect();
    if order_set != raw_set || profile.raw_field_order.len() != raw_set.len() {
        return Err("ChatPermissionsRaw: field_order is not a permutation of fields".into());
    }
    // Consts: 16 permission bits in profile order (1, 1<<1, ... 1<<15)
    // plus the composite alias last.
    if profile.consts.len() != 17 {
        return Err(format!(
            "ChatPermissions: expected 17 consts (16 bits + alias), got {}",
            profile.consts.len()
        ));
    }
    let mut const_names: BTreeSet<&str> = BTreeSet::new();
    // Bit assignment is a teloxide API decision: pin name+value sequence.
    let expect_consts: [(&str, &str); 16] = [
        ("SEND_MESSAGES", "1"),
        ("SEND_POLLS", "1 << 1"),
        ("SEND_OTHER_MESSAGES", "1 << 2"),
        ("ADD_WEB_PAGE_PREVIEWS", "1 << 3"),
        ("CHANGE_INFO", "1 << 4"),
        ("INVITE_USERS", "1 << 5"),
        ("PIN_MESSAGES", "1 << 6"),
        ("MANAGE_TOPICS", "1 << 7"),
        ("SEND_AUDIOS", "1 << 8"),
        ("SEND_DOCUMENTS", "1 << 9"),
        ("SEND_PHOTOS", "1 << 10"),
        ("SEND_VIDEOS", "1 << 11"),
        ("SEND_VIDEO_NOTES", "1 << 12"),
        ("SEND_VOICE_NOTES", "1 << 13"),
        ("REACT_TO_MESSAGES", "1 << 14"),
        ("EDIT_TAG", "1 << 15"),
    ];
    for (i, c) in profile.consts.iter().enumerate().take(16) {
        let (expect_name, expect_value) = expect_consts[i];
        if c.name != expect_name || c.value != expect_value {
            return Err(format!(
                "ChatPermissions: const #{i} pinned {} = {:?}, got {} = {:?}",
                expect_name, expect_value, c.name, c.value
            ));
        }
        if !const_names.insert(c.name.as_str()) {
            return Err(format!("ChatPermissions.{}: duplicate const", c.name));
        }
    }
    let alias = &profile.consts[16];
    if alias.name != "SEND_MEDIA_MESSAGES" {
        return Err(format!(
            "ChatPermissions: last const must be SEND_MEDIA_MESSAGES alias, got {}",
            alias.name
        ));
    }
    {
        let expect_alias = "Self::SEND_AUDIOS.bits() | Self::SEND_DOCUMENTS.bits() | Self::SEND_PHOTOS.bits() | Self::SEND_VIDEOS.bits() | Self::SEND_VIDEO_NOTES.bits() | Self::SEND_VOICE_NOTES.bits()";
        let normalized: String = alias.value.split_whitespace().collect::<Vec<_>>().join(" ");
        let expect_norm: String = expect_alias
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if normalized != expect_norm {
            return Err(format!(
                "ChatPermissions.SEND_MEDIA_MESSAGES: value must be exactly the six media bits OR-ed, got {:?}",
                alias.value
            ));
        }
    }
    // Every contract permission has exactly one bit const.
    for fname in &contract_names {
        if !const_names.contains(upper_snake(fname).as_str()) {
            return Err(format!(
                "ChatPermissions: contract field {fname} has no bit const"
            ));
        }
    }
    // Raw order is teloxide's serialization order: pin it.
    let expect_raw_order: [&str; 16] = [
        "can_send_messages",
        "can_send_audios",
        "can_send_documents",
        "can_send_photos",
        "can_send_videos",
        "can_send_video_notes",
        "can_send_voice_notes",
        "can_send_polls",
        "can_send_other_messages",
        "can_add_web_page_previews",
        "can_change_info",
        "can_invite_users",
        "can_pin_messages",
        "can_manage_topics",
        "can_react_to_messages",
        "can_edit_tag",
    ];
    if profile.raw_field_order.len() != expect_raw_order.len()
        || profile
            .raw_field_order
            .iter()
            .zip(expect_raw_order.iter())
            .any(|(a, b)| a != b)
    {
        return Err(format!(
            "ChatPermissionsRaw: field order {:?} != pinned serialization order",
            profile.raw_field_order
        ));
    }
    // Header/struct wire-critical pins.
    if !profile
        .header_uses
        .iter()
        .any(|l| l == "#[path = \"chat_permissions_inheritance.rs\"]")
    {
        return Err("ChatPermissions: header missing #[path] inheritance module".into());
    }
    if !profile
        .struct_attrs
        .iter()
        .any(|a| a == "#[serde(from = \"ChatPermissionsRaw\", into = \"ChatPermissionsRaw\")]")
    {
        return Err("ChatPermissions: struct_attrs missing serde(from/into) routing".into());
    }
    // Getters: bijection with consts, method == can_<snake(const)>.
    {
        let getter_consts: BTreeSet<&str> = profile
            .getters
            .iter()
            .map(|g| g.const_name.as_str())
            .collect();
        let all_consts: BTreeSet<&str> = profile.consts.iter().map(|c| c.name.as_str()).collect();
        if getter_consts != all_consts || profile.getters.len() != all_consts.len() {
            return Err(format!(
                "ChatPermissions getters {getter_consts:?} != consts {all_consts:?} (bijection required)"
            ));
        }
    }
    if profile.getters.len() != profile.consts.len() {
        return Err(format!(
            "ChatPermissions: {} getters for {} consts",
            profile.getters.len(),
            profile.consts.len()
        ));
    }
    for g in &profile.getters {
        let expect_method = format!("can_{}", g.const_name.to_ascii_lowercase());
        if g.method != expect_method {
            return Err(format!(
                "ChatPermissions getter {} != expected {expect_method} for {}",
                g.method, g.const_name
            ));
        }
        if !profile.consts.iter().any(|c| c.name == g.const_name) {
            return Err(format!(
                "ChatPermissions getter {}: unknown const",
                g.method
            ));
        }
    }
    // Raw types: 13 bool + 3 Option<bool> inheritable.
    for fname in &profile.raw_field_order {
        let f = &profile.raw_fields[fname];
        let inheritable = matches!(
            fname.as_str(),
            "can_manage_topics" | "can_react_to_messages" | "can_edit_tag"
        );
        let expect_ty = if inheritable { "Option<bool>" } else { "bool" };
        if f.ty != expect_ty {
            return Err(format!(
                "ChatPermissionsRaw.{fname}: type pinned to {expect_ty}"
            ));
        }
        if inheritable {
            let expect_attrs = [
                "#[serde(default, deserialize_with = \"present_bool\", skip_serializing_if = \"Option::is_none\")]",
                "#[cfg_attr(test, schemars(with = \"bool\"))]",
            ];
            if f.attrs.len() != expect_attrs.len()
                || f.attrs.iter().zip(expect_attrs.iter()).any(|(a, b)| a != b)
            {
                return Err(format!(
                    "ChatPermissionsRaw.{fname}: attrs pinned to present_bool+Option::is_none+schemars"
                ));
            }
        } else if f.attrs.len() != 1
            || f.attrs[0] != "#[serde(default, skip_serializing_if = \"Not::not\")]"
        {
            return Err(format!(
                "ChatPermissionsRaw.{fname}: attrs pinned to default+Not::not"
            ));
        }
    }
    Ok(())
}

pub fn generate_chat_permissions_files(
    contract: &Contract,
    profile: &ChatPermissionsProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<BTreeMap<String, String>, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    for (i, line) in profile.header_uses.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if profile.header_blank_after.contains(&i) {
            out.push('\n');
        }
    }
    out.push_str("mod chat_permissions_inheritance;\n\n");

    out.push_str("bitflags::bitflags! {\n");
    doc_lines(&mut out, "    ", &profile.struct_doc);
    for a in &profile.struct_attrs {
        out.push_str(&format!("    {a}\n"));
    }
    out.push_str("    pub struct ChatPermissions: u32 {\n");
    for c in &profile.consts {
        if let Some(doc) = &c.doc {
            doc_lines(&mut out, "        ", doc);
        }
        out.push_str(&format!("        const {} = {};\n\n", c.name, c.value));
    }
    out.push_str("    }\n}\n\n");

    // getters
    out.push_str("impl ChatPermissions {\n");
    for (i, g) in profile.getters.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "    /// Checks for [`{}`] permission.\n    ///\n    /// [`{}`]: ChatPermissions::{}\n    pub fn {}(&self) -> bool {{\n        self.contains(ChatPermissions::{})\n    }}\n",
            g.const_name, g.const_name, g.const_name, g.method, g.const_name
        ));
    }
    out.push_str("}\n\n");

    // Raw helper
    out.push_str("/// Helper for (de)serialization\n#[derive(Serialize, Deserialize)]\n#[cfg_attr(test, derive(schemars::JsonSchema))]\nstruct ChatPermissionsRaw {\n");
    for (ri, fname) in profile.raw_field_order.iter().enumerate() {
        let f = &profile.raw_fields[fname];
        if ri > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(comments) = &f.leading_comments {
            for c in comments.lines() {
                out.push_str(&format!("    // {c}\n"));
            }
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    out.push_str("// Called only for present fields. An explicit null is not a wire boolean.\nfn present_bool<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>\nwhere\n    D: Deserializer<'de>,\n{\n    bool::deserialize(deserializer).map(Some)\n}\n\n");

    // From<ChatPermissions> for Raw
    out.push_str("impl From<ChatPermissions> for ChatPermissionsRaw {\n    fn from(this: ChatPermissions) -> Self {\n        // Keep the effective booleans explicit so Telegram cannot reapply defaults.\n        Self {\n");
    for fname in &profile.raw_field_order {
        let inheritable = matches!(
            fname.as_str(),
            "can_manage_topics" | "can_react_to_messages" | "can_edit_tag"
        );
        if inheritable {
            out.push_str(&format!("            {fname}: Some(this.{fname}()),\n"));
        } else {
            out.push_str(&format!("            {fname}: this.{fname}(),\n"));
        }
    }
    out.push_str("        }\n    }\n}\n\n");

    // From<Raw> for ChatPermissions
    out.push_str("impl From<ChatPermissionsRaw> for ChatPermissions {\n    fn from(\n        ChatPermissionsRaw {\n");
    for fname in &profile.raw_field_order {
        out.push_str(&format!("            {fname},\n"));
    }
    out.push_str("        }: ChatPermissionsRaw,\n    ) -> Self {\n        let mut this = Self::empty();\n\n");
    for fname in &profile.raw_field_order {
        let inheritable = matches!(
            fname.as_str(),
            "can_manage_topics" | "can_react_to_messages" | "can_edit_tag"
        );
        if !inheritable {
            let konst = upper_snake(fname);
            out.push_str(&format!(
                "        if {fname} {{\n            this |= Self::{konst};\n        }}\n"
            ));
        }
    }
    out.push_str("        let (can_manage_topics, can_react_to_messages, can_edit_tag) =\n            chat_permissions_inheritance::inherit_permissions(\n                can_pin_messages,\n                can_send_messages,\n                can_manage_topics,\n                can_react_to_messages,\n                can_edit_tag,\n            );\n");
    out.push_str(
        "        if can_manage_topics {\n            this |= Self::MANAGE_TOPICS\n        }\n",
    );
    out.push_str("        if can_react_to_messages {\n            this |= Self::REACT_TO_MESSAGES\n        }\n");
    out.push_str("        if can_edit_tag {\n            this |= Self::EDIT_TAG\n        }\n\n        this\n    }\n}\n");

    let main = super::reformat(out, rustfmt, rustfmt_toml);
    let inheritance = super::reformat(INHERITANCE_FILE.to_string(), rustfmt, rustfmt_toml);
    let mut files = BTreeMap::new();
    files.insert("chat_permissions.rs".to_string(), main);
    files.insert("chat_permissions_inheritance.rs".to_string(), inheritance);
    Ok(files)
}
