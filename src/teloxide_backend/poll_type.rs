// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `KeyboardButtonPollType` generation for the teloxide backend
//! (P3): teloxide models this as a snake_case enum serialized as
//! a single-tag object, with a hand-written `Deserialize` impl
//! that tolerates an omitted or unknown `type` (resolving to the
//! unrestricted variant). The enum shape (docs/attrs/variants)
//! comes from the compatibility profile
//! (`tests/fixtures/teloxide-poll-type-profile.json`, extracted
//! by `research/p3_extract_poll_type.py`); the custom Deserialize
//! body is fixed scaffolding emitted from the template below with
//! variant-derived tag arms. The handwritten `#[cfg(test)]`
//! module is excluded from byte comparison by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PollTypeProfile {
    pub enum_name: String,
    #[serde(default)]
    pub enum_doc: String,
    #[serde(default)]
    pub enum_attrs: Vec<String>,
    pub variants: Vec<VariantEntry>,
    #[serde(default)]
    pub tag_literals: BTreeMap<String, String>,
    #[serde(default)]
    pub unknown_literals: Vec<String>,
    pub fallback_variant: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
}

pub fn parse_poll_type_profile(text: &str) -> Result<PollTypeProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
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

fn serde_name(v: &VariantEntry) -> Result<String, String> {
    for a in &v.attrs {
        if let Some(rest) = a.strip_prefix("#[serde(rename") {
            if let Some(inner) = rest
                .strip_prefix(" = \"")
                .and_then(|r| r.strip_suffix("\")]"))
            {
                return Ok(inner.to_string());
            }
            return Err(format!(
                "{}: unsupported rename attr form {a} (only plain rename captured)",
                v.variant
            ));
        }
    }
    Ok(snake_case(&v.variant))
}

fn validate(contract: &Contract, profile: &PollTypeProfile) -> Result<(), String> {
    // Template placeholders must not appear inside substituted
    // values (chained replace would rewrite inserted text).
    for (label, value) in [
        ("enum_name", profile.enum_name.as_str()),
        ("fallback_variant", profile.fallback_variant.as_str()),
    ] {
        for token in ["ENUM_NAME", "FALLBACK", "UNKNOWN_LIST"] {
            if value.contains(token) {
                return Err(format!(
                    "{label} {value:?} contains template placeholder {token}"
                ));
            }
        }
    }
    // Rust string escapes in literals are unsupported: captured
    // raw spellings would be re-escaped on emission ({lit:?}).
    let has_escape = |s: &str| s.contains('\\');
    for (vname, lit) in &profile.tag_literals {
        if has_escape(lit) {
            return Err(format!(
                "{vname}: tag literal {lit:?} contains a backslash escape (unsupported capture)"
            ));
        }
    }
    for lit in &profile.unknown_literals {
        if has_escape(lit) {
            return Err(format!(
                "unknown literal {lit:?} contains a backslash escape (unsupported capture)"
            ));
        }
    }
    // Contract shape: struct with a single optional string `type`.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == profile.enum_name)
        .ok_or_else(|| format!("contract has no object {}", profile.enum_name))?;
    let ObjectKind::Struct(fields) = &obj.kind else {
        return Err(format!(
            "{} is not a struct object in the contract",
            profile.enum_name
        ));
    };
    if fields.len() != 1
        || fields[0].name != "type"
        || fields[0].required
        || !matches!(
            &fields[0].ty,
            crate::contract::Ty::Str {
                const_value: None,
                ..
            }
        )
    {
        return Err(format!(
            "{}: expected single optional `type` field in contract, got {:?}",
            profile.enum_name,
            fields
                .iter()
                .map(|f| (&f.name, f.required))
                .collect::<Vec<_>>()
        ));
    }
    // Wire-critical attrs.
    for required in [
        "#[serde(rename_all = \"snake_case\")]",
        "#[serde(tag = \"type\")]",
    ] {
        if !profile.enum_attrs.iter().any(|a| a == required) {
            return Err(format!(
                "{}: enum_attrs missing {required} (wire-critical)",
                profile.enum_name
            ));
        }
    }
    if profile.variants.is_empty() {
        return Err(format!("{}: no variants in profile", profile.enum_name));
    }
    {
        let names: std::collections::BTreeSet<&str> = profile
            .variants
            .iter()
            .map(|v| v.variant.as_str())
            .collect();
        if names.len() != profile.variants.len() {
            return Err(format!("{}: duplicate variant names", profile.enum_name));
        }
        let tag_keys: std::collections::BTreeSet<&str> =
            profile.tag_literals.keys().map(|s| s.as_str()).collect();
        if tag_keys != names {
            return Err(format!(
                "{}: tag_literals keys {tag_keys:?} != variant names {names:?} (orphans/missing)",
                profile.enum_name
            ));
        }
    }
    let mut serde_names: Vec<String> = Vec::new();
    let mut fallback_serde: Option<String> = None;
    for v in &profile.variants {
        let name = serde_name(v)?;
        match profile.tag_literals.get(&v.variant) {
            Some(lit) if *lit == name => {}
            Some(lit) => {
                return Err(format!(
                    "{}.{}: serde name {name:?} != parse_tag literal {lit:?}",
                    profile.enum_name, v.variant
                ));
            }
            None => {
                return Err(format!(
                    "{}.{}: no parse_tag literal captured",
                    profile.enum_name, v.variant
                ));
            }
        }
        if v.variant == profile.fallback_variant {
            fallback_serde = Some(name.clone());
        }
        serde_names.push(name);
    }
    if fallback_serde.as_deref() != Some("") {
        return Err(format!(
            "{}: fallback variant {:?} must have serde name \"\" (got {:?})",
            profile.enum_name, profile.fallback_variant, fallback_serde
        ));
    }
    {
        let uniq: std::collections::BTreeSet<&String> = serde_names.iter().collect();
        if uniq.len() != serde_names.len() {
            return Err(format!(
                "{}: duplicate serde names {serde_names:?}",
                profile.enum_name
            ));
        }
    }
    if profile.unknown_literals != serde_names {
        return Err(format!(
            "{}: unknown-variant list {:?} != serde names in variant order {serde_names:?}",
            profile.enum_name, profile.unknown_literals
        ));
    }
    if serde_names.iter().filter(|n| n.is_empty()).count() != 1 {
        return Err(format!(
            "{}: exactly one variant must have empty serde name",
            profile.enum_name
        ));
    }
    Ok(())
}

const DESERIALIZE_TEMPLATE_PRE: &str = r#"impl<'de> Deserialize<'de> for ENUM_NAME {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Field<'a> {
            Text(#[serde(borrow)] std::borrow::Cow<'a, str>),
            Other(de::IgnoredAny),
        }

        fn parse_tag(tag: &str) -> Option<ENUM_NAME> {
            match tag {
"#;

const DESERIALIZE_TEMPLATE_POST: &str = r#"            }
        }

        struct PollTypeVisitor;

        impl<'de> de::Visitor<'de> for PollTypeVisitor {
            type Value = ENUM_NAME;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a poll type object")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut poll_type = None;
                while let Some(field) = map.next_key()? {
                    if matches!(field, Field::Text(name) if name == "type") {
                        if poll_type.is_some() {
                            return Err(de::Error::duplicate_field("type"));
                        }
                        // The key may be omitted, but an explicit value must be a string.
                        poll_type = Some(map.next_value::<String>()?);
                    } else {
                        map.next_value::<de::IgnoredAny>()?;
                    }
                }
                Ok(poll_type.as_deref().and_then(parse_tag).unwrap_or(Self::Value::FALLBACK))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                // Keep the historical single-tag positional form without
                // extending it to the omitted/unknown object-field cases.
                let tag: String =
                    seq.next_element()?.ok_or_else(|| de::Error::missing_field("type"))?;
                if seq.next_element::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(2, &"exactly one poll type tag"));
                }
                parse_tag(&tag)
                    .ok_or_else(|| de::Error::unknown_variant(&tag, &UNKNOWN_LIST))
            }
        }

        deserializer.deserialize_any(PollTypeVisitor)
    }
}

"#;

pub fn generate_poll_type_file(
    contract: &Contract,
    profile: &PollTypeProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    out.push_str("use std::fmt;\n\nuse serde::{de, Deserialize, Serialize};\n\n");
    // enum doc
    for line in profile.enum_doc.lines() {
        if line.is_empty() {
            out.push_str("///\n");
        } else {
            out.push_str(&format!("/// {line}\n"));
        }
    }
    for a in &profile.enum_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub enum {} {{\n", profile.enum_name));
    for v in &profile.variants {
        if let Some(doc) = &v.doc {
            for line in doc.lines() {
                if line.is_empty() {
                    out.push_str("    ///\n");
                } else {
                    out.push_str(&format!("    /// {line}\n"));
                }
            }
        }
        for a in &v.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {},\n", v.variant));
    }
    out.push_str("}\n\n");

    // custom Deserialize impl (fixed scaffolding, variant-derived arms)
    out.push_str(&DESERIALIZE_TEMPLATE_PRE.replace("ENUM_NAME", &profile.enum_name));
    for v in &profile.variants {
        let lit = &profile.tag_literals[&v.variant];
        out.push_str(&format!(
            "                {lit:?} => Some({}::{}),\n",
            profile.enum_name, v.variant
        ));
    }
    out.push_str("                _ => None,\n");
    let unknown_list: Vec<String> = profile
        .unknown_literals
        .iter()
        .map(|l| format!("{l:?}"))
        .collect();
    out.push_str(
        &DESERIALIZE_TEMPLATE_POST
            .replace("ENUM_NAME", &profile.enum_name)
            .replace("FALLBACK", &profile.fallback_variant)
            .replace("UNKNOWN_LIST", &format!("[{}]", unknown_list.join(", "))),
    );

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
