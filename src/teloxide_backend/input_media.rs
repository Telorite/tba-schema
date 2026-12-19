// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InputMedia` family generation for the teloxide backend (P3):
//! the tagged enum plus its member structs, which teloxide keeps
//! in one hand-written file (`types/input_media.rs`) built on the
//! `input_media_wire!` macro and `WireFileReference` helpers.
//! Everything data-varying (docs, attrs, field/wire types, setter
//! signatures and assignments, `new()` inits, file-field orders)
//! comes from the object compatibility profile
//! (`tests/fixtures/teloxide-input-media-profile.json`, extracted
//! by `research/p3_extract_input_media.py`); the file scaffolding
//! (wire helpers, macro definition, `From`/`files` impl shapes)
//! is emitted from the templates below and byte-verified against
//! teloxide by the harness. The `#[cfg(test)]` module at the end
//! of teloxide's file is handwritten tests, not generated code,
//! and is excluded from the comparison.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InputMediaProfile {
    #[serde(default)]
    pub enum_doc: Option<String>,
    #[serde(default)]
    pub enum_official_link: Option<String>,
    pub enum_variants: Vec<EnumVariant>,
    #[serde(default)]
    pub file_order: Vec<String>,
    #[serde(default)]
    pub file_like_order: Vec<String>,
    #[serde(default)]
    pub from_arm_order: Vec<String>,
    #[serde(default)]
    pub files_match_order: Vec<String>,
    #[serde(default)]
    pub enum_file_fields: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub enum_file_fields_move: BTreeMap<String, Vec<String>>,
    pub types: BTreeMap<String, InputMediaTypeEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct EnumVariant {
    pub variant: String,
    #[serde(rename = "type")]
    pub type_name: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct InputMediaTypeEntry {
    pub kind: String,
    #[serde(default)]
    pub wire_name: Option<String>,
    #[serde(default)]
    pub official_link: Option<String>,
    #[serde(default)]
    pub struct_doc: Option<String>,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub fields: BTreeMap<String, InputMediaFieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    #[serde(default)]
    pub setters: BTreeMap<String, SetterEntry>,
    #[serde(default)]
    pub setter_order: Vec<String>,
    #[serde(default)]
    pub new_params: Option<Vec<String>>,
    #[serde(default)]
    pub new_const: Option<bool>,
    #[serde(default)]
    pub new_init: Option<Vec<NewInitEntry>>,
    /// Field order of `new_init` (informational; generation uses
    /// `new_init` entries directly).
    #[serde(default)]
    pub new_init_order: Option<Vec<String>>,
    /// Captured `new()` parameter types keyed by parameter name
    /// (not assumed equal to field types).
    #[serde(default)]
    pub new_param_types: BTreeMap<String, String>,
    #[serde(default)]
    pub file_fields: Option<Vec<String>>,
    /// `move_into` field order (captured separately from copy).
    #[serde(default)]
    pub file_fields_move: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct InputMediaFieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub wire_type: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub leading_comments: Option<String>,
    #[serde(default)]
    pub trailing_comment: Option<String>,
    /// Whether a blank line preceded this field in teloxide.
    #[serde(default)]
    pub blank_before: bool,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct SetterEntry {
    #[serde(default)]
    pub const_fn: bool,
    #[serde(default)]
    pub must_use: bool,
    #[serde(default)]
    pub no_param: bool,
    #[serde(default)]
    pub param_name: String,
    #[serde(default)]
    pub param_type: String,
    #[serde(default)]
    pub generics: Option<String>,
    #[serde(default)]
    pub where_clause: Option<String>,
    #[serde(default)]
    pub assign_field: Option<String>,
    #[serde(default)]
    pub assign_expr: Option<String>,
    /// All captured assignments in body order.
    #[serde(default)]
    pub assigns: Vec<AssignEntry>,
    #[serde(default)]
    pub doc: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct AssignEntry {
    pub field: String,
    pub expr: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct NewInitEntry {
    pub field: String,
    #[serde(default)]
    pub expr: Option<String>,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const INPUT_MEDIA_DOCS_SHA256: &str =
    "236f382c620fa955127648f4f15c11301ed04e0a2c5b44326d93418f13f58ab9";

fn docs_parts(profile: &InputMediaProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(&mut parts, "im:enum_doc", profile.enum_doc.as_deref(), &[]);
    super::doc_part(
        &mut parts,
        "im:enum_official_link",
        profile.enum_official_link.as_deref(),
        &[],
    );
    for (tname, t) in &profile.types {
        super::doc_part(
            &mut parts,
            &format!("im:{tname}:struct_doc"),
            t.struct_doc.as_deref(),
            &t.struct_attrs,
        );
        super::doc_part(
            &mut parts,
            &format!("im:{tname}:official_link"),
            t.official_link.as_deref(),
            &[],
        );
        for (fname, f) in &t.fields {
            let combined = format!(
                "{}\0{}\0{}",
                f.doc.as_deref().unwrap_or(""),
                f.leading_comments.as_deref().unwrap_or(""),
                f.trailing_comment.as_deref().unwrap_or("")
            );
            super::doc_part(
                &mut parts,
                &format!("im:{tname}.{fname}"),
                Some(&combined),
                &f.attrs,
            );
        }
        for (sname, st) in &t.setters {
            super::doc_part(
                &mut parts,
                &format!("im:{tname}.setter:{sname}"),
                st.doc.as_deref(),
                &[],
            );
        }
    }
    parts
}

pub fn parse_input_media_profile(text: &str) -> Result<InputMediaProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

const WIRE_HELPERS: &str = r#"pub(super) struct WireFileReference(InputFile);

impl<'de> Deserialize<'de> for WireFileReference {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        super::input_file::deserialize_file_reference(deserializer).map(Self)
    }
}

impl From<WireFileReference> for InputFile {
    fn from(value: WireFileReference) -> Self {
        value.0
    }
}

#[derive(Default)]
pub(super) struct WireOptionalFileReference(Option<InputFile>);

impl<'de> Deserialize<'de> for WireOptionalFileReference {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        super::input_file::deserialize_optional_file_reference(deserializer).map(Self)
    }
}

impl From<WireOptionalFileReference> for Option<InputFile> {
    fn from(value: WireOptionalFileReference) -> Self {
        value.0
    }
}

macro_rules! input_media_wire {
    (
        $(#[$meta:meta])*
        pub struct $name:ident => $wire:ident {
            $(
                $(#[$field_meta:meta])*
                pub $field:ident: $ty:ty => $wire_ty:ty
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Serialize)]
        #[cfg_attr(test, derive(schemars::JsonSchema))]
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        #[derive(Deserialize)]
        pub(super) struct $wire {
            $(
                $(#[$field_meta])*
                pub $field: $wire_ty,
            )*
        }

        impl From<$wire> for $name {
            fn from(wire: $wire) -> Self {
                Self {
                    $($field: wire.$field.into(),)*
                }
            }
        }
    };
}

"#;

fn doc_lines(out: &mut String, indent: &str, doc: Option<&String>, official: Option<&String>) {
    let mut emitted = false;
    if let Some(doc) = doc {
        for line in doc.lines() {
            if line.is_empty() {
                out.push_str(&format!("{indent}///\n"));
            } else {
                out.push_str(&format!("{indent}/// {line}\n"));
            }
            emitted = true;
        }
    }
    if let Some(link) = official {
        if !link.is_empty() {
            if emitted {
                out.push_str(&format!("{indent}///\n"));
            }
            out.push_str(&format!("{indent}/// [The official docs]({link}).\n"));
        }
    }
}

fn is_permutation(order: &[String], want: &std::collections::BTreeSet<&str>) -> bool {
    let got: std::collections::BTreeSet<&str> = order.iter().map(|s| s.as_str()).collect();
    got == *want && order.len() == want.len()
}

/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned profile field types for InputMedia members, generated from `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_TY_PINS: &[(&str, &str, &str)] = &[
    ("InputMediaAnimation", "caption", "Option<String>"),
    (
        "InputMediaAnimation",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaAnimation", "duration", "Option<u32>"),
    ("InputMediaAnimation", "has_spoiler", "bool"),
    ("InputMediaAnimation", "height", "Option<u32>"),
    ("InputMediaAnimation", "media", "InputFile"),
    ("InputMediaAnimation", "parse_mode", "Option<ParseMode>"),
    ("InputMediaAnimation", "show_caption_above_media", "bool"),
    ("InputMediaAnimation", "thumbnail", "Option<InputFile>"),
    ("InputMediaAnimation", "width", "Option<u32>"),
    ("InputMediaAudio", "caption", "Option<String>"),
    (
        "InputMediaAudio",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaAudio", "duration", "Option<u32>"),
    ("InputMediaAudio", "media", "InputFile"),
    ("InputMediaAudio", "parse_mode", "Option<ParseMode>"),
    ("InputMediaAudio", "performer", "Option<String>"),
    ("InputMediaAudio", "thumbnail", "Option<InputFile>"),
    ("InputMediaAudio", "title", "Option<String>"),
    ("InputMediaDocument", "caption", "Option<String>"),
    (
        "InputMediaDocument",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InputMediaDocument",
        "disable_content_type_detection",
        "Option<bool>",
    ),
    ("InputMediaDocument", "media", "InputFile"),
    ("InputMediaDocument", "parse_mode", "Option<ParseMode>"),
    ("InputMediaDocument", "thumbnail", "Option<InputFile>"),
    ("InputMediaLink", "url", "String"),
    ("InputMediaLivePhoto", "caption", "Option<String>"),
    (
        "InputMediaLivePhoto",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaLivePhoto", "has_spoiler", "bool"),
    ("InputMediaLivePhoto", "media", "InputFile"),
    ("InputMediaLivePhoto", "parse_mode", "Option<ParseMode>"),
    ("InputMediaLivePhoto", "photo", "InputFile"),
    ("InputMediaLivePhoto", "show_caption_above_media", "bool"),
    ("InputMediaLocation", "horizontal_accuracy", "Option<f64>"),
    ("InputMediaLocation", "latitude", "f64"),
    ("InputMediaLocation", "longitude", "f64"),
    ("InputMediaPhoto", "caption", "Option<String>"),
    (
        "InputMediaPhoto",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaPhoto", "has_spoiler", "bool"),
    ("InputMediaPhoto", "media", "InputFile"),
    ("InputMediaPhoto", "parse_mode", "Option<ParseMode>"),
    ("InputMediaPhoto", "show_caption_above_media", "bool"),
    ("InputMediaSticker", "emoji", "Option<String>"),
    ("InputMediaSticker", "media", "InputFile"),
    ("InputMediaVenue", "address", "String"),
    ("InputMediaVenue", "foursquare_id", "Option<String>"),
    ("InputMediaVenue", "foursquare_type", "Option<String>"),
    ("InputMediaVenue", "google_place_id", "Option<String>"),
    ("InputMediaVenue", "google_place_type", "Option<String>"),
    ("InputMediaVenue", "latitude", "f64"),
    ("InputMediaVenue", "longitude", "f64"),
    ("InputMediaVenue", "title", "String"),
    ("InputMediaVideo", "caption", "Option<String>"),
    (
        "InputMediaVideo",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaVideo", "cover", "Option<InputFile>"),
    ("InputMediaVideo", "duration", "Option<u32>"),
    ("InputMediaVideo", "has_spoiler", "bool"),
    ("InputMediaVideo", "height", "Option<u32>"),
    ("InputMediaVideo", "media", "InputFile"),
    ("InputMediaVideo", "parse_mode", "Option<ParseMode>"),
    ("InputMediaVideo", "show_caption_above_media", "bool"),
    ("InputMediaVideo", "start_timestamp", "Option<Seconds>"),
    ("InputMediaVideo", "supports_streaming", "Option<bool>"),
    ("InputMediaVideo", "thumbnail", "Option<InputFile>"),
    ("InputMediaVideo", "width", "Option<u32>"),
];

/// Pinned profile wire types for InputMedia members.
pub const INPUT_MEDIA_WIRE_TY_PINS: &[(&str, &str, &str)] = &[
    ("InputMediaAnimation", "caption", "Option<String>"),
    (
        "InputMediaAnimation",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaAnimation", "duration", "Option<u32>"),
    ("InputMediaAnimation", "has_spoiler", "bool"),
    ("InputMediaAnimation", "height", "Option<u32>"),
    ("InputMediaAnimation", "media", "WireFileReference"),
    ("InputMediaAnimation", "parse_mode", "Option<ParseMode>"),
    ("InputMediaAnimation", "show_caption_above_media", "bool"),
    (
        "InputMediaAnimation",
        "thumbnail",
        "WireOptionalFileReference",
    ),
    ("InputMediaAnimation", "width", "Option<u32>"),
    ("InputMediaAudio", "caption", "Option<String>"),
    (
        "InputMediaAudio",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaAudio", "duration", "Option<u32>"),
    ("InputMediaAudio", "media", "WireFileReference"),
    ("InputMediaAudio", "parse_mode", "Option<ParseMode>"),
    ("InputMediaAudio", "performer", "Option<String>"),
    ("InputMediaAudio", "thumbnail", "WireOptionalFileReference"),
    ("InputMediaAudio", "title", "Option<String>"),
    ("InputMediaDocument", "caption", "Option<String>"),
    (
        "InputMediaDocument",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InputMediaDocument",
        "disable_content_type_detection",
        "Option<bool>",
    ),
    ("InputMediaDocument", "media", "WireFileReference"),
    ("InputMediaDocument", "parse_mode", "Option<ParseMode>"),
    (
        "InputMediaDocument",
        "thumbnail",
        "WireOptionalFileReference",
    ),
    ("InputMediaPhoto", "caption", "Option<String>"),
    (
        "InputMediaPhoto",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaPhoto", "has_spoiler", "bool"),
    ("InputMediaPhoto", "media", "WireFileReference"),
    ("InputMediaPhoto", "parse_mode", "Option<ParseMode>"),
    ("InputMediaPhoto", "show_caption_above_media", "bool"),
    ("InputMediaVideo", "caption", "Option<String>"),
    (
        "InputMediaVideo",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
    ),
    ("InputMediaVideo", "cover", "WireOptionalFileReference"),
    ("InputMediaVideo", "duration", "Option<u32>"),
    ("InputMediaVideo", "has_spoiler", "bool"),
    ("InputMediaVideo", "height", "Option<u32>"),
    ("InputMediaVideo", "media", "WireFileReference"),
    ("InputMediaVideo", "parse_mode", "Option<ParseMode>"),
    ("InputMediaVideo", "show_caption_above_media", "bool"),
    ("InputMediaVideo", "start_timestamp", "Option<Seconds>"),
    ("InputMediaVideo", "supports_streaming", "Option<bool>"),
    ("InputMediaVideo", "thumbnail", "WireOptionalFileReference"),
    ("InputMediaVideo", "width", "Option<u32>"),
];

/// Pinned enum variant <-> type pairings (variant, type), generated from `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_ENUM_VARIANT_PINS: &[(&str, &str, &str)] = &[
    ("Photo", "InputMediaPhoto", "InputMediaPhoto"),
    ("Video", "InputMediaVideo", "InputMediaVideo"),
    ("Animation", "InputMediaAnimation", "InputMediaAnimation"),
    ("Audio", "InputMediaAudio", "InputMediaAudio"),
    ("Document", "InputMediaDocument", "InputMediaDocument"),
    ("LivePhoto", "InputMediaLivePhoto", "InputMediaLivePhoto"),
];

/// Pinned setter (param_type, generics, where_clause), generated
/// from `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_SETTER_PINS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "InputMediaAnimation",
        "caption",
        "S",
        "S",
        "S: Into<String>",
    ),
    (
        "InputMediaAnimation",
        "caption_entities",
        "C",
        "C",
        "C: IntoIterator<Item = MessageEntity>",
    ),
    ("InputMediaAnimation", "duration", "u32", "", ""),
    ("InputMediaAnimation", "height", "u32", "", ""),
    ("InputMediaAnimation", "media", "InputFile", "", ""),
    ("InputMediaAnimation", "parse_mode", "ParseMode", "", ""),
    (
        "InputMediaAnimation",
        "show_caption_above_media",
        "bool",
        "",
        "",
    ),
    ("InputMediaAnimation", "spoiler", "", "", ""),
    ("InputMediaAnimation", "thumbnail", "InputFile", "", ""),
    ("InputMediaAnimation", "width", "u32", "", ""),
    ("InputMediaAudio", "caption", "S", "S", "S: Into<String>"),
    (
        "InputMediaAudio",
        "caption_entities",
        "C",
        "C",
        "C: IntoIterator<Item = MessageEntity>",
    ),
    ("InputMediaAudio", "duration", "u32", "", ""),
    ("InputMediaAudio", "media", "InputFile", "", ""),
    ("InputMediaAudio", "parse_mode", "ParseMode", "", ""),
    ("InputMediaAudio", "performer", "S", "S", "S: Into<String>"),
    ("InputMediaAudio", "thumbnail", "InputFile", "", ""),
    ("InputMediaAudio", "title", "S", "S", "S: Into<String>"),
    ("InputMediaDocument", "caption", "S", "S", "S: Into<String>"),
    (
        "InputMediaDocument",
        "caption_entities",
        "C",
        "C",
        "C: IntoIterator<Item = MessageEntity>",
    ),
    ("InputMediaDocument", "media", "InputFile", "", ""),
    ("InputMediaDocument", "parse_mode", "ParseMode", "", ""),
    ("InputMediaDocument", "thumbnail", "InputFile", "", ""),
    ("InputMediaPhoto", "caption", "S", "S", "S: Into<String>"),
    (
        "InputMediaPhoto",
        "caption_entities",
        "C",
        "C",
        "C: IntoIterator<Item = MessageEntity>",
    ),
    ("InputMediaPhoto", "media", "InputFile", "", ""),
    ("InputMediaPhoto", "parse_mode", "ParseMode", "", ""),
    (
        "InputMediaPhoto",
        "show_caption_above_media",
        "bool",
        "",
        "",
    ),
    ("InputMediaPhoto", "spoiler", "", "", ""),
    ("InputMediaVideo", "caption", "S", "S", "S: Into<String>"),
    (
        "InputMediaVideo",
        "caption_entities",
        "C",
        "C",
        "C: IntoIterator<Item = MessageEntity>",
    ),
    ("InputMediaVideo", "cover", "InputFile", "", ""),
    ("InputMediaVideo", "duration", "u32", "", ""),
    ("InputMediaVideo", "height", "u32", "", ""),
    ("InputMediaVideo", "media", "InputFile", "", ""),
    ("InputMediaVideo", "parse_mode", "ParseMode", "", ""),
    (
        "InputMediaVideo",
        "show_caption_above_media",
        "bool",
        "",
        "",
    ),
    ("InputMediaVideo", "spoiler", "", "", ""),
    ("InputMediaVideo", "start_timestamp", "Seconds", "", ""),
    ("InputMediaVideo", "supports_streaming", "bool", "", ""),
    ("InputMediaVideo", "thumbnail", "InputFile", "", ""),
    ("InputMediaVideo", "width", "u32", "", ""),
];

/// Pinned new_param_types values, generated from
/// `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_NEW_TY_PINS: &[(&str, &str, &str)] = &[
    ("InputMediaAnimation", "media", "InputFile"),
    ("InputMediaAudio", "media", "InputFile"),
    ("InputMediaDocument", "media", "InputFile"),
    ("InputMediaLivePhoto", "media", "InputFile"),
    ("InputMediaLivePhoto", "photo", "InputFile"),
    ("InputMediaPhoto", "media", "InputFile"),
    ("InputMediaVideo", "media", "InputFile"),
];

/// Pinned setter (param_name, const_fn, must_use, no_param), generated from `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_SETTER_FLAG_PINS: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "InputMediaAnimation",
        "caption",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "caption_entities",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "duration",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "height",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "media",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "parse_mode",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "show_caption_above_media",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "spoiler",
        "val",
        "false",
        "false",
        "true",
    ),
    (
        "InputMediaAnimation",
        "thumbnail",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAnimation",
        "width",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaAudio",
        "caption",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAudio",
        "caption_entities",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAudio",
        "duration",
        "val",
        "true",
        "false",
        "false",
    ),
    ("InputMediaAudio", "media", "val", "false", "false", "false"),
    (
        "InputMediaAudio",
        "parse_mode",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaAudio",
        "performer",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaAudio",
        "thumbnail",
        "val",
        "false",
        "false",
        "false",
    ),
    ("InputMediaAudio", "title", "val", "false", "false", "false"),
    (
        "InputMediaDocument",
        "caption",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaDocument",
        "caption_entities",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaDocument",
        "media",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaDocument",
        "parse_mode",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaDocument",
        "thumbnail",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaPhoto",
        "caption",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaPhoto",
        "caption_entities",
        "val",
        "false",
        "false",
        "false",
    ),
    ("InputMediaPhoto", "media", "val", "false", "false", "false"),
    (
        "InputMediaPhoto",
        "parse_mode",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaPhoto",
        "show_caption_above_media",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaPhoto",
        "spoiler",
        "val",
        "false",
        "false",
        "true",
    ),
    (
        "InputMediaVideo",
        "caption",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaVideo",
        "caption_entities",
        "val",
        "false",
        "false",
        "false",
    ),
    ("InputMediaVideo", "cover", "val", "false", "false", "false"),
    (
        "InputMediaVideo",
        "duration",
        "val",
        "true",
        "false",
        "false",
    ),
    ("InputMediaVideo", "height", "val", "true", "false", "false"),
    ("InputMediaVideo", "media", "val", "false", "false", "false"),
    (
        "InputMediaVideo",
        "parse_mode",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaVideo",
        "show_caption_above_media",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaVideo",
        "spoiler",
        "val",
        "false",
        "false",
        "true",
    ),
    (
        "InputMediaVideo",
        "start_timestamp",
        "val",
        "false",
        "false",
        "false",
    ),
    (
        "InputMediaVideo",
        "supports_streaming",
        "val",
        "true",
        "false",
        "false",
    ),
    (
        "InputMediaVideo",
        "thumbnail",
        "val",
        "false",
        "false",
        "false",
    ),
    ("InputMediaVideo", "width", "val", "true", "false", "false"),
];

/// Pinned setter assigns + legacy assign form, generated from `teloxide-input-media-profile.json`.
pub const INPUT_MEDIA_SETTER_ASSIGN_PINS: &[(&str, &str, &str)] = &[
    (
        "InputMediaAnimation",
        "caption",
        "caption=Some(val.into());legacy=caption|Some(val.into())",
    ),
    (
        "InputMediaAnimation",
        "caption_entities",
        "caption_entities=Some(val.into_iter().collect());legacy=caption_entities|Some(val.into_iter().collect())",
    ),
    (
        "InputMediaAnimation",
        "duration",
        "duration=Some(val);legacy=duration|Some(val)",
    ),
    (
        "InputMediaAnimation",
        "height",
        "height=Some(val);legacy=height|Some(val)",
    ),
    ("InputMediaAnimation", "media", "media=val;legacy=media|val"),
    (
        "InputMediaAnimation",
        "parse_mode",
        "parse_mode=Some(val);legacy=parse_mode|Some(val)",
    ),
    (
        "InputMediaAnimation",
        "show_caption_above_media",
        "show_caption_above_media=val;legacy=show_caption_above_media|val",
    ),
    (
        "InputMediaAnimation",
        "spoiler",
        "has_spoiler=true;legacy=has_spoiler|true",
    ),
    (
        "InputMediaAnimation",
        "thumbnail",
        "thumbnail=Some(val);legacy=thumbnail|Some(val)",
    ),
    (
        "InputMediaAnimation",
        "width",
        "width=Some(val);legacy=width|Some(val)",
    ),
    (
        "InputMediaAudio",
        "caption",
        "caption=Some(val.into());legacy=caption|Some(val.into())",
    ),
    (
        "InputMediaAudio",
        "caption_entities",
        "caption_entities=Some(val.into_iter().collect());legacy=caption_entities|Some(val.into_iter().collect())",
    ),
    (
        "InputMediaAudio",
        "duration",
        "duration=Some(val);legacy=duration|Some(val)",
    ),
    ("InputMediaAudio", "media", "media=val;legacy=media|val"),
    (
        "InputMediaAudio",
        "parse_mode",
        "parse_mode=Some(val);legacy=parse_mode|Some(val)",
    ),
    (
        "InputMediaAudio",
        "performer",
        "performer=Some(val.into());legacy=performer|Some(val.into())",
    ),
    (
        "InputMediaAudio",
        "thumbnail",
        "thumbnail=Some(val);legacy=thumbnail|Some(val)",
    ),
    (
        "InputMediaAudio",
        "title",
        "title=Some(val.into());legacy=title|Some(val.into())",
    ),
    (
        "InputMediaDocument",
        "caption",
        "caption=Some(val.into());legacy=caption|Some(val.into())",
    ),
    (
        "InputMediaDocument",
        "caption_entities",
        "caption_entities=Some(val.into_iter().collect());legacy=caption_entities|Some(val.into_iter().collect())",
    ),
    ("InputMediaDocument", "media", "media=val;legacy=media|val"),
    (
        "InputMediaDocument",
        "parse_mode",
        "parse_mode=Some(val);legacy=parse_mode|Some(val)",
    ),
    (
        "InputMediaDocument",
        "thumbnail",
        "thumbnail=Some(val);legacy=thumbnail|Some(val)",
    ),
    (
        "InputMediaPhoto",
        "caption",
        "caption=Some(val.into());legacy=caption|Some(val.into())",
    ),
    (
        "InputMediaPhoto",
        "caption_entities",
        "caption_entities=Some(val.into_iter().collect());legacy=caption_entities|Some(val.into_iter().collect())",
    ),
    ("InputMediaPhoto", "media", "media=val;legacy=media|val"),
    (
        "InputMediaPhoto",
        "parse_mode",
        "parse_mode=Some(val);legacy=parse_mode|Some(val)",
    ),
    (
        "InputMediaPhoto",
        "show_caption_above_media",
        "show_caption_above_media=val;legacy=show_caption_above_media|val",
    ),
    (
        "InputMediaPhoto",
        "spoiler",
        "has_spoiler=true;legacy=has_spoiler|true",
    ),
    (
        "InputMediaVideo",
        "caption",
        "caption=Some(val.into());legacy=caption|Some(val.into())",
    ),
    (
        "InputMediaVideo",
        "caption_entities",
        "caption_entities=Some(val.into_iter().collect());legacy=caption_entities|Some(val.into_iter().collect())",
    ),
    (
        "InputMediaVideo",
        "cover",
        "cover=Some(val);legacy=cover|Some(val)",
    ),
    (
        "InputMediaVideo",
        "duration",
        "duration=Some(val);legacy=duration|Some(val)",
    ),
    (
        "InputMediaVideo",
        "height",
        "height=Some(val);legacy=height|Some(val)",
    ),
    ("InputMediaVideo", "media", "media=val;legacy=media|val"),
    (
        "InputMediaVideo",
        "parse_mode",
        "parse_mode=Some(val);legacy=parse_mode|Some(val)",
    ),
    (
        "InputMediaVideo",
        "show_caption_above_media",
        "show_caption_above_media=val;legacy=show_caption_above_media|val",
    ),
    (
        "InputMediaVideo",
        "spoiler",
        "has_spoiler=true;legacy=has_spoiler|true",
    ),
    (
        "InputMediaVideo",
        "start_timestamp",
        "start_timestamp=Some(val);legacy=start_timestamp|Some(val)",
    ),
    (
        "InputMediaVideo",
        "supports_streaming",
        "supports_streaming=Some(val);legacy=supports_streaming|Some(val)",
    ),
    (
        "InputMediaVideo",
        "thumbnail",
        "thumbnail=Some(val);legacy=thumbnail|Some(val)",
    ),
    (
        "InputMediaVideo",
        "width",
        "width=Some(val);legacy=width|Some(val)",
    ),
];

fn input_media_member_spec(
    type_name: &str,
) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "InputMediaAnimation" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("thumbnail", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("width", "int", false),
            ("height", "int", false),
            ("duration", "int", false),
            ("has_spoiler", "bool:plain", false),
        ],
        "InputMediaAudio" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("thumbnail", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("duration", "int", false),
            ("performer", "string", false),
            ("title", "string", false),
        ],
        "InputMediaDocument" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("thumbnail", "string", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("disable_content_type_detection", "bool:plain", false),
        ],
        "InputMediaLink" => &[("type", "string", true), ("url", "string", true)],
        "InputMediaLivePhoto" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("photo", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("has_spoiler", "bool:plain", false),
        ],
        "InputMediaLocation" => &[
            ("type", "string", true),
            ("latitude", "float", true),
            ("longitude", "float", true),
            ("horizontal_accuracy", "float", false),
        ],
        "InputMediaPhoto" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("has_spoiler", "bool:plain", false),
        ],
        "InputMediaSticker" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("emoji", "string", false),
        ],
        "InputMediaVenue" => &[
            ("type", "string", true),
            ("latitude", "float", true),
            ("longitude", "float", true),
            ("title", "string", true),
            ("address", "string", true),
            ("foursquare_id", "string", false),
            ("foursquare_type", "string", false),
            ("google_place_id", "string", false),
            ("google_place_type", "string", false),
        ],
        "InputMediaVideo" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("thumbnail", "string", false),
            ("cover", "string", false),
            ("start_timestamp", "int", false),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("show_caption_above_media", "bool:plain", false),
            ("width", "int", false),
            ("height", "int", false),
            ("duration", "int", false),
            ("supports_streaming", "bool:plain", false),
            ("has_spoiler", "bool:plain", false),
        ],
        "InputMediaVoiceNote" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("duration", "int", false),
        ],
        _ => return None,
    })
}

fn validate(contract: &Contract, profile: &InputMediaProfile) -> Result<(), String> {
    super::check_docs_fingerprint("input_media", &docs_parts(profile), INPUT_MEDIA_DOCS_SHA256)?;
    use std::collections::BTreeSet;
    // file_order: no duplicates, exactly the profile types, and
    // exactly the contract's InputMedia* struct objects.
    let file_set: BTreeSet<&str> = profile.file_order.iter().map(|s| s.as_str()).collect();
    if file_set.len() != profile.file_order.len() {
        return Err("input media profile: duplicate names in file_order".into());
    }
    if profile.types.len() != profile.file_order.len() {
        return Err(format!(
            "input media profile: {} types but file_order has {}",
            profile.types.len(),
            profile.file_order.len()
        ));
    }
    let contract_types: BTreeSet<&str> = contract
        .objects
        .iter()
        .filter(|o| {
            o.name.starts_with("InputMedia")
                && o.name != "InputMedia"
                && matches!(o.kind, ObjectKind::Struct(_))
        })
        .map(|o| o.name.as_str())
        .collect();
    // Every profile type must exist in the contract; contract
    // InputMedia* structs absent from teloxide's file (e.g.
    // InputMediaVoiceNote) are inventory-classified unsupported
    // objects, not profile gaps — completeness is enforced
    // against the enum variants below instead.
    if !file_set.is_subset(&contract_types) {
        let extra: Vec<&&str> = file_set.difference(&contract_types).collect();
        return Err(format!(
            "input media profile: file_order entries not in contract InputMedia* structs: {extra:?}"
        ));
    }
    // enum cross-validation
    let variant_names: BTreeSet<&str> = profile
        .enum_variants
        .iter()
        .map(|v| v.variant.as_str())
        .collect();
    if variant_names.len() != profile.enum_variants.len() {
        return Err("input media profile: duplicate enum variants".into());
    }
    for v in &profile.enum_variants {
        let entry = profile.types.get(&v.type_name).ok_or_else(|| {
            format!(
                "enum variant {} type {} not in profile",
                v.variant, v.type_name
            )
        })?;
        if !entry.fields.contains_key("media") {
            return Err(format!(
                "enum variant {} ({}): no media field (From/slot logic assumes it)",
                v.variant, v.type_name
            ));
        }
        if !file_set.contains(v.type_name.as_str()) {
            return Err(format!(
                "enum variant {} type {} not in file_order",
                v.variant, v.type_name
            ));
        }
        if let Some((_, pin_type, _)) = INPUT_MEDIA_ENUM_VARIANT_PINS
            .iter()
            .find(|(var, _, _)| *var == v.variant)
        {
            if *pin_type != v.type_name {
                return Err(format!(
                    "enum variant {}: type {} != pinned {pin_type}",
                    v.variant, v.type_name
                ));
            }
        }
    }
    for (label, order) in [
        ("from_arm_order", &profile.from_arm_order),
        ("files_match_order", &profile.files_match_order),
    ] {
        if !is_permutation(order, &variant_names) {
            return Err(format!(
                "input media profile: {label} {order:?} is not a permutation of enum variants {variant_names:?}"
            ));
        }
    }
    for (label, map) in [
        ("enum_file_fields", &profile.enum_file_fields),
        ("enum_file_fields_move", &profile.enum_file_fields_move),
    ] {
        let keys: BTreeSet<&str> = map.keys().map(|s| s.as_str()).collect();
        if keys != variant_names {
            return Err(format!(
                "input media profile: {label} keys {keys:?} != enum variants {variant_names:?}"
            ));
        }
        for (var, fields) in map {
            let v = profile
                .enum_variants
                .iter()
                .find(|x| &x.variant == var)
                .unwrap();
            let entry = &profile.types[&v.type_name];
            for f in fields {
                if !entry.fields.contains_key(f) {
                    return Err(format!(
                        "{label}[{var}]: {f} is not a field of {}",
                        v.type_name
                    ));
                }
            }
            if fields.is_empty() {
                return Err(format!("{label}[{var}]: empty file field list"));
            }
        }
    }
    let fl_dup: BTreeSet<&str> = profile.file_like_order.iter().map(|s| s.as_str()).collect();
    if fl_dup.len() != profile.file_like_order.len() {
        return Err("input media profile: duplicate names in file_like_order".into());
    }

    for name in &profile.file_order {
        let entry = profile
            .types
            .get(name)
            .ok_or_else(|| format!("input media profile: {name} in file_order but no entry"))?;
        if entry.kind != "wire" && entry.kind != "plain" {
            return Err(format!(
                "{name}: unknown kind {:?} (expected wire/plain)",
                entry.kind
            ));
        }
        let obj = contract
            .objects
            .iter()
            .find(|o| &o.name == name)
            .ok_or_else(|| format!("contract has no object {name}"))?;
        let ObjectKind::Struct(fields) = &obj.kind else {
            return Err(format!("{name} is not a struct object in the contract"));
        };
        // Discriminator literal value must match the contract
        // tagged union (InputMedia) entry for this member.
        if fields.iter().any(|f| {
            f.name == "type"
                && matches!(
                    &f.ty,
                    crate::contract::Ty::Str {
                        const_value: Some(_),
                        ..
                    }
                )
        }) {
            super::pin_discriminator_literal(contract, name, "type")?;
        }
        if let Some(spec) = input_media_member_spec(name) {
            super::pin_field_kinds(name, fields, spec)?;
        }
        if fields.iter().any(|f| f.name == "caption") {
            super::pin_string_len(name, fields, "caption", Some(0), Some(1024))?;
        }
        // Only a const-string discriminator field named `type` is
        // omitted (teloxide member structs under the tagged enum).
        let contract_fields: Vec<&str> = fields
            .iter()
            .filter(|f| {
                !(f.name == "type"
                    && matches!(
                        &f.ty,
                        crate::contract::Ty::Str {
                            const_value: Some(_),
                            ..
                        }
                    ))
            })
            .map(|f| f.name.as_str())
            .collect();
        let contract_set: BTreeSet<&str> = contract_fields.iter().copied().collect();
        let profile_fields: BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
        if profile_fields != contract_set {
            return Err(format!(
                "{name}: profile fields {profile_fields:?} != contract fields {contract_set:?}"
            ));
        }
        if !is_permutation(&entry.field_order, &contract_set) {
            return Err(format!(
                "{name}: field_order {:?} is not a permutation of contract fields {contract_set:?}",
                entry.field_order
            ));
        }
        if entry.kind == "wire" && entry.wire_name.is_none() {
            return Err(format!("{name}: wire kind without wire_name"));
        }
        for (fname, f) in &entry.fields {
            if entry.kind == "wire" && f.wire_type.is_none() {
                return Err(format!("{name}.{fname}: wire field without wire_type"));
            }
            super::check_profile_ty(name, fname, &f.ty, INPUT_MEDIA_TY_PINS)?;
            if let Some(wt) = &f.wire_type {
                super::check_profile_ty(name, fname, wt, INPUT_MEDIA_WIRE_TY_PINS)?;
            }
        }
        // setters
        let setter_set: BTreeSet<&str> = entry.setters.keys().map(|s| s.as_str()).collect();
        if !is_permutation(&entry.setter_order, &setter_set) && !entry.setter_order.is_empty() {
            return Err(format!(
                "{name}: setter_order {:?} is not a permutation of setters {setter_set:?}",
                entry.setter_order
            ));
        }
        if entry.setter_order.is_empty() && !entry.setters.is_empty() {
            return Err(format!("{name}: setters captured without setter_order"));
        }
        for (sname, st) in &entry.setters {
            if let Some((_, _, pin_pt, pin_gen, pin_where)) = INPUT_MEDIA_SETTER_PINS
                .iter()
                .find(|(t, s, _, _, _)| *t == name.as_str() && *s == sname.as_str())
            {
                if st.param_type != *pin_pt
                    || st.generics.as_deref().unwrap_or("") != *pin_gen
                    || st.where_clause.as_deref().unwrap_or("") != *pin_where
                {
                    return Err(format!(
                        "{name}.{sname}: setter (param_type={}, generics={}, where_clause={}) != pinned ({pin_pt},{pin_gen},{pin_where})",
                        st.param_type,
                        st.generics.as_deref().unwrap_or(""),
                        st.where_clause.as_deref().unwrap_or("")
                    ));
                }
            }
            if let Some((_, _, pin_pn, pin_cf, pin_mu, pin_np)) = INPUT_MEDIA_SETTER_FLAG_PINS
                .iter()
                .find(|(t, s, _, _, _, _)| *t == name.as_str() && *s == sname.as_str())
            {
                let b = |v: bool| if v { "true" } else { "false" };
                if st.param_name != *pin_pn
                    || b(st.const_fn) != *pin_cf
                    || b(st.must_use) != *pin_mu
                    || b(st.no_param) != *pin_np
                {
                    return Err(format!(
                        "{name}.{sname}: setter flags (param_name={}, const_fn={}, must_use={}, no_param={}) != pinned ({pin_pn},{pin_cf},{pin_mu},{pin_np}) (semantic precondition)",
                        st.param_name,
                        b(st.const_fn),
                        b(st.must_use),
                        b(st.no_param)
                    ));
                }
            }
            if let Some((_, _, pin_ser)) = INPUT_MEDIA_SETTER_ASSIGN_PINS
                .iter()
                .find(|(t, s, _)| *t == name.as_str() && *s == sname.as_str())
            {
                let assigns_ser = st
                    .assigns
                    .iter()
                    .map(|a| format!("{}={}", a.field, a.expr))
                    .collect::<Vec<_>>()
                    .join(";");
                let ser = format!(
                    "{assigns_ser};legacy={}|{}",
                    st.assign_field.as_deref().unwrap_or(""),
                    st.assign_expr.as_deref().unwrap_or("")
                );
                if ser != *pin_ser {
                    return Err(format!(
                        "{name}.{sname}: setter assigns {ser} != pinned {pin_ser} (semantic precondition)"
                    ));
                }
            }
            let assigns: Vec<&AssignEntry> = if !st.assigns.is_empty() {
                st.assigns.iter().collect()
            } else if st.assign_field.is_some() && st.assign_expr.is_some() {
                // legacy single-assign form: synthesise via fields below
                Vec::new()
            } else {
                Vec::new()
            };
            let check_field = |f: &str| -> Result<(), String> {
                if entry.fields.contains_key(f) {
                    Ok(())
                } else {
                    Err(format!("{name}.{sname}: assign to unknown field {f}"))
                }
            };
            if !assigns.is_empty() {
                for a in &assigns {
                    check_field(&a.field)?;
                }
            } else if let (Some(f), Some(_)) = (&st.assign_field, &st.assign_expr) {
                check_field(f)?;
            } else {
                return Err(format!(
                    "{name}.{sname}: setter without captured assignment in profile \
                     (non-setter pub fns are not generatable)"
                ));
            }
        }
        // new()
        if let Some(params) = &entry.new_params {
            let param_set: BTreeSet<&str> = params.iter().map(|s| s.as_str()).collect();
            if param_set.len() != params.len() {
                return Err(format!("{name}: duplicate new params"));
            }
            for p in params {
                if !entry.fields.contains_key(p) {
                    return Err(format!("{name}: new param {p} is not a profile field"));
                }
                if !entry.new_param_types.contains_key(p) {
                    return Err(format!("{name}: new param {p} without captured param type"));
                }
                super::check_profile_ty(
                    name,
                    p,
                    &entry.new_param_types[p],
                    INPUT_MEDIA_NEW_TY_PINS,
                )?;
            }
            let inits = entry
                .new_init
                .as_ref()
                .ok_or_else(|| format!("{name}: new() without captured new_init"))?;
            let init_fields: Vec<String> = inits.iter().map(|e| e.field.clone()).collect();
            if !is_permutation(&init_fields, &contract_set) {
                return Err(format!(
                    "{name}: new_init fields {init_fields:?} are not a permutation of the struct fields"
                ));
            }
            for e in inits {
                if e.expr.is_none() && !param_set.contains(e.field.as_str()) {
                    return Err(format!(
                        "{name}: shorthand new_init entry {} is not a new() parameter",
                        e.field
                    ));
                }
            }
        }
        // file fields
        for (label, list) in [
            ("file_fields", &entry.file_fields),
            ("file_fields_move", &entry.file_fields_move),
        ] {
            if let Some(list) = list {
                for f in list {
                    if !entry.fields.contains_key(f) {
                        return Err(format!("{name}.{label}: {f} is not a profile field"));
                    }
                }
            }
        }
        if entry.file_fields.is_some() != entry.file_fields_move.is_some() {
            return Err(format!(
                "{name}: file_fields and file_fields_move must both be present (captured separately)"
            ));
        }
    }
    for tn in &profile.file_like_order {
        if !profile.types.contains_key(tn) {
            return Err(format!("file_like_order entry {tn} has no profile entry"));
        }
        let e = &profile.types[tn];
        if e.file_fields.is_none() {
            return Err(format!("{tn}: in file_like_order but without file_fields"));
        }
    }
    Ok(())
}

fn file_like_impl(type_name: &str, copy_fields: &[String], move_fields: &[String]) -> String {
    let mut s = format!("impl InputFileLike for {type_name} {{\n");
    s.push_str(
        "    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n",
    );
    for f in copy_fields {
        s.push_str(&format!(
            "        self.{f}.copy_into(only_attachments, into);\n"
        ));
    }
    s.push_str("    }\n\n");
    s.push_str(
        "    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n",
    );
    for f in move_fields {
        s.push_str(&format!(
            "        self.{f}.move_into(only_attachments, into);\n"
        ));
    }
    s.push_str("    }\n}\n");
    s
}

pub fn generate_input_media_file(
    contract: &Contract,
    profile: &InputMediaProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_input_media_file_revision(contract, profile, rustfmt, rustfmt_toml, false)
}

pub fn generate_current_input_media_file(
    contract: &Contract,
    profile: &InputMediaProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    if profile.enum_file_fields != profile.enum_file_fields_move
        || profile
            .types
            .values()
            .any(|entry| entry.file_fields != entry.file_fields_move)
    {
        return Err("InputMedia: immutable/mutable attachment slot profiles differ".into());
    }
    generate_input_media_file_revision(contract, profile, rustfmt, rustfmt_toml, true)
}

fn generate_input_media_file_revision(
    contract: &Contract,
    profile: &InputMediaProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    typed_leaves: bool,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    out.push_str("use serde::{Deserialize, Serialize};\n\n");
    // crate::types imports: every capitalised identifier used in a
    // profile field type (plus the always-needed InputFileLike),
    // sorted — matches teloxide's import list for this file.
    {
        let mut names: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        names.insert("InputFile");
        names.insert("InputFileLike");
        for entry in profile.types.values() {
            for f in entry.fields.values() {
                let mut cur = String::new();
                for ch in f.ty.chars().chain(std::iter::once(' ')) {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        cur.push(ch);
                    } else {
                        if cur.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                            && cur.len() > 1
                            && !matches!(
                                cur.as_str(),
                                "Option" | "String" | "Vec" | "Box" | "Result" | "bool" | "Self"
                            )
                        {
                            names.insert(Box::leak(cur.clone().into_boxed_str()));
                        }
                        cur.clear();
                    }
                }
            }
        }
        let list: Vec<&str> = names.iter().copied().collect();
        out.push_str(&format!("use crate::types::{{{}}};\n\n", list.join(", ")));
    }
    out.push_str(WIRE_HELPERS);

    // ---- enum ----
    doc_lines(
        &mut out,
        "",
        profile.enum_doc.as_ref(),
        profile.enum_official_link.as_ref(),
    );
    out.push_str("#[derive(Clone, Debug, PartialEq, Serialize)]\n");
    out.push_str("#[cfg_attr(test, derive(schemars::JsonSchema))]\n");
    out.push_str("#[serde(tag = \"type\")]\n");
    out.push_str("#[serde(rename_all = \"snake_case\")]\n");
    out.push_str("pub enum InputMedia {\n");
    for v in &profile.enum_variants {
        out.push_str(&format!("    {}({}),\n", v.variant, v.type_name));
    }
    out.push_str("}\n\n");

    // ---- enum InputFileLike ----
    out.push_str("impl InputFileLike for InputMedia {\n");
    if typed_leaves {
        out.push_str(
            r#"    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        self.files().for_each(visit);
        true
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        self.files_mut().for_each(visit);
    }
"#,
        );
    } else {
        for mode in ["copy_into", "move_into"] {
            let sig = if mode == "copy_into" {
                "fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile))"
            } else {
                "fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile))"
            };
            let field_map = if mode == "copy_into" {
                &profile.enum_file_fields
            } else {
                &profile.enum_file_fields_move
            };
            out.push_str(&format!("    {sig} {{\n        match self {{\n"));
            for v in &profile.enum_variants {
                let fields = field_map
                    .get(&v.variant)
                    .ok_or_else(|| format!("no file fields for variant {} in {mode}", v.variant))?;
                if fields.len() == 1 && fields[0] == "media" {
                    out.push_str(&format!(
                        "            Self::{} (media) => media.{mode}(only_attachments, into),\n",
                        v.variant
                    ));
                } else {
                    out.push_str(&format!("            Self::{}(media) => {{\n", v.variant));
                    for f in fields {
                        out.push_str(&format!(
                            "                media.{f}.{mode}(only_attachments, into);\n"
                        ));
                    }
                    out.push_str("            }\n");
                }
            }
            out.push_str("        }\n    }\n\n");
        }
    }
    out.push_str("}\n\n");

    // ---- member InputFileLike impls ----
    if typed_leaves {
        out.push_str(
            r#"macro_rules! file_fields {
    ($media:ty: $($field:ident),+) => {
        impl InputFileLike for $media {
            fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
                self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
            }

            fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
                self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
            }

            fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
                true $(&& self.$field.visit_file_refs(visit))+
            }

            fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
                $(self.$field.visit_files_mut(visit);)+
            }
        }
    };
}

"#,
        );
        for type_name in &profile.file_like_order {
            let entry = profile
                .types
                .get(type_name)
                .ok_or_else(|| format!("file_like_order entry {type_name} has no profile entry"))?;
            let fields = entry
                .file_fields
                .as_ref()
                .ok_or_else(|| format!("{type_name}: InputFileLike without file_fields"))?;
            out.push_str(&format!(
                "file_fields!({type_name}: {});
",
                fields.join(", ")
            ));
        }
        out.push('\n');
    } else {
        for type_name in &profile.file_like_order {
            let entry = profile
                .types
                .get(type_name)
                .ok_or_else(|| format!("file_like_order entry {type_name} has no profile entry"))?;
            let fields = entry
                .file_fields
                .as_ref()
                .ok_or_else(|| format!("{type_name}: InputFileLike without file_fields"))?;
            let move_fields = entry
                .file_fields_move
                .as_ref()
                .ok_or_else(|| format!("{type_name}: InputFileLike without file_fields_move"))?;
            out.push_str(&file_like_impl(type_name, fields, move_fields));
            out.push('\n');
        }
    }

    // ---- types in file order ----
    for name in &profile.file_order {
        let entry = &profile.types[name];
        if entry.kind == "wire" {
            out.push_str("input_media_wire! {\n");
            doc_lines(
                &mut out,
                "    ",
                entry.struct_doc.as_ref(),
                entry.official_link.as_ref(),
            );
            for a in &entry.struct_attrs {
                out.push_str(&format!("    {a}\n"));
            }
            out.push_str(&format!(
                "    pub struct {name} => {} {{\n",
                entry.wire_name.as_deref().unwrap_or_default()
            ));
            for (i, fname) in entry.field_order.iter().enumerate() {
                let f = &entry.fields[fname];
                if i > 0 && f.blank_before {
                    out.push('\n');
                }
                if let Some(comments) = &f.leading_comments {
                    for c in comments.lines() {
                        out.push_str(&format!("        // {c}\n"));
                    }
                }
                doc_lines(&mut out, "        ", f.doc.as_ref(), None);
                for a in &f.attrs {
                    out.push_str(&format!("        {a}\n"));
                }
                if let Some(tc) = &f.trailing_comment {
                    out.push_str(&format!(
                        "        pub {fname}: {} => {}, // {tc}\n",
                        f.ty,
                        f.wire_type.as_deref().unwrap_or_default()
                    ));
                } else {
                    out.push_str(&format!(
                        "        pub {fname}: {} => {},\n",
                        f.ty,
                        f.wire_type.as_deref().unwrap_or_default()
                    ));
                }
            }
            out.push_str("    }\n}\n");
        } else {
            doc_lines(
                &mut out,
                "",
                entry.struct_doc.as_ref(),
                entry.official_link.as_ref(),
            );
            for a in &entry.struct_attrs {
                out.push_str(&format!("{a}\n"));
            }
            out.push_str(&format!("pub struct {name} {{\n"));
            for (i, fname) in entry.field_order.iter().enumerate() {
                let f = &entry.fields[fname];
                // Blank-line separation is captured per field
                // (blank_before), not inferred from docs.
                if i > 0 && f.blank_before {
                    out.push('\n');
                }
                if let Some(comments) = &f.leading_comments {
                    for c in comments.lines() {
                        out.push_str(&format!("    // {c}\n"));
                    }
                }
                doc_lines(&mut out, "    ", f.doc.as_ref(), None);
                for a in &f.attrs {
                    out.push_str(&format!("    {a}\n"));
                }
                if let Some(tc) = &f.trailing_comment {
                    out.push_str(&format!("    pub {fname}: {}, // {tc}\n", f.ty));
                } else {
                    out.push_str(&format!("    pub {fname}: {},\n", f.ty));
                }
            }
            out.push_str("}\n");
        }

        // impl block (new + setters) when the profile captured one
        let has_new = entry.new_params.is_some();
        let has_setters = !entry.setter_order.is_empty();
        if has_new || has_setters {
            out.push('\n');
            out.push_str(&format!("impl {name} {{\n"));
            if has_new {
                let const_kw = if entry.new_const.unwrap_or(false) {
                    "const "
                } else {
                    ""
                };
                let mut params: Vec<String> = Vec::new();
                for p in entry.new_params.as_ref().unwrap() {
                    let pty = entry.new_param_types.get(p).ok_or_else(|| {
                        format!("{name}: new param {p} without captured param type")
                    })?;
                    params.push(format!("{p}: {pty}"));
                }
                out.push_str(&format!(
                    "    pub {const_kw}fn new({}) -> Self {{\n        Self {{\n",
                    params.join(", ")
                ));
                // validate() guarantees new_init is present and a
                // permutation when new_params is present.
                let inits = entry
                    .new_init
                    .as_ref()
                    .ok_or_else(|| format!("{name}: new() without captured new_init"))?;
                for e in inits {
                    match &e.expr {
                        Some(expr) => out.push_str(&format!("            {}: {expr},\n", e.field)),
                        None => out.push_str(&format!("            {},\n", e.field)),
                    }
                }
                out.push_str("        }\n    }\n");
            }
            for sname in &entry.setter_order {
                let st = entry.setters.get(sname).ok_or_else(|| {
                    format!("{name}.{sname}: in setter_order but no setter entry")
                })?;
                out.push('\n');
                doc_lines(&mut out, "    ", st.doc.as_ref(), None);
                if st.must_use {
                    out.push_str("    #[must_use]\n");
                }
                let const_kw = if st.const_fn { "const " } else { "" };
                let generics = match &st.generics {
                    Some(g) => format!("<{g}>"),
                    None => String::new(),
                };
                // Body assignments: captured list, else legacy single.
                let mut body = String::new();
                if !st.assigns.is_empty() {
                    for a in &st.assigns {
                        body.push_str(&format!("        self.{} = {};\n", a.field, a.expr));
                    }
                } else {
                    let af = st.assign_field.as_deref().ok_or_else(|| {
                        format!("{name}.{sname}: setter without captured assignment in profile")
                    })?;
                    let ae = st.assign_expr.as_deref().ok_or_else(|| {
                        format!("{name}.{sname}: setter without captured assignment in profile")
                    })?;
                    body.push_str(&format!("        self.{af} = {ae};\n"));
                }
                let where_part = match &st.where_clause {
                    Some(w) => format!("\n    where\n        {w},"),
                    None => String::new(),
                };
                if st.no_param {
                    out.push_str(&format!(
                        "    pub {const_kw}fn {sname}{generics}(mut self) -> Self{where_part} {{\n{body}        self\n    }}\n"
                    ));
                } else if st.where_clause.is_some() {
                    out.push_str(&format!(
                        "    pub {const_kw}fn {sname}{generics}(mut self, {}: {}) -> Self{where_part} {{\n{body}        self\n    }}\n",
                        st.param_name, st.param_type
                    ));
                } else {
                    out.push_str(&format!(
                        "    pub {const_kw}fn {sname}{generics}(mut self, {}: {}) -> Self {{\n{body}        self\n    }}\n",
                        st.param_name, st.param_type
                    ));
                }
            }
            out.push_str("}\n");
        }
        out.push('\n');
    }

    // ---- From<InputMedia> for InputFile ----
    out.push_str("impl From<InputMedia> for InputFile {\n    fn from(media: InputMedia) -> InputFile {\n        match media {\n");
    let arm_types: Vec<&EnumVariant> = profile
        .from_arm_order
        .iter()
        .map(|var| {
            profile
                .enum_variants
                .iter()
                .find(|v| &v.variant == var)
                .ok_or_else(|| format!("from_arm_order variant {var} unknown"))
        })
        .collect::<Result<_, _>>()?;
    for (i, v) in arm_types.iter().enumerate() {
        let sep = if i == 0 { "" } else { " |" };
        let last = i == arm_types.len() - 1;
        if last {
            out.push_str(&format!(
                "            {sep}InputMedia::{}({} {{ media, .. }}) => media,\n",
                v.variant, v.type_name
            ));
        } else {
            out.push_str(&format!(
                "            {sep}InputMedia::{}({} {{ media, .. }})\n",
                v.variant, v.type_name
            ));
        }
    }
    out.push_str("        }\n    }\n}\n\n");

    // ---- impl InputMedia { files, files_mut } ----
    // Slots come from the captured per-variant file-field lists
    // (copy list for files(), move list for files_mut()); the
    // accessor shape follows the field's captured type. At most
    // three slots (media, thumbnail, cover in teloxide's shape).
    out.push_str("impl InputMedia {\n");
    for (_method, mutable) in [("files", false), ("files_mut", true)] {
        let sig = if mutable {
            "pub(crate) fn files_mut(&mut self)"
        } else {
            "pub(crate) fn files(&self)"
        };
        let field_map = if mutable {
            &profile.enum_file_fields_move
        } else {
            &profile.enum_file_fields
        };
        out.push_str(&format!(
            "    /// Returns an iterator of all {}files in this input media.\n    {sig} -> impl Iterator<Item = {}InputFile> {{\n        let (media, thumbnail, cover) = match self {{\n",
            if mutable { "mutable " } else { "" },
            if mutable { "&mut " } else { "&" }
        ));
        for var in &profile.files_match_order {
            let v = profile
                .enum_variants
                .iter()
                .find(|v| &v.variant == var)
                .ok_or_else(|| format!("files_match_order variant {var} unknown"))?;
            let entry = profile.types.get(&v.type_name).ok_or_else(|| {
                format!("variant {} type {} not in profile", v.variant, v.type_name)
            })?;
            // files() slots traverse the member type's own file
            // fields (its InputFileLike list), NOT the enum's
            // delegation list (single-media variants delegate but
            // files() still enumerates thumbnail/cover). Types
            // without a member impl (LivePhoto) use the enum list.
            let member_fields = if mutable {
                entry.file_fields_move.as_ref()
            } else {
                entry.file_fields.as_ref()
            };
            let enum_fields = field_map
                .get(var)
                .ok_or_else(|| format!("no file fields for variant {var}"))?;
            let fields: &[String] = member_fields.unwrap_or(enum_fields);
            if fields.len() > 3 {
                return Err(format!(
                    "{}: {} file fields — files() slot shape supports at most 3",
                    v.type_name,
                    fields.len()
                ));
            }
            let slot = |idx: usize| -> Result<String, String> {
                match fields.get(idx) {
                    None => Ok("None".to_string()),
                    Some(fname) => {
                        let f = entry.fields.get(fname).ok_or_else(|| {
                            format!("{}: slot field {fname} not in profile", v.type_name)
                        })?;
                        if idx == 0 {
                            if f.ty.starts_with("Option<") {
                                return Err(format!(
                                    "{}: first file field {fname} is Option — files() slot 1 assumes a plain file",
                                    v.type_name
                                ));
                            }
                            Ok(if mutable {
                                format!("&mut media.{fname}")
                            } else {
                                format!("&media.{fname}")
                            })
                        } else if f.ty.starts_with("Option<") {
                            Ok(format!(
                                "media.{fname}.{}",
                                if mutable { "as_mut()" } else { "as_ref()" }
                            ))
                        } else if mutable {
                            Ok(format!("Some(&mut media.{fname})"))
                        } else {
                            Ok(format!("Some(&media.{fname})"))
                        }
                    }
                }
            };
            let (m1, slot2, slot3) = (slot(0)?, slot(1)?, slot(2)?);
            out.push_str(&format!(
                "            Self::{} (media) => ({m1}, {slot2}, {slot3}),\n",
                v.variant
            ));
        }
        out.push_str(
            "        };\n        std::iter::once(media).chain(thumbnail).chain(cover)\n    }\n\n",
        );
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
