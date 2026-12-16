// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `File`/`FileMeta` generation for the teloxide backend (P3
//! flatten-kind): `File` flattens `FileMeta` and carries an
//! optional renamed `file_path`, with a hand-written `Deserialize`
//! visitor (flattened derived Deserialize cannot round-trip RON,
//! per teloxide's own comment). Docs/attrs/fields and the visitor
//! slot mapping come from the compatibility profile
//! (`tests/fixtures/teloxide-file-profile.json`, extracted by
//! `research/p3_extract_file.py`); visitor/download_path/Deref
//! bodies are fixed scaffolding derived from the captured slot
//! mapping and contract field requirements. The handwritten
//! `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FileProfile {
    pub file: FileStruct,
    #[serde(default)]
    pub deserialize_slots: Vec<SlotEntry>,
    #[serde(default)]
    pub download_error: DownloadErrorEntry,
    #[serde(default)]
    pub download_path_doc: String,
    pub newtypes: BTreeMap<String, NewtypeEntry>,
    pub file_meta: FileStruct,
    #[serde(default)]
    pub deref_doc: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileStruct {
    #[serde(default)]
    pub official_link: String,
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

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct SlotEntry {
    pub wire: String,
    pub slot: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct DownloadErrorEntry {
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<ErrorVariant>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ErrorVariant {
    pub variant: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct NewtypeEntry {
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
}

pub fn parse_file_profile(text: &str) -> Result<FileProfile, String> {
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

fn rename_of(attrs: &[String]) -> Option<String> {
    for a in attrs {
        if let Some(rest) = a.strip_prefix("#[serde(") {
            for part in rest.split(',') {
                let part = part.trim().trim_end_matches([')', ']']);
                if let Some(v) = part.strip_prefix("rename = \"") {
                    return Some(v.trim_end_matches('"').to_string());
                }
            }
        }
    }
    None
}

fn validate(contract: &Contract, profile: &FileProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    // Contract File fields (wire names).
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "File")
        .ok_or_else(|| "contract has no object File".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("File is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "File",
        cfields,
        &[
            ("file_id", "string", true),
            ("file_unique_id", "string", true),
            ("file_size", "int", false),
            ("file_path", "string", false),
        ],
    )?;
    super::pin_unbounded("File", cfields, &["file_size"])?;
    let wire_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    let required: BTreeSet<&str> = cfields
        .iter()
        .filter(|f| f.required)
        .map(|f| f.name.as_str())
        .collect();

    // FileMeta: profile fields' wire names (rename or field name)
    // must be exactly the contract File fields minus file_path, in
    // contract order.
    let meta_wires: Vec<String> = profile
        .file_meta
        .field_order
        .iter()
        .map(|fname| {
            let f =
                profile.file_meta.fields.get(fname).ok_or_else(|| {
                    format!("FileMeta: field_order entry {fname} has no field entry")
                })?;
            Ok(rename_of(&f.attrs).unwrap_or_else(|| fname.clone()))
        })
        .collect::<Result<_, String>>()?;
    let contract_order: Vec<String> = cfields
        .iter()
        .filter(|f| f.name != "file_path")
        .map(|f| f.name.clone())
        .collect();
    if meta_wires != contract_order {
        return Err(format!(
            "FileMeta wire fields {meta_wires:?} != contract File fields minus file_path {contract_order:?}"
        ));
    }
    // File struct: meta flatten + path rename file_path.
    if profile.file.field_order != ["meta", "path"] {
        return Err(format!(
            "File: field_order {:?} != [meta, path]",
            profile.file.field_order
        ));
    }
    let path_f = profile
        .file
        .fields
        .get("path")
        .ok_or_else(|| "File: no path field in profile".to_string())?;
    if rename_of(&path_f.attrs).as_deref() != Some("file_path") {
        return Err("File.path: rename attr must be file_path".into());
    }
    let meta_f = profile
        .file
        .fields
        .get("meta")
        .ok_or_else(|| "File: no meta field in profile".to_string())?;
    if meta_f.attrs != ["#[serde(flatten)]"] {
        return Err("File.meta: missing #[serde(flatten)] (wire-critical)".into());
    }
    // Teloxide API type decisions (compatibility profile): field
    // types are not contract facts, so pin them explicitly.
    if meta_f.ty != "FileMeta" {
        return Err(format!("File.meta: type {:?} != FileMeta", meta_f.ty));
    }
    if path_f.ty != "Option<String>" {
        return Err(format!("File.path: type {:?} != Option<String>", path_f.ty));
    }
    for (fname, expect_ty) in [
        ("id", "FileId"),
        ("unique_id", "FileUniqueId"),
        ("size", "Option<u64>"),
    ] {
        let f = profile
            .file_meta
            .fields
            .get(fname)
            .ok_or_else(|| format!("FileMeta: no {fname} field"))?;
        if f.ty != expect_ty {
            return Err(format!("FileMeta.{fname}: type {:?} != {expect_ty}", f.ty));
        }
    }
    // fields maps must not carry entries beyond field_order.
    for (label, st) in [("File", &profile.file), ("FileMeta", &profile.file_meta)] {
        let keys: BTreeSet<&str> = st.fields.keys().map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = st.field_order.iter().map(|s| s.as_str()).collect();
        if keys != order_set {
            return Err(format!(
                "{label}: fields {keys:?} != field_order set {order_set:?}"
            ));
        }
    }
    // Optional contract fields must carry a serde `default` in the
    // profile (absence/null tolerance is wire semantics); the
    // visitor template assumes file_path optional (.flatten()).
    if required.contains("file_path") {
        return Err(
            "File: contract file_path is required but the visitor template assumes optional".into(),
        );
    }
    for (wire, st_field) in [("file_size", "size")] {
        if !required.contains(wire) {
            let f = &profile.file_meta.fields[st_field];
            if !f.attrs.iter().any(|a| a.contains("default")) {
                return Err(format!(
                    "FileMeta.{st_field}: optional wire field without serde default attr"
                ));
            }
        }
    }
    if !required.contains("file_path") && !path_f.attrs.iter().any(|a| a.contains("default")) {
        return Err("File.path: optional wire field without serde default attr".into());
    }
    // Error enum: exact variants the download_path template maps.
    let err_variants: Vec<&str> = profile
        .download_error
        .variants
        .iter()
        .map(|v| v.variant.as_str())
        .collect();
    if err_variants != ["Missing", "Empty"] {
        return Err(format!(
            "FileDownloadPathError: variants {err_variants:?} != [Missing, Empty] (download_path template)"
        ));
    }
    // Newtypes: exactly the two known transparent String newtypes.
    {
        let keys: BTreeSet<&str> = profile.newtypes.keys().map(|s| s.as_str()).collect();
        if keys
            != ["FileId", "FileUniqueId"]
                .into_iter()
                .collect::<BTreeSet<_>>()
        {
            return Err(format!(
                "newtypes {keys:?} != [FileId, FileUniqueId] (completeness)"
            ));
        }
        for (name, nt) in &profile.newtypes {
            if !nt.struct_attrs.iter().any(|a| a == "#[serde(transparent)]") {
                return Err(format!("{name}: missing #[serde(transparent)]"));
            }
        }
    }
    // Visitor slots: wires == contract wire names exactly, in
    // contract order; meta slots reference FileMeta fields, the
    // path slot references File.path.
    let slot_wires: Vec<String> = profile
        .deserialize_slots
        .iter()
        .map(|s| s.wire.clone())
        .collect();
    let contract_wire_order: Vec<String> = cfields.iter().map(|f| f.name.clone()).collect();
    if slot_wires != contract_wire_order {
        return Err(format!(
            "deserialize slots {slot_wires:?} != contract wire order {contract_wire_order:?}"
        ));
    }
    if wire_names.len() != slot_wires.len() {
        return Err("deserialize slots: duplicate wires".into());
    }
    {
        let slots: BTreeSet<&str> = profile
            .deserialize_slots
            .iter()
            .map(|s| s.slot.as_str())
            .collect();
        if slots.len() != profile.deserialize_slots.len() {
            return Err("deserialize slots: duplicate slot bindings".into());
        }
    }
    for s in &profile.deserialize_slots {
        if s.wire == "file_path" {
            if s.slot != "path" {
                return Err(format!(
                    "slot for file_path must be `path`, got {:?}",
                    s.slot
                ));
            }
        } else {
            // Slot must be THE FileMeta field for this wire name
            // (construction writes slot values into same-named
            // fields): its rename (or name) must equal the wire.
            let f = profile.file_meta.fields.get(&s.slot).ok_or_else(|| {
                format!(
                    "slot {:?} for wire {:?} is not a FileMeta field",
                    s.slot, s.wire
                )
            })?;
            let field_wire = rename_of(&f.attrs).unwrap_or_else(|| s.slot.clone());
            if field_wire != s.wire {
                return Err(format!(
                    "slot {:?} maps to FileMeta field {:?} (wire {field_wire:?}), not wire {:?} — cross-wired slots rejected",
                    s.slot, s.slot, s.wire
                ));
            }
        }
    }
    // Official link, when present, must appear inside the doc text
    // (this family's docs are emitted verbatim, link included).
    for (label, st) in [
        ("File", &profile.file.struct_doc),
        ("FileMeta", &profile.file_meta.struct_doc),
    ] {
        let link = if label == "File" {
            &profile.file.official_link
        } else {
            &profile.file_meta.official_link
        };
        if !link.is_empty()
            && !st.contains(&format!("[The official docs]({link})]"))
            && !st.contains(&format!("[The official docs]({link})."))
        {
            return Err(format!(
                "{label}: official_link {link:?} not present in struct_doc"
            ));
        }
    }
    Ok(())
}

fn emit_struct(out: &mut String, name: &str, st: &FileStruct) {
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

pub fn generate_file_file(
    contract: &Contract,
    profile: &FileProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let obj = contract.objects.iter().find(|o| o.name == "File").unwrap();
    let ObjectKind::Struct(cfields) = &obj.kind else {
        unreachable!()
    };
    let required_wires: std::collections::BTreeSet<&str> = cfields
        .iter()
        .filter(|f| f.required)
        .map(|f| f.name.as_str())
        .collect();

    let mut out = String::new();
    out.push_str("use std::ops::Deref;\n\nuse derive_more::derive::From;\nuse serde::{Deserialize, Serialize};\n\n");

    // ---- File struct ----
    emit_struct(&mut out, "File", &profile.file);
    out.push('\n');

    // ---- custom Deserialize visitor (slot-derived) ----
    let slot_names: Vec<&str> = profile
        .deserialize_slots
        .iter()
        .map(|s| s.slot.as_str())
        .collect();
    out.push_str("impl<'de> Deserialize<'de> for File {\n");
    out.push_str("    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {\n");
    out.push_str("        use serde::de::{Error as _, IgnoredAny, MapAccess, Visitor};\n\n");
    out.push_str("        struct WireFile;\n\n");
    out.push_str("        impl<'de> Visitor<'de> for WireFile {\n");
    out.push_str("            type Value = File;\n\n");
    out.push_str("            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n");
    out.push_str("                formatter.write_str(\"a map of Telegram file metadata\")\n");
    out.push_str("            }\n\n");
    out.push_str("            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<File, A::Error> {\n");
    out.push_str(&format!(
        "                let ({}) = ({});\n",
        slot_names
            .iter()
            .map(|s| format!("mut {s}"))
            .collect::<Vec<_>>()
            .join(", "),
        slot_names
            .iter()
            .map(|_| "None")
            .collect::<Vec<_>>()
            .join(", ")
    ));
    out.push_str(
        "                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {\n",
    );
    out.push_str("                    // The flattened serializer writes string map keys. RON\n");
    out.push_str("                    // distinguishes those from bare struct identifiers, so\n");
    out.push_str("                    // deriving Deserialize for the flattened struct cannot\n");
    out.push_str("                    // read its own output. Read each wire value directly.\n");
    out.push_str("                    macro_rules! read_once {\n");
    out.push_str("                        ($slot:ident, $name:literal) => {{\n");
    out.push_str("                            if $slot.is_some() {\n");
    out.push_str("                                return Err(A::Error::duplicate_field($name));\n");
    out.push_str("                            }\n");
    out.push_str("                            $slot = Some(map.next_value()?);\n");
    out.push_str("                        }};\n");
    out.push_str("                    }\n");
    out.push_str("                    match key.as_ref() {\n");
    for s in &profile.deserialize_slots {
        out.push_str(&format!(
            "                        {:?} => read_once!({}, {:?}),\n",
            s.wire, s.slot, s.wire
        ));
    }
    out.push_str("                        _ => {\n");
    out.push_str("                            map.next_value::<IgnoredAny>()?;\n");
    out.push_str("                        }\n");
    out.push_str("                    }\n");
    out.push_str("                }\n");
    // construction
    out.push_str("                Ok(File {\n                    meta: FileMeta {\n");
    for s in &profile.deserialize_slots {
        if s.wire == "file_path" {
            continue;
        }
        if required_wires.contains(s.wire.as_str()) {
            out.push_str(&format!(
                "                        {}: {}.ok_or_else(|| A::Error::missing_field({:?}))?,\n",
                s.slot, s.slot, s.wire
            ));
        } else {
            out.push_str(&format!(
                "                        {}: {}.flatten(),\n",
                s.slot, s.slot
            ));
        }
    }
    out.push_str("                    },\n");
    for s in &profile.deserialize_slots {
        if s.wire == "file_path" {
            out.push_str(&format!(
                "                    {}: {}.flatten(),\n",
                s.slot, s.slot
            ));
        }
    }
    out.push_str("                })\n            }\n        }\n\n");
    out.push_str("        deserializer.deserialize_map(WireFile)\n    }\n}\n\n");

    // ---- FileDownloadPathError ----
    doc_lines(&mut out, "", &profile.download_error.struct_doc);
    for a in &profile.download_error.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum FileDownloadPathError {\n");
    for v in &profile.download_error.variants {
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &v.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {},\n", v.variant));
    }
    out.push_str("}\n\n");

    // ---- impl File { download_path } (fixed scaffolding) ----
    out.push_str("impl File {\n");
    doc_lines(&mut out, "    ", &profile.download_path_doc);
    out.push_str("    pub fn download_path(&self) -> Result<&str, FileDownloadPathError> {\n");
    out.push_str("        match self.path.as_deref() {\n");
    out.push_str("            None => Err(FileDownloadPathError::Missing),\n");
    out.push_str("            Some(\"\") => Err(FileDownloadPathError::Empty),\n");
    out.push_str("            Some(path) => Ok(path),\n");
    out.push_str("        }\n    }\n}\n\n");

    // ---- newtypes (FileId, FileUniqueId in profile map order) ----
    for name in ["FileId", "FileUniqueId"] {
        let nt = profile
            .newtypes
            .get(name)
            .ok_or_else(|| format!("profile: missing newtype {name}"))?;
        doc_lines(&mut out, "", &nt.struct_doc);
        for a in &nt.struct_attrs {
            out.push_str(&format!("{a}\n"));
        }
        out.push_str(&format!("pub struct {name}(pub String);\n\n"));
    }

    // ---- FileMeta ----
    emit_struct(&mut out, "FileMeta", &profile.file_meta);
    out.push('\n');

    // ---- Deref (fixed scaffolding) ----
    doc_lines(&mut out, "", &profile.deref_doc);
    out.push_str("impl Deref for File {\n    type Target = FileMeta;\n\n    fn deref(&self) -> &Self::Target {\n        &self.meta\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
