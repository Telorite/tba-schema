// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `EncryptedPassportElement` generation for the teloxide backend
//! (P3): wrapper `{ hash, flattened untagged kind }` over thirteen
//! plain member structs. The contract models this as one flat
//! object whose `type` one_of enumerates the variants (member
//! types are teloxide-side splits, with the temporary-registration
//! variant named `EncryptedPassportElement`). Data comes from
//! `tests/fixtures/teloxide-encrypted-passport-profile.json`
//! (extracted by `research/p3_extract_encrypted_passport.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct EncryptedPassportProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub wrapper: StructEntry,
    pub members: BTreeMap<String, StructEntry>,
    #[serde(default)]
    pub member_order: Vec<String>,
    pub kind_variants: Vec<KindVariant>,
    #[serde(default)]
    pub kind_attrs: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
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
pub struct KindVariant {
    pub variant: String,
    #[serde(rename = "type")]
    pub type_name: String,
}

pub fn parse_encrypted_passport_profile(text: &str) -> Result<EncryptedPassportProfile, String> {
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

fn validate(contract: &Contract, profile: &EncryptedPassportProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("EncryptedPassportElement: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "EncryptedPassportElement: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    // Wrapper: hash + flattened kind, wire-critical.
    let w = &profile.wrapper;
    if w.field_order != ["hash", "kind"] {
        return Err(format!(
            "EncryptedPassportElement: wrapper field order {:?} != [hash, kind]",
            w.field_order
        ));
    }
    let kind_f = w
        .fields
        .get("kind")
        .ok_or_else(|| "EncryptedPassportElement: no kind field".to_string())?;
    if kind_f.ty != "EncryptedPassportElementKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "EncryptedPassportElement.kind: must be flattened EncryptedPassportElementKind (wire-critical)"
                .into(),
        );
    }
    if w.fields["hash"].ty != "String" {
        return Err("EncryptedPassportElement.hash: type pinned to String".into());
    }
    if !profile.kind_attrs.iter().any(|a| a.contains("untagged")) {
        return Err("EncryptedPassportElementKind: missing untagged attr (wire-critical)".into());
    }
    // Contract type one_of == variant wire names (with the
    // temporary_registration variant-name quirk).
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "EncryptedPassportElement")
        .ok_or_else(|| "contract has no object EncryptedPassportElement".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("EncryptedPassportElement is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "EncryptedPassportElement",
        cfields,
        &[
            ("type", "string", true),
            ("data", "string", false),
            ("phone_number", "string", false),
            ("email", "string", false),
            ("files", "array:ref:PassportFile", false),
            ("front_side", "ref:PassportFile", false),
            ("reverse_side", "ref:PassportFile", false),
            ("selfie", "ref:PassportFile", false),
            ("translation", "array:ref:PassportFile", false),
            ("hash", "string", true),
        ],
    )?;
    let type_f = cfields
        .iter()
        .find(|f| f.name == "type")
        .ok_or_else(|| "EncryptedPassportElement.type missing in contract".to_string())?;
    let one_of: &[String] = match &type_f.ty {
        Ty::Str { one_of, .. } => one_of,
        other => {
            return Err(format!(
                "EncryptedPassportElement.type: contract type must be string enum, got {other:?}"
            ));
        }
    };
    let wire_names: Vec<String> = profile
        .kind_variants
        .iter()
        .map(|v| {
            if v.type_name == "EncryptedPassportElementTemporaryRegistration" {
                "temporary_registration".to_string()
            } else {
                snake_case(&v.variant)
            }
        })
        .collect();
    for v in &profile.kind_variants {
        if v.type_name == "EncryptedPassportElementTemporaryRegistration"
            && v.variant != "EncryptedPassportElement"
        {
            return Err(format!(
                "EncryptedPassportElementKind: temporary_registration variant must be named EncryptedPassportElement, got {}",
                v.variant
            ));
        }
    }
    {
        let a: BTreeSet<&str> = wire_names.iter().map(|s| s.as_str()).collect();
        let b: BTreeSet<&str> = one_of.iter().map(|s| s.as_str()).collect();
        if a != b || wire_names.len() != one_of.len() {
            return Err(format!(
                "EncryptedPassportElementKind: wire names {wire_names:?} != contract type one_of {one_of:?} (as sets)"
            ));
        }
    }
    // Member order == kind payload order; all members present, field orders permutations.
    let payloads: Vec<&str> = profile
        .kind_variants
        .iter()
        .map(|v| v.type_name.as_str())
        .collect();
    if profile
        .member_order
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        != payloads
    {
        return Err(format!(
            "EncryptedPassportElement: member order {:?} != kind payload order {payloads:?}",
            profile.member_order
        ));
    }
    if profile.members.len() != payloads.len() {
        return Err(format!(
            "EncryptedPassportElement: {} members for {} kind variants",
            profile.members.len(),
            payloads.len()
        ));
    }
    for name in &profile.member_order {
        let entry = profile
            .members
            .get(name)
            .ok_or_else(|| format!("EncryptedPassportElement: member {name} missing in profile"))?;
        let keys: BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = entry.field_order.iter().map(|s| s.as_str()).collect();
        if keys != order_set || entry.field_order.len() != keys.len() {
            return Err(format!(
                "{name}: fields {keys:?} != field_order set {order_set:?}"
            ));
        }
        if entry.field_order.is_empty() {
            return Err(format!("{name}: no fields in profile"));
        }
    }
    Ok(())
}

fn emit_struct(out: &mut String, name: &str, st: &StructEntry) {
    doc_lines(out, "", &st.struct_doc);
    if !st.official_link.is_empty() && !st.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        out.push_str(&format!("/// [The official docs]({}).\n", st.official_link));
    }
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

const ELEMENT_TYPE_PREFIX: &str = r###"/// Discriminator of a Telegram Passport element: the wire `type` string.
///
/// This is the single canonical list of the 13 element types. It is the
/// dispatch key for [`EncryptedPassportElementKind`] and the `type` domain
/// of [`crate::types::PassportElementErrorUnspecified`] (re-exported there
/// as `PassportElementErrorUnspecifiedType`).
///
/// Old error-source names no longer denote an element:
///
/// ```compile_fail,E0599
/// use teloxide_core::types::PassportElementErrorUnspecifiedType;
/// let _ = PassportElementErrorUnspecifiedType::DataField;
/// ```
///
/// The old temporary-registration variant name no longer exists:
///
/// ```compile_fail,E0599
/// use teloxide_core::types::{
///     EncryptedPassportElementKind, EncryptedPassportElementTemporaryRegistration,
/// };
/// let _ = EncryptedPassportElementKind::EncryptedPassportElement(
///     EncryptedPassportElementTemporaryRegistration { files: Vec::new(), translation: None },
/// );
/// ```
///
/// The old mandatory-`selfie` construction no longer compiles; wrap the
/// file in `Some(...)` or pass `None`:
///
/// ```compile_fail,E0308
/// use teloxide_core::types::{EncryptedPassportElementPassport, PassportFile};
/// fn check(front: PassportFile, selfie: PassportFile) {
///     let _ = EncryptedPassportElementPassport {
///         data: String::new(),
///         front_side: front,
///         selfie,
///         translation: None,
///     };
/// }
/// ```
///
/// The element types are:
///
/// ```
/// use teloxide_core::types::PassportElementErrorUnspecifiedType;
/// let _ = PassportElementErrorUnspecifiedType::Passport;
/// ```
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
"###;

const TAGGED_KIND_DOC: &str = r###"/// Kind of an [`EncryptedPassportElement`], dispatched explicitly by the
/// wire `type` discriminator ([`PassportElementType`]).
///
/// The temporary-registration variant is named `TemporaryRegistration`
/// after its wire value:
///
/// ```
/// use teloxide_core::types::{
///     EncryptedPassportElementKind, EncryptedPassportElementTemporaryRegistration,
/// };
/// let _ = EncryptedPassportElementKind::TemporaryRegistration(
///     EncryptedPassportElementTemporaryRegistration { files: Vec::new(), translation: None },
/// );
/// ```
"###;

pub fn generate_encrypted_passport_file(
    contract: &Contract,
    profile: &EncryptedPassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_encrypted_passport(contract, profile, rustfmt, rustfmt_toml, false)
}

/// Generate the corrected Bot API 10.5 tagged wire model. The same pinned
/// structural profile still feeds the historical parity lane.
pub fn generate_encrypted_passport_current_file(
    contract: &Contract,
    profile: &EncryptedPassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_encrypted_passport(contract, profile, rustfmt, rustfmt_toml, true)
}

fn generate_encrypted_passport(
    contract: &Contract,
    profile: &EncryptedPassportProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    tagged: bool,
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

    emit_struct(&mut out, "EncryptedPassportElement", &profile.wrapper);
    out.push('\n');

    let variant = |v: &KindVariant| -> String {
        if tagged && v.type_name == "EncryptedPassportElementTemporaryRegistration" {
            "TemporaryRegistration".to_owned()
        } else {
            v.variant.clone()
        }
    };
    if tagged {
        out.push_str(ELEMENT_TYPE_PREFIX);
        out.push_str("pub enum PassportElementType {\n");
        for v in &profile.kind_variants {
            out.push_str(&format!("    {},\n", variant(v)));
        }
        out.push_str("}\n\n");
        out.push_str(TAGGED_KIND_DOC);
    }
    for a in &profile.kind_attrs {
        if tagged && a.contains("untagged") {
            out.push_str("#[serde(tag = \"type\", rename_all = \"snake_case\")]\n");
        } else {
            out.push_str(&format!("{a}\n"));
        }
    }
    out.push_str("pub enum EncryptedPassportElementKind {\n");
    for v in &profile.kind_variants {
        out.push_str(&format!("    {}({}),\n", variant(v), v.type_name));
    }
    out.push_str("}\n\n");
    if tagged {
        out.push_str("impl EncryptedPassportElementKind {\n");
        out.push_str("    /// The [`PassportElementType`] discriminator of this element kind.\n");
        out.push_str("    #[must_use]\n    pub const fn element_type(&self) -> PassportElementType {\n        match self {\n");
        for v in &profile.kind_variants {
            let name = variant(v);
            out.push_str(&format!(
                "            Self::{name}(_) => PassportElementType::{name},\n"
            ));
        }
        out.push_str("        }\n    }\n}\n\n");
    }

    for (i, name) in profile.member_order.iter().enumerate() {
        if tagged
            && matches!(
                name.as_str(),
                "EncryptedPassportElementPassport"
                    | "EncryptedPassportElementDriverLicense"
                    | "EncryptedPassportElementIdentityCard"
                    | "EncryptedPassportElementInternalPassport"
            )
        {
            let mut member = profile.members[name].clone();
            let selfie = member
                .fields
                .get_mut("selfie")
                .ok_or_else(|| format!("{name}: missing selfie field in profile"))?;
            if selfie.ty != "PassportFile" {
                return Err(format!("{name}: historical selfie must be PassportFile"));
            }
            selfie.ty = "Option<PassportFile>".to_owned();
            emit_struct(&mut out, name, &member);
        } else {
            emit_struct(&mut out, name, &profile.members[name]);
        }
        if i + 1 < profile.member_order.len() {
            out.push('\n');
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
