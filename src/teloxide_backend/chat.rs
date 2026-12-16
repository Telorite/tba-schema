// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `Chat` generation for the teloxide backend (P3): `Chat` is
//! `{ id, flattened untagged ChatKind }` splitting Public
//! (title + tagged PublicChatKind) from Private (serde-helper
//! typed `type = "private"`). Data comes from
//! `tests/fixtures/teloxide-chat-profile.json` (extracted by
//! `research/p3_extract_chat.py`); predicate/getter bodies and
//! the serde helper are fixed scaffolding.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ChatProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub items: Vec<ItemEntry>,
    #[serde(default)]
    pub method_docs: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ItemEntry {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub doc: String,
    #[serde(default, rename = "struct_doc")]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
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

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
}

pub fn parse_chat_profile(text: &str) -> Result<ChatProfile, String> {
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

fn item<'a>(profile: &'a ChatProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("chat profile: item {name} missing"))
}

fn validate(contract: &Contract, profile: &ChatProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("Chat: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "Chat: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.items.len() != 7 {
        return Err(format!(
            "Chat: expected 7 top-level items, got {}",
            profile.items.len()
        ));
    }
    // Contract Chat fields pinned.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "Chat")
        .ok_or_else(|| "contract has no object Chat".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("Chat is not a struct object in the contract".into());
    };
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names
        != [
            "id",
            "type",
            "title",
            "username",
            "first_name",
            "last_name",
            "is_forum",
            "is_direct_messages",
        ]
        .into_iter()
        .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "Chat: contract fields {contract_names:?} != expected shape"
        ));
    }
    // Contract type/requiredness pins (semantic, not just names).
    for f in cfields.iter() {
        let ok = match f.name.as_str() {
            "id" => f.required && matches!(&f.ty, crate::contract::Ty::Int { .. }),
            "type" => {
                f.required
                    && match &f.ty {
                        crate::contract::Ty::Str { one_of, .. } => {
                            let set: BTreeSet<&str> = one_of.iter().map(|s| s.as_str()).collect();
                            set == ["private", "group", "supergroup", "channel"]
                                .into_iter()
                                .collect::<BTreeSet<_>>()
                        }
                        _ => false,
                    }
            }
            "title" | "username" | "first_name" | "last_name" => {
                !f.required && matches!(&f.ty, crate::contract::Ty::Str { .. })
            }
            "is_forum" | "is_direct_messages" => {
                !f.required
                    && matches!(
                        &f.ty,
                        crate::contract::Ty::Bool {
                            const_value: Some(true),
                            ..
                        }
                    )
            }
            _ => false,
        };
        if !ok {
            return Err(format!(
                "Chat.{}: contract type/requiredness drift (required={}, ty={:?})",
                f.name, f.required, f.ty
            ));
        }
    }
    super::pin_unbounded("Chat", cfields, &["id"])?;
    super::check_object_facets("Chat", cfields)?;
    // Chat wrapper pins.
    let chat = item(profile, "Chat")?;
    if chat.field_order != ["id", "kind"] {
        return Err(format!(
            "Chat: field order {:?} != [id, kind]",
            chat.field_order
        ));
    }
    let kind_f = chat
        .fields
        .get("kind")
        .ok_or_else(|| "Chat: no kind field".to_string())?;
    if kind_f.ty != "ChatKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err("Chat.kind: must be flattened ChatKind (wire-critical)".into());
    }
    if chat.fields["id"].ty != "ChatId" {
        return Err("Chat.id: type pinned to ChatId".into());
    }
    // ChatKind untagged pin + variants.
    let ck = item(profile, "ChatKind")?;
    if !ck.attrs.iter().any(|a| a == "#[serde(untagged)]") {
        return Err("ChatKind: missing untagged attr (wire-critical)".into());
    }
    let ck_vs: Vec<(&str, Option<&str>)> = ck
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref()))
        .collect();
    if ck_vs
        != [
            ("Public", Some("ChatPublic")),
            ("Private", Some("ChatPrivate")),
        ]
    {
        return Err(format!("ChatKind variants {ck_vs:?} != pinned shape"));
    }
    // ChatPublic fields.
    let cp = item(profile, "ChatPublic")?;
    if cp.field_order != ["title", "kind"] {
        return Err(format!(
            "ChatPublic: field order {:?} != [title, kind]",
            cp.field_order
        ));
    }
    let pk = cp
        .fields
        .get("kind")
        .ok_or_else(|| "ChatPublic: no kind field".to_string())?;
    if pk.ty != "PublicChatKind" || pk.attrs != ["#[serde(flatten)]"] {
        return Err("ChatPublic.kind: must be flattened PublicChatKind (wire-critical)".into());
    }
    if cp.fields["title"].ty != "Option<String>" {
        return Err("ChatPublic.title: type pinned to Option<String>".into());
    }
    // ChatPrivate fields.
    let cpriv = item(profile, "ChatPrivate")?;
    if cpriv.field_order != ["username", "first_name", "last_name"] {
        return Err(format!(
            "ChatPrivate: field order {:?} != [username, first_name, last_name]",
            cpriv.field_order
        ));
    }
    for fname in ["username", "first_name", "last_name"] {
        if cpriv.fields[fname].ty != "Option<String>" {
            return Err(format!(
                "ChatPrivate.{fname}: type pinned to Option<String>"
            ));
        }
    }
    if !cpriv.struct_attrs.iter().any(|a| {
        a == "#[serde(from = \"serde_helper::ChatPrivate\", into = \"serde_helper::ChatPrivate\")]"
    }) {
        return Err("ChatPrivate: missing serde_helper routing attrs (wire-critical)".into());
    }
    // PublicChatKind tagged pin + variants.
    let pck = item(profile, "PublicChatKind")?;
    if !pck.attrs.iter().any(|a| a == "#[serde(tag = \"type\")]")
        || !pck
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("PublicChatKind: missing tag/rename_all attrs (wire-critical)".into());
    }
    let pk_vs: Vec<(&str, Option<&str>)> = pck
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref()))
        .collect();
    if pk_vs
        != [
            ("Channel", Some("PublicChatChannel")),
            ("Group", None),
            ("Supergroup", Some("PublicChatSupergroup")),
        ]
    {
        return Err(format!("PublicChatKind variants {pk_vs:?} != pinned shape"));
    }
    // Channel/Supergroup fields.
    let chan = item(profile, "PublicChatChannel")?;
    if chan.field_order != ["username"] || chan.fields["username"].ty != "Option<String>" {
        return Err("PublicChatChannel: fields pinned (username)".into());
    }
    let super_g = item(profile, "PublicChatSupergroup")?;
    for fname in ["is_forum", "is_direct_messages"] {
        let expect = ["#[serde(default, skip_serializing_if = \"std::ops::Not::not\")]"];
        if super_g.fields[fname].attrs != expect {
            return Err(format!(
                "PublicChatSupergroup.{fname}: attrs pinned to default+Not::not, got {:?}",
                super_g.fields[fname].attrs
            ));
        }
    }
    if super_g.field_order != ["username", "is_forum", "is_direct_messages"] {
        return Err(format!(
            "PublicChatSupergroup: field order {:?} != pinned",
            super_g.field_order
        ));
    }
    for fname in ["is_forum", "is_direct_messages"] {
        if super_g.fields[fname].ty != "bool" {
            return Err(format!("PublicChatSupergroup.{fname}: type pinned to bool"));
        }
    }
    // Getter docs present.
    for m in ["title", "username", "first_name", "last_name"] {
        if !profile.method_docs.contains_key(m) {
            return Err(format!("Chat.{m}: getter doc missing in profile"));
        }
    }
    Ok(())
}

const SERDE_HELPER: &str = r#"mod serde_helper {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    enum Type {
        #[allow(non_camel_case_types)]
        private,
    }

    #[serde_with::skip_serializing_none]
    #[derive(Serialize, Deserialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    pub(super) struct ChatPrivate {
        /// A dummy field. Used to ensure that the `type` field is equal to
        /// `private`.
        r#type: Type,

        username: Option<String>,
        first_name: Option<String>,
        last_name: Option<String>,
    }

    impl From<ChatPrivate> for super::ChatPrivate {
        fn from(ChatPrivate { r#type: _, username, first_name, last_name }: ChatPrivate) -> Self {
            Self { username, first_name, last_name }
        }
    }

    impl From<super::ChatPrivate> for ChatPrivate {
        fn from(
            super::ChatPrivate { username, first_name, last_name }: super::ChatPrivate,
        ) -> Self {
            Self { r#type: Type::private, username, first_name, last_name }
        }
    }
}

"#;

fn emit_struct(out: &mut String, entry: &ItemEntry) {
    doc_lines(out, "", &entry.struct_doc);
    if !entry.official_link.is_empty() && !entry.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        out.push_str(&format!(
            "/// [The official docs]({}).\n",
            entry.official_link
        ));
    }
    for a in &entry.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub struct {} {{\n", entry.name));
    for (i, fname) in entry.field_order.iter().enumerate() {
        let f = &entry.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(out, "    ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n");
}

pub fn generate_chat_file(
    contract: &Contract,
    profile: &ChatProfile,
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

    for entry in &profile.items {
        match entry.kind.as_str() {
            "struct" => {
                emit_struct(&mut out, entry);
                out.push('\n');
            }
            "enum" => {
                doc_lines(&mut out, "", &entry.doc);
                for a in &entry.attrs {
                    out.push_str(&format!("{a}\n"));
                }
                out.push_str(&format!("pub enum {} {{\n", entry.name));
                for v in &entry.variants {
                    match &v.payload {
                        Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
                        None => out.push_str(&format!("    {},\n", v.variant)),
                    }
                }
                out.push_str("}\n\n");
            }
            other => return Err(format!("unknown item kind {other}")),
        }
        if entry.name == "PublicChatSupergroup" {
            // predicates impl
            out.push_str("impl Chat {\n    #[must_use]\n    pub fn is_private(&self) -> bool {\n        matches!(self.kind, ChatKind::Private(_))\n    }\n\n    #[must_use]\n    pub fn is_group(&self) -> bool {\n        if let ChatKind::Public(chat_pub) = &self.kind {\n            matches!(*chat_pub, ChatPublic { kind: PublicChatKind::Group, .. })\n        } else {\n            false\n        }\n    }\n\n    #[must_use]\n    pub fn is_supergroup(&self) -> bool {\n        if let ChatKind::Public(chat_pub) = &self.kind {\n            matches!(*chat_pub, ChatPublic { kind: PublicChatKind::Supergroup(_), .. })\n        } else {\n            false\n        }\n    }\n\n    #[must_use]\n    pub fn is_channel(&self) -> bool {\n        if let ChatKind::Public(chat_pub) = &self.kind {\n            matches!(*chat_pub, ChatPublic { kind: PublicChatKind::Channel(_), .. })\n        } else {\n            false\n        }\n    }\n\n    #[must_use]\n    pub fn is_chat(&self) -> bool {\n        self.is_private() || self.is_group() || self.is_supergroup()\n    }\n}\n\n");
            // getters impl
            out.push_str("/// Getters\nimpl Chat {\n");
            for (method, body) in [
                (
                    "title",
                    "        match &self.kind {\n            ChatKind::Public(this) => this.title.as_deref(),\n            _ => None,\n        }",
                ),
                (
                    "username",
                    "        match &self.kind {\n            ChatKind::Public(this) => match &this.kind {\n                PublicChatKind::Channel(PublicChatChannel { username, .. })\n                | PublicChatKind::Supergroup(PublicChatSupergroup { username, .. }) => {\n                    username.as_deref()\n                }\n                PublicChatKind::Group => None,\n            },\n            ChatKind::Private(this) => this.username.as_deref(),\n        }",
                ),
                (
                    "first_name",
                    "        match &self.kind {\n            ChatKind::Private(this) => this.first_name.as_deref(),\n            _ => None,\n        }",
                ),
                (
                    "last_name",
                    "        match &self.kind {\n            ChatKind::Private(this) => this.last_name.as_deref(),\n            _ => None,\n        }",
                ),
            ] {
                if let Some(doc) = profile.method_docs.get(method) {
                    doc_lines(&mut out, "    ", doc);
                }
                out.push_str(&format!(
                    "    #[must_use]\n    pub fn {method}(&self) -> Option<&str> {{\n{body}\n    }}\n\n"
                ));
            }
            if out.ends_with("\n\n") {
                out.pop();
            }
            out.push_str("}\n\n");
            out.push_str(SERDE_HELPER);
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
