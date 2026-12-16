// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `ChatFullInfo` generation for the teloxide backend (P3):
//! mirrors the `Chat` shape (wrapper + untagged kind + tagged
//! public kind + serde-helper private) with the full-info field
//! sets and a large getter surface captured verbatim from
//! teloxide's impl blocks. Data comes from
//! `tests/fixtures/teloxide-chat-full-profile.json` (extracted
//! by `research/p3_extract_chat_full.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct ChatFullProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub custom_emoji_id: NewtypeEntry,
    pub items: Vec<ItemEntry>,
    pub impl_blocks: Vec<String>,
    pub serde_helper: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct NewtypeEntry {
    pub inner_type: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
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
    pub trailing_comment: Option<String>,
    #[serde(default)]
    pub leading_comments: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
}

pub fn parse_chat_full_profile(text: &str) -> Result<ChatFullProfile, String> {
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

fn item<'a>(profile: &'a ChatFullProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("chat full profile: item {name} missing"))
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

fn validate(contract: &Contract, profile: &ChatFullProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("ChatFullInfo: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "ChatFullInfo: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.custom_emoji_id.inner_type != "String"
        || !profile
            .custom_emoji_id
            .struct_attrs
            .iter()
            .any(|a| a == "#[serde(transparent)]")
    {
        return Err("CustomEmojiId: must be transparent String newtype".into());
    }
    if profile.items.len() != 8 {
        return Err(format!(
            "ChatFullInfo: expected 8 items, got {}",
            profile.items.len()
        ));
    }
    // Wrapper pins.
    let top = item(profile, "ChatFullInfo")?;
    let kind_f = top
        .fields
        .get("kind")
        .ok_or_else(|| "ChatFullInfo: no kind field".to_string())?;
    if kind_f.ty != "ChatFullInfoKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err("ChatFullInfo.kind: must be flattened ChatFullInfoKind (wire-critical)".into());
    }
    if top.fields["id"].ty != "ChatId" {
        return Err("ChatFullInfo.id: type pinned to ChatId".into());
    }
    let ck = item(profile, "ChatFullInfoKind")?;
    if !ck.attrs.iter().any(|a| a == "#[serde(untagged)]") {
        return Err("ChatFullInfoKind: missing untagged attr (wire-critical)".into());
    }
    let ck_vs: Vec<(&str, Option<&str>)> = ck
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref()))
        .collect();
    if ck_vs
        != [
            ("Public", Some("Box<ChatFullInfoPublic>")),
            ("Private", Some("Box<ChatFullInfoPrivate>")),
        ]
    {
        return Err(format!(
            "ChatFullInfoKind variants {ck_vs:?} != pinned shape"
        ));
    }
    let cp = item(profile, "ChatFullInfoPublic")?;
    let pk = cp
        .fields
        .get("kind")
        .ok_or_else(|| "ChatFullInfoPublic: no kind field".to_string())?;
    if pk.ty != "ChatFullInfoPublicKind" || pk.attrs != ["#[serde(flatten)]"] {
        return Err(
            "ChatFullInfoPublic.kind: must be flattened ChatFullInfoPublicKind (wire-critical)"
                .into(),
        );
    }
    let pck = item(profile, "ChatFullInfoPublicKind")?;
    if !pck.attrs.iter().any(|a| a == "#[serde(tag = \"type\")]")
        || !pck
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("ChatFullInfoPublicKind: missing tag/rename_all attrs (wire-critical)".into());
    }
    let pk_vs: Vec<(&str, Option<&str>)> = pck
        .variants
        .iter()
        .map(|v| (v.variant.as_str(), v.payload.as_deref()))
        .collect();
    if pk_vs
        != [
            ("Channel", Some("ChatFullInfoPublicChannel")),
            ("Group", Some("ChatFullInfoPublicGroup")),
            ("Supergroup", Some("Box<ChatFullInfoPublicSupergroup>")),
        ]
    {
        return Err(format!(
            "ChatFullInfoPublicKind variants {pk_vs:?} != pinned shape"
        ));
    }
    if !item(profile, "ChatFullInfoPrivate")?
        .struct_attrs
        .iter()
        .any(|a| a.contains("serde_helper::ChatPrivateFullInfo"))
    {
        return Err("ChatFullInfoPrivate: missing serde_helper routing attrs".into());
    }
    // Contract union agreement: contract flat fields == id + own +
    // public + private + (channel|group|supergroup) fields minus type.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "ChatFullInfo")
        .ok_or_else(|| "contract has no object ChatFullInfo".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("ChatFullInfo is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "ChatFullInfo",
        cfields,
        &[
            ("id", "int", true),
            ("type", "string", true),
            ("title", "string", false),
            ("username", "string", false),
            ("first_name", "string", false),
            ("last_name", "string", false),
            ("is_forum", "bool:true", false),
            ("is_direct_messages", "bool:true", false),
            ("accent_color_id", "int", true),
            ("max_reaction_count", "int", true),
            ("photo", "ref:ChatPhoto", false),
            ("active_usernames", "array:string", false),
            ("birthdate", "ref:Birthdate", false),
            ("business_intro", "ref:BusinessIntro", false),
            ("business_location", "ref:BusinessLocation", false),
            ("business_opening_hours", "ref:BusinessOpeningHours", false),
            ("personal_chat", "ref:Chat", false),
            ("parent_chat", "ref:Chat", false),
            ("available_reactions", "array:ref:ReactionType", false),
            ("background_custom_emoji_id", "string", false),
            ("profile_accent_color_id", "int", false),
            ("profile_background_custom_emoji_id", "string", false),
            ("emoji_status_custom_emoji_id", "string", false),
            ("emoji_status_expiration_date", "int", false),
            ("bio", "string", false),
            ("has_private_forwards", "bool:true", false),
            (
                "has_restricted_voice_and_video_messages",
                "bool:true",
                false,
            ),
            ("join_to_send_messages", "bool:true", false),
            ("join_by_request", "bool:true", false),
            ("description", "string", false),
            ("invite_link", "string", false),
            ("pinned_message", "ref:Message", false),
            ("permissions", "ref:ChatPermissions", false),
            ("accepted_gift_types", "ref:AcceptedGiftTypes", true),
            ("can_send_paid_media", "bool:true", false),
            ("slow_mode_delay", "int", false),
            ("unrestrict_boost_count", "int", false),
            ("message_auto_delete_time", "int", false),
            ("has_aggressive_anti_spam_enabled", "bool:true", false),
            ("has_hidden_members", "bool:true", false),
            ("has_protected_content", "bool:true", false),
            ("has_visible_history", "bool:true", false),
            ("sticker_set_name", "string", false),
            ("can_set_sticker_set", "bool:true", false),
            ("custom_emoji_sticker_set_name", "string", false),
            ("linked_chat_id", "int", false),
            ("location", "ref:ChatLocation", false),
            ("rating", "ref:UserRating", false),
            ("first_profile_audio", "ref:Audio", false),
            ("unique_gift_colors", "ref:UniqueGiftColors", false),
            ("paid_message_star_count", "int", false),
            ("guard_bot", "ref:User", false),
            ("community", "ref:Community", false),
            ("ton_wallet_card", "ref:TonWalletCard", false),
            ("share_theme", "ref:ChatShareTheme", false),
        ],
    )?;
    super::pin_string_one_of(
        "ChatFullInfo",
        cfields,
        "type",
        &["private", "group", "supergroup", "channel"],
    )?;
    super::pin_unbounded(
        "ChatFullInfo",
        cfields,
        &[
            "id",
            "accent_color_id",
            "max_reaction_count",
            "profile_accent_color_id",
            "unrestrict_boost_count",
            "paid_message_star_count",
            "linked_chat_id",
            "slow_mode_delay",
            "message_auto_delete_time",
            "emoji_status_expiration_date",
        ],
    )?;
    let contract_names: BTreeSet<&str> = cfields
        .iter()
        .filter(|f| f.name != "type")
        .map(|f| f.name.as_str())
        .collect();
    let mut union: BTreeSet<&str> = BTreeSet::new();
    for name in [
        "ChatFullInfo",
        "ChatFullInfoPublic",
        "ChatFullInfoPrivate",
        "ChatFullInfoPublicChannel",
        "ChatFullInfoPublicGroup",
        "ChatFullInfoPublicSupergroup",
    ] {
        let e = item(profile, name)?;
        let keys: BTreeSet<&str> = e.fields.keys().map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = e.field_order.iter().map(|s| s.as_str()).collect();
        if keys != order_set || e.field_order.len() != keys.len() {
            return Err(format!("{name}: fields keys != field_order set"));
        }
        for f in e.field_order.iter() {
            if f != "kind" {
                union.insert(f.as_str());
            }
        }
    }
    if union != contract_names {
        return Err(format!(
            "ChatFullInfo: teloxide field union {union:?} != contract fields minus type {contract_names:?}"
        ));
    }
    // Impl blocks: pinned method sequences.
    if profile.impl_blocks.len() != 2 {
        return Err(format!(
            "ChatFullInfo: {} impl blocks != pinned 2",
            profile.impl_blocks.len()
        ));
    }
    let expect_predicates: [&str; 6] = [
        "is_private",
        "is_group",
        "is_supergroup",
        "is_channel",
        "is_chat",
        "is_group_chat",
    ];
    if method_names(&profile.impl_blocks[0]) != expect_predicates {
        return Err(format!(
            "ChatFullInfo predicates {:?} != pinned sequence",
            method_names(&profile.impl_blocks[0])
        ));
    }
    let expect_getters: [&str; 22] = [
        "title",
        "username",
        "active_usernames",
        "linked_chat_id",
        "permissions",
        "sticker_set_name",
        "can_set_sticker_set",
        "custom_emoji_sticker_set_name",
        "slow_mode_delay",
        "unrestrict_boost_count",
        "location",
        "join_to_send_messages",
        "join_by_request",
        "description",
        "invite_link",
        "has_protected_content",
        "available_reactions",
        "first_name",
        "last_name",
        "bio",
        "has_private_forwards",
        "mentioned_users",
    ];
    if method_names(&profile.impl_blocks[1]) != expect_getters {
        return Err(format!(
            "ChatFullInfo getters {:?} != pinned sequence",
            method_names(&profile.impl_blocks[1])
        ));
    }
    if !profile.serde_helper.contains("mod serde_helper") {
        return Err("ChatFullInfo: serde_helper block missing".into());
    }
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
        if let Some(comments) = &f.leading_comments {
            for c in comments.lines() {
                out.push_str(&format!("    // {c}\n"));
            }
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        let trailing = f
            .trailing_comment
            .as_ref()
            .map(|c| format!(" // {c}"))
            .unwrap_or_default();
        out.push_str(&format!("    pub {fname}: {},{}\n", f.ty, trailing));
    }
    out.push_str("}\n");
}

pub fn generate_chat_full_file(
    contract: &Contract,
    profile: &ChatFullProfile,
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

    // CustomEmojiId newtype
    doc_lines(&mut out, "", &profile.custom_emoji_id.struct_doc);
    for a in &profile.custom_emoji_id.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!(
        "pub struct CustomEmojiId(pub {});\n\n",
        profile.custom_emoji_id.inner_type
    ));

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
    }

    out.push_str(&profile.impl_blocks[0]);
    out.push_str("\n\n");
    out.push_str(&profile.impl_blocks[1]);
    out.push_str("\n\n");
    out.push_str(&profile.serde_helper);
    out.push('\n');

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

/// Retain the Bot API protection flag for private chats in the current
/// Teloxide layout. The archived profile deliberately remains unchanged.
pub fn generate_current_chat_full_file(
    contract: &Contract,
    profile: &ChatFullProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    let mut profile = profile.clone();
    let protected = item(&profile, "ChatFullInfoPublic")?
        .fields
        .get("has_protected_content")
        .ok_or("ChatFullInfoPublic: missing protection field")?
        .clone();
    let private = profile
        .items
        .iter_mut()
        .find(|item| item.name == "ChatFullInfoPrivate")
        .ok_or("ChatFullInfoPrivate: missing current target")?;
    let key = "has_protected_content";
    let anchor = private
        .field_order
        .iter()
        .position(|field| field == "has_private_forwards")
        .ok_or("ChatFullInfoPrivate: missing private-forward field")?;
    if private.field_order.iter().any(|field| field == key)
        || private.fields.insert(key.into(), protected).is_some()
    {
        return Err("ChatFullInfoPrivate: archived protection policy changed".into());
    }
    private.field_order.insert(anchor + 1, key.into());

    fn replace_exact(
        source: &mut String,
        from: &str,
        to: &str,
        count: usize,
    ) -> Result<(), String> {
        if source.matches(from).count() != count {
            return Err(format!(
                "ChatFullInfo: archived profile anchor changed: {from:?}"
            ));
        }
        *source = source.replace(from, to);
        Ok(())
    }

    let getters = profile
        .impl_blocks
        .get_mut(1)
        .ok_or("ChatFullInfo: getters missing")?;
    replace_exact(
        getters,
        "ChatFullInfoKind::Public(this) => this.has_protected_content,\n            _ => false,",
        "ChatFullInfoKind::Public(this) => this.has_protected_content,\n            ChatFullInfoKind::Private(this) => this.has_protected_content,",
        1,
    )?;
    replace_exact(
        &mut profile.serde_helper,
        "        has_private_forwards: bool,",
        concat!(
            "        has_private_forwards: bool,\n",
            "        #[serde(default, skip_serializing_if = \"std::ops::Not::not\")]\n",
            "        has_protected_content: bool,"
        ),
        1,
    )?;
    replace_exact(
        &mut profile.serde_helper,
        "                has_private_forwards,",
        "                has_private_forwards,\n                has_protected_content,",
        4,
    )?;
    generate_chat_full_file(contract, &profile, rustfmt, rustfmt_toml)
}
