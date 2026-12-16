// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Object struct generation for the teloxide backend (P3):
//! discriminator-omitted member structs that live in their own
//! teloxide files (the `InlineQueryResult*` family). Struct
//! definition and the profiled `impl` block (`new()` + setters
//! present in the profile) are generated; anything not captured
//! in the profile is not invented.
//! Field Rust types come from the object compatibility profile
//! (`tests/fixtures/teloxide-object-profile.json` shape, extracted
//! from teloxide's hand-written types by
//! `research/p3_extract_object_profile.py`): the profile is data,
//! the generation rules below are code.

use serde::Deserialize;
use std::collections::BTreeMap;

use super::{DocLinkContext, doc_from};
use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ObjectProfile {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub objects: BTreeMap<String, ObjectProfileEntry>,
    /// Extraction record (types not yet covered by the profile);
    /// informational only, not consumed by generation.
    #[serde(default)]
    pub skipped: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ObjectProfileEntry {
    pub file: String,
    pub fields: BTreeMap<String, String>,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    /// Verbatim struct doc text ( extracted from teloxide's
    /// hand-written docs, `///` prefixes stripped, trailing
    /// official-docs paragraph removed — generator re-adds it).
    #[serde(default)]
    pub struct_doc: Option<String>,
    /// Verbatim field doc texts keyed by field name.
    #[serde(default)]
    pub field_docs: BTreeMap<String, String>,
    /// Official-docs link as written in teloxide (includes its
    /// copy-paste errors); empty string suppresses the line.
    /// Absent (older profiles) falls back to the IR docs_link.
    #[serde(default)]
    pub official_link: Option<String>,
    /// Verbatim attribute lines per field (after doc, before pub).
    #[serde(default)]
    pub field_attrs: BTreeMap<String, Vec<String>>,
    /// Trailing `//` comment text per field.
    #[serde(default)]
    pub field_comments: BTreeMap<String, String>,
    /// Leading `//` comment lines per field (before its doc block).
    #[serde(default)]
    pub field_leading_comments: BTreeMap<String, String>,
    /// Fields that have a setter in teloxide's hand-written impl.
    /// Absent (legacy profiles) means: setter for every field.
    #[serde(default)]
    pub setters: Option<Vec<String>>,
    /// Per-field `#[must_use]` as written in teloxide.
    #[serde(default)]
    pub setter_must_use: BTreeMap<String, bool>,
    /// Non-default setter parameter names (default is `val`).
    #[serde(default)]
    pub setter_params: BTreeMap<String, String>,
    /// Verbatim setter doc texts keyed by field name.
    #[serde(default)]
    pub setter_docs: BTreeMap<String, String>,
    /// `new()` generic naming mode as written: "plain" (`<S>`),
    /// "numbered" (`<S1, S2>`), or "none" (no `new()` in teloxide).
    #[serde(default)]
    pub new_generics: Option<String>,
    #[serde(default)]
    pub new_doc: Option<String>,
    /// `new()` parameter order as written in teloxide (may differ
    /// from struct field order).
    #[serde(default)]
    pub new_params: Option<Vec<String>>,
    /// `Self { ... }` initialisation order in teloxide's `new()`.
    #[serde(default)]
    pub new_init_order: Option<Vec<String>>,
    /// Flattened FileMeta field (P3 flatten-kind family): the
    /// contract's file_id/file_unique_id/file_size fields collapse
    /// into one `#[serde(flatten)] pub file: FileMeta` field.
    #[serde(default)]
    pub flatten_file_meta: Option<FlattenFileMeta>,
    /// Contract field name -> teloxide field name (wire rename
    /// template disagreements, e.g. file_date -> date). Profile
    /// field maps are keyed by teloxide name.
    #[serde(default)]
    pub field_renames: std::collections::BTreeMap<String, String>,
    /// Verbatim external `use` lines (e.g. chrono) emitted before
    /// the serde import; their names are excluded from the
    /// crate::types import computation.
    #[serde(default)]
    pub external_uses: Vec<String>,
    /// Fields emitted without `pub` (private), exposed via getters.
    #[serde(default)]
    pub private_fields: Vec<String>,
    /// Captured getter methods: field -> {name, doc, const_fn, ret_ty}.
    #[serde(default)]
    pub getters: std::collections::BTreeMap<String, GetterEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct GetterEntry {
    pub name: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub const_fn: bool,
    #[serde(default)]
    pub ret_ty: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct FlattenFileMeta {
    pub field_name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const OBJECTS_DOCS_SHA256: &str =
    "2450473810b4177dab357ad6d56e8dccf96f3c68a5e01d72adb3e423c0cd88b6";

fn docs_parts(profile: &ObjectProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for (name, o) in &profile.objects {
        // None vs Some("") matters for struct_doc/official_link
        // (emission falls back on None): encode absence explicitly.
        let struct_doc_enc = match &o.struct_doc {
            None => "\0absent".to_string(),
            Some(s) => s.clone(),
        };
        super::doc_part(
            &mut parts,
            &format!("ob:{name}:struct_doc"),
            Some(&struct_doc_enc),
            &o.struct_attrs,
        );
        let official_enc = match &o.official_link {
            None => "\0absent".to_string(),
            Some(s) => s.clone(),
        };
        super::doc_part(
            &mut parts,
            &format!("ob:{name}:official_link"),
            Some(&official_enc),
            &[],
        );
        let field_keys: std::collections::BTreeSet<&str> = o
            .field_docs
            .keys()
            .chain(o.field_comments.keys())
            .chain(o.field_leading_comments.keys())
            .chain(o.field_attrs.keys())
            .map(|s| s.as_str())
            .collect();
        for fname in field_keys {
            let doc = o.field_docs.get(fname).map(|s| s.as_str()).unwrap_or("");
            let combined = format!(
                "{}\0{}\0{}",
                doc,
                o.field_leading_comments
                    .get(fname)
                    .map(|s| s.as_str())
                    .unwrap_or(""),
                o.field_comments
                    .get(fname)
                    .map(|s| s.as_str())
                    .unwrap_or("")
            );
            let attrs: &[String] = o
                .field_attrs
                .get(fname)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.{fname}"),
                Some(&combined),
                attrs,
            );
        }
        for (fname, doc) in &o.setter_docs {
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.setter:{fname}"),
                Some(doc),
                &[],
            );
        }
        for (fname, v) in &o.setter_must_use {
            let b = if *v { "true" } else { "false" };
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.setter_must_use:{fname}"),
                Some(b),
                &[],
            );
        }
        for (fname, v) in &o.setter_params {
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.setter_param:{fname}"),
                Some(v),
                &[],
            );
        }
        for (fname, g) in &o.getters {
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.getter:{fname}"),
                g.doc.as_deref(),
                &[],
            );
        }
        super::doc_part(
            &mut parts,
            &format!("ob:{name}:external_uses"),
            Some(&o.external_uses.join("\n")),
            &[],
        );
        if let Some(fl) = &o.flatten_file_meta {
            super::doc_part(
                &mut parts,
                &format!("ob:{name}.flatten"),
                fl.doc.as_deref(),
                &fl.attrs,
            );
        }
        super::doc_part(
            &mut parts,
            &format!("ob:{name}:new_doc"),
            o.new_doc.as_deref(),
            &[],
        );
    }
    parts
}

pub fn parse_object_profile(text: &str) -> Result<ObjectProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// Teloxide hand-written type docs keep only links resolving to
/// the official docs host (fragment links absolutized by
/// `doc_from`); path-relative feature links are unwrapped to plain
/// text. Payload docs (teloxide `doc_from` consumers) keep all.
fn filter_type_doc(doc: crate::teloxide_backend::Doc) -> crate::teloxide_backend::Doc {
    let mut md = doc.md.clone();
    let mut kept = indexmap::IndexMap::new();
    for (name, link) in &doc.md_links {
        if link.starts_with("https://core.telegram.org") {
            kept.insert(name.clone(), link.clone());
        } else {
            md = md.replace(&format!("[{name}]"), name);
        }
    }
    crate::teloxide_backend::Doc { md, md_links: kept }
}

fn render_doc_lines(out: &mut String, md: &str, md_links: &indexmap::IndexMap<String, String>) {
    for line in md.lines() {
        if line.is_empty() {
            out.push_str("///\n");
        } else {
            out.push_str(&format!("/// {line}\n"));
        }
    }
    for (name, link) in md_links {
        out.push_str(&format!("/// [{name}]: {link}\n"));
    }
}

/// Generate the struct definition block (doc comment, attributes,
/// fields) for one discriminator-omitted member object.
/// The discriminator field itself (`type`/`status` string const)
/// is omitted, mirroring teloxide's hand-written member structs
/// whose parent enum owns the tag.
/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned profile field types for object-profile members, generated from `teloxide-object-profile.json`. Enforced in generation; completeness vs the profile is harness-asserted.
pub const OBJECT_PROFILE_TY_PINS: &[(&str, &str, &str)] = &[
    ("Animation", "duration", "Seconds"),
    ("Animation", "file_name", "Option<String>"),
    ("Animation", "height", "u32"),
    ("Animation", "mime_type", "Option<Mime>"),
    ("Animation", "thumbnail", "Option<PhotoSize>"),
    ("Animation", "width", "u32"),
    ("Audio", "duration", "Seconds"),
    ("Audio", "file_name", "Option<String>"),
    ("Audio", "mime_type", "Option<Mime>"),
    ("Audio", "performer", "Option<String>"),
    ("Audio", "thumbnail", "Option<PhotoSize>"),
    ("Audio", "title", "Option<String>"),
    ("Document", "file_name", "Option<String>"),
    ("Document", "mime_type", "Option<Mime>"),
    ("Document", "thumbnail", "Option<PhotoSize>"),
    ("ForumTopic", "icon_color", "Rgb"),
    (
        "ForumTopic",
        "icon_custom_emoji_id",
        "Option<CustomEmojiId>",
    ),
    (
        "ForumTopic",
        "is_name_implicit",
        "Option<crate::types::True>",
    ),
    ("ForumTopic", "name", "String"),
    ("ForumTopic", "thread_id", "ThreadId"),
    ("InlineQueryResultArticle", "description", "Option<String>"),
    ("InlineQueryResultArticle", "id", "String"),
    (
        "InlineQueryResultArticle",
        "input_message_content",
        "InputMessageContent",
    ),
    (
        "InlineQueryResultArticle",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultArticle",
        "thumbnail_height",
        "Option<u32>",
    ),
    (
        "InlineQueryResultArticle",
        "thumbnail_url",
        "Option<reqwest::Url>",
    ),
    ("InlineQueryResultArticle", "thumbnail_width", "Option<u32>"),
    ("InlineQueryResultArticle", "title", "String"),
    ("InlineQueryResultArticle", "url", "Option<reqwest::Url>"),
    (
        "InlineQueryResultAudio",
        "audio_duration",
        "Option<Seconds>",
    ),
    ("InlineQueryResultAudio", "audio_url", "reqwest::Url"),
    ("InlineQueryResultAudio", "caption", "Option<String>"),
    (
        "InlineQueryResultAudio",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultAudio", "id", "String"),
    (
        "InlineQueryResultAudio",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultAudio", "parse_mode", "Option<ParseMode>"),
    ("InlineQueryResultAudio", "performer", "Option<String>"),
    (
        "InlineQueryResultAudio",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultAudio", "title", "String"),
    ("InlineQueryResultCachedAudio", "audio_file_id", "FileId"),
    ("InlineQueryResultCachedAudio", "caption", "Option<String>"),
    (
        "InlineQueryResultCachedAudio",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultCachedAudio", "id", "String"),
    (
        "InlineQueryResultCachedAudio",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedAudio",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedAudio",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "caption",
        "Option<String>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "description",
        "Option<String>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "document_file_id",
        "FileId",
    ),
    ("InlineQueryResultCachedDocument", "id", "String"),
    (
        "InlineQueryResultCachedDocument",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedDocument",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultCachedDocument", "title", "String"),
    ("InlineQueryResultCachedGif", "caption", "Option<String>"),
    (
        "InlineQueryResultCachedGif",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultCachedGif", "gif_file_id", "FileId"),
    ("InlineQueryResultCachedGif", "id", "String"),
    (
        "InlineQueryResultCachedGif",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedGif",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedGif",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedGif",
        "show_caption_above_media",
        "bool",
    ),
    ("InlineQueryResultCachedGif", "title", "Option<String>"),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "caption",
        "Option<String>",
    ),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultCachedMpeg4Gif", "id", "String"),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultCachedMpeg4Gif", "mpeg4_file_id", "FileId"),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedMpeg4Gif",
        "show_caption_above_media",
        "bool",
    ),
    ("InlineQueryResultCachedMpeg4Gif", "title", "Option<String>"),
    ("InlineQueryResultCachedPhoto", "caption", "Option<String>"),
    (
        "InlineQueryResultCachedPhoto",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InlineQueryResultCachedPhoto",
        "description",
        "Option<String>",
    ),
    ("InlineQueryResultCachedPhoto", "id", "String"),
    (
        "InlineQueryResultCachedPhoto",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedPhoto",
        "parse_mode",
        "Option<ParseMode>",
    ),
    ("InlineQueryResultCachedPhoto", "photo_file_id", "FileId"),
    (
        "InlineQueryResultCachedPhoto",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedPhoto",
        "show_caption_above_media",
        "bool",
    ),
    ("InlineQueryResultCachedPhoto", "title", "Option<String>"),
    ("InlineQueryResultCachedSticker", "id", "String"),
    (
        "InlineQueryResultCachedSticker",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedSticker",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedSticker",
        "sticker_file_id",
        "FileId",
    ),
    ("InlineQueryResultCachedVideo", "caption", "Option<String>"),
    (
        "InlineQueryResultCachedVideo",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InlineQueryResultCachedVideo",
        "description",
        "Option<String>",
    ),
    ("InlineQueryResultCachedVideo", "id", "String"),
    (
        "InlineQueryResultCachedVideo",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedVideo",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedVideo",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultCachedVideo",
        "show_caption_above_media",
        "bool",
    ),
    ("InlineQueryResultCachedVideo", "title", "String"),
    ("InlineQueryResultCachedVideo", "video_file_id", "FileId"),
    ("InlineQueryResultCachedVoice", "caption", "Option<String>"),
    (
        "InlineQueryResultCachedVoice",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultCachedVoice", "id", "String"),
    (
        "InlineQueryResultCachedVoice",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultCachedVoice",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultCachedVoice",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultCachedVoice", "title", "String"),
    ("InlineQueryResultCachedVoice", "voice_file_id", "FileId"),
    ("InlineQueryResultContact", "first_name", "String"),
    ("InlineQueryResultContact", "id", "String"),
    (
        "InlineQueryResultContact",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultContact", "last_name", "Option<String>"),
    ("InlineQueryResultContact", "phone_number", "String"),
    (
        "InlineQueryResultContact",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultContact",
        "thumbnail_height",
        "Option<u32>",
    ),
    (
        "InlineQueryResultContact",
        "thumbnail_url",
        "Option<reqwest::Url>",
    ),
    ("InlineQueryResultContact", "thumbnail_width", "Option<u32>"),
    ("InlineQueryResultContact", "vcard", "Option<String>"),
    ("InlineQueryResultDocument", "caption", "Option<String>"),
    (
        "InlineQueryResultDocument",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultDocument", "description", "Option<String>"),
    ("InlineQueryResultDocument", "document_url", "reqwest::Url"),
    ("InlineQueryResultDocument", "id", "String"),
    (
        "InlineQueryResultDocument",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultDocument", "mime_type", "Mime"),
    (
        "InlineQueryResultDocument",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultDocument",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultDocument",
        "thumbnail_height",
        "Option<u32>",
    ),
    (
        "InlineQueryResultDocument",
        "thumbnail_url",
        "Option<reqwest::Url>",
    ),
    (
        "InlineQueryResultDocument",
        "thumbnail_width",
        "Option<u32>",
    ),
    ("InlineQueryResultDocument", "title", "String"),
    ("InlineQueryResultGame", "game_short_name", "String"),
    ("InlineQueryResultGame", "id", "String"),
    (
        "InlineQueryResultGame",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultGif", "caption", "Option<String>"),
    (
        "InlineQueryResultGif",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultGif", "gif_duration", "Option<Seconds>"),
    ("InlineQueryResultGif", "gif_height", "Option<u32>"),
    ("InlineQueryResultGif", "gif_url", "reqwest::Url"),
    ("InlineQueryResultGif", "gif_width", "Option<u32>"),
    ("InlineQueryResultGif", "id", "String"),
    (
        "InlineQueryResultGif",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultGif", "parse_mode", "Option<ParseMode>"),
    (
        "InlineQueryResultGif",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultGif", "show_caption_above_media", "bool"),
    (
        "InlineQueryResultGif",
        "thumbnail_mime_type",
        "Option<String>",
    ),
    ("InlineQueryResultGif", "thumbnail_url", "reqwest::Url"),
    ("InlineQueryResultGif", "title", "Option<String>"),
    ("InlineQueryResultLocation", "heading", "Option<u16>"),
    (
        "InlineQueryResultLocation",
        "horizontal_accuracy",
        "Option<f64>",
    ),
    ("InlineQueryResultLocation", "id", "String"),
    (
        "InlineQueryResultLocation",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultLocation", "latitude", "f64"),
    (
        "InlineQueryResultLocation",
        "live_period",
        "Option<LivePeriod>",
    ),
    ("InlineQueryResultLocation", "longitude", "f64"),
    (
        "InlineQueryResultLocation",
        "proximity_alert_radius",
        "Option<u32>",
    ),
    (
        "InlineQueryResultLocation",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultLocation",
        "thumbnail_height",
        "Option<u32>",
    ),
    (
        "InlineQueryResultLocation",
        "thumbnail_url",
        "Option<reqwest::Url>",
    ),
    (
        "InlineQueryResultLocation",
        "thumbnail_width",
        "Option<u32>",
    ),
    ("InlineQueryResultLocation", "title", "String"),
    ("InlineQueryResultMpeg4Gif", "caption", "Option<String>"),
    (
        "InlineQueryResultMpeg4Gif",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultMpeg4Gif", "id", "String"),
    (
        "InlineQueryResultMpeg4Gif",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "mpeg4_duration",
        "Option<Seconds>",
    ),
    ("InlineQueryResultMpeg4Gif", "mpeg4_height", "Option<u32>"),
    ("InlineQueryResultMpeg4Gif", "mpeg4_url", "reqwest::Url"),
    ("InlineQueryResultMpeg4Gif", "mpeg4_width", "Option<u32>"),
    (
        "InlineQueryResultMpeg4Gif",
        "parse_mode",
        "Option<ParseMode>",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "show_caption_above_media",
        "bool",
    ),
    (
        "InlineQueryResultMpeg4Gif",
        "thumbnail_mime_type",
        "Option<String>",
    ),
    ("InlineQueryResultMpeg4Gif", "thumbnail_url", "reqwest::Url"),
    ("InlineQueryResultMpeg4Gif", "title", "Option<String>"),
    ("InlineQueryResultPhoto", "caption", "Option<String>"),
    (
        "InlineQueryResultPhoto",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultPhoto", "description", "Option<String>"),
    ("InlineQueryResultPhoto", "id", "String"),
    (
        "InlineQueryResultPhoto",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultPhoto", "parse_mode", "Option<ParseMode>"),
    ("InlineQueryResultPhoto", "photo_height", "Option<u32>"),
    ("InlineQueryResultPhoto", "photo_url", "reqwest::Url"),
    ("InlineQueryResultPhoto", "photo_width", "Option<u32>"),
    (
        "InlineQueryResultPhoto",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultPhoto", "show_caption_above_media", "bool"),
    ("InlineQueryResultPhoto", "thumbnail_url", "reqwest::Url"),
    ("InlineQueryResultPhoto", "title", "Option<String>"),
    ("InlineQueryResultVenue", "address", "String"),
    ("InlineQueryResultVenue", "foursquare_id", "Option<String>"),
    (
        "InlineQueryResultVenue",
        "foursquare_type",
        "Option<String>",
    ),
    (
        "InlineQueryResultVenue",
        "google_place_id",
        "Option<String>",
    ),
    (
        "InlineQueryResultVenue",
        "google_place_type",
        "Option<String>",
    ),
    ("InlineQueryResultVenue", "id", "String"),
    (
        "InlineQueryResultVenue",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultVenue", "latitude", "f64"),
    ("InlineQueryResultVenue", "longitude", "f64"),
    (
        "InlineQueryResultVenue",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultVenue", "thumbnail_height", "Option<u32>"),
    (
        "InlineQueryResultVenue",
        "thumbnail_url",
        "Option<reqwest::Url>",
    ),
    ("InlineQueryResultVenue", "thumbnail_width", "Option<u32>"),
    ("InlineQueryResultVenue", "title", "String"),
    ("InlineQueryResultVideo", "caption", "Option<String>"),
    (
        "InlineQueryResultVideo",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultVideo", "description", "Option<String>"),
    ("InlineQueryResultVideo", "id", "String"),
    (
        "InlineQueryResultVideo",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultVideo", "mime_type", "Mime"),
    ("InlineQueryResultVideo", "parse_mode", "Option<ParseMode>"),
    (
        "InlineQueryResultVideo",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultVideo", "show_caption_above_media", "bool"),
    ("InlineQueryResultVideo", "thumbnail_url", "reqwest::Url"),
    ("InlineQueryResultVideo", "title", "String"),
    (
        "InlineQueryResultVideo",
        "video_duration",
        "Option<Seconds>",
    ),
    ("InlineQueryResultVideo", "video_height", "Option<u32>"),
    ("InlineQueryResultVideo", "video_url", "reqwest::Url"),
    ("InlineQueryResultVideo", "video_width", "Option<u32>"),
    ("InlineQueryResultVoice", "caption", "Option<String>"),
    (
        "InlineQueryResultVoice",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InlineQueryResultVoice", "id", "String"),
    (
        "InlineQueryResultVoice",
        "input_message_content",
        "Option<InputMessageContent>",
    ),
    ("InlineQueryResultVoice", "parse_mode", "Option<ParseMode>"),
    (
        "InlineQueryResultVoice",
        "reply_markup",
        "Option<InlineKeyboardMarkup>",
    ),
    ("InlineQueryResultVoice", "title", "String"),
    (
        "InlineQueryResultVoice",
        "voice_duration",
        "Option<Seconds>",
    ),
    ("InlineQueryResultVoice", "voice_url", "reqwest::Url"),
    ("PassportFile", "date", "DateTime<Utc>"),
    ("PhotoSize", "height", "u32"),
    ("PhotoSize", "width", "u32"),
    ("Video", "cover", "Option<Vec<PhotoSize>>"),
    ("Video", "duration", "Seconds"),
    ("Video", "file_name", "Option<String>"),
    ("Video", "height", "u32"),
    ("Video", "mime_type", "Option<Mime>"),
    ("Video", "qualities", "Option<Vec<VideoQuality>>"),
    ("Video", "start_timestamp", "Option<Seconds>"),
    ("Video", "thumbnail", "Option<PhotoSize>"),
    ("Video", "width", "u32"),
    ("VideoChatEnded", "duration", "Seconds"),
    ("VideoNote", "duration", "Seconds"),
    ("VideoNote", "length", "u32"),
    ("VideoNote", "thumbnail", "Option<PhotoSize>"),
    ("Voice", "duration", "Seconds"),
    ("Voice", "mime_type", "Option<Mime>"),
];

/// Pinned getter return-type overrides, generated from `teloxide-object-profile.json`.
pub const OBJECT_GETTER_RET_TY_PINS: &[(&str, &str, &str)] =
    &[("VideoChatEnded", "duration", "Seconds")];

/// Pinned getter (name, const_fn), generated from `teloxide-object-profile.json`.
pub const OBJECT_GETTER_NAME_PINS: &[(&str, &str, &str, &str)] =
    &[("VideoChatEnded", "duration", "duration", "true")];

fn object_member_spec(type_name: &str) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "Animation" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("width", "int", true),
            ("height", "int", true),
            ("duration", "int", true),
            ("thumbnail", "ref:PhotoSize", false),
            ("file_name", "string", false),
            ("mime_type", "string", false),
            ("file_size", "int", false),
        ],
        "Audio" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("duration", "int", true),
            ("performer", "string", false),
            ("title", "string", false),
            ("file_name", "string", false),
            ("mime_type", "string", false),
            ("file_size", "int", false),
            ("thumbnail", "ref:PhotoSize", false),
        ],
        "Document" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("thumbnail", "ref:PhotoSize", false),
            ("file_name", "string", false),
            ("mime_type", "string", false),
            ("file_size", "int", false),
        ],
        "ForumTopic" => &[
            ("message_thread_id", "int", true),
            ("name", "string", true),
            ("icon_color", "int", true),
            ("icon_custom_emoji_id", "string", false),
            ("is_name_implicit", "bool:true", false),
        ],
        "InlineQueryResultArticle" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("title", "string", true),
            ("input_message_content", "ref:InputMessageContent", true),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("url", "string", false),
            ("description", "string", false),
            ("thumbnail_url", "string", false),
            ("thumbnail_width", "int", false),
            ("thumbnail_height", "int", false),
        ],
        "InlineQueryResultAudio" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("audio_url", "string", true),
            ("title", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("performer", "string", false),
            ("audio_duration", "int", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedAudio" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("audio_file_id", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedDocument" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("title", "string", true),
            ("document_file_id", "string", true),
            ("description", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedGif" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("gif_file_id", "string", true),
            ("title", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedMpeg4Gif" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("mpeg4_file_id", "string", true),
            ("title", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedPhoto" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("photo_file_id", "string", true),
            ("title", "string", false),
            ("description", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedSticker" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("sticker_file_id", "string", true),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedVideo" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("video_file_id", "string", true),
            ("title", "string", true),
            ("description", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultCachedVoice" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("voice_file_id", "string", true),
            ("title", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultContact" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("phone_number", "string", true),
            ("first_name", "string", true),
            ("last_name", "string", false),
            ("vcard", "string", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
            ("thumbnail_url", "string", false),
            ("thumbnail_width", "int", false),
            ("thumbnail_height", "int", false),
        ],
        "InlineQueryResultDocument" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("title", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("document_url", "string", true),
            ("mime_type", "string", true),
            ("description", "string", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
            ("thumbnail_url", "string", false),
            ("thumbnail_width", "int", false),
            ("thumbnail_height", "int", false),
        ],
        "InlineQueryResultGame" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("game_short_name", "string", true),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
        ],
        "InlineQueryResultGif" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("gif_url", "string", true),
            ("gif_width", "int", false),
            ("gif_height", "int", false),
            ("gif_duration", "int", false),
            ("thumbnail_url", "string", true),
            ("thumbnail_mime_type", "string", false),
            ("title", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultLocation" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("latitude", "float", true),
            ("longitude", "float", true),
            ("title", "string", true),
            ("horizontal_accuracy", "float", false),
            ("live_period", "int", false),
            ("heading", "int", false),
            ("proximity_alert_radius", "int", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
            ("thumbnail_url", "string", false),
            ("thumbnail_width", "int", false),
            ("thumbnail_height", "int", false),
        ],
        "InlineQueryResultMpeg4Gif" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("mpeg4_url", "string", true),
            ("mpeg4_width", "int", false),
            ("mpeg4_height", "int", false),
            ("mpeg4_duration", "int", false),
            ("thumbnail_url", "string", true),
            ("thumbnail_mime_type", "string", false),
            ("title", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultPhoto" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("photo_url", "string", true),
            ("thumbnail_url", "string", true),
            ("photo_width", "int", false),
            ("photo_height", "int", false),
            ("title", "string", false),
            ("description", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultVenue" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("latitude", "float", true),
            ("longitude", "float", true),
            ("title", "string", true),
            ("address", "string", true),
            ("foursquare_id", "string", false),
            ("foursquare_type", "string", false),
            ("google_place_id", "string", false),
            ("google_place_type", "string", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
            ("thumbnail_url", "string", false),
            ("thumbnail_width", "int", false),
            ("thumbnail_height", "int", false),
        ],
        "InlineQueryResultVideo" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("video_url", "string", true),
            ("mime_type", "string", true),
            ("thumbnail_url", "string", true),
            ("title", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("video_width", "int", false),
            ("video_height", "int", false),
            ("video_duration", "int", false),
            ("description", "string", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "InlineQueryResultVoice" => &[
            ("type", "string", true),
            ("id", "string", true),
            ("voice_url", "string", true),
            ("title", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("voice_duration", "int", false),
            ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ("input_message_content", "ref:InputMessageContent", false),
        ],
        "PassportFile" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("file_size", "int", true),
            ("file_date", "int", true),
        ],
        "PhotoSize" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("width", "int", true),
            ("height", "int", true),
            ("file_size", "int", false),
        ],
        "Video" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("width", "int", true),
            ("height", "int", true),
            ("duration", "int", true),
            ("thumbnail", "ref:PhotoSize", false),
            ("cover", "array:ref:PhotoSize", false),
            ("start_timestamp", "int", false),
            ("qualities", "array:ref:VideoQuality", false),
            ("file_name", "string", false),
            ("mime_type", "string", false),
            ("file_size", "int", false),
        ],
        "VideoChatEnded" => &[("duration", "int", true)],
        "VideoNote" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("length", "int", true),
            ("duration", "int", true),
            ("thumbnail", "ref:PhotoSize", false),
            ("file_size", "int", false),
        ],
        "Voice" => &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("duration", "int", true),
            ("mime_type", "string", false),
            ("file_size", "int", false),
        ],
        _ => return None,
    })
}

pub fn generate_member_struct_block(
    contract: &Contract,
    profile: &ObjectProfile,
    object_name: &str,
) -> Result<String, String> {
    // (docs fingerprint checked in generate_member_file, the
    // production entrypoint; struct_block unit tests use
    // synthetic profiles.)
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == object_name)
        .ok_or_else(|| format!("unknown object {object_name}"))?;
    let entry = profile
        .objects
        .get(object_name)
        .ok_or_else(|| format!("no object profile entry for {object_name}"))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!("{object_name} is not a struct object"));
    };
    if let Some(spec) = object_member_spec(object_name) {
        super::pin_field_kinds(object_name, fields, spec)?;
    }
    if fields.iter().any(|f| f.name == "caption") {
        super::pin_string_len(object_name, fields, "caption", Some(0), Some(1024))?;
    }
    let is_meta_wire = |name: &str| {
        entry.flatten_file_meta.is_some()
            && matches!(name, "file_id" | "file_unique_id" | "file_size")
    };
    // Validate captured init order is an exact permutation (no
    // silent fallback: a corrupted profile must fail loudly).
    if let Some(order) = &entry.new_init_order {
        let want: std::collections::BTreeSet<&str> = fields
            .iter()
            .filter(|f| {
                !(matches!(
                    &f.ty,
                    Ty::Str {
                        const_value: Some(_),
                        ..
                    }
                ) && (f.name == "type" || f.name == "status"))
                    && !is_meta_wire(&f.name)
            })
            .map(|f| f.name.as_str())
            .collect();
        let got: std::collections::BTreeSet<&str> = order.iter().map(|s| s.as_str()).collect();
        if got != want || order.len() != want.len() {
            return Err(format!(
                "{object_name}: new_init_order is not a permutation of struct fields \
                 (profile {order:?}, struct {want:?})"
            ));
        }
    }
    // Programmatic guards (review M3): this generator is only for
    // discriminator-omitted member structs with an exactly matching
    // profile — misuse must fail loudly, not degrade silently.
    let has_discriminator = fields.iter().any(|f| {
        (f.name == "type" || f.name == "status")
            && matches!(
                &f.ty,
                Ty::Str {
                    const_value: Some(_),
                    ..
                }
            )
    });
    let has_flatten = entry.flatten_file_meta.is_some();
    if has_discriminator {
        // Pin the literal value against the contract tagged union
        // that references this member (not just const presence).
        for df in ["type", "status"] {
            if fields.iter().any(|f| {
                f.name == df
                    && matches!(
                        &f.ty,
                        Ty::Str {
                            const_value: Some(_),
                            ..
                        }
                    )
            }) {
                super::pin_discriminator_literal(contract, object_name, df)?;
            }
        }
    }
    // Width-pinned contract fields (profile renders u32/u16/u64):
    // a future IR bound on them must be a reviewed change.
    {
        let present: Vec<&str> = ["width", "height", "file_size"]
            .into_iter()
            .filter(|n| fields.iter().any(|f| &f.name == n))
            .collect();
        if !present.is_empty() {
            super::pin_unbounded(object_name, fields, &present)?;
        }
    }
    if has_discriminator && has_flatten {
        return Err(format!(
            "{object_name}: discriminator-omitted and flatten-FileMeta modes are mutually exclusive"
        ));
    }
    // Plain mode (neither): profile fields must match the contract
    // exactly (modulo field_renames), checked below; no impl is
    // invented (setters/new handled by generate_member_file).
    if has_flatten {
        let fl = entry.flatten_file_meta.as_ref().unwrap();
        if fl.field_name != "file" || fl.ty != "FileMeta" {
            return Err(format!(
                "{object_name}: flatten spec must be `pub file: FileMeta`, got {}: {}",
                fl.field_name, fl.ty
            ));
        }
        // Exact attrs: plain flatten, or flatten+deref (PassportFile).
        if fl.attrs != ["#[serde(flatten)]"] && fl.attrs != ["#[deref]", "#[serde(flatten)]"] {
            return Err(format!(
                "{object_name}: flatten field attrs must be exactly #[serde(flatten)] (optionally preceded by #[deref]) (wire-critical)"
            ));
        }
        for wire in ["file_id", "file_unique_id", "file_size"] {
            if !fields.iter().any(|f| f.name == wire) {
                return Err(format!(
                    "{object_name}: flatten mode but contract lacks {wire} field"
                ));
            }
        }
        // Synthetic field position is contract-derived: file_id
        // must be the first non-discriminator contract field.
        let first = fields
            .iter()
            .find(|f| {
                !(matches!(
                    &f.ty,
                    Ty::Str {
                        const_value: Some(_),
                        ..
                    }
                ) && (f.name == "type" || f.name == "status"))
            })
            .map(|f| f.name.as_str());
        if first != Some("file_id") {
            return Err(format!(
                "{object_name}: flatten mode requires file_id as first contract field, got {first:?}"
            ));
        }
    }
    // new_generics vocabulary is closed.
    if let Some(mode) = &entry.new_generics {
        if !matches!(mode.as_str(), "plain" | "numbered" | "none") {
            return Err(format!(
                "{object_name}: unknown new_generics mode {mode:?} (expected plain|numbered|none)"
            ));
        }
    }
    if entry.file != format!("{}.rs", super::to_snake(object_name)) {
        return Err(format!(
            "{object_name}: profile file {:?} does not match expected {}.rs",
            entry.file,
            super::to_snake(object_name)
        ));
    }
    {
        let contract_fields: std::collections::BTreeSet<&str> = fields
            .iter()
            .filter(|f| {
                !(matches!(
                    &f.ty,
                    Ty::Str {
                        const_value: Some(_),
                        ..
                    }
                ) && (f.name == "type" || f.name == "status"))
                    && !is_meta_wire(&f.name)
            })
            .map(|f| {
                entry
                    .field_renames
                    .get(&f.name)
                    .map(|s| s.as_str())
                    .unwrap_or_else(|| f.name.as_str())
            })
            .collect();
        // Renames must target real non-omitted contract fields (not
        // discriminator/meta wires, which are omitted from emission)
        // and be injective.
        {
            let mut targets: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
            for (from, to) in &entry.field_renames {
                let is_omitted = fields.iter().any(|f| {
                    &f.name == from
                        && ((matches!(
                            &f.ty,
                            Ty::Str {
                                const_value: Some(_),
                                ..
                            }
                        ) && (f.name == "type" || f.name == "status"))
                            || is_meta_wire(&f.name))
                });
                if !fields.iter().any(|f| &f.name == from) || is_omitted {
                    return Err(format!(
                        "{object_name}: field_renames key {from} is not an emitted contract field"
                    ));
                }
                if to == "file" && entry.flatten_file_meta.is_some() {
                    return Err(format!(
                        "{object_name}: field_renames target {to} collides with synthetic flatten field"
                    ));
                }
                if !targets.insert(to.as_str()) {
                    return Err(format!(
                        "{object_name}: field_renames duplicate target {to}"
                    ));
                }
            }
            if contract_fields.len()
                != fields
                    .iter()
                    .filter(|f| {
                        !(matches!(
                            &f.ty,
                            Ty::Str {
                                const_value: Some(_),
                                ..
                            }
                        ) && (f.name == "type" || f.name == "status"))
                            && !is_meta_wire(&f.name)
                    })
                    .count()
            {
                return Err(format!(
                    "{object_name}: field_renames are not injective over contract fields"
                ));
            }
        }
        let profile_fields: std::collections::BTreeSet<&str> =
            entry.fields.keys().map(|s| s.as_str()).collect();
        if contract_fields != profile_fields {
            return Err(format!(
                "{object_name}: profile fields {profile_fields:?} != contract fields \
                 (minus discriminator) {contract_fields:?}"
            ));
        }
    }
    for (fname, ty) in &entry.fields {
        super::check_profile_ty(object_name, fname, ty, OBJECT_PROFILE_TY_PINS)?;
    }
    let ctx = DocLinkContext {
        payloads: contract
            .methods
            .iter()
            .map(|m| super::to_pascal(&m.name))
            .collect(),
        types: contract
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Struct(_)))
            .map(|o| o.name.clone())
            .collect(),
        deny_types: Default::default(),
        keep_keys: Default::default(),
    };

    let mut out = String::new();
    if let Some(sd) = &entry.struct_doc {
        for line in sd.lines() {
            if line.is_empty() {
                out.push_str("///\n");
            } else {
                out.push_str(&format!("/// {line}\n"));
            }
        }
    } else {
        let obj_doc = filter_type_doc(doc_from(&obj.description, &obj.links, &ctx));
        render_doc_lines(&mut out, &obj_doc.md, &obj_doc.md_links);
    }
    let official_link = entry.official_link.as_deref().unwrap_or(&obj.docs_link);
    let doc_already_has_official = entry
        .struct_doc
        .as_deref()
        .is_some_and(|sd| sd.contains("[The official docs]("));
    if !official_link.is_empty() && !doc_already_has_official {
        out.push_str("///\n");
        out.push_str(&format!("/// [The official docs]({official_link}).\n"));
    }
    if entry.struct_attrs.is_empty() {
        out.push_str("#[serde_with::skip_serializing_none]\n");
        out.push_str("#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]\n");
        out.push_str("#[cfg_attr(test, derive(schemars::JsonSchema))]\n");
    } else {
        for attr in &entry.struct_attrs {
            out.push_str(attr);
            out.push('\n');
        }
    }
    out.push_str(&format!("pub struct {} {{\n", obj.name));
    let mut first_field = true;
    let mut flatten_emitted = false;
    for f in fields {
        // Flatten-FileMeta: the three wire meta fields collapse
        // into one synthetic `pub file: FileMeta` field emitted at
        // the position of the first wire field.
        if is_meta_wire(&f.name) {
            if !flatten_emitted {
                flatten_emitted = true;
                let fl = entry.flatten_file_meta.as_ref().unwrap();
                if !first_field {
                    out.push('\n');
                }
                first_field = false;
                if let Some(doc) = &fl.doc {
                    for line in doc.lines() {
                        if line.is_empty() {
                            out.push_str("    ///\n");
                        } else {
                            out.push_str(&format!("    /// {line}\n"));
                        }
                    }
                }
                for attr in &fl.attrs {
                    out.push_str(&format!("    {attr}\n"));
                }
                out.push_str(&format!("    pub {}: {},\n", fl.field_name, fl.ty));
            }
            continue;
        }
        // Discriminator-omitted: skip the const string tag field.
        if matches!(
            &f.ty,
            Ty::Str {
                const_value: Some(_),
                ..
            }
        ) && (f.name == "type" || f.name == "status")
        {
            continue;
        }
        let teloxide_name: &str = entry
            .field_renames
            .get(&f.name)
            .map(|s| s.as_str())
            .unwrap_or_else(|| f.name.as_str());
        let rust_ty = entry
            .fields
            .get(teloxide_name)
            .ok_or_else(|| format!("{object_name}.{teloxide_name}: no profile field type"))?;
        if !first_field {
            out.push('\n');
        }
        first_field = false;
        let fdoc = doc_from(&f.description, &f.links, &ctx);
        // Teloxide type docs strip the IR `Optional.` marker
        // (optionality is shown by Option<>) and terminate sentences.
        let md_clean = fdoc.md.strip_prefix("Optional. ").unwrap_or(&fdoc.md);
        let md_clean = if !md_clean.is_empty()
            && md_clean
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            format!("{md_clean}.")
        } else {
            md_clean.to_string()
        };
        if let Some(lead) = entry.field_leading_comments.get(teloxide_name) {
            for line in lead.lines() {
                out.push_str(&format!("    // {line}\n"));
            }
        }
        let mut doc_block = String::new();
        if let Some(override_doc) = entry.field_docs.get(teloxide_name) {
            for line in override_doc.lines() {
                if line.is_empty() {
                    doc_block.push_str("///\n");
                } else {
                    doc_block.push_str(&format!("/// {line}\n"));
                }
            }
        } else {
            let fdoc = filter_type_doc(crate::teloxide_backend::Doc {
                md: md_clean,
                md_links: fdoc.md_links,
            });
            render_doc_lines(&mut doc_block, &fdoc.md, &fdoc.md_links);
        }
        for line in doc_block.lines() {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
        if let Some(attrs) = entry.field_attrs.get(teloxide_name) {
            for attr in attrs {
                out.push_str(&format!("    {attr}\n"));
            }
        } else if f.name == "show_caption_above_media"
            && matches!(
                &f.ty,
                Ty::Bool {
                    const_value: None,
                    default: None
                }
            )
        {
            out.push_str("    #[serde(default, skip_serializing_if = \"std::ops::Not::not\")]\n");
        }
        let trailing = entry
            .field_comments
            .get(teloxide_name)
            .map(|c| format!(" // {c}"))
            .unwrap_or_default();
        let vis = if entry.private_fields.iter().any(|p| p == teloxide_name) {
            ""
        } else {
            "pub "
        };
        out.push_str(&format!(
            "    {vis}{}: {},{}\n",
            teloxide_name, rust_ty, trailing
        ));
    }
    out.push_str("}\n");
    Ok(out)
}

fn unwrap_option(ty: &str) -> &str {
    ty.strip_prefix("Option<")
        .and_then(|t| t.strip_suffix('>'))
        .unwrap_or(ty)
}

/// Generate the full teloxide type file (uses + struct block +
/// impl block with `new()` and setters), formatted with the
/// caller-pinned rustfmt. Impl generation follows teloxide's
/// builder conventions (see census in research/p3-field-mapping-census.json):
/// String params are `Into<String>` generics, Vec params are
/// `IntoIterator` generics, concrete params take `#[must_use]`
/// unless the profile records otherwise.
pub fn generate_member_file(
    contract: &Contract,
    profile: &ObjectProfile,
    object_name: &str,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    super::check_docs_fingerprint("objects", &docs_parts(profile), OBJECTS_DOCS_SHA256)?;
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == object_name)
        .ok_or_else(|| format!("unknown object {object_name}"))?;
    let entry = profile
        .objects
        .get(object_name)
        .ok_or_else(|| format!("no object profile entry for {object_name}"))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!("{object_name} is not a struct object"));
    };
    if let Some(spec) = object_member_spec(object_name) {
        super::pin_field_kinds(object_name, fields, spec)?;
    }
    if fields.iter().any(|f| f.name == "caption") {
        super::pin_string_len(object_name, fields, "caption", Some(0), Some(1024))?;
    }
    let is_disc = |f: &crate::contract::Field| {
        matches!(
            &f.ty,
            Ty::Str {
                const_value: Some(_),
                ..
            }
        ) && (f.name == "type" || f.name == "status")
    };
    let is_meta_wire = |name: &str| {
        entry.flatten_file_meta.is_some()
            && matches!(name, "file_id" | "file_unique_id" | "file_size")
    };
    let member_fields: Vec<&crate::contract::Field> = fields
        .iter()
        .filter(|f| !is_disc(f) && !is_meta_wire(&f.name))
        .collect();

    if !entry.field_renames.is_empty()
        && (entry.setters.is_some()
            || matches!(entry.new_generics.as_deref(), Some("plain" | "numbered")))
    {
        return Err(format!(
            "{object_name}: field_renames with new()/setters is unsupported in this generator \
             (impl paths are contract-keyed)"
        ));
    }
    if entry.flatten_file_meta.is_some()
        && matches!(entry.new_generics.as_deref(), Some("plain" | "numbered"))
    {
        return Err(format!(
            "{object_name}: flatten-FileMeta with new() is unsupported \
             (synthetic file field has no captured init)"
        ));
    }
    // Plain mode trusts no impl data: setters/new must be absent
    // (plain teloxide structs here carry no builders).
    let is_plain_mode = !fields.iter().any(is_disc) && entry.flatten_file_meta.is_none();
    if is_plain_mode
        && (entry.setters.is_some()
            || matches!(entry.new_generics.as_deref(), Some("plain" | "numbered")))
    {
        return Err(format!(
            "{object_name}: plain mode with new()/setters is unsupported"
        ));
    }
    // Setter names must be emitted fields (no silent drops).
    if let Some(list) = &entry.setters {
        let mut seen = std::collections::BTreeSet::new();
        for n in list {
            if !member_fields.iter().any(|f| &f.name == n) {
                return Err(format!("{object_name}: setter {n} is not an emitted field"));
            }
            if !seen.insert(n.as_str()) {
                return Err(format!("{object_name}: duplicate setter {n}"));
            }
        }
    }
    // Private fields and getters correspond 1:1 by name.
    {
        let priv_set: std::collections::BTreeSet<&str> =
            entry.private_fields.iter().map(|s| s.as_str()).collect();
        if priv_set.len() != entry.private_fields.len() {
            return Err(format!("{object_name}: duplicate private_fields"));
        }
        let getter_set: std::collections::BTreeSet<&str> =
            entry.getters.keys().map(|s| s.as_str()).collect();
        if priv_set != getter_set {
            return Err(format!(
                "{object_name}: private_fields {priv_set:?} != getters {getter_set:?}"
            ));
        }
        for fname in &entry.private_fields {
            if !entry.fields.contains_key(fname) {
                return Err(format!(
                    "{object_name}: private field {fname} is not a profile field"
                ));
            }
            let g = &entry.getters[fname];
            if g.name.is_empty() {
                return Err(format!("{object_name}.{fname}: getter with empty name"));
            }
            if let Some(ret_ty) = &g.ret_ty {
                super::check_profile_ty(object_name, fname, ret_ty, OBJECT_GETTER_RET_TY_PINS)?;
            } else if OBJECT_GETTER_RET_TY_PINS
                .iter()
                .any(|(o, f, _)| *o == object_name && *f == fname.as_str())
            {
                return Err(format!(
                    "{object_name}.{fname}: getter ret_ty deleted but pinned (semantic precondition)"
                ));
            }
            if let Some((_, _, pin_name, pin_cf)) = OBJECT_GETTER_NAME_PINS
                .iter()
                .find(|(o, f, _, _)| *o == object_name && *f == fname.as_str())
            {
                let cf = if g.const_fn { "true" } else { "false" };
                if g.name != *pin_name || cf != *pin_cf {
                    return Err(format!(
                        "{object_name}.{fname}: getter (name={}, const_fn={}) != pinned ({pin_name},{pin_cf}) (semantic precondition)",
                        g.name, cf
                    ));
                }
            }
            if g.ret_ty.is_none() && !entry.fields.contains_key(fname) {
                return Err(format!(
                    "{object_name}.{fname}: getter without ret_ty and without profile field type"
                ));
            }
        }
    }
    // uses: serde always; crate::types for capitalized profile type names.
    let mut type_names = std::collections::BTreeSet::new();
    if let Some(fl) = &entry.flatten_file_meta {
        type_names.insert(fl.ty.clone());
    }
    // Names imported via external_uses are excluded below.
    let mut external_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for line in &entry.external_uses {
        for tok in line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if tok.starts_with(|c: char| c.is_ascii_uppercase()) {
                external_names.insert(tok.to_string());
            }
        }
    }
    for f in &member_fields {
        let teloxide_name: &str = entry
            .field_renames
            .get(&f.name)
            .map(|s| s.as_str())
            .unwrap_or_else(|| f.name.as_str());
        let ty = entry
            .fields
            .get(teloxide_name)
            .ok_or_else(|| format!("{object_name}.{teloxide_name}: no profile field type"))?;
        // Strip qualified paths (reqwest::Url, std::...) entirely —
        // fully qualified names need no import.
        let unqualified = {
            let mut s = ty.clone();
            while let Some(pos) = s.find("::") {
                let start = s[..pos]
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .map(|i| i + 1)
                    .unwrap_or(0);
                let end = s[pos + 2..]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .map(|i| pos + 2 + i)
                    .unwrap_or(s.len());
                s.replace_range(start..end, "");
            }
            s
        };
        for tok in unqualified.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if tok.starts_with(|c: char| c.is_ascii_uppercase())
                && !matches!(tok, "String" | "Vec" | "Option" | "Box")
            {
                type_names.insert(tok.to_string());
            }
        }
    }
    let mut out = String::new();
    for line in &entry.external_uses {
        out.push_str(line);
        out.push('\n');
    }
    if type_names.contains("Mime") {
        out.push_str("use mime::Mime;\n");
    }
    out.push_str("use serde::{Deserialize, Serialize};\n\n");
    type_names.retain(|t| t != "Mime" && !external_names.contains(t));
    if !type_names.is_empty() {
        let names: Vec<&str> = type_names.iter().map(|s| s.as_str()).collect();
        out.push_str(&format!("use crate::types::{{{}}};\n\n", names.join(", ")));
    }
    out.push_str(&generate_member_struct_block(
        contract,
        profile,
        object_name,
    )?);

    // ---- impl block ----
    // Profile completeness is load-bearing: without captured
    // new_generics/setters data we emit neither (inventing them
    // would fabricate API teloxide does not have — e.g. a legacy
    // profile would invent setters teloxide lacks).
    let new_mode = entry.new_generics.as_deref();
    let emit_new = matches!(new_mode, Some("plain" | "numbered"));
    let has_setters_data = entry.setters.is_some();
    let has_getters = !entry.getters.is_empty();
    if entry.private_fields.len() != entry.getters.len() {
        return Err(format!(
            "{object_name}: private_fields {:?} and getters {:?} must correspond 1:1",
            entry.private_fields,
            entry.getters.keys().collect::<Vec<_>>()
        ));
    }
    let setter_ordered: Vec<&crate::contract::Field> = match &entry.setters {
        Some(list) => list
            .iter()
            .filter_map(|n| member_fields.iter().find(|f| &f.name == n))
            .copied()
            .collect(),
        None => Vec::new(),
    };
    if emit_new || has_setters_data || has_getters {
        out.push_str(&format!("\nimpl {object_name} {{\n"));
        if emit_new {
            if let Some(doc) = &entry.new_doc {
                for line in doc.lines() {
                    if line.is_empty() {
                        out.push_str("    ///\n");
                    } else {
                        out.push_str(&format!("    /// {line}\n"));
                    }
                }
            }
            // String-typed required params become Into<String> generics.
            // Param order follows the profile's captured new()
            // signature when present (teloxide hand orders differ
            // from struct order for a few types).
            let required_struct_order: Vec<&crate::contract::Field> = member_fields
                .iter()
                .copied()
                .filter(|f| f.required)
                .collect();
            let required: Vec<&crate::contract::Field> = match &entry.new_params {
                Some(order) => {
                    let mut errs = Vec::new();
                    let mut ordered = Vec::new();
                    for n in order {
                        match required_struct_order.iter().find(|f| &f.name == n) {
                            Some(f) => ordered.push(*f),
                            None => {
                                errs.push(format!("new_params entry {n} is not a required field"))
                            }
                        }
                    }
                    if ordered.len() != required_struct_order.len() {
                        errs.push(format!(
                            "new_params covers {} of {} required fields",
                            ordered.len(),
                            required_struct_order.len()
                        ));
                    }
                    if !errs.is_empty() {
                        return Err(format!("{object_name}: {}", errs.join("; ")));
                    }
                    ordered
                }
                None => required_struct_order,
            };
            let string_params: Vec<&crate::contract::Field> = required
                .iter()
                .copied()
                .filter(|f| entry.fields.get(&f.name).map(|t| t.as_str()) == Some("String"))
                .collect();
            if new_mode == Some("plain") && string_params.len() > 1 {
                return Err(format!(
                    "{object_name}: plain generic mode with {} String params would emit duplicate <S>",
                    string_params.len()
                ));
            }
            let generic_name = |idx: usize| -> String {
                match new_mode {
                    Some("plain") => "S".to_string(),
                    Some(_) => format!("S{}", idx + 1),
                    None => {
                        if string_params.len() == 1 {
                            "S".to_string()
                        } else {
                            format!("S{}", idx + 1)
                        }
                    }
                }
            };
            let mut param_names: std::collections::BTreeMap<String, String> = Default::default();
            for (i, f) in string_params.iter().enumerate() {
                param_names.insert(f.name.clone(), generic_name(i));
            }
            let generics: Vec<String> = string_params
                .iter()
                .enumerate()
                .map(|(i, _)| generic_name(i))
                .collect();
            let sig_params: Vec<String> = required
                .iter()
                .map(|f| match param_names.get(&f.name) {
                    Some(g) => format!("{}: {}", f.name, g),
                    None => format!(
                        "{}: {}",
                        f.name,
                        entry.fields.get(&f.name).cloned().unwrap_or_default()
                    ),
                })
                .collect();
            out.push_str("    pub fn new");
            if !generics.is_empty() {
                out.push_str(&format!("<{}>", generics.join(", ")));
            }
            out.push_str(&format!("({}) -> Self", sig_params.join(", ")));
            if !generics.is_empty() {
                out.push_str("\n    where\n");
                for g in &generics {
                    out.push_str(&format!("        {g}: Into<String>,\n"));
                }
            }
            out.push_str("    {\n        Self {\n");
            let init_fields: Vec<&crate::contract::Field> = match &entry.new_init_order {
                Some(order) => order
                    .iter()
                    .filter_map(|n| member_fields.iter().find(|f| &f.name == n))
                    .copied()
                    .collect(),
                None => member_fields.clone(),
            };
            for f in &init_fields {
                if f.required {
                    match param_names.get(&f.name) {
                        Some(_) => {
                            out.push_str(&format!("            {}: {}.into(),\n", f.name, f.name))
                        }
                        None => out.push_str(&format!("            {},\n", f.name)),
                    }
                } else if entry.fields.get(&f.name).map(|t| t.as_str()) == Some("bool") {
                    out.push_str(&format!("            {}: false,\n", f.name));
                } else {
                    out.push_str(&format!("            {}: None,\n", f.name));
                }
            }
            out.push_str("        }\n    }\n\n");
        }
        for f in &setter_ordered {
            if let Some(doc) = entry.setter_docs.get(&f.name) {
                for line in doc.lines() {
                    if line.is_empty() {
                        out.push_str("    ///\n");
                    } else {
                        out.push_str(&format!("    /// {line}\n"));
                    }
                }
            }
            let profile_ty = entry.fields.get(&f.name).cloned().unwrap_or_default();
            let inner = unwrap_option(&profile_ty).to_string();
            let optional = profile_ty.starts_with("Option<");
            let param_name = entry
                .setter_params
                .get(&f.name)
                .cloned()
                .unwrap_or_else(|| "val".to_string());
            let (generic_decl, param_ty, where_decl, assign_expr) = if inner == "String" {
                (
                    "<S>".to_string(),
                    "S".to_string(),
                    "\n    where\n        S: Into<String>,\n    ".to_string(),
                    if optional {
                        "Some(val.into())".to_string()
                    } else {
                        "val.into()".to_string()
                    },
                )
            } else if let Some(item) = inner.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>'))
            {
                (
                    "<C>".to_string(),
                    "C".to_string(),
                    format!("\n    where\n        C: IntoIterator<Item = {item}>,\n    "),
                    if optional {
                        "Some(val.into_iter().collect())".to_string()
                    } else {
                        "val.into_iter().collect()".to_string()
                    },
                )
            } else {
                (
                    String::new(),
                    inner.clone(),
                    String::new(),
                    if optional {
                        "Some(val)".to_string()
                    } else {
                        "val".to_string()
                    },
                )
            };
            let must_use = match entry.setter_must_use.get(&f.name) {
                Some(b) => *b,
                None if !entry.setter_must_use.is_empty() => {
                    return Err(format!(
                        "{object_name}.{}: setter without must_use entry in profile \
                         (profile must_use map is incomplete)",
                        f.name
                    ));
                }
                None => {
                    !(inner == "String"
                        || inner.starts_with("Vec<")
                        || inner == "bool"
                        || inner == "FileId")
                }
            };
            if must_use {
                out.push_str("    #[must_use]\n");
            }
            let assign = format!(
                "\n        self.{} = {};\n        self\n    ",
                f.name,
                assign_expr.replace("val", &param_name)
            );
            out.push_str(&format!(
                "    pub fn {}{generic_decl}(mut self, {param_name}: {param_ty}) -> Self{where_decl}{{{assign}}}\n",
                f.name,
            ));
            // blank line between items (rustfmt preserves single blank lines)
            out.push('\n');
        }
        if has_getters {
            let mut first = true;
            for fname in &entry.private_fields {
                let g = entry.getters.get(fname).ok_or_else(|| {
                    format!("{object_name}.{fname}: private field without getter in profile")
                })?;
                if !first || emit_new || has_setters_data {
                    out.push('\n');
                }
                first = false;
                if let Some(doc) = &g.doc {
                    for line in doc.lines() {
                        if line.is_empty() {
                            out.push_str("    ///\n");
                        } else {
                            out.push_str(&format!("    /// {line}\n"));
                        }
                    }
                }
                let const_kw = if g.const_fn { "const " } else { "" };
                let ret = g
                    .ret_ty
                    .clone()
                    .unwrap_or_else(|| entry.fields.get(fname).cloned().unwrap_or_default());
                out.push_str(&format!(
                    "    pub {const_kw}fn {}(&self) -> {ret} {{\n        self.{fname}\n    }}\n",
                    g.name
                ));
            }
        }
        out.push_str("}\n");
    }
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{DocumentedIr, resolve};

    #[test]
    fn fallback_doc_path_without_profile_overrides() {
        // No struct_doc/field_docs/official_link/attrs in profile:
        // generator must fall back to doc_from(IR) + defaults
        // (Optional. stripped, sentence terminated, official line
        // from IR docs_link, default attr triple).
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Widget","description":"A widget thing.","description_md":"","docs_link":"https://core.telegram.org/bots/api#widget","links":[],"data":{"kind":"fields","fields":[
              {"name":"type","required":true,"description":"","type":{"kind":"string","const":"widget"}},
              {"name":"title","required":true,"description":"The title","type":{"kind":"string"}},
              {"name":"note","required":false,"description":"Optional. Some note without period","type":{"kind":"string"}},
              {"name":"show_caption_above_media","required":false,"description":"Pass True to show","type":{"kind":"bool"}}
            ]}} ,{"name":"Widgets","data":{"kind":"elements","items":[{"kind":"reference","name":"Widget"}]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let profile: ObjectProfile = serde_json::from_str(
            r#"{"source":"test","objects":{"Widget":{"file":"widget.rs","fields":{"title":"String","note":"Option<String>","show_caption_above_media":"bool"}}}}"#,
        )
        .expect("profile");
        let block = generate_member_struct_block(&contract, &profile, "Widget").expect("generate");
        assert!(
            block.contains("#[serde_with::skip_serializing_none]"),
            "{block}"
        );
        assert!(
            block.contains("#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]"),
            "{block}"
        );
        assert!(block.contains("/// A widget thing."), "{block}");
        assert!(
            block.contains("/// [The official docs](https://core.telegram.org/bots/api#widget)."),
            "{block}"
        );
        assert!(block.contains("/// The title."), "{block}");
        assert!(block.contains("/// Some note without period."), "{block}");
        assert!(!block.contains("Optional."), "{block}");
        assert!(
            block.contains("#[serde(default, skip_serializing_if = \"std::ops::Not::not\")]"),
            "{block}"
        );
        assert!(
            !block.contains("pub r#type"),
            "discriminator omitted: {block}"
        );
    }

    #[test]
    fn guards_reject_misuse() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Widget","description":"d","data":{"kind":"fields","fields":[
              {"name":"title","required":true,"description":"t","type":{"kind":"string"}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let profile: ObjectProfile = serde_json::from_str(
            r#"{"source":"test","objects":{"Widget":{"file":"widget.rs","fields":{"title":"String"}}}}"#,
        )
        .expect("profile");
        // Plain mode (no discriminator, no flatten) is legitimate:
        // exact field match generates, mismatched field still fails.
        let block = generate_member_struct_block(&contract, &profile, "Widget")
            .expect("plain mode with exact fields generates");
        assert!(block.contains("pub struct Widget"), "{block}");
        // Both modes at once must fail.
        let both_profile: ObjectProfile = serde_json::from_str(
            r##"{"source":"test","objects":{"Widget":{"file":"widget.rs","fields":{"title":"String"},"flatten_file_meta":{"field_name":"file","type":"FileMeta","attrs":["#[serde(flatten)]"]}}}}"##,
        )
        .expect("both profile");
        let doc3: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Widget","description":"d","data":{"kind":"fields","fields":[
              {"name":"type","required":true,"description":"","type":{"kind":"string","const":"widget"}},
              {"name":"title","required":true,"description":"t","type":{"kind":"string"}},
              {"name":"file_id","required":true,"description":"id","type":{"kind":"string"}},
              {"name":"file_unique_id","required":true,"description":"uid","type":{"kind":"string"}},
              {"name":"file_size","required":false,"description":"size","type":{"kind":"integer"}}
            ]}} ,{"name":"Widgets","data":{"kind":"elements","items":[{"kind":"reference","name":"Widget"}]}}]}"#,
        )
        .expect("fixture3");
        let contract3 = resolve(&doc3).expect("resolve3");
        let err = generate_member_struct_block(&contract3, &both_profile, "Widget")
            .expect_err("discriminator+flatten must fail");
        assert!(err.contains("mutually exclusive"), "{err}");
        // Profile field-set mismatch must fail loudly.
        let doc2: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Widget","description":"d","data":{"kind":"fields","fields":[
              {"name":"type","required":true,"description":"","type":{"kind":"string","const":"widget"}},
              {"name":"title","required":true,"description":"t","type":{"kind":"string"}}
            ]}} ,{"name":"Widgets","data":{"kind":"elements","items":[{"kind":"reference","name":"Widget"}]}}]}"#,
        )
        .expect("fixture2");
        let contract2 = resolve(&doc2).expect("resolve2");
        let bad_profile: ObjectProfile = serde_json::from_str(
            r#"{"source":"test","objects":{"Widget":{"file":"widget.rs","fields":{"title":"String","stale":"i64"}}}}"#,
        )
        .expect("profile2");
        let err = generate_member_struct_block(&contract2, &bad_profile, "Widget")
            .expect_err("stale profile field must fail");
        assert!(err.contains("profile fields"), "{err}");
    }
}
