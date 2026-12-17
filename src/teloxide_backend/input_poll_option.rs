// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InputPollOption` generation for the teloxide backend (P3):
//! the contract's `text_parse_mode`/`text_entities` alternatives
//! collapse into one flattened `Option<InputPollOptionFormatting>`
//! enum field; `media` is send-only (builder-created options
//! serialize it, but the custom Deserialize rejects any `media`
//! key). Data comes from
//! `tests/fixtures/teloxide-input-poll-option-profile.json`
//! (extracted by `research/p3_extract_input_poll_option.py`);
//! deserializer/rejector/impl bodies are fixed scaffolding with
//! profile-derived names/docs. The handwritten `#[cfg(test)]`
//! module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InputPollOptionProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    pub formatting_enum: FormattingEnumEntry,
    #[serde(default)]
    pub media_setter_doc: String,
    #[serde(default)]
    pub reject_media_message: String,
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
pub struct FormattingEnumEntry {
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
    pub payload: String,
    #[serde(default)]
    pub doc: Option<String>,
}

pub fn parse_input_poll_option_profile(text: &str) -> Result<InputPollOptionProfile, String> {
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

fn validate(contract: &Contract, profile: &InputPollOptionProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("InputPollOption: header_uses must be non-empty".into());
    }
    if profile.reject_media_message.is_empty()
        || profile
            .reject_media_message
            .chars()
            .any(|c| c == '"' || c == '\\')
    {
        return Err("InputPollOption: reject_media_message missing or escapable".into());
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "InputPollOption")
        .ok_or_else(|| "contract has no object InputPollOption".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("InputPollOption is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "InputPollOption",
        cfields,
        &[
            ("text", "string", true),
            ("text_parse_mode", "string", false),
            ("text_entities", "array:ref:MessageEntity", false),
            ("media", "ref:InputPollOptionMedia", false),
        ],
    )?;
    super::pin_string_len("InputPollOption", cfields, "text", Some(1), Some(100))?;
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    let expect_contract: BTreeSet<&str> = ["text", "text_parse_mode", "text_entities", "media"]
        .into_iter()
        .collect();
    if contract_names != expect_contract {
        return Err(format!(
            "InputPollOption: contract fields {contract_names:?} != expected {expect_contract:?}"
        ));
    }
    // Teloxide struct fields: text + formatting + media exactly.
    let profile_fields: BTreeSet<&str> = profile.fields.keys().map(|s| s.as_str()).collect();
    if profile_fields
        != ["text", "formatting", "media"]
            .into_iter()
            .collect::<BTreeSet<_>>()
    {
        return Err(format!(
            "InputPollOption: profile fields {profile_fields:?} != [text, formatting, media]"
        ));
    }
    let order_set: BTreeSet<&str> = profile.field_order.iter().map(|s| s.as_str()).collect();
    if order_set != profile_fields || profile.field_order.len() != 3 {
        return Err("InputPollOption: field_order is not a permutation of profile fields".into());
    }
    let formatting_f = &profile.fields["formatting"];
    if formatting_f.ty != "Option<InputPollOptionFormatting>"
        || formatting_f.attrs != ["#[serde(flatten, skip_serializing_if = \"Option::is_none\")]"]
    {
        return Err(
            "InputPollOption.formatting: must be Option<InputPollOptionFormatting> with flatten+skip attr"
                .into(),
        );
    }
    if profile.fields["text"].ty != "String"
        || profile.fields["media"].ty != "Option<InputPollOptionMedia>"
    {
        return Err(
            "InputPollOption: text/media types pinned (String / Option<InputPollOptionMedia>)"
                .into(),
        );
    }
    if !profile.fields["media"]
        .attrs
        .iter()
        .any(|a| a == "#[serde(skip_serializing_if = \"Option::is_none\")]")
    {
        return Err(
            "InputPollOption.media: missing skip_serializing_if attr (wire-critical)".into(),
        );
    }
    if !profile.struct_attrs.iter().any(|a| a.contains("Serialize")) {
        return Err("InputPollOption: struct_attrs missing Serialize derive".into());
    }
    if !profile
        .formatting_enum
        .attrs
        .iter()
        .any(|a| a.contains("Serialize") && a.contains("Deserialize"))
    {
        return Err(
            "InputPollOptionFormatting: attrs missing Serialize+Deserialize derives".into(),
        );
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "InputPollOption: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // Formatting enum variants <-> contract optional alternatives.
    let variant_snakes: Vec<String> = profile
        .formatting_enum
        .variants
        .iter()
        .map(|v| snake_case(&v.variant))
        .collect();
    if variant_snakes != ["text_parse_mode", "text_entities"] {
        return Err(format!(
            "InputPollOptionFormatting: variant snake names {variant_snakes:?} != contract alternatives"
        ));
    }
    let payload_of = |name: &str| -> Option<&str> {
        profile
            .formatting_enum
            .variants
            .iter()
            .find(|v| v.variant == name)
            .map(|v| v.payload.as_str())
    };
    if payload_of("TextParseMode") != Some("ParseMode")
        || payload_of("TextEntities") != Some("Vec<MessageEntity>")
    {
        return Err(
            "InputPollOptionFormatting: payload types pinned (ParseMode / Vec<MessageEntity>)"
                .into(),
        );
    }
    if !profile
        .formatting_enum
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err(
            "InputPollOptionFormatting: missing rename_all snake_case (wire-critical)".into(),
        );
    }
    Ok(())
}

pub fn generate_input_poll_option_file(
    contract: &Contract,
    profile: &InputPollOptionProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_input_poll_option_file_with_layout(contract, profile, rustfmt, rustfmt_toml, false)
}

pub(super) fn generate_input_poll_option_file_with_layout(
    contract: &Contract,
    profile: &InputPollOptionProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    current_types: bool,
) -> Result<String, String> {
    validate(contract, profile)?;
    let strict_formatting = current_types.then(|| {
        include_str!("input_poll_option_strict_formatting.rs.inc")
            .split_once("// REJECT_MEDIA_FROM_PROFILE\n")
            .expect("strict poll formatting template has a reject-media insertion slot")
    });
    let mut out = String::new();
    for (i, line) in profile.header_uses.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if profile.header_blank_after.contains(&i) {
            out.push('\n');
        }
    }
    out.push('\n');

    // struct
    doc_lines(&mut out, "", &profile.struct_doc);
    if !profile.official_link.is_empty() && !profile.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        out.push_str(&format!(
            "/// [The official docs]({}).\n",
            profile.official_link
        ));
    }
    for a in &profile.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct InputPollOption {\n");
    for (i, fname) in profile.field_order.iter().enumerate() {
        let f = &profile.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    // deserializer helper + rejector + Deserialize impl (fixed scaffolding)
    if let Some((helper, _)) = strict_formatting {
        out.push_str(helper);
    } else {
        out.push_str("#[derive(Deserialize)]\nstruct InputPollOptionDeserializer {\n    text: String,\n\n    #[serde(flatten)]\n    formatting: Option<InputPollOptionFormatting>,\n\n    #[serde(default, deserialize_with = \"reject_media\")]\n    media: (),\n}\n\n");
    }
    out.push_str(&format!(
        "fn reject_media<'de, D>(deserializer: D) -> Result<(), D::Error>\nwhere\n    D: de::Deserializer<'de>,\n{{\n    de::IgnoredAny::deserialize(deserializer)?;\n    Err(de::Error::custom({:?}))\n}}\n\n",
        profile.reject_media_message
    ));
    if let Some((_, deserialize)) = strict_formatting {
        out.push_str(deserialize);
        out.push('\n');
    } else {
        out.push_str("impl<'de> Deserialize<'de> for InputPollOption {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: de::Deserializer<'de>,\n    {\n        let InputPollOptionDeserializer { text, formatting, media: () } =\n            InputPollOptionDeserializer::deserialize(deserializer)?;\n\n        Ok(Self { text, formatting, media: None })\n    }\n}\n\n");
    }

    // formatting enum
    doc_lines(&mut out, "", &profile.formatting_enum.doc);
    for a in &profile.formatting_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum InputPollOptionFormatting {\n");
    for (i, v) in profile.formatting_enum.variants.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!("    {}({}),\n", v.variant, v.payload));
    }
    out.push_str("}\n\n");

    // impl block
    out.push_str("impl InputPollOption {\n");
    out.push_str("    pub fn new<S>(text: S) -> Self\n    where\n        S: Into<String>,\n    {\n        Self { text: text.into(), formatting: None, media: None }\n    }\n\n");
    out.push_str("    pub fn text_parse_mode(self, text_parse_mode: ParseMode) -> Self {\n        Self { formatting: Some(InputPollOptionFormatting::TextParseMode(text_parse_mode)), ..self }\n    }\n\n");
    out.push_str("    pub fn text_entities(self, text_entities: Vec<MessageEntity>) -> Self {\n        Self { formatting: Some(InputPollOptionFormatting::TextEntities(text_entities)), ..self }\n    }\n\n");
    doc_lines(&mut out, "    ", &profile.media_setter_doc);
    out.push_str("    pub fn media(mut self, media: InputPollOptionMedia) -> Self {\n        self.media = Some(media);\n        self\n    }\n}\n\n");

    out.push_str("impl From<String> for InputPollOption {\n    fn from(value: String) -> Self {\n        Self::new(value)\n    }\n}\n\n");
    out.push_str("impl From<&str> for InputPollOption {\n    fn from(value: &str) -> Self {\n        Self::new(value.to_owned())\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
