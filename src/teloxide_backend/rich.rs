// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `rich_message.rs` generation for the teloxide backend (P3):
//! RichMessage/RichMessageButton, the untagged RichText enum with
//! Value-based dispatch to known objects (unknown preserved),
//! KnownRichTextObject + macro-generated member wrappers/links,
//! and the RichBlock/KnownKind pair with unknown preservation.
//! Data comes from `tests/fixtures/teloxide-rich-profile.json`
//! (extracted by `research/p3_extract_rich.py`); dispatch/serde
//! bodies and macro definitions are fixed scaffolding with
//! profile-derived variant/literal lists. The handwritten
//! `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RichProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub rich_message: StructEntry,
    pub rich_message_button: StructEntry,
    #[serde(default)]
    pub button_impl_docs: BTreeMap<String, String>,
    pub rich_text_enum: EnumEntry,
    pub rich_text_object_enum: EnumEntry,
    pub known_enum: EnumEntry,
    #[serde(default)]
    pub known_literals: Vec<String>,
    #[serde(default)]
    pub known_block_literals: Vec<String>,
    #[serde(default)]
    pub wrapper_pairs: Vec<PairEntry>,
    #[serde(default)]
    pub link_triples: Vec<LinkEntry>,
    #[serde(default)]
    pub from_invocations: Vec<PairEntry>,
    #[serde(default)]
    pub block_macro_types: Vec<String>,
    pub standalone_structs: BTreeMap<String, StructEntry>,
    pub rich_block_enum: EnumEntry,
    pub rich_block_kind_enum: EnumEntry,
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
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct EnumEntry {
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct PairEntry {
    #[serde(rename = "type")]
    pub type_name: String,
    pub variant: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct LinkEntry {
    #[serde(rename = "type")]
    pub type_name: String,
    pub variant: String,
    pub field: String,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const RICH_DOCS_SHA256: &str =
    "0c53c7c4dfea379449fd7fc5e270215dfc94ee8984b7b8c92716aab406d52595";

fn docs_parts(profile: &RichProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(
        &mut parts,
        "rich:header_uses",
        Some(&profile.header_uses.join("\n")),
        &[],
    );
    super::doc_part(
        &mut parts,
        "rich:header_blank_after",
        Some(
            &profile
                .header_blank_after
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(","),
        ),
        &[],
    );
    let struct_parts = |parts: &mut Vec<String>, sname: &str, st: &StructEntry| {
        super::doc_part(
            &mut *parts,
            &format!("rich:{sname}:struct_doc"),
            Some(&st.struct_doc),
            &st.struct_attrs,
        );
        for (fname, f) in &st.fields {
            super::doc_part(
                &mut *parts,
                &format!("rich:{sname}.{fname}"),
                f.doc.as_deref(),
                &f.attrs,
            );
        }
    };
    for (sname, st) in &profile.standalone_structs {
        struct_parts(&mut parts, sname, st);
    }
    struct_parts(&mut parts, "RichMessage", &profile.rich_message);
    struct_parts(
        &mut parts,
        "RichMessageButton",
        &profile.rich_message_button,
    );
    for (k, v) in &profile.button_impl_docs {
        super::doc_part(&mut parts, &format!("rich:button_impl:{k}"), Some(v), &[]);
    }
    for (ename, e) in [
        ("known_enum", &profile.known_enum),
        ("rich_text_enum", &profile.rich_text_enum),
        ("rich_text_object_enum", &profile.rich_text_object_enum),
        ("rich_block_enum", &profile.rich_block_enum),
        ("rich_block_kind_enum", &profile.rich_block_kind_enum),
    ] {
        super::doc_part(
            &mut parts,
            &format!("rich:enum:{ename}"),
            Some(&e.doc),
            &e.attrs,
        );
        for v in &e.variants {
            super::doc_part(
                &mut parts,
                &format!("rich:enum:{ename}.{}", v.variant),
                v.doc.as_deref(),
                &[],
            );
        }
    }
    parts
}

pub fn parse_rich_profile(text: &str) -> Result<RichProfile, String> {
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

fn is_type_const(f: &crate::contract::Field) -> bool {
    f.name == "type"
        && matches!(
            &f.ty,
            Ty::Str {
                const_value: Some(_),
                ..
            }
        )
}

fn contract_struct_fields<'a>(
    contract: &'a Contract,
    name: &str,
) -> Result<Vec<&'a crate::contract::Field>, String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == name)
        .ok_or_else(|| format!("contract has no object {name}"))?;
    match &obj.kind {
        ObjectKind::Struct(fields) => Ok(fields.iter().collect()),
        other => Err(format!("{name}: expected struct object, got {other:?}")),
    }
}

fn contract_union_names(contract: &Contract, name: &str) -> Result<Vec<String>, String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == name)
        .ok_or_else(|| format!("contract has no object {name}"))?;
    match &obj.kind {
        ObjectKind::TaggedUnion { variants, .. } => {
            Ok(variants.iter().map(|(_, t)| t.clone()).collect())
        }
        ObjectKind::Union(elems) => Ok(elems
            .iter()
            .filter_map(|t| match t {
                Ty::Ref(n) => Some(n.clone()),
                _ => None,
            })
            .collect()),
        other => Err(format!("{name}: expected union object, got {other:?}")),
    }
}

/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned profile field types for rich standalone structs, generated from `teloxide-rich-profile.json`.
pub const RICH_PROFILE_TY_PINS: &[(&str, &str, &str)] = &[
    ("RichBlockAnchor", "name", "String"),
    ("RichBlockAnimation", "animation", "Animation"),
    ("RichBlockAnimation", "caption", "Option<RichBlockCaption>"),
    ("RichBlockAnimation", "has_spoiler", "Option<bool>"),
    ("RichBlockAudio", "audio", "Audio"),
    ("RichBlockAudio", "caption", "Option<RichBlockCaption>"),
    ("RichBlockBlockQuotation", "blocks", "Vec<RichBlock>"),
    ("RichBlockBlockQuotation", "credit", "Option<RichText>"),
    ("RichBlockButtons", "align", "Option<String>"),
    ("RichBlockButtons", "buttons", "Vec<RichMessageButton>"),
    ("RichBlockCaption", "credit", "Option<RichText>"),
    ("RichBlockCaption", "text", "RichText"),
    ("RichBlockCollage", "blocks", "Vec<RichBlock>"),
    ("RichBlockCollage", "caption", "Option<RichBlockCaption>"),
    ("RichBlockDetails", "blocks", "Vec<RichBlock>"),
    ("RichBlockDetails", "is_open", "Option<bool>"),
    ("RichBlockDetails", "summary", "RichText"),
    ("RichBlockDocument", "caption", "Option<RichBlockCaption>"),
    ("RichBlockDocument", "document", "Document"),
    (
        "RichBlockExpandableBlockQuotation",
        "blocks",
        "Vec<RichBlock>",
    ),
    (
        "RichBlockExpandableBlockQuotation",
        "credit",
        "Option<RichText>",
    ),
    ("RichBlockList", "items", "Vec<RichBlockListItem>"),
    ("RichBlockListItem", "blocks", "Vec<RichBlock>"),
    ("RichBlockListItem", "has_checkbox", "Option<bool>"),
    ("RichBlockListItem", "is_checked", "Option<bool>"),
    ("RichBlockListItem", "label", "String"),
    ("RichBlockListItem", "type_field", "Option<String>"),
    ("RichBlockListItem", "value", "Option<i64>"),
    ("RichBlockMap", "caption", "Option<RichBlockCaption>"),
    ("RichBlockMap", "height", "u32"),
    ("RichBlockMap", "location", "Location"),
    ("RichBlockMap", "width", "u32"),
    ("RichBlockMap", "zoom", "u8"),
    ("RichBlockMathematicalExpression", "expression", "String"),
    ("RichBlockPhoto", "caption", "Option<RichBlockCaption>"),
    ("RichBlockPhoto", "has_spoiler", "Option<bool>"),
    ("RichBlockPhoto", "photo", "Vec<PhotoSize>"),
    ("RichBlockPreformatted", "language", "Option<String>"),
    ("RichBlockPreformatted", "text", "RichText"),
    ("RichBlockPullQuotation", "credit", "Option<RichText>"),
    ("RichBlockPullQuotation", "text", "RichText"),
    ("RichBlockSectionHeading", "size", "u8"),
    ("RichBlockSectionHeading", "text", "RichText"),
    ("RichBlockSlideshow", "blocks", "Vec<RichBlock>"),
    ("RichBlockSlideshow", "caption", "Option<RichBlockCaption>"),
    ("RichBlockTable", "caption", "Option<RichText>"),
    ("RichBlockTable", "cells", "Vec<Vec<RichBlockTableCell>>"),
    ("RichBlockTable", "is_bordered", "Option<bool>"),
    ("RichBlockTable", "is_compact", "Option<bool>"),
    ("RichBlockTable", "is_striped", "Option<bool>"),
    ("RichBlockTableCell", "align", "String"),
    ("RichBlockTableCell", "colspan", "Option<u32>"),
    ("RichBlockTableCell", "is_header", "Option<bool>"),
    ("RichBlockTableCell", "rowspan", "Option<u32>"),
    ("RichBlockTableCell", "text", "Option<RichText>"),
    ("RichBlockTableCell", "valign", "String"),
    ("RichBlockVideo", "caption", "Option<RichBlockCaption>"),
    ("RichBlockVideo", "has_spoiler", "Option<bool>"),
    ("RichBlockVideo", "video", "Video"),
    ("RichBlockVoiceNote", "caption", "Option<RichBlockCaption>"),
    ("RichBlockVoiceNote", "voice_note", "Voice"),
    ("RichTextAnchor", "name", "String"),
    ("RichTextButton", "button", "Box<RichMessageButton>"),
    ("RichTextCustomEmoji", "alternative_text", "String"),
    ("RichTextCustomEmoji", "custom_emoji_id", "String"),
    ("RichTextDateTime", "date_time_format", "String"),
    ("RichTextDateTime", "text", "Box<RichText>"),
    ("RichTextDateTime", "unix_time", "i64"),
    ("RichTextMathematicalExpression", "expression", "String"),
    ("RichTextTextMention", "text", "Box<RichText>"),
    ("RichTextTextMention", "user", "User"),
    ("RichMessage", "blocks", "Vec<RichBlock>"),
    ("RichMessage", "is_rtl", "Option<bool>"),
    ("RichMessageButton", "callback_data", "Option<String>"),
    ("RichMessageButton", "copy_text", "Option<CopyTextButton>"),
    ("RichMessageButton", "disabled", "Option<DisabledButton>"),
    ("RichMessageButton", "login_url", "Option<LoginUrl>"),
    ("RichMessageButton", "style", "Option<String>"),
    ("RichMessageButton", "switch_inline_query", "Option<String>"),
    (
        "RichMessageButton",
        "switch_inline_query_chosen_chat",
        "Option<SwitchInlineQueryChosenChat>",
    ),
    (
        "RichMessageButton",
        "switch_inline_query_current_chat",
        "Option<String>",
    ),
    ("RichMessageButton", "text", "RichText"),
    ("RichMessageButton", "url", "Option<String>"),
    ("RichMessageButton", "web_app", "Option<WebAppInfo>"),
];

fn rich_member_spec(type_name: &str) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "RichBlockAnchor" => &[("type", "string", true), ("name", "string", true)],
        "RichBlockAnimation" => &[
            ("type", "string", true),
            ("animation", "ref:Animation", true),
            ("has_spoiler", "bool:true", false),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockAudio" => &[
            ("type", "string", true),
            ("audio", "ref:Audio", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockBlockQuotation" => &[
            ("type", "string", true),
            ("blocks", "array:ref:RichBlock", true),
            ("credit", "ref:RichText", false),
        ],
        "RichBlockButtons" => &[
            ("type", "string", true),
            ("buttons", "array:ref:RichMessageButton", true),
            ("align", "string", false),
        ],
        "RichBlockCaption" => &[
            ("text", "ref:RichText", true),
            ("credit", "ref:RichText", false),
        ],
        "RichBlockCollage" => &[
            ("type", "string", true),
            ("blocks", "array:ref:RichBlock", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockDetails" => &[
            ("type", "string", true),
            ("summary", "ref:RichText", true),
            ("blocks", "array:ref:RichBlock", true),
            ("is_open", "bool:true", false),
        ],
        "RichBlockDivider" => &[("type", "string", true)],
        "RichBlockDocument" => &[
            ("type", "string", true),
            ("document", "ref:Document", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockExpandableBlockQuotation" => &[
            ("type", "string", true),
            ("blocks", "array:ref:RichBlock", true),
            ("credit", "ref:RichText", false),
        ],
        "RichBlockFooter" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichBlockList" => &[
            ("type", "string", true),
            ("items", "array:ref:RichBlockListItem", true),
        ],
        "RichBlockListItem" => &[
            ("label", "string", true),
            ("blocks", "array:ref:RichBlock", true),
            ("has_checkbox", "bool:true", false),
            ("is_checked", "bool:true", false),
            ("value", "int", false),
            ("type", "string", false),
        ],
        "RichBlockMap" => &[
            ("type", "string", true),
            ("location", "ref:Location", true),
            ("zoom", "int", true),
            ("width", "int", true),
            ("height", "int", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockMathematicalExpression" => {
            &[("type", "string", true), ("expression", "string", true)]
        }
        "RichBlockParagraph" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichBlockPhoto" => &[
            ("type", "string", true),
            ("photo", "array:ref:PhotoSize", true),
            ("has_spoiler", "bool:true", false),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockPreformatted" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("language", "string", false),
        ],
        "RichBlockPullQuotation" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("credit", "ref:RichText", false),
        ],
        "RichBlockSectionHeading" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("size", "int", true),
        ],
        "RichBlockSlideshow" => &[
            ("type", "string", true),
            ("blocks", "array:ref:RichBlock", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockTable" => &[
            ("type", "string", true),
            ("cells", "array:array:ref:RichBlockTableCell", true),
            ("is_bordered", "bool:true", false),
            ("is_striped", "bool:true", false),
            ("is_compact", "bool:true", false),
            ("caption", "ref:RichText", false),
        ],
        "RichBlockTableCell" => &[
            ("text", "ref:RichText", false),
            ("is_header", "bool:true", false),
            ("colspan", "int", false),
            ("rowspan", "int", false),
            ("align", "string", true),
            ("valign", "string", true),
        ],
        "RichBlockThinking" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichBlockVideo" => &[
            ("type", "string", true),
            ("video", "ref:Video", true),
            ("has_spoiler", "bool:true", false),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichBlockVoiceNote" => &[
            ("type", "string", true),
            ("voice_note", "ref:Voice", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "RichMessage" => &[
            ("blocks", "array:ref:RichBlock", true),
            ("is_rtl", "bool:plain", false),
        ],
        "RichMessageButton" => &[
            ("text", "ref:RichText", true),
            ("style", "string", false),
            ("url", "string", false),
            ("callback_data", "string", false),
            ("web_app", "ref:WebAppInfo", false),
            ("login_url", "ref:LoginUrl", false),
            ("switch_inline_query", "string", false),
            ("switch_inline_query_current_chat", "string", false),
            (
                "switch_inline_query_chosen_chat",
                "ref:SwitchInlineQueryChosenChat",
                false,
            ),
            ("copy_text", "ref:CopyTextButton", false),
            ("disabled", "ref:DisabledButton", false),
        ],
        "RichTextAnchor" => &[("type", "string", true), ("name", "string", true)],
        "RichTextAnchorLink" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("anchor_name", "string", true),
        ],
        "RichTextBankCardNumber" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("bank_card_number", "string", true),
        ],
        "RichTextBold" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextBotCommand" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("bot_command", "string", true),
        ],
        "RichTextButton" => &[
            ("type", "string", true),
            ("button", "ref:RichMessageButton", true),
        ],
        "RichTextCashtag" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("cashtag", "string", true),
        ],
        "RichTextCode" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextCustomEmoji" => &[
            ("type", "string", true),
            ("custom_emoji_id", "string", true),
            ("alternative_text", "string", true),
        ],
        "RichTextDateTime" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("unix_time", "int", true),
            ("date_time_format", "string", true),
        ],
        "RichTextEmailAddress" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("email_address", "string", true),
        ],
        "RichTextHashtag" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("hashtag", "string", true),
        ],
        "RichTextItalic" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextMarked" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextMathematicalExpression" => {
            &[("type", "string", true), ("expression", "string", true)]
        }
        "RichTextMention" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("username", "string", true),
        ],
        "RichTextPhoneNumber" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("phone_number", "string", true),
        ],
        "RichTextReference" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("name", "string", true),
        ],
        "RichTextReferenceLink" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("reference_name", "string", true),
        ],
        "RichTextSpoiler" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextStrikethrough" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextSubscript" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextSuperscript" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextTextMention" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("user", "ref:User", true),
        ],
        "RichTextTonAddress" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("address", "string", true),
        ],
        "RichTextUnderline" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "RichTextUrl" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("url", "string", true),
        ],
        _ => return None,
    })
}

fn check_member_fields(
    contract: &Contract,
    type_name: &str,
    entry: &StructEntry,
    renames: &BTreeMap<String, String>,
) -> Result<(), String> {
    let cfields = contract_struct_fields(contract, type_name)?;
    if cfields.iter().any(|f| is_type_const(f)) {
        super::pin_discriminator_literal(contract, type_name, "type")?;
    }
    if let Some(spec) = rich_member_spec(type_name) {
        let owned: Vec<crate::contract::Field> = cfields.iter().map(|f| (*f).clone()).collect();
        super::pin_field_kinds(type_name, &owned, spec)?;
    }
    for (fname, f) in &entry.fields {
        super::check_profile_ty(type_name, fname, &f.ty, RICH_PROFILE_TY_PINS)?;
    }
    let want: std::collections::BTreeSet<String> = cfields
        .iter()
        .filter(|f| !is_type_const(f))
        .map(|f| {
            renames
                .get(&f.name)
                .cloned()
                .unwrap_or_else(|| f.name.clone())
        })
        .collect();
    let got: std::collections::BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
    let want_ref: std::collections::BTreeSet<&str> = want.iter().map(|s| s.as_str()).collect();
    if got != want_ref {
        return Err(format!(
            "{type_name}: profile fields {got:?} != contract fields (minus type const, renamed) {want_ref:?}"
        ));
    }
    let order_set: std::collections::BTreeSet<&str> =
        entry.field_order.iter().map(|s| s.as_str()).collect();
    if order_set != got || entry.field_order.len() != got.len() {
        return Err(format!(
            "{type_name}: field_order is not a permutation of fields"
        ));
    }
    Ok(())
}

fn validate(contract: &Contract, profile: &RichProfile) -> Result<(), String> {
    super::check_docs_fingerprint("rich", &docs_parts(profile), RICH_DOCS_SHA256)?;
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("rich_message: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "rich_message: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // RichMessage / button field sets (exact, no renames expected there).
    check_member_fields(
        contract,
        "RichMessage",
        &profile.rich_message,
        &BTreeMap::new(),
    )?;
    check_member_fields(
        contract,
        "RichMessageButton",
        &profile.rich_message_button,
        &BTreeMap::new(),
    )?;

    // Known variants <-> RichTextObject variants (minus Unknown).
    let known_names: Vec<&str> = profile
        .known_enum
        .variants
        .iter()
        .map(|v| v.variant.as_str())
        .collect();
    let object_names: Vec<&str> = profile
        .rich_text_object_enum
        .variants
        .iter()
        .filter(|v| v.variant != "Unknown")
        .map(|v| v.variant.as_str())
        .collect();
    if known_names != object_names {
        return Err(format!(
            "RichTextObject/Known variant mismatch: {object_names:?} vs {known_names:?}"
        ));
    }
    // Payload agreement (TextMention boxed only in Known).
    for (kv, ov) in profile
        .known_enum
        .variants
        .iter()
        .zip(profile.rich_text_object_enum.variants.iter())
    {
        let kpay = kv.payload.as_deref().unwrap_or_default();
        let opay = ov.payload.as_deref().unwrap_or_default();
        let expect_k = if kv.variant == "TextMention" {
            format!("Box<{opay}>")
        } else {
            opay.to_string()
        };
        if kpay != expect_k {
            return Err(format!(
                "variant {}: Known payload {kpay:?} != expected {expect_k:?}",
                kv.variant
            ));
        }
        if opay != format!("RichText{}", kv.variant) {
            return Err(format!(
                "variant {}: RichTextObject payload {opay:?} != RichText{}",
                kv.variant, kv.variant
            ));
        }
    }
    // Literals == snake_case(known variants) in order.
    let expect_literals: Vec<String> = known_names.iter().map(|n| snake_case(n)).collect();
    if profile.known_literals != expect_literals {
        return Err(format!(
            "is_known literals {:?} != snake variants {expect_literals:?}",
            profile.known_literals
        ));
    }
    // Contract RichText union elements == known payload base types.
    let contract_elems = contract_union_names(contract, "RichText")?;
    let payload_bases: Vec<String> = profile
        .known_enum
        .variants
        .iter()
        .map(|v| {
            let p = v.payload.as_deref().unwrap_or_default();
            p.strip_prefix("Box<")
                .and_then(|s| s.strip_suffix('>'))
                .unwrap_or(p)
                .to_string()
        })
        .collect();
    if contract_elems != payload_bases {
        return Err(format!(
            "RichText: contract elements {contract_elems:?} != Known payloads {payload_bases:?}"
        ));
    }
    // RichBlockKind vs contract RichBlock elements.
    let block_elems = contract_union_names(contract, "RichBlock")?;
    let kind_payloads: Vec<String> = profile
        .rich_block_kind_enum
        .variants
        .iter()
        .map(|v| v.payload.clone().unwrap_or_default())
        .collect();
    // Teloxide enum order differs from documented IR order
    // (Buttons/Document before Details/Map): set equality only.
    {
        let a: BTreeSet<&str> = block_elems.iter().map(|s| s.as_str()).collect();
        let b: BTreeSet<&str> = kind_payloads.iter().map(|s| s.as_str()).collect();
        if a != b || block_elems.len() != kind_payloads.len() {
            return Err(format!(
                "RichBlock: contract elements {block_elems:?} != Kind payloads {kind_payloads:?} (as sets)"
            ));
        }
    }
    let block_expect: Vec<String> = profile
        .rich_block_kind_enum
        .variants
        .iter()
        .map(|v| snake_case(&v.variant))
        .collect();
    if profile.known_block_literals != block_expect {
        return Err(format!(
            "RichBlock known literals {:?} != snake kind variants {block_expect:?}",
            profile.known_block_literals
        ));
    }
    // Wrapper pairs correspond to known variants RichText<Variant>.
    for p in &profile.wrapper_pairs {
        if let Some(spec) = rich_member_spec(&p.type_name) {
            let cfields = contract_struct_fields(contract, &p.type_name)?;
            let owned: Vec<crate::contract::Field> = cfields.iter().map(|f| (*f).clone()).collect();
            super::pin_field_kinds(&p.type_name, &owned, spec)?;
        }
        if !known_names.contains(&p.variant.as_str())
            || p.type_name != format!("RichText{}", p.variant)
        {
            return Err(format!(
                "rich_text_wrapper pair {} => {} does not match a known RichText<Variant>",
                p.type_name, p.variant
            ));
        }
    }
    if profile.wrapper_pairs.len() != 9 {
        return Err(format!(
            "rich_text_wrapper: expected 9 pairs, got {}",
            profile.wrapper_pairs.len()
        ));
    }
    if profile.link_triples.len() != 12 {
        return Err(format!(
            "rich_text_link: expected 12 triples, got {}",
            profile.link_triples.len()
        ));
    }
    // from_invocations: exact sequence the emission grouping assumes.
    let expect_from: [(&str, &str); 6] = [
        ("RichTextDateTime", "DateTime"),
        ("RichTextTextMention", "TextMention"),
        ("RichTextCustomEmoji", "CustomEmoji"),
        ("RichTextMathematicalExpression", "MathematicalExpression"),
        ("RichTextButton", "Button"),
        ("RichTextAnchor", "Anchor"),
    ];
    if profile.from_invocations.len() != expect_from.len() {
        return Err(format!(
            "rich_text_from: expected {} invocations, got {}",
            expect_from.len(),
            profile.from_invocations.len()
        ));
    }
    for (got, expect) in profile.from_invocations.iter().zip(expect_from.iter()) {
        if (got.type_name.as_str(), got.variant.as_str()) != *expect {
            return Err(format!(
                "rich_text_from: invocation {} => {} != expected {:?}",
                got.type_name, got.variant, expect
            ));
        }
    }
    // RichText / RichBlock enum shapes pinned (fixed scaffolding).
    let rt: Vec<(&str, &str)> = profile
        .rich_text_enum
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref().unwrap_or_default()))
        .collect();
    if rt
        != [
            ("Text", "String"),
            ("List", "Vec<Self>"),
            ("Object", "RichTextObject"),
        ]
    {
        return Err(format!("RichText enum variants {rt:?} != pinned shape"));
    }
    let rb: Vec<(&str, &str)> = profile
        .rich_block_enum
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref().unwrap_or_default()))
        .collect();
    if rb != [("Known", "Box<RichBlockKind>"), ("Unknown", "Value")] {
        return Err(format!("RichBlock enum variants {rb:?} != pinned shape"));
    }
    // block macro types are Kind payloads without duplicates.
    {
        let macro_set: BTreeSet<&str> = profile
            .block_macro_types
            .iter()
            .map(|s| s.as_str())
            .collect();
        for t in &profile.block_macro_types {
            if !kind_payloads.contains(t) {
                return Err(format!(
                    "rich_text_block type {t} is not a RichBlockKind payload"
                ));
            }
            if let Some(spec) = rich_member_spec(t) {
                let cfields = contract_struct_fields(contract, t)?;
                if cfields.iter().any(|f| is_type_const(f)) {
                    super::pin_discriminator_literal(contract, t, "type")?;
                }
                let owned: Vec<crate::contract::Field> =
                    cfields.iter().map(|f| (*f).clone()).collect();
                super::pin_field_kinds(t, &owned, spec)?;
            }
        }
        if macro_set.len() != profile.block_macro_types.len() {
            return Err("rich_text_block: duplicate types".into());
        }
        // Macro types + BLOCK_STRUCT_ORDER partition Kind payloads.
        let order_set: BTreeSet<&str> = BLOCK_STRUCT_ORDER.iter().copied().collect();
        let payload_set: BTreeSet<&str> = kind_payloads.iter().map(|s| s.as_str()).collect();
        let union: BTreeSet<&str> = macro_set.union(&order_set).copied().collect();
        if union != payload_set
            || macro_set.intersection(&order_set).next().is_some()
            || macro_set.len() + order_set.len() != payload_set.len()
        {
            return Err(format!(
                "rich_text_block types {macro_set:?} + BLOCK_STRUCT_ORDER do not partition Kind payloads {payload_set:?}"
            ));
        }
        // Standalone structs emitted by name must be present.
        for name in [
            "RichBlockCaption",
            "RichBlockTableCell",
            "RichBlockListItem",
        ] {
            if !profile.standalone_structs.contains_key(name) {
                return Err(format!("rich: standalone struct {name} missing in profile"));
            }
        }
        for name in BLOCK_STRUCT_ORDER {
            if !profile.standalone_structs.contains_key(*name) {
                return Err(format!("rich: standalone struct {name} missing in profile"));
            }
        }
    }
    // Link triples: contract fields == {text, field} minus type const.
    for l in &profile.link_triples {
        let entry_fields: BTreeSet<&str> = ["text", l.field.as_str()].into_iter().collect();
        let cfields = contract_struct_fields(contract, &l.type_name)?;
        if let Some(spec) = rich_member_spec(&l.type_name) {
            let owned: Vec<crate::contract::Field> = cfields.iter().map(|f| (*f).clone()).collect();
            super::pin_field_kinds(&l.type_name, &owned, spec)?;
        }
        let want: BTreeSet<&str> = cfields
            .iter()
            .filter(|f| !is_type_const(f))
            .map(|f| f.name.as_str())
            .collect();
        if want != entry_fields {
            return Err(format!(
                "{}: contract fields {want:?} != link fields {entry_fields:?}",
                l.type_name
            ));
        }
        if !known_names.contains(&l.variant.as_str())
            || l.type_name != format!("RichText{}", l.variant)
        {
            return Err(format!(
                "rich_text_link {} => {} does not match a known RichText<Variant>",
                l.type_name, l.variant
            ));
        }
    }
    // Standalone structs field sets vs contract (minus type const;
    // RichBlockListItem type -> type_field rename).
    for (name, entry) in &profile.standalone_structs {
        let mut renames = BTreeMap::new();
        if name == "RichBlockListItem" {
            renames.insert("type".to_string(), "type_field".to_string());
        }
        check_member_fields(contract, name, entry, &renames)?;
    }
    // from_invocations / wrapper / link / standalone coverage:
    // every known variant's type is generated exactly once.
    {
        let mut generated: BTreeSet<String> = BTreeSet::new();
        let mut count = 0usize;
        let mut add = |t: &str| {
            count += 1;
            generated.insert(t.to_string())
        };
        for p in &profile.wrapper_pairs {
            add(&p.type_name);
        }
        for l in &profile.link_triples {
            add(&l.type_name);
        }
        for p in &profile.from_invocations {
            add(&p.type_name);
        }
        // Standalone RichText* structs are exactly the from_invocation
        // types (already added above): account them separately.
        let standalone_rich: BTreeSet<&str> = profile
            .standalone_structs
            .keys()
            .filter(|n| n.starts_with("RichText"))
            .map(|s| s.as_str())
            .collect();
        let from_types: BTreeSet<&str> = profile
            .from_invocations
            .iter()
            .map(|p| p.type_name.as_str())
            .collect();
        if standalone_rich != from_types {
            return Err(format!(
                "rich text standalone structs {standalone_rich:?} != from_invocation types {from_types:?}"
            ));
        }
        if count != generated.len() {
            return Err(format!(
                "rich text member generation has duplicates ({count} adds for {} types)",
                generated.len()
            ));
        }
        let want: BTreeSet<String> = payload_bases.iter().cloned().collect();
        if generated != want {
            return Err(format!(
                "rich text member generation coverage {generated:?} != contract payloads {want:?}"
            ));
        }
    }
    Ok(())
}

fn emit_struct(out: &mut String, name: &str, st: &StructEntry) {
    doc_lines(out, "", &st.struct_doc);
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub struct {name} {{\n"));
    for (i, fname) in st.field_order.iter().enumerate() {
        let f = &st.fields[fname];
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

const MACRO_FROM: &str = r#"macro_rules! rich_text_from {
    ($type:ident, $variant:ident) => {
        impl From<$type> for RichText {
            fn from(value: $type) -> Self {
                Self::Object(RichTextObject::$variant(value))
            }
        }
    };
}

"#;

const MACRO_WRAPPER: &str = r#"macro_rules! rich_text_wrapper {
    ($($type:ident => $variant:ident),+ $(,)?) => {
        $(
            #[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
            #[cfg_attr(test, derive(schemars::JsonSchema))]
            pub struct $type {
                pub text: Box<RichText>,
            }

            impl $type {
                pub fn new(text: impl Into<RichText>) -> Self {
                    Self { text: Box::new(text.into()) }
                }
            }

            rich_text_from!($type, $variant);
        )+
    };
}

"#;

const MACRO_LINK: &str = r#"macro_rules! rich_text_link {
    ($type:ident, $variant:ident, $field:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(test, derive(schemars::JsonSchema))]
        pub struct $type {
            pub text: Box<RichText>,
            pub $field: String,
        }

        rich_text_from!($type, $variant);
    };
}

"#;

const MACRO_BLOCK: &str = r#"macro_rules! rich_text_block {
    ($($type:ident),+ $(,)?) => {
        $(
            #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
            #[cfg_attr(test, derive(schemars::JsonSchema))]
            pub struct $type {
                pub text: RichText,
            }
        )+
    };
}

"#;

const BLOCK_STRUCT_ORDER: &[&str] = &[
    "RichBlockSectionHeading",
    "RichBlockPreformatted",
    "RichBlockDivider",
    "RichBlockMathematicalExpression",
    "RichBlockAnchor",
    "RichBlockList",
    "RichBlockBlockQuotation",
    "RichBlockExpandableBlockQuotation",
    "RichBlockPullQuotation",
    "RichBlockCollage",
    "RichBlockSlideshow",
    "RichBlockTable",
    "RichBlockButtons",
    "RichBlockDocument",
    "RichBlockDetails",
    "RichBlockMap",
    "RichBlockAnimation",
    "RichBlockAudio",
    "RichBlockPhoto",
    "RichBlockVideo",
    "RichBlockVoiceNote",
];

pub fn generate_rich_file(
    contract: &Contract,
    profile: &RichProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_rich_file_for_layout(contract, profile, rustfmt, rustfmt_toml, false)
}

pub(crate) fn generate_rich_file_for_layout(
    contract: &Contract,
    profile: &RichProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    current_types: bool,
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

    // RichMessage
    emit_struct(&mut out, "RichMessage", &profile.rich_message);
    out.push('\n');
    // RichMessageButton + impl
    emit_struct(&mut out, "RichMessageButton", &profile.rich_message_button);
    out.push('\n');
    out.push_str("impl RichMessageButton {\n");
    let bdoc = |out: &mut String, key: &str| {
        if let Some(doc) = profile.button_impl_docs.get(key) {
            doc_lines(out, "    ", doc);
        }
    };
    bdoc(&mut out, "new");
    out.push_str("    pub fn new(text: impl Into<RichText>) -> Self {\n        Self {\n            text: text.into(),\n            style: None,\n            url: None,\n            callback_data: None,\n            web_app: None,\n            login_url: None,\n            switch_inline_query: None,\n            switch_inline_query_current_chat: None,\n            switch_inline_query_chosen_chat: None,\n            copy_text: None,\n            disabled: None,\n        }\n    }\n\n");
    bdoc(&mut out, "callback");
    out.push_str("    pub fn callback(text: impl Into<RichText>, callback_data: impl Into<String>) -> Self {\n        let mut button = Self::new(text);\n        button.callback_data = Some(callback_data.into());\n        button\n    }\n\n");
    bdoc(&mut out, "url");
    out.push_str("    pub fn url(text: impl Into<RichText>, url: impl Into<String>) -> Self {\n        let mut button = Self::new(text);\n        button.url = Some(url.into());\n        button\n    }\n\n");
    bdoc(&mut out, "disabled");
    out.push_str("    pub fn disabled(text: impl Into<RichText>) -> Self {\n        let mut button = Self::new(text);\n        button.disabled = Some(DisabledButton {});\n        button\n    }\n\n");
    bdoc(&mut out, "style");
    out.push_str("    #[must_use]\n    pub fn style(mut self, style: impl Into<String>) -> Self {\n        self.style = Some(style.into());\n        self\n    }\n}\n\n");

    // RichText enum + custom Deserialize + From impls
    doc_lines(&mut out, "", &profile.rich_text_enum.doc);
    for a in &profile.rich_text_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum RichText {\n");
    for v in &profile.rich_text_enum.variants {
        out.push_str(&format!(
            "    {}({}),\n",
            v.variant,
            v.payload.as_deref().unwrap_or_default()
        ));
    }
    out.push_str("}\n\n");
    out.push_str("impl<'de> Deserialize<'de> for RichText {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        let value = Value::deserialize(deserializer)?;\n        match value {\n            Value::String(text) => Ok(Self::Text(text)),\n            Value::Array(_) => {\n                serde_json::from_value(value).map(Self::List).map_err(de::Error::custom)\n            }\n            Value::Object(object) => {\n                let type_name = object\n                    .get(\"type\")\n                    .and_then(Value::as_str)\n                    .map(str::to_owned)\n                    .ok_or_else(|| de::Error::missing_field(\"type\"))?;\n                let value = Value::Object(object);\n                if is_known_rich_text_type(&type_name) {\n                    serde_json::from_value(value).map(Self::Object).map_err(de::Error::custom)\n                } else {\n                    Ok(Self::Object(RichTextObject::Unknown(value)))\n                }\n            }\n            _ => Err(de::Error::custom(\"rich text must be a string, array, or object\")),\n        }\n    }\n}\n\n");
    out.push_str("impl From<String> for RichText {\n    fn from(value: String) -> Self {\n        Self::Text(value)\n    }\n}\n\n");
    out.push_str("impl From<&str> for RichText {\n    fn from(value: &str) -> Self {\n        Self::Text(value.to_owned())\n    }\n}\n\n");
    out.push_str("impl From<Vec<Self>> for RichText {\n    fn from(value: Vec<Self>) -> Self {\n        Self::List(value)\n    }\n}\n\n");

    // RichTextObject enum
    doc_lines(&mut out, "", &profile.rich_text_object_enum.doc);
    for a in &profile.rich_text_object_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum RichTextObject {\n");
    for v in &profile.rich_text_object_enum.variants {
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!(
            "    {}({}),\n",
            v.variant,
            v.payload.as_deref().unwrap_or_default()
        ));
    }
    out.push_str("}\n\n");

    // is_known_rich_text_type
    out.push_str("fn is_known_rich_text_type(type_name: &str) -> bool {\n    matches!(\n        type_name,\n");
    for (i, lit) in profile.known_literals.iter().enumerate() {
        if i == 0 {
            out.push_str(&format!("        {lit:?}\n"));
        } else {
            out.push_str(&format!("            | {lit:?}\n"));
        }
    }
    out.push_str("    )\n}\n\n");

    // Deserialize for RichTextObject
    out.push_str("impl<'de> Deserialize<'de> for RichTextObject {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        let value = Value::deserialize(deserializer)?;\n        let type_name = value\n            .get(\"type\")\n            .and_then(Value::as_str)\n            .ok_or_else(|| de::Error::missing_field(\"type\"))?;\n        if is_known_rich_text_type(type_name) {\n            let known =\n                serde_json::from_value::<KnownRichTextObject>(value).map_err(de::Error::custom)?;\n            Ok(known.into())\n        } else {\n            Ok(Self::Unknown(value))\n        }\n    }\n}\n\n");

    // KnownRichTextObject enum
    for a in &profile.known_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("enum KnownRichTextObject {\n");
    for v in &profile.known_enum.variants {
        out.push_str(&format!(
            "    {}({}),\n",
            v.variant,
            v.payload.as_deref().unwrap_or_default()
        ));
    }
    out.push_str("}\n\n");

    // From<KnownRichTextObject>
    out.push_str("impl From<KnownRichTextObject> for RichTextObject {\n    fn from(value: KnownRichTextObject) -> Self {\n        match value {\n");
    for v in &profile.known_enum.variants {
        if v.variant == "TextMention" {
            out.push_str("            KnownRichTextObject::TextMention(value) => Self::TextMention(*value),\n");
        } else {
            out.push_str(&format!(
                "            KnownRichTextObject::{} (value) => Self::{}(value),\n",
                v.variant, v.variant
            ));
        }
    }
    out.push_str("        }\n    }\n}\n\n");

    // serialize helper + Serialize impl
    if current_types {
        out.push_str("fn serialize_rich_text_object<S, T>(\n    serializer: S,\n    type_name: &'static str,\n    value: &T,\n) -> Result<S::Ok, S::Error>\nwhere\n    S: Serializer,\n    T: Serialize,\n{\n    // Keep typed numerics native for RON/CBOR instead of passing them\n    // through serde_json::Number's arbitrary-precision serialization.\n    #[derive(Serialize)]\n    struct Tagged<'a, T> {\n        #[serde(rename = \"type\")]\n        type_name: &'static str,\n        #[serde(flatten)]\n        payload: &'a T,\n    }\n\n    Tagged { type_name, payload: value }.serialize(serializer)\n}\n\n");
    } else {
        out.push_str("fn serialize_rich_text_object<S, T>(\n    serializer: S,\n    type_name: &'static str,\n    value: &T,\n) -> Result<S::Ok, S::Error>\nwhere\n    S: Serializer,\n    T: Serialize,\n{\n    let mut object = serde_json::to_value(value).map_err(serde::ser::Error::custom)?;\n    let map = object\n        .as_object_mut()\n        .ok_or_else(|| serde::ser::Error::custom(\"rich-text object must serialize to an object\"))?;\n    map.insert(\"type\".to_owned(), Value::String(type_name.to_owned()));\n    object.serialize(serializer)\n}\n\n");
    }
    out.push_str("impl Serialize for RichTextObject {\n    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n    where\n        S: Serializer,\n    {\n        match self {\n");
    for v in &profile.known_enum.variants {
        out.push_str(&format!(
            "            Self::{} (value) => serialize_rich_text_object(serializer, {:?}, value),\n",
            v.variant,
            snake_case(&v.variant)
        ));
    }
    out.push_str(
        "            Self::Unknown(value) => value.serialize(serializer),\n        }\n    }\n}\n\n",
    );

    // macros + invocations
    out.push_str(MACRO_FROM);
    out.push_str(MACRO_WRAPPER);
    out.push_str("rich_text_wrapper! {\n");
    for p in &profile.wrapper_pairs {
        out.push_str(&format!("    {} => {},\n", p.type_name, p.variant));
    }
    out.push_str("}\n\n");
    out.push_str(MACRO_LINK);
    // standalone DateTime/TextMention/CustomEmoji/MathExpr with from!
    for inv in &profile.from_invocations[..4] {
        let st = &profile.standalone_structs[&inv.type_name];
        emit_struct(&mut out, &inv.type_name, st);
        out.push_str(&format!(
            "rich_text_from!({}, {});\n\n",
            inv.type_name, inv.variant
        ));
    }
    // first link group (up to RichTextButton)
    for l in &profile.link_triples[..9] {
        out.push_str(&format!(
            "rich_text_link!({}, {}, {});\n",
            l.type_name, l.variant, l.field
        ));
    }
    out.push('\n');
    let st = &profile.standalone_structs["RichTextButton"];
    emit_struct(&mut out, "RichTextButton", st);
    out.push_str("rich_text_from!(RichTextButton, Button);\n\n");
    for l in &profile.link_triples[9..] {
        out.push_str(&format!(
            "rich_text_link!({}, {}, {});\n",
            l.type_name, l.variant, l.field
        ));
    }
    out.push('\n');
    let st = &profile.standalone_structs["RichTextAnchor"];
    emit_struct(&mut out, "RichTextAnchor", st);
    out.push_str("rich_text_from!(RichTextAnchor, Anchor);\n\n");

    // RichBlockCaption / TableCell / ListItem
    for name in [
        "RichBlockCaption",
        "RichBlockTableCell",
        "RichBlockListItem",
    ] {
        emit_struct(&mut out, name, &profile.standalone_structs[name]);
        out.push('\n');
    }

    // RichBlock enum + Serialize + Deserialize + From
    doc_lines(&mut out, "", &profile.rich_block_enum.doc);
    for a in &profile.rich_block_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum RichBlock {\n");
    for v in &profile.rich_block_enum.variants {
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!(
            "    {}({}),\n",
            v.variant,
            v.payload.as_deref().unwrap_or_default()
        ));
    }
    out.push_str("}\n\n");
    out.push_str("impl Serialize for RichBlock {\n    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n    where\n        S: Serializer,\n    {\n        match self {\n            Self::Known(value) => value.serialize(serializer),\n            Self::Unknown(value) => value.serialize(serializer),\n        }\n    }\n}\n\n");
    out.push_str("impl<'de> Deserialize<'de> for RichBlock {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        let value = Value::deserialize(deserializer)?;\n        let type_name = value\n            .get(\"type\")\n            .and_then(Value::as_str)\n            .ok_or_else(|| de::Error::missing_field(\"type\"))?;\n\n        match type_name {\n");
    for (i, lit) in profile.known_block_literals.iter().enumerate() {
        let sep = if i == 0 { "" } else { "            | " };
        out.push_str(&format!("{sep}{lit:?}\n"));
    }
    out.push_str("            => serde_json::from_value::<RichBlockKind>(value)\n                .map(|value| Self::Known(Box::new(value)))\n                .map_err(de::Error::custom),\n            _ => Ok(Self::Unknown(value)),\n        }\n    }\n}\n\n");
    out.push_str("impl From<RichBlockKind> for RichBlock {\n    fn from(value: RichBlockKind) -> Self {\n        Self::Known(Box::new(value))\n    }\n}\n\n");

    // RichBlockKind enum
    doc_lines(&mut out, "", &profile.rich_block_kind_enum.doc);
    for a in &profile.rich_block_kind_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum RichBlockKind {\n");
    for v in &profile.rich_block_kind_enum.variants {
        out.push_str(&format!(
            "    {}({}),\n",
            v.variant,
            v.payload.as_deref().unwrap_or_default()
        ));
    }
    out.push_str("}\n\n");

    // block macro + invocation + remaining block structs
    out.push_str(MACRO_BLOCK);
    out.push_str(&format!(
        "rich_text_block!({});\n\n",
        profile.block_macro_types.join(", ")
    ));
    for name in BLOCK_STRUCT_ORDER {
        let st = profile
            .standalone_structs
            .get(*name)
            .ok_or_else(|| format!("rich: missing standalone struct {name}"))?;
        emit_struct(&mut out, name, st);
        out.push('\n');
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
