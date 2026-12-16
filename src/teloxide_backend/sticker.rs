// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `Sticker` family generation for the teloxide backend (P3):
//! Sticker with flattened FileMeta/kind/flags, the tagged
//! StickerKind (struct variants), dataless StickerType,
//! StickerFormatFlags, StickerFormat, Deref, and the five
//! method impl blocks. Data comes from
//! `tests/fixtures/teloxide-sticker-profile.json` (extracted by
//! `research/p3_extract_sticker.py`); method bodies are fixed
//! scaffolding over pinned variant/method lists.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StickerProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub items: Vec<ItemEntry>,
    #[serde(default)]
    pub impl_docs: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub deref_doc: String,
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

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

pub fn parse_sticker_profile(text: &str) -> Result<StickerProfile, String> {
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

fn item<'a>(profile: &'a StickerProfile, name: &str) -> Result<&'a ItemEntry, String> {
    profile
        .items
        .iter()
        .find(|it| it.name == name)
        .ok_or_else(|| format!("sticker profile: item {name} missing"))
}

fn validate(contract: &Contract, profile: &StickerProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("Sticker: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "Sticker: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    if profile.items.len() != 5 {
        return Err(format!(
            "Sticker: expected 5 top-level items, got {}",
            profile.items.len()
        ));
    }
    let st = item(profile, "Sticker")?;
    for (fname, expect_ty) in [
        ("file", "FileMeta"),
        ("kind", "StickerKind"),
        ("flags", "StickerFormatFlags"),
    ] {
        let f = st
            .fields
            .get(fname)
            .ok_or_else(|| format!("Sticker: no {fname} field"))?;
        if f.ty != expect_ty || f.attrs != ["#[serde(flatten)]"] {
            return Err(format!(
                "Sticker.{fname}: must be flattened {expect_ty} (wire-critical)"
            ));
        }
    }
    // Contract: own fields == contract minus meta wires/type/flags/kind fields.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "Sticker")
        .ok_or_else(|| "contract has no object Sticker".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("Sticker is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "Sticker",
        cfields,
        &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("type", "string", true),
            ("width", "int", true),
            ("height", "int", true),
            ("is_animated", "bool:plain", true),
            ("is_video", "bool:plain", true),
            ("thumbnail", "ref:PhotoSize", false),
            ("emoji", "string", false),
            ("set_name", "string", false),
            ("premium_animation", "ref:File", false),
            ("mask_position", "ref:MaskPosition", false),
            ("custom_emoji_id", "string", false),
            ("needs_repainting", "bool:true", false),
            ("file_size", "int", false),
        ],
    )?;
    super::pin_unbounded("Sticker", cfields, &["width", "height", "file_size"])?;
    let omit: BTreeSet<&str> = [
        "file_id",
        "file_unique_id",
        "file_size",
        "type",
        "is_animated",
        "is_video",
        "premium_animation",
        "mask_position",
        "custom_emoji_id",
    ]
    .into_iter()
    .collect();
    // Contract Sticker.type discriminator literal set matches kind variants.
    {
        let type_f = cfields
            .iter()
            .find(|f| f.name == "type")
            .ok_or_else(|| "Sticker.type missing in contract".to_string())?;
        let one_of_ok = match &type_f.ty {
            crate::contract::Ty::Str { one_of, .. } => {
                let set: BTreeSet<&str> = one_of.iter().map(|s| s.as_str()).collect();
                set == ["regular", "mask", "custom_emoji"]
                    .into_iter()
                    .collect::<BTreeSet<_>>()
            }
            _ => false,
        };
        if !one_of_ok {
            return Err(format!(
                "Sticker.type: contract one_of {:?} != [regular, mask, custom_emoji]",
                type_f.ty
            ));
        }
    }
    let want: BTreeSet<&str> = cfields
        .iter()
        .filter(|f| !omit.contains(f.name.as_str()))
        .map(|f| f.name.as_str())
        .collect();
    let own: BTreeSet<&str> = st
        .fields
        .keys()
        .filter(|k| !matches!(k.as_str(), "file" | "kind" | "flags"))
        .map(|s| s.as_str())
        .collect();
    if own != want {
        return Err(format!(
            "Sticker: own fields {own:?} != contract minus meta/type/flags/kind {want:?}"
        ));
    }
    for (fname, expect) in [
        ("width", "u16"),
        ("height", "u16"),
        ("thumbnail", "Option<PhotoSize>"),
        ("emoji", "Option<String>"),
        ("set_name", "Option<String>"),
        ("needs_repainting", "bool"),
    ] {
        if st.fields[fname].ty != expect {
            return Err(format!("Sticker.{fname}: type pinned to {expect}"));
        }
    }
    // Kind variants pinned.
    let kind = item(profile, "StickerKind")?;
    if !kind.attrs.iter().any(|a| a == "#[serde(tag = \"type\")]") {
        return Err("StickerKind: missing tag attr (wire-critical)".into());
    }
    let expect_kind: [(&str, &str, &str); 3] = [
        ("Regular", "premium_animation", "Option<File>"),
        ("Mask", "mask_position", "Option<MaskPosition>"),
        ("CustomEmoji", "custom_emoji_id", "Option<CustomEmojiId>"),
    ];
    if kind.variants.len() != expect_kind.len() {
        return Err("StickerKind: variant count != pinned 3".into());
    }
    for (v, (expect_var, expect_field, expect_ty)) in kind.variants.iter().zip(expect_kind.iter()) {
        if v.variant != *expect_var
            || v.field_order != [*expect_field]
            || v.fields.get(*expect_field).map(|f| f.ty.as_str()) != Some(*expect_ty)
        {
            return Err(format!(
                "StickerKind variant {} != pinned {expect_var} {{{expect_field}: {expect_ty}}}",
                v.variant
            ));
        }
    }
    // StickerType + StickerFormat unit variants pinned.
    for (type_name, expect) in [
        ("StickerType", vec!["Regular", "Mask", "CustomEmoji"]),
        ("StickerFormat", vec!["Static", "Animated", "Video"]),
    ] {
        let e = item(profile, type_name)?;
        let got: Vec<&str> = e.variants.iter().map(|v| v.variant.as_str()).collect();
        if got != expect || e.variants.iter().any(|v| v.payload.is_some()) {
            return Err(format!(
                "{type_name}: variants {got:?} != pinned unit variants {expect:?}"
            ));
        }
    }
    // Wire-critical attrs.
    if !st
        .struct_attrs
        .iter()
        .any(|a| a == "#[serde_with::skip_serializing_none]")
    {
        return Err("Sticker: struct_attrs missing skip_serializing_none".into());
    }
    for type_name in ["StickerKind", "StickerType", "StickerFormat"] {
        let e = item(profile, type_name)?;
        if !e
            .attrs
            .iter()
            .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
        {
            return Err(format!(
                "{type_name}: missing rename_all snake_case (wire-critical)"
            ));
        }
    }
    // Variant-field serde attrs (#257 absence preservation).
    {
        let kind = item(profile, "StickerKind")?;
        let regular = &kind.variants[0].fields["premium_animation"];
        if regular.attrs != ["#[serde(skip_serializing_if = \"Option::is_none\")]"] {
            return Err(format!(
                "StickerKind.Regular.premium_animation: attrs pinned to skip_serializing_if only, got {:?}",
                regular.attrs
            ));
        }
        for (vi, fname) in [(1usize, "mask_position"), (2, "custom_emoji_id")] {
            let f = &kind.variants[vi].fields[fname];
            if f.attrs != ["#[serde(default, skip_serializing_if = \"Option::is_none\")]"] {
                return Err(format!(
                    "StickerKind variant field {fname}: attrs pinned to default+skip_serializing_if, got {:?}",
                    f.attrs
                ));
            }
        }
    }
    if !st.fields["needs_repainting"]
        .attrs
        .iter()
        .any(|a| a.contains("default") && a.contains("Not::not"))
    {
        return Err("Sticker.needs_repainting: missing default+Not::not attrs".into());
    }
    // Flags struct fields.
    let flags = item(profile, "StickerFormatFlags")?;
    for fname in ["is_animated", "is_video"] {
        if !flags.fields[fname]
            .attrs
            .iter()
            .any(|a| a == "#[serde(default)]")
        {
            return Err(format!(
                "StickerFormatFlags.{fname}: missing #[serde(default)]"
            ));
        }
    }
    if flags.field_order != ["is_animated", "is_video"]
        || flags.fields["is_animated"].ty != "bool"
        || flags.fields["is_video"].ty != "bool"
    {
        return Err("StickerFormatFlags: fields pinned (is_animated/is_video bool)".into());
    }
    // Impl method docs present.
    for (type_name, methods) in [
        (
            "Sticker",
            ["format", "is_static", "is_animated", "is_video"].as_slice(),
        ),
        (
            "StickerKind",
            [
                "type_",
                "is_regular",
                "is_mask",
                "is_custom_emoji",
                "premium_animation",
                "mask_position",
                "custom_emoji_id",
            ]
            .as_slice(),
        ),
        (
            "StickerType",
            ["is_regular", "is_mask", "is_custom_emoji"].as_slice(),
        ),
        ("StickerFormatFlags", ["try_format", "format"].as_slice()),
        (
            "StickerFormat",
            ["is_static", "is_animated", "is_video"].as_slice(),
        ),
    ] {
        let docs = profile
            .impl_docs
            .get(type_name)
            .ok_or_else(|| format!("Sticker: impl docs for {type_name} missing"))?;
        for m in methods {
            if !docs.contains_key(*m) {
                return Err(format!("Sticker: {type_name}.{m} doc missing in profile"));
            }
        }
    }
    Ok(())
}

fn emit_struct_fields(out: &mut String, entry: &ItemEntry) {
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
}

fn mdoc(out: &mut String, profile: &StickerProfile, type_name: &str, method: &str) {
    if let Some(doc) = profile.impl_docs.get(type_name).and_then(|d| d.get(method)) {
        doc_lines(out, "    ", doc);
    }
}

pub fn generate_sticker_file(
    contract: &Contract,
    profile: &StickerProfile,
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
                doc_lines(&mut out, "", &entry.struct_doc);
                if !entry.official_link.is_empty()
                    && !entry.struct_doc.contains("[The official docs](")
                {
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
                emit_struct_fields(&mut out, entry);
                out.push_str("}\n\n");
            }
            "enum" => {
                doc_lines(&mut out, "", &entry.doc);
                for a in &entry.attrs {
                    out.push_str(&format!("{a}\n"));
                }
                out.push_str(&format!("pub enum {} {{\n", entry.name));
                for v in entry.variants.iter() {
                    if let Some(doc) = &v.doc {
                        doc_lines(&mut out, "    ", doc);
                    }
                    if !v.field_order.is_empty() {
                        out.push_str(&format!("    {} {{\n", v.variant));
                        for fname in &v.field_order {
                            let f = &v.fields[fname];
                            if let Some(doc) = &f.doc {
                                doc_lines(&mut out, "        ", doc);
                            }
                            for a in &f.attrs {
                                out.push_str(&format!("        {a}\n"));
                            }
                            out.push_str(&format!("        {fname}: {},\n", f.ty));
                        }
                        out.push_str("    },\n");
                    } else {
                        match &v.payload {
                            Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
                            None => out.push_str(&format!("    {},\n", v.variant)),
                        }
                    }
                }
                out.push_str("}\n\n");
            }
            other => return Err(format!("unknown item kind {other}")),
        }
    }

    // Deref
    doc_lines(&mut out, "", &profile.deref_doc);
    out.push_str("impl Deref for Sticker {\n    type Target = StickerKind;\n\n    fn deref(&self) -> &Self::Target {\n        &self.kind\n    }\n}\n\n");

    // impl Sticker
    out.push_str("impl Sticker {\n");
    mdoc(&mut out, profile, "Sticker", "format");
    out.push_str("    #[must_use]\n    pub fn format(&self) -> StickerFormat {\n        self.flags.format()\n    }\n\n");
    mdoc(&mut out, profile, "Sticker", "is_static");
    out.push_str("    #[must_use]\n    pub fn is_static(&self) -> bool {\n        self.format().is_static()\n    }\n\n");
    mdoc(&mut out, profile, "Sticker", "is_animated");
    out.push_str("    #[must_use]\n    pub fn is_animated(&self) -> bool {\n        self.format().is_animated()\n    }\n\n");
    mdoc(&mut out, profile, "Sticker", "is_video");
    out.push_str("    #[must_use]\n    pub fn is_video(&self) -> bool {\n        self.format().is_video()\n    }\n}\n\n");

    // impl StickerKind
    out.push_str("impl StickerKind {\n");
    mdoc(&mut out, profile, "StickerKind", "type_");
    out.push_str("    #[must_use]\n    pub fn type_(&self) -> StickerType {\n        match self {\n            StickerKind::Regular { .. } => StickerType::Regular,\n            StickerKind::Mask { .. } => StickerType::Mask,\n            StickerKind::CustomEmoji { .. } => StickerType::CustomEmoji,\n        }\n    }\n\n");
    for (method, variant) in [
        ("is_regular", "Regular"),
        ("is_mask", "Mask"),
        ("is_custom_emoji", "CustomEmoji"),
    ] {
        mdoc(&mut out, profile, "StickerKind", method);
        out.push_str(&format!(
            "    #[must_use]\n    pub fn {method}(&self) -> bool {{\n        self.type_().{method}()\n    }}\n\n"
        ));
        let _ = variant;
    }
    mdoc(&mut out, profile, "StickerKind", "premium_animation");
    out.push_str("    #[must_use]\n    pub fn premium_animation(&self) -> Option<&File> {\n        if let Self::Regular { premium_animation } = self {\n            premium_animation.as_ref()\n        } else {\n            None\n        }\n    }\n\n");
    mdoc(&mut out, profile, "StickerKind", "mask_position");
    out.push_str("    #[must_use]\n    pub fn mask_position(&self) -> Option<MaskPosition> {\n        if let Self::Mask { mask_position } = self {\n            *mask_position\n        } else {\n            None\n        }\n    }\n\n");
    mdoc(&mut out, profile, "StickerKind", "custom_emoji_id");
    out.push_str("    #[must_use]\n    pub fn custom_emoji_id(&self) -> Option<&CustomEmojiId> {\n        if let Self::CustomEmoji { custom_emoji_id } = self {\n            custom_emoji_id.as_ref()\n        } else {\n            None\n        }\n    }\n}\n\n");

    // impl StickerType
    out.push_str("impl StickerType {\n");
    for (i, (method, variant)) in [
        ("is_regular", "Regular"),
        ("is_mask", "Mask"),
        ("is_custom_emoji", "CustomEmoji"),
    ]
    .iter()
    .enumerate()
    {
        if i > 0 {
            out.push('\n');
        }
        mdoc(&mut out, profile, "StickerType", method);
        out.push_str(&format!(
            "    #[must_use]\n    pub fn {method}(&self) -> bool {{\n        matches!(self, Self::{variant})\n    }}\n"
        ));
    }
    out.push_str("}\n\n");

    // impl StickerFormatFlags
    out.push_str("impl StickerFormatFlags {\n");
    mdoc(&mut out, profile, "StickerFormatFlags", "try_format");
    out.push_str("    #[must_use]\n    pub fn try_format(&self) -> Option<StickerFormat> {\n        match (self.is_animated, self.is_video) {\n            (false, false) => Some(StickerFormat::Static),\n            (true, false) => Some(StickerFormat::Animated),\n            (false, true) => Some(StickerFormat::Video),\n            (true, true) => None,\n        }\n    }\n\n");
    mdoc(&mut out, profile, "StickerFormatFlags", "format");
    out.push_str("    #[must_use]\n    pub fn format(&self) -> StickerFormat {\n        self.try_format().unwrap_or(StickerFormat::Video)\n    }\n}\n\n");

    // impl StickerFormat
    out.push_str("impl StickerFormat {\n");
    for (i, (method, variant)) in [
        ("is_static", "Static"),
        ("is_animated", "Animated"),
        ("is_video", "Video"),
    ]
    .iter()
    .enumerate()
    {
        if i > 0 {
            out.push('\n');
        }
        mdoc(&mut out, profile, "StickerFormat", method);
        out.push_str(&format!(
            "    #[must_use]\n    pub fn {method}(&self) -> bool {{\n        matches!(self, Self::{variant})\n    }}\n"
        ));
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
