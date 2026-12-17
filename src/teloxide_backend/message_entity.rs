// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `MessageEntity` generation for the teloxide backend (P3):
//! wrapper `{ flattened kind, offset, length }`, UTF-8 parsed
//! refs with checked offset mapping, and the tagged
//! `MessageEntityKind` with an `Unknown` forward-compat variant.
//! Impl blocks are captured verbatim from teloxide (constructors
//! and UTF-16 parsing are handwritten extensions, not generated
//! shape). Data comes from
//! `tests/fixtures/teloxide-message-entity-profile.json`
//! (extracted by `research/p3_extract_message_entity.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MessageEntityProfile {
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
    #[serde(default)]
    pub is_pub: bool,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ImplBlock {
    pub for_type: String,
    pub text: String,
}

pub fn parse_message_entity_profile(text: &str) -> Result<MessageEntityProfile, String> {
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

fn item<'a>(profile: &'a MessageEntityProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("message entity profile: item {name} missing"))
}

fn method_names(block: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in block.lines() {
        let s = line.trim();
        if let Some(rest) = s
            .strip_prefix("pub fn ")
            .or_else(|| s.strip_prefix("pub const fn "))
        {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            out.push(name);
        }
    }
    out
}

fn validate(contract: &Contract, profile: &MessageEntityProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("MessageEntity: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "MessageEntity: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.items.len() != 6 {
        return Err(format!(
            "MessageEntity: expected 6 items, got {}",
            profile.items.len()
        ));
    }
    let st = item(profile, "MessageEntity")?;
    if st.field_order != ["kind", "offset", "length"] {
        return Err(format!(
            "MessageEntity: field order {:?} != [kind, offset, length]",
            st.field_order
        ));
    }
    let kind_f = st
        .fields
        .get("kind")
        .ok_or_else(|| "MessageEntity: no kind field".to_string())?;
    if kind_f.ty != "MessageEntityKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "MessageEntity.kind: must be flattened MessageEntityKind (wire-critical)".into(),
        );
    }
    for fname in ["offset", "length"] {
        if st.fields[fname].ty != "usize" {
            return Err(format!("MessageEntity.{fname}: type pinned to usize"));
        }
    }
    // Kind enum pins.
    let kind = item(profile, "MessageEntityKind")?;
    if !kind.attrs.iter().any(|a| a == "#[serde(tag = \"type\")]")
        || !kind
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("MessageEntityKind: missing tag/rename_all attrs (wire-critical)".into());
    }
    let expect_variants: [(&str, &[(&str, &str)]); 23] = [
        ("Mention", &[]),
        ("Hashtag", &[]),
        ("Cashtag", &[]),
        ("BotCommand", &[]),
        ("Url", &[]),
        ("Email", &[]),
        ("PhoneNumber", &[]),
        ("TonAddress", &[]),
        ("BankCardNumber", &[]),
        ("Bold", &[]),
        ("Blockquote", &[]),
        ("ExpandableBlockquote", &[]),
        ("Italic", &[]),
        ("Underline", &[]),
        ("Strikethrough", &[]),
        ("Spoiler", &[]),
        ("Code", &[]),
        ("Pre", &[("language", "Option<String>")]),
        ("TextLink", &[("url", "reqwest::Url")]),
        ("TextMention", &[("user", "User")]),
        ("CustomEmoji", &[("custom_emoji_id", "CustomEmojiId")]),
        (
            "DateTime",
            &[
                ("unix_time", "Option<i64>"),
                ("date_time_format", "Option<String>"),
            ],
        ),
        ("Unknown", &[]),
    ];
    if kind.variants.len() != expect_variants.len() {
        return Err(format!(
            "MessageEntityKind: {} variants != pinned 23",
            kind.variants.len()
        ));
    }
    for (v, (expect_name, expect_fields)) in kind.variants.iter().zip(expect_variants.iter()) {
        if v.variant != *expect_name {
            return Err(format!(
                "MessageEntityKind variant {} != pinned {expect_name}",
                v.variant
            ));
        }
        let got_fields: Vec<(&str, &str)> = v
            .field_order
            .iter()
            .map(|f| (f.as_str(), v.fields[f].ty.as_str()))
            .collect();
        if got_fields != *expect_fields {
            return Err(format!(
                "MessageEntityKind.{expect_name}: fields {got_fields:?} != pinned {expect_fields:?}"
            ));
        }
    }
    let unknown = &kind.variants[22];
    if !unknown.attrs.iter().any(|a| a == "#[serde(other)]") {
        return Err("MessageEntityKind.Unknown: missing #[serde(other)] (wire-critical)".into());
    }
    // Contract agreement: fields minus type == offset/length + kind fields.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "MessageEntity")
        .ok_or_else(|| "contract has no object MessageEntity".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("MessageEntity is not a struct object in the contract".into());
    };
    for f in cfields.iter() {
        let ok = match f.name.as_str() {
            "offset" | "length" => f.required && matches!(&f.ty, crate::contract::Ty::Int { .. }),
            "type" => {
                f.required
                    && match &f.ty {
                        crate::contract::Ty::Str { one_of, .. } => {
                            let set: BTreeSet<&str> = one_of.iter().map(|s| s.as_str()).collect();
                            set == [
                                "mention",
                                "hashtag",
                                "cashtag",
                                "bot_command",
                                "url",
                                "email",
                                "phone_number",
                                "bank_card_number",
                                "ton_address",
                                "bold",
                                "italic",
                                "underline",
                                "strikethrough",
                                "spoiler",
                                "blockquote",
                                "expandable_blockquote",
                                "code",
                                "pre",
                                "text_link",
                                "text_mention",
                                "custom_emoji",
                                "date_time",
                            ]
                            .into_iter()
                            .collect::<BTreeSet<_>>()
                        }
                        _ => false,
                    }
            }
            "url" | "language" | "custom_emoji_id" | "date_time_format" => {
                !f.required && matches!(&f.ty, crate::contract::Ty::Str { .. })
            }
            "user" => !f.required && matches!(&f.ty, crate::contract::Ty::Ref(n) if n == "User"),
            "unix_time" => !f.required && matches!(&f.ty, crate::contract::Ty::Int { .. }),
            _ => true,
        };
        if !ok {
            return Err(format!(
                "MessageEntity.{}: contract type/requiredness drift (required={}, ty={:?})",
                f.name, f.required, f.ty
            ));
        }
    }
    super::pin_unbounded("MessageEntity", cfields, &["offset", "length", "unix_time"])?;
    super::check_object_facets("MessageEntity", cfields)?;
    let contract_names: BTreeSet<&str> = cfields
        .iter()
        .filter(|f| f.name != "type")
        .map(|f| f.name.as_str())
        .collect();
    let mut union: BTreeSet<&str> = ["offset", "length"].into_iter().collect();
    for v in &kind.variants {
        for f in &v.field_order {
            union.insert(f.as_str());
        }
    }
    if union != contract_names {
        return Err(format!(
            "MessageEntity: teloxide field union {union:?} != contract minus type {contract_names:?}"
        ));
    }
    // Impl blocks: for_type sequence + method sequences.
    let expect_for: [&str; 3] = ["Utf16OffsetMap", "MessageEntity", "MessageEntityRef"];
    if profile.impl_blocks.len() != expect_for.len() {
        return Err(format!(
            "MessageEntity: {} impl blocks != pinned 3",
            profile.impl_blocks.len()
        ));
    }
    for (i, b) in profile.impl_blocks.iter().enumerate() {
        if b.for_type != expect_for[i] {
            return Err(format!(
                "MessageEntity impl block #{i} for {:?} != pinned {:?}",
                b.for_type, expect_for[i]
            ));
        }
    }
    let expect_methods: [Vec<&str>; 3] = [
        vec!["new", "byte_offset", "range"],
        vec![
            "new",
            "bold",
            "italic",
            "underline",
            "strikethrough",
            "spoiler",
            "code",
            "pre",
            "text_link",
            "text_mention",
            "text_mention_id",
            "custom_emoji",
            "kind",
            "offset",
            "length",
        ],
        vec![
            "kind",
            "text",
            "range",
            "start",
            "end",
            "len",
            "message_text",
            "parse",
            "parse_checked",
            "parse_lossy",
        ],
    ];
    for (i, expect) in expect_methods.iter().enumerate() {
        let got = method_names(&profile.impl_blocks[i].text);
        let got_refs: Vec<&str> = got.iter().map(|s| s.as_str()).collect();
        if got_refs != *expect {
            return Err(format!(
                "MessageEntity impl block #{i} methods {got_refs:?} != pinned {expect:?}"
            ));
        }
    }
    Ok(())
}

const ARCHIVED_ENTITY_DERIVE: &str =
    "#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]";
const CURRENT_ENTITY_DERIVE: &str = "#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]";

fn emit_struct(out: &mut String, entry: &ItemEntry, current_entity: bool) {
    doc_lines(out, "", &entry.struct_doc);
    if !entry.official_link.is_empty() && !entry.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        out.push_str(&format!(
            "/// [The official docs]({}).\n",
            entry.official_link
        ));
    }
    for a in &entry.struct_attrs {
        let attr = if current_entity && a == ARCHIVED_ENTITY_DERIVE {
            CURRENT_ENTITY_DERIVE
        } else {
            a
        };
        out.push_str(&format!("{attr}\n"));
    }
    // MessageEntityRef has a lifetime parameter.
    let lifetime = if entry.name == "MessageEntityRef" {
        "<'a>"
    } else {
        ""
    };
    out.push_str(&format!("pub struct {}{lifetime} {{\n", entry.name));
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
        let vis = if f.is_pub { "pub " } else { "" };
        out.push_str(&format!("    {vis}{fname}: {},\n", f.ty));
    }
    out.push_str("}\n");
}

pub fn generate_message_entity_file(
    contract: &Contract,
    profile: &MessageEntityProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_message_entity_file_for_layout(contract, profile, rustfmt, rustfmt_toml, false)
}

/// Current Teloxide uses a handwritten archival codec. The archived profile
/// still validates all 22 Bot API tags, their field union, and the old layout.
pub fn generate_current_message_entity_file(
    contract: &Contract,
    profile: &MessageEntityProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_message_entity_file_for_layout(contract, profile, rustfmt, rustfmt_toml, true)
}

fn generate_message_entity_file_for_layout(
    contract: &Contract,
    profile: &MessageEntityProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    current_types: bool,
) -> Result<String, String> {
    validate(contract, profile)?;
    if current_types
        && item(profile, "MessageEntity")?
            .struct_attrs
            .iter()
            .filter(|attr| attr.as_str() == ARCHIVED_ENTITY_DERIVE)
            .count()
            != 1
    {
        return Err("MessageEntity: archive derive anchor changed".into());
    }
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
                emit_struct(
                    &mut out,
                    entry,
                    current_types && entry.name == "MessageEntity",
                );
                out.push('\n');
            }
            "enum" => {
                let current_kind = current_types && entry.name == "MessageEntityKind";
                doc_lines(&mut out, "", &entry.doc);
                if current_kind {
                    out.push_str(concat!(
                        "#[derive(Clone, Debug, Eq, Hash, PartialEq)]\n",
                        "#[cfg_attr(test, derive(schemars::JsonSchema))]\n",
                        "#[cfg_attr(test, serde(rename_all = \"snake_case\", tag = \"type\"))]\n",
                    ));
                } else {
                    for a in &entry.attrs {
                        out.push_str(&format!("{a}\n"));
                    }
                }
                out.push_str(&format!("pub enum {} {{\n", entry.name));
                for v in &entry.variants {
                    if current_kind && v.variant == "Unknown" {
                        out.push_str(concat!(
                            "    /// Unknown Telegram entity retained for archival round-tripping.\n",
                            "    ///\n",
                            "    /// Typed Bot requests reject this variant. Map it to a recognized entity\n",
                            "    /// explicitly, or omit it without modifying the surrounding text.\n",
                            "    #[cfg_attr(test, schemars(with = \"()\"))]\n",
                            "    Unknown(UnknownMessageEntityKind),\n",
                        ));
                        continue;
                    }
                    if let Some(doc) = &v.doc {
                        doc_lines(&mut out, "    ", doc);
                    }
                    for a in &v.attrs {
                        out.push_str(&format!("    {a}\n"));
                    }
                    if !v.field_order.is_empty() {
                        out.push_str(&format!("    {} {{\n", v.variant));
                        for fname in &v.field_order {
                            let f = &v.fields[fname];
                            out.push_str(&format!("        {fname}: {},\n", f.ty));
                        }
                        out.push_str("    },\n");
                    } else {
                        out.push_str(&format!("    {},\n", v.variant));
                    }
                }
                out.push_str("}\n\n");
                if current_kind {
                    // Teloxide BC-021-27, runtime from a1edc9c11340. This is
                    // SDK archival/egress logic, not the Telegram contract.
                    out.push_str(include_str!("templates/message_entity_archive.rs"));
                }
            }
            other => return Err(format!("unknown item kind {other}")),
        }
        if entry.name == "Utf16OffsetMap" {
            out.push_str(&profile.impl_blocks[0].text);
            out.push_str("\n\n");
        }
        if entry.name == "EntityParseError" {
            out.push_str(&profile.impl_blocks[1].text);
            out.push_str("\n\n");
            out.push_str(&profile.impl_blocks[2].text);
            out.push_str("\n\n");
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
