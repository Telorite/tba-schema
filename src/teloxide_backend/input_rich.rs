// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InputRichMessage` generation for the teloxide backend (P3):
//! the send-side rich message (private blocks/html/markdown
//! source selection), its wire decoder, media content tagged
//! enum (incl. the teloxide-only `InputMediaVoiceNote`), the
//! tagged `InputRichBlock` enum, and all `rich_wire_struct!`
//! block structs. Data comes from
//! `tests/fixtures/teloxide-input-rich-profile.json` (extracted
//! by `research/p3_extract_input_rich.py`); macro definitions and
//! visitor/constructor bodies are fixed scaffolding.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InputRichProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    #[serde(rename = "InputRichMessage")]
    pub rich_message: StructEntry,
    #[serde(rename = "InputRichMessageContent")]
    pub rich_message_content: StructEntry,
    pub query_result_enum: QueryResultEnum,
    pub wire_structs: Vec<WireStructEntry>,
    pub tagged_inputs: Vec<TaggedEntry>,
    #[serde(default)]
    pub impl_docs: BTreeMap<String, BTreeMap<String, String>>,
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

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct QueryResultEnum {
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct WireStructEntry {
    pub name: String,
    pub wire_name: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub fields: BTreeMap<String, WireFieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct WireFieldEntry {
    pub public_type: String,
    pub wire_type: String,
    pub convert: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    /// Verbatim source lines (rustfmt does not format macro bodies).
    #[serde(default)]
    pub raw: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TaggedEntry {
    pub name: String,
    pub wire_name: String,
    #[serde(default)]
    pub doc: String,
    pub variants: Vec<TaggedVariant>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TaggedVariant {
    pub variant: String,
    pub payload: String,
    pub tag: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
}

/// Pinned docs/attrs fingerprint (see `docs_fingerprint` in the parent module).
pub const INPUT_RICH_DOCS_SHA256: &str =
    "cc3c34183486c5ebd1630f7d86a16d814c35d521b417fc804cd1e3400fe47523";

fn docs_parts(profile: &InputRichProfile) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(
        &mut parts,
        "ir:header_uses",
        Some(&profile.header_uses.join("\n")),
        &[],
    );
    super::doc_part(
        &mut parts,
        "ir:header_blank_after",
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
    for (sname, st) in [
        ("InputRichMessage", &profile.rich_message),
        ("InputRichMessageContent", &profile.rich_message_content),
    ] {
        super::doc_part(
            &mut parts,
            &format!("ir:{sname}:struct_doc"),
            Some(&st.struct_doc),
            &st.struct_attrs,
        );
        for (fname, f) in &st.fields {
            super::doc_part(
                &mut parts,
                &format!("ir:{sname}.{fname}"),
                f.doc.as_deref(),
                &f.attrs,
            );
        }
    }
    for w in &profile.wire_structs {
        super::doc_part(
            &mut parts,
            &format!("ir:wire:{}:struct_doc", w.name),
            Some(&w.struct_doc),
            &w.struct_attrs,
        );
        for (fname, f) in &w.fields {
            // wire-field `raw` is emitted verbatim and supersedes
            // the constructed line: include it in the doc component.
            let combined = format!(
                "{}\0{}",
                f.doc.as_deref().unwrap_or(""),
                f.raw.as_deref().unwrap_or("")
            );
            super::doc_part(
                &mut parts,
                &format!("ir:wire:{}.{}", w.name, fname),
                Some(&combined),
                &f.attrs,
            );
        }
    }
    for tg in &profile.tagged_inputs {
        super::doc_part(
            &mut parts,
            &format!("ir:tagged:{}", tg.name),
            Some(&tg.doc),
            &[],
        );
        for v in &tg.variants {
            super::doc_part(
                &mut parts,
                &format!("ir:tagged:{}.{}", tg.name, v.variant),
                v.doc.as_deref(),
                &[],
            );
        }
    }
    for (gname, map) in &profile.impl_docs {
        for (mname, doc) in map {
            super::doc_part(
                &mut parts,
                &format!("ir:impl_doc:{gname}.{mname}"),
                Some(doc),
                &[],
            );
        }
    }
    super::doc_part(
        &mut parts,
        "ir:query_result_enum",
        Some(&profile.query_result_enum.doc),
        &profile.query_result_enum.attrs,
    );
    parts
}

pub fn parse_input_rich_profile(text: &str) -> Result<InputRichProfile, String> {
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

fn contract_fields<'a>(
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
        other => Err(format!("{name}: expected struct, got {other:?}")),
    }
}

/// Typed contract pins per member object (kind + requiredness for
/// every field), generated from the pinned teloxide IR.
/// Pinned wire-struct (public_type, wire_type) pairs, generated from `teloxide-input-rich-profile.json`.
pub const INPUT_RICH_WIRE_TY_PINS: &[(&str, &str, &str, &str)] = &[
    ("InputRichMessageMedia", "id", "String", "String"),
    (
        "InputRichMessageMedia",
        "media",
        "InputRichMessageMediaContent",
        "WireInputRichMessageMediaContent",
    ),
    (
        "InputMediaVoiceNote",
        "caption",
        "Option<String>",
        "Option<String>",
    ),
    (
        "InputMediaVoiceNote",
        "caption_entities",
        "Option<Vec<MessageEntity>>",
        "Option<Vec<MessageEntity>>",
    ),
    (
        "InputMediaVoiceNote",
        "duration",
        "Option<u32>",
        "Option<u32>",
    ),
    (
        "InputMediaVoiceNote",
        "media",
        "InputFile",
        "super::input_media::WireFileReference",
    ),
    (
        "InputMediaVoiceNote",
        "parse_mode",
        "Option<ParseMode>",
        "Option<ParseMode>",
    ),
    ("InputRichBlockParagraph", "text", "RichText", "RichText"),
    ("InputRichBlockFooter", "text", "RichText", "RichText"),
    ("InputRichBlockSectionHeading", "size", "u8", "u8"),
    (
        "InputRichBlockSectionHeading",
        "text",
        "RichText",
        "RichText",
    ),
    (
        "InputRichBlockPreformatted",
        "language",
        "Option<String>",
        "Option<String>",
    ),
    ("InputRichBlockPreformatted", "text", "RichText", "RichText"),
    (
        "InputRichBlockMathematicalExpression",
        "expression",
        "String",
        "String",
    ),
    ("InputRichBlockAnchor", "name", "String", "String"),
    (
        "InputRichBlockList",
        "items",
        "Vec<InputRichBlockListItem>",
        "Vec<WireInputRichBlockListItem>",
    ),
    (
        "InputRichBlockListItem",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockListItem",
        "has_checkbox",
        "Option<bool>",
        "Option<bool>",
    ),
    (
        "InputRichBlockListItem",
        "is_checked",
        "Option<bool>",
        "Option<bool>",
    ),
    (
        "InputRichBlockListItem",
        "type_field",
        "Option<String>",
        "Option<String>",
    ),
    (
        "InputRichBlockListItem",
        "value",
        "Option<i64>",
        "Option<i64>",
    ),
    (
        "InputRichBlockBlockQuotation",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockBlockQuotation",
        "credit",
        "Option<RichText>",
        "Option<RichText>",
    ),
    (
        "InputRichBlockExpandableBlockQuotation",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockExpandableBlockQuotation",
        "credit",
        "Option<RichText>",
        "Option<RichText>",
    ),
    (
        "InputRichBlockPullQuotation",
        "credit",
        "Option<RichText>",
        "Option<RichText>",
    ),
    (
        "InputRichBlockPullQuotation",
        "text",
        "RichText",
        "RichText",
    ),
    (
        "InputRichBlockCollage",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockCollage",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockSlideshow",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockSlideshow",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockTable",
        "caption",
        "Option<RichText>",
        "Option<RichText>",
    ),
    (
        "InputRichBlockTable",
        "cells",
        "Vec<Vec<RichBlockTableCell>>",
        "Vec<Vec<RichBlockTableCell>>",
    ),
    (
        "InputRichBlockTable",
        "is_bordered",
        "Option<bool>",
        "Option<bool>",
    ),
    (
        "InputRichBlockTable",
        "is_compact",
        "Option<bool>",
        "Option<bool>",
    ),
    (
        "InputRichBlockTable",
        "is_striped",
        "Option<bool>",
        "Option<bool>",
    ),
    (
        "InputRichBlockButtons",
        "align",
        "Option<String>",
        "Option<String>",
    ),
    (
        "InputRichBlockButtons",
        "buttons",
        "Vec<RichMessageButton>",
        "Vec<RichMessageButton>",
    ),
    (
        "InputRichBlockDocument",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockDocument",
        "document",
        "InputMediaDocument",
        "super::input_media::WireInputMediaDocument",
    ),
    (
        "InputRichBlockDetails",
        "blocks",
        "Vec<InputRichBlock>",
        "Vec<WireInputRichBlock>",
    ),
    (
        "InputRichBlockDetails",
        "is_open",
        "Option<bool>",
        "Option<bool>",
    ),
    ("InputRichBlockDetails", "summary", "RichText", "RichText"),
    (
        "InputRichBlockMap",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    ("InputRichBlockMap", "height", "Option<u32>", "Option<u32>"),
    ("InputRichBlockMap", "location", "Location", "Location"),
    ("InputRichBlockMap", "width", "Option<u32>", "Option<u32>"),
    ("InputRichBlockMap", "zoom", "Option<u8>", "Option<u8>"),
    (
        "InputRichBlockAnimation",
        "animation",
        "InputMediaAnimation",
        "super::input_media::WireInputMediaAnimation",
    ),
    (
        "InputRichBlockAnimation",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockAudio",
        "audio",
        "InputMediaAudio",
        "super::input_media::WireInputMediaAudio",
    ),
    (
        "InputRichBlockAudio",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockPhoto",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockPhoto",
        "photo",
        "InputMediaPhoto",
        "super::input_media::WireInputMediaPhoto",
    ),
    (
        "InputRichBlockVideo",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockVideo",
        "video",
        "InputMediaVideo",
        "super::input_media::WireInputMediaVideo",
    ),
    (
        "InputRichBlockVoiceNote",
        "caption",
        "Option<RichBlockCaption>",
        "Option<RichBlockCaption>",
    ),
    (
        "InputRichBlockVoiceNote",
        "voice_note",
        "InputMediaVoiceNote",
        "WireInputMediaVoiceNote",
    ),
    ("InputRichBlockThinking", "text", "RichText", "RichText"),
];

/// Pinned main-struct field types (InputRichMessage/Content), generated from `teloxide-input-rich-profile.json`.
pub const INPUT_RICH_MAIN_TY_PINS: &[(&str, &str, &str)] = &[
    ("InputRichMessage", "blocks", "Option<Vec<InputRichBlock>>"),
    ("InputRichMessage", "html", "Option<String>"),
    ("InputRichMessage", "is_rtl", "Option<bool>"),
    ("InputRichMessage", "markdown", "Option<String>"),
    (
        "InputRichMessage",
        "media",
        "Option<Vec<InputRichMessageMedia>>",
    ),
    ("InputRichMessage", "skip_entity_detection", "Option<bool>"),
    (
        "InputRichMessageContent",
        "rich_message",
        "InputRichMessage",
    ),
];

/// Pinned tagged-variant raw lines, generated from `teloxide-input-rich-profile.json` tagged_inputs.
pub const INPUT_RICH_TAGGED_RAW_PINS: &[(&str, &str, &str)] = &[
    (
        "InputRichMessageMediaContent",
        "Animation",
        "        Animation(InputMediaAnimation => super::input_media::WireInputMediaAnimation) => \"animation\",",
    ),
    (
        "InputRichMessageMediaContent",
        "Audio",
        "        Audio(InputMediaAudio => super::input_media::WireInputMediaAudio) => \"audio\",",
    ),
    (
        "InputRichMessageMediaContent",
        "Document",
        "        Document(InputMediaDocument => super::input_media::WireInputMediaDocument) => \"document\",",
    ),
    (
        "InputRichMessageMediaContent",
        "Photo",
        "        Photo(InputMediaPhoto => super::input_media::WireInputMediaPhoto) => \"photo\",",
    ),
    (
        "InputRichMessageMediaContent",
        "Video",
        "        Video(InputMediaVideo => super::input_media::WireInputMediaVideo) => \"video\",",
    ),
    (
        "InputRichMessageMediaContent",
        "VoiceNote",
        "        VoiceNote(InputMediaVoiceNote => WireInputMediaVoiceNote) => \"voice_note\",",
    ),
    (
        "InputRichBlock",
        "Paragraph",
        "        Paragraph(InputRichBlockParagraph => WireInputRichBlockParagraph) => \"paragraph\",",
    ),
    (
        "InputRichBlock",
        "Heading",
        "        Heading(InputRichBlockSectionHeading => WireInputRichBlockSectionHeading) => \"heading\",",
    ),
    (
        "InputRichBlock",
        "Pre",
        "        Pre(InputRichBlockPreformatted => WireInputRichBlockPreformatted) => \"pre\",",
    ),
    (
        "InputRichBlock",
        "Footer",
        "        Footer(InputRichBlockFooter => WireInputRichBlockFooter) => \"footer\",",
    ),
    (
        "InputRichBlock",
        "Divider",
        "        Divider(InputRichBlockDivider => WireInputRichBlockDivider) => \"divider\",",
    ),
    (
        "InputRichBlock",
        "MathematicalExpression",
        "        MathematicalExpression(
            InputRichBlockMathematicalExpression => WireInputRichBlockMathematicalExpression
        ) => \"mathematical_expression\",",
    ),
    (
        "InputRichBlock",
        "Anchor",
        "        Anchor(InputRichBlockAnchor => WireInputRichBlockAnchor) => \"anchor\",",
    ),
    (
        "InputRichBlock",
        "List",
        "        List(InputRichBlockList => WireInputRichBlockList) => \"list\",",
    ),
    (
        "InputRichBlock",
        "Blockquote",
        "        Blockquote(InputRichBlockBlockQuotation => WireInputRichBlockBlockQuotation) => \"blockquote\",",
    ),
    (
        "InputRichBlock",
        "ExpandableBlockquote",
        "        ExpandableBlockquote(
            InputRichBlockExpandableBlockQuotation => WireInputRichBlockExpandableBlockQuotation
        ) => \"expandable_blockquote\",",
    ),
    (
        "InputRichBlock",
        "Pullquote",
        "        Pullquote(InputRichBlockPullQuotation => WireInputRichBlockPullQuotation) => \"pullquote\",",
    ),
    (
        "InputRichBlock",
        "Collage",
        "        Collage(InputRichBlockCollage => WireInputRichBlockCollage) => \"collage\",",
    ),
    (
        "InputRichBlock",
        "Slideshow",
        "        Slideshow(InputRichBlockSlideshow => WireInputRichBlockSlideshow) => \"slideshow\",",
    ),
    (
        "InputRichBlock",
        "Table",
        "        Table(InputRichBlockTable => WireInputRichBlockTable) => \"table\",",
    ),
    (
        "InputRichBlock",
        "Buttons",
        "        Buttons(InputRichBlockButtons => WireInputRichBlockButtons) => \"buttons\",",
    ),
    (
        "InputRichBlock",
        "Document",
        "        Document(InputRichBlockDocument => WireInputRichBlockDocument) => \"document\",",
    ),
    (
        "InputRichBlock",
        "Details",
        "        Details(InputRichBlockDetails => WireInputRichBlockDetails) => \"details\",",
    ),
    (
        "InputRichBlock",
        "Map",
        "        Map(InputRichBlockMap => WireInputRichBlockMap) => \"map\",",
    ),
    (
        "InputRichBlock",
        "Animation",
        "        Animation(InputRichBlockAnimation => WireInputRichBlockAnimation) => \"animation\",",
    ),
    (
        "InputRichBlock",
        "Audio",
        "        Audio(InputRichBlockAudio => WireInputRichBlockAudio) => \"audio\",",
    ),
    (
        "InputRichBlock",
        "Photo",
        "        Photo(InputRichBlockPhoto => WireInputRichBlockPhoto) => \"photo\",",
    ),
    (
        "InputRichBlock",
        "Video",
        "        Video(InputRichBlockVideo => WireInputRichBlockVideo) => \"video\",",
    ),
    (
        "InputRichBlock",
        "VoiceNote",
        "        VoiceNote(InputRichBlockVoiceNote => WireInputRichBlockVoiceNote) => \"voice_note\",",
    ),
    (
        "InputRichBlock",
        "Thinking",
        "        Thinking(InputRichBlockThinking => WireInputRichBlockThinking) => \"thinking\",",
    ),
];

/// Pinned tagged-input wire enum names, generated from `teloxide-input-rich-profile.json`.
pub const INPUT_RICH_TAGGED_WIRE_NAME_PINS: &[(&str, &str)] = &[
    (
        "InputRichMessageMediaContent",
        "WireInputRichMessageMediaContent",
    ),
    ("InputRichBlock", "WireInputRichBlock"),
];

fn input_rich_member_spec(
    type_name: &str,
) -> Option<&'static [(&'static str, &'static str, bool)]> {
    Some(match type_name {
        "InputMediaVoiceNote" => &[
            ("type", "string", true),
            ("media", "string", true),
            ("caption", "string", false),
            ("parse_mode", "string", false),
            ("caption_entities", "array:ref:MessageEntity", false),
            ("duration", "int", false),
        ],
        "InputRichBlockAnchor" => &[("type", "string", true), ("name", "string", true)],
        "InputRichBlockAnimation" => &[
            ("type", "string", true),
            ("animation", "ref:InputMediaAnimation", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockAudio" => &[
            ("type", "string", true),
            ("audio", "ref:InputMediaAudio", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockBlockQuotation" => &[
            ("type", "string", true),
            ("blocks", "array:ref:InputRichBlock", true),
            ("credit", "ref:RichText", false),
        ],
        "InputRichBlockButtons" => &[
            ("type", "string", true),
            ("buttons", "array:ref:RichMessageButton", true),
            ("align", "string", false),
        ],
        "InputRichBlockCollage" => &[
            ("type", "string", true),
            ("blocks", "array:ref:InputRichBlock", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockDetails" => &[
            ("type", "string", true),
            ("summary", "ref:RichText", true),
            ("blocks", "array:ref:InputRichBlock", true),
            ("is_open", "bool:true", false),
        ],
        "InputRichBlockDivider" => &[("type", "string", true)],
        "InputRichBlockDocument" => &[
            ("type", "string", true),
            ("document", "ref:InputMediaDocument", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockExpandableBlockQuotation" => &[
            ("type", "string", true),
            ("blocks", "array:ref:InputRichBlock", true),
            ("credit", "ref:RichText", false),
        ],
        "InputRichBlockFooter" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "InputRichBlockList" => &[
            ("type", "string", true),
            ("items", "array:ref:InputRichBlockListItem", true),
        ],
        "InputRichBlockListItem" => &[
            ("blocks", "array:ref:InputRichBlock", true),
            ("has_checkbox", "bool:true", false),
            ("is_checked", "bool:true", false),
            ("value", "int", false),
            ("type", "string", false),
        ],
        "InputRichBlockMap" => &[
            ("type", "string", true),
            ("location", "ref:Location", true),
            ("zoom", "int", false),
            ("width", "int", false),
            ("height", "int", false),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockMathematicalExpression" => {
            &[("type", "string", true), ("expression", "string", true)]
        }
        "InputRichBlockParagraph" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "InputRichBlockPhoto" => &[
            ("type", "string", true),
            ("photo", "ref:InputMediaPhoto", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockPreformatted" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("language", "string", false),
        ],
        "InputRichBlockPullQuotation" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("credit", "ref:RichText", false),
        ],
        "InputRichBlockSectionHeading" => &[
            ("type", "string", true),
            ("text", "ref:RichText", true),
            ("size", "int", true),
        ],
        "InputRichBlockSlideshow" => &[
            ("type", "string", true),
            ("blocks", "array:ref:InputRichBlock", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockTable" => &[
            ("type", "string", true),
            ("cells", "array:array:ref:RichBlockTableCell", true),
            ("is_bordered", "bool:true", false),
            ("is_striped", "bool:true", false),
            ("is_compact", "bool:true", false),
            ("caption", "ref:RichText", false),
        ],
        "InputRichBlockThinking" => &[("type", "string", true), ("text", "ref:RichText", true)],
        "InputRichBlockVideo" => &[
            ("type", "string", true),
            ("video", "ref:InputMediaVideo", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichBlockVoiceNote" => &[
            ("type", "string", true),
            ("voice_note", "ref:InputMediaVoiceNote", true),
            ("caption", "ref:RichBlockCaption", false),
        ],
        "InputRichMessage" => &[
            ("blocks", "array:ref:InputRichBlock", false),
            ("html", "string", false),
            ("markdown", "string", false),
            ("media", "array:ref:InputRichMessageMedia", false),
            ("is_rtl", "bool:plain", false),
            ("skip_entity_detection", "bool:plain", false),
        ],
        "InputRichMessageMedia" => &[("id", "string", true), ("media", "or", true)],
        "InputRichMessageContent" => &[("rich_message", "ref:InputRichMessage", true)],
        _ => return None,
    })
}

fn check_tagged_raw(tagged_name: &str, v: &TaggedVariant) -> Result<(), String> {
    let pin = INPUT_RICH_TAGGED_RAW_PINS
        .iter()
        .find(|(t, var, _)| *t == tagged_name && *var == v.variant)
        .map(|(_, _, raw)| *raw);
    match (pin, &v.raw) {
        (Some(pin), Some(raw)) if pin == raw => Ok(()),
        (Some(pin), _) => Err(format!(
            "{tagged_name}.{}: raw != pinned {pin:?} (semantic precondition)",
            v.variant
        )),
        (None, Some(_)) => Err(format!(
            "{tagged_name}.{}: unpinned raw variant line (semantic precondition)",
            v.variant
        )),
        (None, None) => Ok(()),
    }
}

fn validate(contract: &Contract, profile: &InputRichProfile) -> Result<(), String> {
    super::check_docs_fingerprint("input_rich", &docs_parts(profile), INPUT_RICH_DOCS_SHA256)?;
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("InputRichMessage: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "InputRichMessage: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // Main struct fields == contract.
    let cfields = contract_fields(contract, "InputRichMessage")?;
    if let Some(spec) = input_rich_member_spec("InputRichMessage") {
        let owned: Vec<crate::contract::Field> = cfields.iter().map(|f| (*f).clone()).collect();
        super::pin_field_kinds("InputRichMessage", &owned, spec)?;
    }
    for (fname, f) in &profile.rich_message.fields {
        super::check_profile_ty("InputRichMessage", fname, &f.ty, INPUT_RICH_MAIN_TY_PINS)?;
    }
    // InputRichMessageContent (emitted wrapper struct).
    {
        let cf = contract_fields(contract, "InputRichMessageContent")?;
        let owned: Vec<crate::contract::Field> = cf.iter().map(|f| (*f).clone()).collect();
        let spec = input_rich_member_spec("InputRichMessageContent")
            .ok_or_else(|| "InputRichMessageContent: missing member spec".to_string())?;
        super::pin_field_kinds("InputRichMessageContent", &owned, spec)?;
        for (fname, f) in &profile.rich_message_content.fields {
            super::check_profile_ty(
                "InputRichMessageContent",
                fname,
                &f.ty,
                INPUT_RICH_MAIN_TY_PINS,
            )?;
        }
        let got: BTreeSet<&str> = profile
            .rich_message_content
            .fields
            .keys()
            .map(|s| s.as_str())
            .collect();
        let want: BTreeSet<&str> = cf.iter().map(|f| f.name.as_str()).collect();
        if got != want {
            return Err(format!(
                "InputRichMessageContent: profile fields {got:?} != contract {want:?}"
            ));
        }
    }
    let want: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    let got: BTreeSet<&str> = profile
        .rich_message
        .fields
        .keys()
        .map(|s| s.as_str())
        .collect();
    if got != want {
        return Err(format!(
            "InputRichMessage: profile fields {got:?} != contract {want:?}"
        ));
    }
    if profile.rich_message.field_order
        != [
            "blocks",
            "html",
            "markdown",
            "media",
            "is_rtl",
            "skip_entity_detection",
        ]
    {
        return Err(format!(
            "InputRichMessage: field order {:?} != pinned shape",
            profile.rich_message.field_order
        ));
    }
    for fname in ["blocks", "html", "markdown"] {
        if profile.rich_message.fields[fname].is_pub {
            return Err(format!(
                "InputRichMessage.{fname}: source field must be private"
            ));
        }
    }
    for fname in ["media", "is_rtl", "skip_entity_detection"] {
        if !profile.rich_message.fields[fname].is_pub {
            return Err(format!("InputRichMessage.{fname}: field must be pub"));
        }
    }
    // Tagged inputs pinned shapes.
    if profile.tagged_inputs.len() != 2 {
        return Err(format!(
            "InputRichMessage: {} tagged inputs != pinned 2",
            profile.tagged_inputs.len()
        ));
    }
    for tg in &profile.tagged_inputs {
        match INPUT_RICH_TAGGED_WIRE_NAME_PINS
            .iter()
            .find(|(n, _)| *n == tg.name)
        {
            Some((_, pin)) if *pin == tg.wire_name => {}
            other => {
                return Err(format!(
                    "{}: wire_name {:?} != pinned {:?} (semantic precondition)",
                    tg.name,
                    tg.wire_name,
                    other.map(|e| e.1)
                ));
            }
        }
    }
    let media_tagged = &profile.tagged_inputs[0];
    let expect_media: [(&str, &str, &str); 6] = [
        (
            "Animation",
            "InputMediaAnimation => super::input_media::WireInputMediaAnimation",
            "animation",
        ),
        (
            "Audio",
            "InputMediaAudio => super::input_media::WireInputMediaAudio",
            "audio",
        ),
        (
            "Document",
            "InputMediaDocument => super::input_media::WireInputMediaDocument",
            "document",
        ),
        (
            "Photo",
            "InputMediaPhoto => super::input_media::WireInputMediaPhoto",
            "photo",
        ),
        (
            "Video",
            "InputMediaVideo => super::input_media::WireInputMediaVideo",
            "video",
        ),
        (
            "VoiceNote",
            "InputMediaVoiceNote => WireInputMediaVoiceNote",
            "voice_note",
        ),
    ];
    if media_tagged.variants.len() != expect_media.len() {
        return Err("InputRichMessageMediaContent: variant count != pinned 6".into());
    }
    for (v, (ev, ep, et)) in media_tagged.variants.iter().zip(expect_media.iter()) {
        if v.variant != *ev || v.payload != *ep || v.tag != *et {
            return Err(format!(
                "InputRichMessageMediaContent variant {}({:?} => {:?}) != pinned {ev}({ep} => {et})",
                v.variant, v.payload, v.tag
            ));
        }
        check_tagged_raw(&media_tagged.name, v)?;
    }
    let block_tagged = &profile.tagged_inputs[1];
    if block_tagged.variants.len() != 24 {
        return Err(format!(
            "InputRichBlock: {} variants != pinned 24",
            block_tagged.variants.len()
        ));
    }
    for v in &block_tagged.variants {
        check_tagged_raw(&block_tagged.name, v)?;
        if v.tag != snake_case(&v.variant) {
            return Err(format!(
                "InputRichBlock.{}: tag {:?} != snake_case variant",
                v.variant, v.tag
            ));
        }
        // Payload public type is a wire struct name (checked below);
        // Heading maps to InputRichBlockSectionHeading (irregular).
        if !v.payload.contains(" => Wire") {
            return Err(format!(
                "InputRichBlock.{}: payload {:?} must be `<Public> => Wire<Public>`",
                v.variant, v.payload
            ));
        }
    }
    // Wire structs: converts vocabulary + identity type equality.
    for w in &profile.wire_structs {
        if let Some(spec) = input_rich_member_spec(&w.name) {
            let cf = contract_fields(contract, &w.name)?;
            let owned: Vec<crate::contract::Field> = cf.iter().map(|f| (*f).clone()).collect();
            super::pin_field_kinds(&w.name, &owned, spec)?;
            // String caption bounds (e.g. InputMediaVoiceNote 0..=1024).
            if cf
                .iter()
                .any(|f| f.name == "caption" && matches!(f.ty, Ty::Str { .. }))
            {
                super::pin_string_len(&w.name, &owned, "caption", Some(0), Some(1024))?;
            }
            if w.name == "InputRichMessageMedia" {
                super::pin_string_len(&w.name, &owned, "id", Some(1), Some(64))?;
                // media Or alternatives pinned exactly (refs).
                let media_f = cf
                    .iter()
                    .find(|f| f.name == "media")
                    .ok_or_else(|| "InputRichMessageMedia.media missing".to_string())?;
                let refs: BTreeSet<&str> = match &media_f.ty {
                    Ty::Or(items) => items
                        .iter()
                        .filter_map(|t| match t {
                            Ty::Ref(n) => Some(n.as_str()),
                            _ => None,
                        })
                        .collect(),
                    other => {
                        return Err(format!(
                            "InputRichMessageMedia.media: expected Or of refs, got {other:?}"
                        ));
                    }
                };
                let n_items = match &media_f.ty {
                    Ty::Or(items) => items.len(),
                    _ => 0,
                };
                if refs.len() != n_items
                    || refs
                        != [
                            "InputMediaAnimation",
                            "InputMediaAudio",
                            "InputMediaDocument",
                            "InputMediaPhoto",
                            "InputMediaVideo",
                            "InputMediaVoiceNote",
                        ]
                        .into_iter()
                        .collect::<BTreeSet<_>>()
                {
                    return Err(format!(
                        "InputRichMessageMedia.media: Or alternatives {refs:?} != pinned InputMedia refs"
                    ));
                }
            }
        }
        for (fname, f) in &w.fields {
            if let Some((_, _, pin_pub, pin_wire)) = INPUT_RICH_WIRE_TY_PINS
                .iter()
                .find(|(n, fl, _, _)| *n == w.name && *fl == *fname)
            {
                if f.public_type != *pin_pub || f.wire_type != *pin_wire {
                    return Err(format!(
                        "{}.{fname}: wire tys ({},{}) != pinned ({pin_pub},{pin_wire}) (semantic precondition)",
                        w.name, f.public_type, f.wire_type
                    ));
                }
            }
        }
        for fname in &w.field_order {
            let f = &w.fields[fname];
            match f.convert.as_str() {
                "rich_identity" => {
                    if f.public_type != f.wire_type {
                        return Err(format!(
                            "{}.{}: rich_identity requires public==wire type",
                            w.name, fname
                        ));
                    }
                }
                "rich_list_items_to_public"
                | "rich_blocks_to_public"
                | "std::convert::Into::into" => {}
                other => return Err(format!("{}.{}: unknown convert {other:?}", w.name, fname)),
            }
        }
        let order_set: BTreeSet<&str> = w.field_order.iter().map(|s| s.as_str()).collect();
        let keys: BTreeSet<&str> = w.fields.keys().map(|s| s.as_str()).collect();
        if keys != order_set || w.field_order.len() != keys.len() {
            return Err(format!("{}: fields keys != field_order set", w.name));
        }
    }
    // InputMediaVoiceNote fields == contract minus type const.
    let vn = profile
        .wire_structs
        .iter()
        .find(|w| w.name == "InputMediaVoiceNote")
        .ok_or_else(|| "InputRichMessage: InputMediaVoiceNote wire struct missing".to_string())?;
    let cfields = contract_fields(contract, "InputMediaVoiceNote")?;
    if cfields.iter().any(|f| is_type_const(f)) {
        // InputMediaVoiceNote is not an element of the pinned IR
        // InputMedia union; its teloxide tag literal is pinned
        // explicitly here.
        super::pin_const_literal(contract, "InputMediaVoiceNote", "type", "voice_note")?;
    }
    let want: BTreeSet<&str> = cfields
        .iter()
        .filter(|f| !is_type_const(f))
        .map(|f| f.name.as_str())
        .collect();
    let got: BTreeSet<&str> = vn.fields.keys().map(|s| s.as_str()).collect();
    if got != want {
        return Err(format!(
            "InputMediaVoiceNote: profile fields {got:?} != contract minus type {want:?}"
        ));
    }
    // Block wire structs present for every tagged block payload.
    for v in &block_tagged.variants {
        let payload_type = v.payload.split("=>").next().unwrap().trim();
        if !profile.wire_structs.iter().any(|w| w.name == payload_type) {
            return Err(format!(
                "InputRichMessage: wire struct for block payload {payload_type} missing"
            ));
        }
    }
    // Query result enum pinned.
    if profile.query_result_enum.variants != ["Approve", "Decline", "Queue"] {
        return Err(format!(
            "ChatJoinRequestQueryResult: variants {:?} != pinned",
            profile.query_result_enum.variants
        ));
    }
    // Impl docs for InputRichMessage methods.
    let docs = profile
        .impl_docs
        .get("InputRichMessage")
        .ok_or_else(|| "InputRichMessage: impl docs missing".to_string())?;
    for m in [
        "html",
        "markdown",
        "blocks",
        "media",
        "rtl",
        "skip_entity_detection",
        "blocks_ref",
        "html_ref",
        "markdown_ref",
    ] {
        if !docs.contains_key(m) {
            return Err(format!("InputRichMessage.{m}: doc missing in profile"));
        }
    }
    Ok(())
}

const MACRO_WIRE_STRUCT: &str = r#"macro_rules! rich_wire_struct {
    (
        $(#[$meta:meta])*
        pub struct $name:ident => $wire:ident {
            $(
                $(#[$field_meta:meta])*
                pub $field:ident: $public_ty:ty => $wire_ty:ty => $convert:path;
            )*
        }
    ) => {
        $(#[$meta])*
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $public_ty,
            )*
        }

        #[derive(Deserialize)]
        struct $wire {
            $(
                $(#[$field_meta])*
                pub $field: $wire_ty,
            )*
        }

        impl From<$wire> for $name {
            fn from(_wire: $wire) -> Self {
                Self {
                    $($field: $convert(_wire.$field),)*
                }
            }
        }
    };
}

"#;

const MACRO_TAGGED: &str = r#"// A single spelling table drives the public serializer and private wire
// decoder. The fast path selects the payload from a leading `type` field and
// decodes its fields as typed values; later tags use a raw-value fallback.
macro_rules! rich_tagged_input {
    (
        $(#[$meta:meta])*
        pub enum $name:ident => $wire:ident {
            $($(#[$attr:meta])* $variant:ident($payload:ty => $wire_payload:ty) => $tag:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Serialize)]
        #[cfg_attr(test, derive(schemars::JsonSchema))]
        #[serde(tag = "type")]
        pub enum $name {
            $($(#[$attr])* #[serde(rename = $tag)] $variant($payload)),+
        }

        tagged_wire! {
            enum $wire {
                $($(#[$attr])* $variant($wire_payload) => $tag),+
            }
        }

        impl From<$wire> for $name {
            fn from(wire: $wire) -> Self {
                match wire {
                    $($wire::$variant(payload) => Self::$variant(payload.into())),+
                }
            }
        }
    };
}

"#;

fn emit_wire_struct_invocation(out: &mut String, w: &WireStructEntry) {
    out.push_str("rich_wire_struct! {\n");
    if !w.struct_doc.is_empty() {
        doc_lines(out, "    ", &w.struct_doc);
    }
    for a in &w.struct_attrs {
        out.push_str(&format!("    {a}\n"));
    }
    let header = format!("    pub struct {} => {} {{", w.name, w.wire_name);
    if w.field_order.is_empty() {
        out.push_str(&format!(
            "    pub struct {} => {} {{}}\n",
            w.name, w.wire_name
        ));
    } else if header.len() > 100 {
        out.push_str(&format!(
            "    pub struct {}\n        => {} {{\n",
            w.name, w.wire_name
        ));
    } else {
        out.push_str(&header);
        out.push('\n');
    }
    for fname in &w.field_order {
        let f = &w.fields[fname];
        if let Some(doc) = &f.doc {
            doc_lines(out, "        ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("        {a}\n"));
        }
        match &f.raw {
            Some(raw) => {
                out.push_str(raw);
                out.push('\n');
            }
            None => out.push_str(&format!(
                "        pub {fname}: {} => {} => {};\n",
                f.public_type, f.wire_type, f.convert
            )),
        }
    }
    if !w.field_order.is_empty() {
        out.push_str("    }\n");
    }
    out.push_str("}\n\n");
}

pub fn generate_input_rich_file(
    contract: &Contract,
    profile: &InputRichProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_input_rich_file_for_layout(contract, profile, rustfmt, rustfmt_toml, false)
}

pub(crate) fn generate_input_rich_file_for_layout(
    contract: &Contract,
    profile: &InputRichProfile,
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
    out.push_str(MACRO_WIRE_STRUCT);
    out.push_str(MACRO_TAGGED);

    // InputRichMessage struct
    let st = &profile.rich_message;
    doc_lines(&mut out, "", &st.struct_doc);
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct InputRichMessage {\n");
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

    // impl InputRichMessage constructors/accessors (fixed body templates)
    let docs = &profile.impl_docs["InputRichMessage"];
    out.push_str("impl InputRichMessage {\n");
    for method in ["html", "markdown", "blocks"] {
        if let Some(doc) = docs.get(method) {
            doc_lines(&mut out, "    ", doc);
        }
        match method {
            "html" => {
                out.push_str("    pub fn html(content: impl Into<String>) -> Self {\n        Self {\n            blocks: None,\n            html: Some(content.into()),\n            markdown: None,\n            media: None,\n            is_rtl: None,\n            skip_entity_detection: None,\n        }\n    }\n\n")
            }
            "markdown" => {
                out.push_str("    pub fn markdown(content: impl Into<String>) -> Self {\n        Self {\n            blocks: None,\n            html: None,\n            markdown: Some(content.into()),\n            media: None,\n            is_rtl: None,\n            skip_entity_detection: None,\n        }\n    }\n\n")
            }
            _ => {
                out.push_str("    pub fn blocks(blocks: impl IntoIterator<Item = InputRichBlock>) -> Self {\n        Self {\n            blocks: Some(blocks.into_iter().collect()),\n            html: None,\n            markdown: None,\n            media: None,\n            is_rtl: None,\n            skip_entity_detection: None,\n        }\n    }\n\n")
            }
        }
    }
    if let Some(doc) = docs.get("media") {
        doc_lines(&mut out, "    ", doc);
    }
    out.push_str("    pub fn media(mut self, media: impl IntoIterator<Item = InputRichMessageMedia>) -> Self {\n        self.media = Some(media.into_iter().collect());\n        self\n    }\n\n");
    if let Some(doc) = docs.get("rtl") {
        doc_lines(&mut out, "    ", doc);
    }
    out.push_str("    pub const fn rtl(mut self, is_rtl: bool) -> Self {\n        self.is_rtl = Some(is_rtl);\n        self\n    }\n\n");
    if let Some(doc) = docs.get("skip_entity_detection") {
        doc_lines(&mut out, "    ", doc);
    }
    out.push_str("    pub const fn skip_entity_detection(mut self, skip: bool) -> Self {\n        self.skip_entity_detection = Some(skip);\n        self\n    }\n\n");
    out.push_str("    fn files(&self) -> impl Iterator<Item = &InputFile> {\n        self.media.iter().flatten().flat_map(InputRichMessageMedia::files)\n    }\n\n");
    out.push_str("    fn files_mut(&mut self) -> impl Iterator<Item = &mut InputFile> {\n        self.media.iter_mut().flatten().flat_map(InputRichMessageMedia::files_mut)\n    }\n\n");
    for (method, field, ret) in [
        ("blocks_ref", "blocks", "Option<&[InputRichBlock]>"),
        ("html_ref", "html", "Option<&str>"),
        ("markdown_ref", "markdown", "Option<&str>"),
    ] {
        if let Some(doc) = docs.get(method) {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!(
            "    pub fn {method}(&self) -> {ret} {{\n        self.{field}.as_deref()\n    }}\n\n"
        ));
    }
    // trim last blank separator then close impl
    if out.ends_with("\n\n") {
        out.pop();
    }
    out.push_str("}\n\n");

    // WireInputRichMessage + visitor + from_wire (fixed scaffolding)
    out.push_str("#[derive(Deserialize)]\nstruct WireInputRichMessage {\n    blocks: Option<Vec<WireInputRichBlock>>,\n    html: Option<String>,\n    markdown: Option<String>,\n    media: Option<Vec<WireInputRichMessageMedia>>,\n    is_rtl: Option<bool>,\n    skip_entity_detection: Option<bool>,\n}\n\n");
    out.push_str("struct WireInputRichMessageObject(WireInputRichMessage);\n\n");
    out.push_str("impl<'de> Deserialize<'de> for WireInputRichMessageObject {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        struct Object;\n\n        impl<'de> de::Visitor<'de> for Object {\n            type Value = WireInputRichMessage;\n\n            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n                formatter.write_str(\"a rich message object\")\n            }\n\n            fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>\n            where\n                A: de::MapAccess<'de>,\n            {\n                WireInputRichMessage::deserialize(de::value::MapAccessDeserializer::new(map))\n            }\n        }\n\n        deserializer.deserialize_map(Object).map(Self)\n    }\n}\n\n");
    out.push_str("impl InputRichMessage {\n    pub(crate) fn from_wire(text: &str) -> serde_json::Result<Self> {\n        super::unique_json_value::validate_unique_json_keys(text)?;\n        let WireInputRichMessageObject(wire) = serde_json::from_str(text)?;\n        Self::from_wire_fields(wire)\n    }\n\n    pub(crate) fn from_buffered_value(value: serde_json::Value) -> serde_json::Result<Self> {\n        let WireInputRichMessageObject(wire) = serde_json::from_value(value)?;\n        Self::from_wire_fields(wire)\n    }\n\n    fn from_wire_fields<E>(wire: WireInputRichMessage) -> Result<Self, E>\n    where\n        E: de::Error,\n    {\n        let mut message = match (wire.blocks, wire.html, wire.markdown) {\n            (Some(blocks), None, None) => {\n                Self::blocks(blocks.into_iter().map(InputRichBlock::from))\n            }\n            (None, Some(html), None) => Self::html(html),\n            (None, None, Some(markdown)) => Self::markdown(markdown),\n            _ => {\n                return Err(de::Error::custom(\"expected exactly one of blocks, html, or markdown\"))\n            }\n        };\n        message.media =\n            wire.media.map(|media| media.into_iter().map(InputRichMessageMedia::from).collect());\n        message.is_rtl = wire.is_rtl;\n        message.skip_entity_detection = wire.skip_entity_detection;\n        Ok(message)\n    }\n}\n\n");
    if current_types {
        out.push_str(
            r#"impl InputFileLike for InputRichMessage {
    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        self.files().for_each(&mut *visit);
        self.blocks.visit_file_refs(visit)
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        self.files_mut().for_each(&mut *visit);
        self.blocks.visit_files_mut(visit);
    }
}
"#,
        );
    } else {
        out.push_str("impl InputFileLike for InputRichMessage {\n    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.files().for_each(|file| file.copy_into(only_attachments, into));\n        self.blocks.copy_into(only_attachments, into);\n    }\n\n    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.files_mut().for_each(|file| file.move_into(only_attachments, into));\n        self.blocks.move_into(only_attachments, into);\n    }\n}\n\n");
    }

    // InputRichMessageMedia wire struct + impl
    let media_ws = profile
        .wire_structs
        .iter()
        .find(|w| w.name == "InputRichMessageMedia")
        .unwrap();
    emit_wire_struct_invocation(&mut out, media_ws);
    out.push_str("impl InputRichMessageMedia {\n    pub fn new(id: impl Into<String>, media: InputRichMessageMediaContent) -> Self {\n        Self { id: id.into(), media }\n    }\n\n    fn files(&self) -> impl Iterator<Item = &InputFile> {\n        self.media.files()\n    }\n\n    fn files_mut(&mut self) -> impl Iterator<Item = &mut InputFile> {\n        self.media.files_mut()\n    }\n}\n\n");

    // MediaContent tagged enum + files impls
    let media_tagged = &profile.tagged_inputs[0];
    out.push_str("rich_tagged_input! {\n");
    doc_lines(&mut out, "    ", &media_tagged.doc);
    out.push_str(&format!(
        "    pub enum {} => {} {{\n",
        media_tagged.name, media_tagged.wire_name
    ));
    for v in &media_tagged.variants {
        match &v.raw {
            Some(raw) => {
                out.push_str(raw);
                out.push('\n');
            }
            None => out.push_str(&format!(
                "        {}({}) => {:?},\n",
                v.variant, v.payload, v.tag
            )),
        }
    }
    out.push_str("    }\n}\n\n");
    out.push_str("impl InputRichMessageMediaContent {\n    fn files(&self) -> impl Iterator<Item = &InputFile> {\n        let (media, thumbnail, cover) = match self {\n");
    // files() arm order in teloxide (differs from enum order).
    let files_order: [&str; 6] = [
        "Photo",
        "Audio",
        "Document",
        "Animation",
        "Video",
        "VoiceNote",
    ];
    for var_name in &files_order {
        let (slot2, slot3) = match *var_name {
            "Video" => ("media.thumbnail.as_ref()", "media.cover.as_ref()"),
            "Audio" | "Document" | "Animation" => ("media.thumbnail.as_ref()", "None"),
            _ => ("None", "None"),
        };
        out.push_str(&format!(
            "            Self::{var_name}(media) => (&media.media, {slot2}, {slot3}),\n"
        ));
    }
    out.push_str(
        "        };\n        std::iter::once(media).chain(thumbnail).chain(cover)\n    }\n\n",
    );
    out.push_str("    fn files_mut(&mut self) -> impl Iterator<Item = &mut InputFile> {\n        let (media, thumbnail, cover) = match self {\n");
    for var_name in &files_order {
        let (slot2, slot3) = match *var_name {
            "Video" => ("media.thumbnail.as_mut()", "media.cover.as_mut()"),
            "Audio" | "Document" | "Animation" => ("media.thumbnail.as_mut()", "None"),
            _ => ("None", "None"),
        };
        if *var_name == "Video" {
            out.push_str(&format!(
                "            Self::Video(media) => {{\n                (&mut media.media, {slot2}, {slot3})\n            }}\n"
            ));
        } else {
            out.push_str(&format!(
                "            Self::{var_name}(media) => (&mut media.media, {slot2}, {slot3}),\n"
            ));
        }
    }
    out.push_str(
        "        };\n        std::iter::once(media).chain(thumbnail).chain(cover)\n    }\n}\n\n",
    );

    // InputMediaVoiceNote wire struct + impl + InputFileLike
    let vn = profile
        .wire_structs
        .iter()
        .find(|w| w.name == "InputMediaVoiceNote")
        .unwrap();
    emit_wire_struct_invocation(&mut out, vn);
    out.push_str("impl InputMediaVoiceNote {\n    pub const fn new(media: InputFile) -> Self {\n        Self { media, caption: None, parse_mode: None, caption_entities: None, duration: None }\n    }\n\n    pub fn caption(mut self, caption: impl Into<String>) -> Self {\n        self.caption = Some(caption.into());\n        self\n    }\n\n    pub const fn parse_mode(mut self, parse_mode: ParseMode) -> Self {\n        self.parse_mode = Some(parse_mode);\n        self\n    }\n\n    pub fn caption_entities(mut self, entities: impl IntoIterator<Item = MessageEntity>) -> Self {\n        self.caption_entities = Some(entities.into_iter().collect());\n        self\n    }\n\n    pub const fn duration(mut self, duration: u32) -> Self {\n        self.duration = Some(duration);\n        self\n    }\n}\n\n");
    if current_types {
        out.push_str(
            r#"impl InputFileLike for InputMediaVoiceNote {
    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        self.media.visit_file_refs(visit)
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        self.media.visit_files_mut(visit);
    }
}
"#,
        );
    } else {
        out.push_str("impl InputFileLike for InputMediaVoiceNote {\n    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.media.copy_into(only_attachments, into);\n    }\n\n    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.media.move_into(only_attachments, into);\n    }\n}\n\n");
    }

    // InputRichBlock tagged enum + InputFileLike
    let block_tagged = &profile.tagged_inputs[1];
    out.push_str("rich_tagged_input! {\n");
    doc_lines(&mut out, "    ", &block_tagged.doc);
    out.push_str(&format!(
        "    pub enum {} => {} {{\n",
        block_tagged.name, block_tagged.wire_name
    ));
    for v in &block_tagged.variants {
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "        ", doc);
        }
        match &v.raw {
            Some(raw) => {
                out.push_str(raw);
                out.push('\n');
            }
            None => out.push_str(&format!(
                "        {}({}) => {:?},\n",
                v.variant, v.payload, v.tag
            )),
        }
    }
    out.push_str("    }\n}\n\n");
    // InputFileLike arms by pinned variant->field delegation table.
    let delegate: [(&str, &str); 12] = [
        ("List", "items"),
        ("Blockquote", "blocks"),
        ("ExpandableBlockquote", "blocks"),
        ("Collage", "blocks"),
        ("Slideshow", "blocks"),
        ("Details", "blocks"),
        ("Document", "document"),
        ("Animation", "animation"),
        ("Audio", "audio"),
        ("Photo", "photo"),
        ("Video", "video"),
        ("VoiceNote", "voice_note"),
    ];
    let empty_variants: [&str; 11] = [
        "Paragraph",
        "Heading",
        "Pre",
        "Footer",
        "Divider",
        "MathematicalExpression",
        "Anchor",
        "Pullquote",
        "Table",
        "Map",
        "Thinking",
    ];
    if current_types {
        out.push_str(
            r#"// Keep the occurrence scan and attachment extraction on the same leaves.
macro_rules! visit_rich_block {
    ($value:expr, $method:ident, $visit:expr, $empty:expr) => {
        match $value {
"#,
        );
        for (variant, field) in &delegate {
            if *variant == "Document" {
                out.push_str(
                    "            Self::Buttons(_) => $empty,
",
                );
            }
            out.push_str(&format!(
                "            Self::{variant}(value) => value.{field}.$method($visit),
"
            ));
        }
        for (i, variant) in empty_variants.iter().enumerate() {
            let sep = if i == 0 { "" } else { "| " };
            out.push_str(&format!("            {sep}Self::{variant}(_)"));
            if i + 1 == empty_variants.len() {
                out.push_str(
                    " => $empty,
",
                );
            } else {
                out.push('\n');
            }
        }
        out.push_str(
            r#"        }
    };
}

impl InputFileLike for InputRichBlock {
    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        visit_rich_block!(self, visit_file_refs, visit, true)
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        visit_rich_block!(self, visit_files_mut, visit, ());
    }
}
"#,
        );
    } else {
        out.push_str("impl InputFileLike for InputRichBlock {\n");
        for mode in ["copy_into", "move_into"] {
            let sig = if mode == "copy_into" {
                "    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        match self {\n"
            } else {
                "    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        match self {\n"
            };
            out.push_str(sig);
            for (variant, field) in &delegate {
                if *variant == "Document" {
                    out.push_str("            Self::Buttons(_) => {}\n");
                }
                out.push_str(&format!(
                    "            Self::{variant}(value) => value.{field}.{mode}(only_attachments, into),\n"
                ));
            }
            for (i, variant) in empty_variants.iter().enumerate() {
                let sep = if i == 0 { "" } else { " | " };
                out.push_str(&format!("            {sep}Self::{variant}(_)"));
                if i + 1 == empty_variants.len() {
                    out.push_str(" => {}\n");
                } else {
                    out.push('\n');
                }
            }
            out.push_str("        }\n    }\n");
            if mode == "copy_into" {
                out.push('\n');
            }
        }
        out.push_str("}\n\n");
    }

    // identity helpers (fixed)
    out.push_str("fn rich_identity<T>(value: T) -> T {\n    value\n}\n\nfn rich_blocks_to_public(blocks: Vec<WireInputRichBlock>) -> Vec<InputRichBlock> {\n    blocks.into_iter().map(InputRichBlock::from).collect()\n}\n\nfn rich_list_items_to_public(\n    items: Vec<WireInputRichBlockListItem>,\n) -> Vec<InputRichBlockListItem> {\n    items.into_iter().map(InputRichBlockListItem::from).collect()\n}\n\n");

    // remaining wire structs in profile order (skip media + voicenote emitted above)
    for w in &profile.wire_structs {
        if matches!(
            w.name.as_str(),
            "InputRichMessageMedia" | "InputMediaVoiceNote"
        ) {
            continue;
        }
        emit_wire_struct_invocation(&mut out, w);
        if w.name == "InputRichBlockListItem" {
            if current_types {
                out.push_str(
                    r#"impl InputFileLike for InputRichBlockListItem {
    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        self.blocks.visit_file_refs(visit)
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        self.blocks.visit_files_mut(visit);
    }
}
"#,
                );
            } else {
                out.push_str("impl InputFileLike for InputRichBlockListItem {\n    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.blocks.copy_into(only_attachments, into);\n    }\n\n    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.blocks.move_into(only_attachments, into);\n    }\n}\n\n");
            }
        }
        if w.name == "InputRichBlockButtons" {
            let bdocs = profile.impl_docs.get("InputRichBlockButtons");
            out.push_str("impl InputRichBlockButtons {\n");
            if let Some(doc) = bdocs.and_then(|d| d.get("new")) {
                doc_lines(&mut out, "    ", doc);
            }
            out.push_str("    pub fn new(buttons: impl IntoIterator<Item = RichMessageButton>) -> Self {\n        Self { buttons: buttons.into_iter().collect(), align: None }\n    }\n\n");
            if let Some(doc) = bdocs.and_then(|d| d.get("align")) {
                doc_lines(&mut out, "    ", doc);
            }
            out.push_str("    #[must_use]\n    pub fn align(mut self, align: impl Into<String>) -> Self {\n        self.align = Some(align.into());\n        self\n    }\n}\n\n");
        }
    }

    // InputRichMessageContent + new + InputFileLike
    let st = &profile.rich_message_content;
    doc_lines(&mut out, "", &st.struct_doc);
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct InputRichMessageContent {\n");
    for fname in &st.field_order {
        let f = &st.fields[fname];
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");
    out.push_str("impl InputRichMessageContent {\n    /// Wraps a rich message as inline-query message content.\n    pub const fn new(rich_message: InputRichMessage) -> Self {\n        Self { rich_message }\n    }\n}\n\n");
    if current_types {
        out.push_str(
            r#"impl InputFileLike for InputRichMessageContent {
    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_file_refs(&mut |file| file.copy_into(only_attachments, into));
    }

    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {
        self.visit_files_mut(&mut |file| file.move_into(only_attachments, into));
    }

    fn visit_file_refs<'a>(&'a self, visit: &mut dyn FnMut(&'a InputFile)) -> bool {
        self.rich_message.visit_file_refs(visit)
    }

    fn visit_files_mut(&mut self, visit: &mut dyn FnMut(&mut InputFile)) {
        self.rich_message.visit_files_mut(visit);
    }
}
"#,
        );
    } else {
        out.push_str("impl InputFileLike for InputRichMessageContent {\n    fn copy_into(&self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.rich_message.copy_into(only_attachments, into);\n    }\n\n    fn move_into(&mut self, only_attachments: bool, into: &mut dyn FnMut(InputFile)) {\n        self.rich_message.move_into(only_attachments, into);\n    }\n}\n\n");
    }

    // ChatJoinRequestQueryResult
    doc_lines(&mut out, "", &profile.query_result_enum.doc);
    for a in &profile.query_result_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum ChatJoinRequestQueryResult {\n");
    for v in &profile.query_result_enum.variants {
        out.push_str(&format!("    {v},\n"));
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
