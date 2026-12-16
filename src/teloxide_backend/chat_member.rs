// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `ChatMember` generation for the teloxide backend (P3):
//! `{ user, flattened ChatMemberKind }` tagged by `status`, five
//! member structs, dataless `ChatMemberStatus`, Deref, and the
//! kind/status method impls (captured verbatim). Data comes from
//! `tests/fixtures/teloxide-chat-member-profile.json` (extracted
//! by `research/p3_extract_chat_member.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ChatMemberProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub items: Vec<ItemEntry>,
    pub impl_blocks: Vec<ImplBlock>,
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
    #[serde(default)]
    pub attrs: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ImplBlock {
    pub for_type: String,
    pub text: String,
}

pub fn parse_chat_member_profile(text: &str) -> Result<ChatMemberProfile, String> {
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

fn item<'a>(profile: &'a ChatMemberProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("chat member profile: item {name} missing"))
}

fn method_names(block: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in block.lines() {
        let s = line.trim();
        if let Some(rest) = s.strip_prefix("pub fn ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            out.push(name);
        }
    }
    out
}

fn check_member(
    contract: &Contract,
    contract_name: &str,
    entry: &ItemEntry,
    omit: &[&str],
) -> Result<(), String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == contract_name)
        .ok_or_else(|| format!("contract has no object {contract_name}"))?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err(format!(
            "{contract_name} is not a struct object in the contract"
        ));
    };
    // status discriminator literal value (creator/kicked/...) is
    // pinned against the expected-literal table, not just kind.
    if cfields.iter().any(|f| {
        f.name == "status"
            && matches!(
                &f.ty,
                crate::contract::Ty::Str {
                    const_value: Some(_),
                    ..
                }
            )
    }) {
        super::pin_discriminator_literal(contract, contract_name, "status")?;
    }
    // status/user are consumed by the wrapper/kind enum, not the
    // member struct: pin their contract shape here explicitly
    // (previously name-omitted and unchecked).
    for f in cfields.iter() {
        let ok = match f.name.as_str() {
            "status" => f.required && matches!(&f.ty, crate::contract::Ty::Str { .. }),
            "user" => f.required && matches!(&f.ty, crate::contract::Ty::Ref(n) if n == "User"),
            _ => true,
        };
        if !ok {
            return Err(format!(
                "{contract_name}.{}: contract status/user drift (required={}, ty={:?})",
                f.name, f.required, f.ty
            ));
        }
    }
    {
        let filtered: Vec<crate::contract::Field> = cfields
            .iter()
            .filter(|f| !omit.contains(&f.name.as_str()))
            .cloned()
            .collect();
        let spec: &[(&str, &str, bool)] = match contract_name {
            "ChatMemberOwner" => &[
                ("is_anonymous", "bool:plain", true),
                ("custom_title", "string", false),
            ],
            "ChatMemberAdministrator" => &[
                ("can_be_edited", "bool:plain", true),
                ("is_anonymous", "bool:plain", true),
                ("can_manage_chat", "bool:plain", true),
                ("can_delete_messages", "bool:plain", true),
                ("can_manage_video_chats", "bool:plain", true),
                ("can_restrict_members", "bool:plain", true),
                ("can_promote_members", "bool:plain", true),
                ("can_change_info", "bool:plain", true),
                ("can_invite_users", "bool:plain", true),
                ("can_post_stories", "bool:plain", true),
                ("can_edit_stories", "bool:plain", true),
                ("can_delete_stories", "bool:plain", true),
                ("can_post_messages", "bool:plain", false),
                ("can_edit_messages", "bool:plain", false),
                ("can_pin_messages", "bool:plain", false),
                ("can_manage_topics", "bool:plain", false),
                ("can_manage_direct_messages", "bool:plain", false),
                ("can_manage_tags", "bool:plain", false),
                ("can_send_welcome_messages", "bool:plain", true),
                ("custom_title", "string", false),
            ],
            "ChatMemberMember" => &[("tag", "string", false), ("until_date", "int", false)],
            "ChatMemberRestricted" => &[
                ("tag", "string", false),
                ("is_member", "bool:plain", true),
                ("can_send_messages", "bool:plain", true),
                ("can_send_audios", "bool:plain", true),
                ("can_send_documents", "bool:plain", true),
                ("can_send_photos", "bool:plain", true),
                ("can_send_videos", "bool:plain", true),
                ("can_send_video_notes", "bool:plain", true),
                ("can_send_voice_notes", "bool:plain", true),
                ("can_send_polls", "bool:plain", true),
                ("can_send_other_messages", "bool:plain", true),
                ("can_add_web_page_previews", "bool:plain", true),
                ("can_react_to_messages", "bool:plain", true),
                ("can_edit_tag", "bool:plain", true),
                ("can_change_info", "bool:plain", true),
                ("can_invite_users", "bool:plain", true),
                ("can_pin_messages", "bool:plain", true),
                ("can_manage_topics", "bool:plain", true),
                ("until_date", "int", true),
            ],
            "ChatMemberBanned" => &[("until_date", "int", true)],
            "ChatMemberLeft" => &[],
            _ => &[],
        };
        if !spec.is_empty() || contract_name == "ChatMemberLeft" {
            super::pin_field_kinds(contract_name, &filtered, spec)?;
        }
        if matches!(contract_name, "ChatMemberMember" | "ChatMemberRestricted") {
            super::pin_unbounded(contract_name, &filtered, &["until_date"])?;
        }
        if matches!(contract_name, "ChatMemberBanned" | "ChatMemberRestricted") {
            super::pin_unbounded(contract_name, &filtered, &["until_date"])?;
        }
    }
    let want: std::collections::BTreeSet<&str> = cfields
        .iter()
        .filter(|f| !omit.contains(&f.name.as_str()))
        .map(|f| f.name.as_str())
        .collect();
    let got: std::collections::BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
    if got != want {
        return Err(format!(
            "{contract_name}: profile fields {got:?} != contract minus {omit:?} {want:?}"
        ));
    }
    let order_set: std::collections::BTreeSet<&str> =
        entry.field_order.iter().map(|s| s.as_str()).collect();
    if order_set != got || entry.field_order.len() != got.len() {
        return Err(format!(
            "{contract_name}: field_order is not a permutation of fields"
        ));
    }
    Ok(())
}

fn validate(contract: &Contract, profile: &ChatMemberProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("ChatMember: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "ChatMember: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.items.len() != 8 {
        return Err(format!(
            "ChatMember: expected 8 items, got {}",
            profile.items.len()
        ));
    }
    // Wrapper pins.
    let top = item(profile, "ChatMember")?;
    if top.field_order != ["user", "kind"] {
        return Err(format!(
            "ChatMember: field order {:?} != [user, kind]",
            top.field_order
        ));
    }
    let kind_f = top
        .fields
        .get("kind")
        .ok_or_else(|| "ChatMember: no kind field".to_string())?;
    if kind_f.ty != "ChatMemberKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err("ChatMember.kind: must be flattened ChatMemberKind (wire-critical)".into());
    }
    if top.fields["user"].ty != "User" {
        return Err("ChatMember.user: type pinned to User".into());
    }
    // Kind enum pins.
    let kind = item(profile, "ChatMemberKind")?;
    if !kind.attrs.iter().any(|a| a == "#[serde(tag = \"status\")]")
        || !kind
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("ChatMemberKind: missing tag/rename_all attrs (wire-critical)".into());
    }
    let expect_kind: [(&str, Option<&str>); 6] = [
        ("Owner", Some("Owner")),
        ("Administrator", Some("Administrator")),
        ("Member", Some("Member")),
        ("Restricted", Some("Restricted")),
        ("Left", None),
        ("Banned", Some("Banned")),
    ];
    if kind.variants.len() != expect_kind.len() {
        return Err("ChatMemberKind: variant count != pinned 6".into());
    }
    for (v, (ev, ep)) in kind.variants.iter().zip(expect_kind.iter()) {
        if v.variant != *ev || v.payload.as_deref() != *ep {
            return Err(format!(
                "ChatMemberKind variant {}({:?}) != pinned {ev}({ep:?})",
                v.variant, v.payload
            ));
        }
    }
    for (v, expect_rename) in kind
        .variants
        .iter()
        .zip(["creator", "", "", "", "", "kicked"].iter())
    {
        if expect_rename.is_empty() {
            if v.attrs.iter().any(|a| a.contains("serde(rename")) {
                return Err(format!(
                    "ChatMemberKind.{}: unexpected rename attr",
                    v.variant
                ));
            }
        } else if !v
            .attrs
            .iter()
            .any(|a| *a == format!("#[serde(rename = \"{expect_rename}\")]"))
        {
            return Err(format!(
                "ChatMemberKind.{}: missing rename {expect_rename:?}",
                v.variant
            ));
        }
    }
    // Status enum mirrors kind variants (unit, same renames).
    let status = item(profile, "ChatMemberStatus")?;
    for (v, expect_rename) in status
        .variants
        .iter()
        .zip(["creator", "", "", "", "", "kicked"].iter())
    {
        if expect_rename.is_empty() {
            if v.attrs.iter().any(|a| a.contains("serde(rename")) {
                return Err(format!(
                    "ChatMemberStatus.{}: unexpected rename attr",
                    v.variant
                ));
            }
        } else if !v
            .attrs
            .iter()
            .any(|a| *a == format!("#[serde(rename = \"{expect_rename}\")]"))
        {
            return Err(format!(
                "ChatMemberStatus.{}: missing rename {expect_rename:?}",
                v.variant
            ));
        }
    }
    if !status
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("ChatMemberStatus: missing rename_all snake_case".into());
    }
    if status.variants.len() != expect_kind.len()
        || status
            .variants
            .iter()
            .zip(expect_kind.iter())
            .any(|(v, (ev, _))| v.variant != *ev || v.payload.is_some())
    {
        return Err("ChatMemberStatus: variants != pinned unit mirror of kind".into());
    }
    // Member structs vs contract (minus status/user).
    for (teloxide_name, contract_name) in [
        ("Owner", "ChatMemberOwner"),
        ("Administrator", "ChatMemberAdministrator"),
        ("Member", "ChatMemberMember"),
        ("Restricted", "ChatMemberRestricted"),
        ("Banned", "ChatMemberBanned"),
    ] {
        check_member(
            contract,
            contract_name,
            item(profile, teloxide_name)?,
            &["status", "user"],
        )?;
    }
    // ChatMemberLeft has no member struct in teloxide (unit kind
    // variant); pin its contract shape directly so mutations of
    // status/user there are still detected.
    {
        let obj = contract
            .objects
            .iter()
            .find(|o| o.name == "ChatMemberLeft")
            .ok_or_else(|| "contract has no object ChatMemberLeft".to_string())?;
        let ObjectKind::Struct(cfields) = &obj.kind else {
            return Err("ChatMemberLeft is not a struct object in the contract".into());
        };
        super::pin_field_kinds(
            "ChatMemberLeft",
            cfields,
            &[("status", "string", true), ("user", "ref:User", true)],
        )?;
        super::pin_discriminator_literal(contract, "ChatMemberLeft", "status")?;
    }
    // Impl blocks: exact for_type sequence + method sequences.
    let expect_for: [&str; 7] = [
        "ChatMember",
        "ChatMemberKind",
        "ChatMemberKind",
        "ChatMemberKind",
        "ChatMemberKind",
        "ChatMemberStatus",
        "ChatMemberStatus",
    ];
    if profile.impl_blocks.len() != expect_for.len() {
        return Err(format!(
            "ChatMember: {} impl blocks != pinned 7",
            profile.impl_blocks.len()
        ));
    }
    for (i, b) in profile.impl_blocks.iter().enumerate() {
        if b.for_type != expect_for[i] {
            return Err(format!(
                "ChatMember impl block #{i} for {:?} != pinned {:?}",
                b.for_type, expect_for[i]
            ));
        }
    }
    let expect_methods: [Vec<&str>; 7] = [
        vec![],
        vec![
            "status",
            "is_owner",
            "is_administrator",
            "is_member",
            "is_restricted",
            "is_left",
            "is_banned",
        ],
        vec!["is_privileged", "is_present"],
        vec!["custom_title", "is_anonymous", "until_date"],
        vec![
            "can_be_edited",
            "can_manage_chat",
            "can_post_messages",
            "can_edit_messages",
            "can_delete_messages",
            "can_post_stories",
            "can_edit_stories",
            "can_delete_stories",
            "can_manage_video_chats",
            "can_restrict_members",
            "can_promote_members",
        ],
        vec![
            "is_owner",
            "is_administrator",
            "is_member",
            "is_restricted",
            "is_left",
            "is_banned",
        ],
        vec!["is_privileged"],
    ];
    for (i, expect) in expect_methods.iter().enumerate() {
        let got = method_names(&profile.impl_blocks[i].text);
        let got_refs: Vec<&str> = got.iter().map(|s| s.as_str()).collect();
        if got_refs != *expect {
            return Err(format!(
                "ChatMember impl block #{i} methods {got_refs:?} != pinned {expect:?}"
            ));
        }
    }
    let _ = BTreeSet::<&str>::new();
    Ok(())
}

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

pub fn generate_chat_member_file(
    contract: &Contract,
    profile: &ChatMemberProfile,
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
                    for a in &v.attrs {
                        out.push_str(&format!("    {a}\n"));
                    }
                    match &v.payload {
                        Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
                        None => out.push_str(&format!("    {},\n", v.variant)),
                    }
                }
                out.push_str("}\n\n");
            }
            other => return Err(format!("unknown item kind {other}")),
        }
        if entry.name == "Banned" {
            // Deref + ChatMemberKind impls (verbatim, source order)
            for b in &profile.impl_blocks[..5] {
                out.push_str(&b.text);
                out.push_str("\n\n");
            }
        }
        if entry.name == "ChatMemberStatus" {
            for b in &profile.impl_blocks[5..] {
                out.push_str(&b.text);
                out.push_str("\n\n");
            }
        }
    }
    // trailing blank lines collapsed by reformat
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
