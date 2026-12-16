// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `BotFullInfo` generation for the teloxide backend (P3): the
//! bot's own fields plus User flattened in (the contract's
//! BotFullInfo field list embeds the User subset). Username
//! convenience methods, Deref to User, and the `Me` alias are
//! fixed scaffolding with profile-captured docs. Data comes from
//! `tests/fixtures/teloxide-bot-full-info-profile.json`
//! (extracted by `research/p3_extract_bot_full_info.py`).

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BotFullInfoProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    #[serde(default)]
    pub method_docs: BTreeMap<String, String>,
    pub alias_name: String,
    #[serde(default)]
    pub alias_doc: String,
}

#[derive(Debug, Deserialize, Clone, Default, PartialEq, Eq)]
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

#[derive(Debug, Deserialize, Clone, Default, PartialEq, Eq)]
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

pub fn parse_bot_full_info_profile(text: &str) -> Result<BotFullInfoProfile, String> {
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

fn contract_fields(contract: &Contract, name: &str) -> Result<Vec<crate::contract::Field>, String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == name)
        .ok_or_else(|| format!("contract has no object {name}"))?;
    match &obj.kind {
        ObjectKind::Struct(fields) => Ok(fields.clone()),
        other => Err(format!("{name}: expected struct object, got {other:?}")),
    }
}

fn contract_field_names(contract: &Contract, name: &str) -> Result<Vec<String>, String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == name)
        .ok_or_else(|| format!("contract has no object {name}"))?;
    match &obj.kind {
        ObjectKind::Struct(fields) => Ok(fields.iter().map(|f| f.name.clone()).collect()),
        other => Err(format!("{name}: expected struct object, got {other:?}")),
    }
}

fn validate(contract: &Contract, profile: &BotFullInfoProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("BotFullInfo: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "BotFullInfo: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let st = &profile.r#struct;
    {
        let keys: BTreeSet<&str> = st.fields.keys().map(|s| s.as_str()).collect();
        let order_set: BTreeSet<&str> = st.field_order.iter().map(|s| s.as_str()).collect();
        if keys != order_set || st.field_order.len() != keys.len() {
            return Err(format!(
                "BotFullInfo: fields {keys:?} != field_order set {order_set:?} (duplicates rejected)"
            ));
        }
    }
    if st.field_order.first().map(|s| s.as_str()) != Some("user") {
        return Err(format!(
            "BotFullInfo: first teloxide field must be flattened user, got {:?}",
            st.field_order
        ));
    }
    let user_f = st
        .fields
        .get("user")
        .ok_or_else(|| "BotFullInfo: no user field".to_string())?;
    if user_f.ty != "User" || user_f.attrs != ["#[serde(flatten)]"] {
        return Err("BotFullInfo.user: must be flattened User (wire-critical)".into());
    }
    // Typed pins for both contract objects (User is flattened, so
    // its mutations must fail here even though it is handwritten).
    super::pin_field_kinds(
        "BotFullInfo",
        &contract_fields(contract, "BotFullInfo")?,
        &[
            ("id", "int", true),
            ("is_bot", "bool:true", true),
            ("first_name", "string", true),
            ("username", "string", false),
            ("active_usernames", "array:string", false),
            ("can_join_groups", "bool:plain", true),
            ("can_read_all_group_messages", "bool:plain", true),
            ("supports_guest_queries", "bool:plain", true),
            ("supports_inline_queries", "bool:plain", true),
            ("inline_query_placeholder", "string", false),
            ("needs_inline_query_location", "bool:plain", true),
            ("can_connect_to_business", "bool:plain", true),
            ("has_main_web_app", "bool:plain", true),
            ("has_topics_enabled", "bool:plain", true),
            ("allows_users_to_create_topics", "bool:plain", true),
            ("has_topic_sidebar", "bool:plain", true),
            ("can_manage_bots", "bool:plain", true),
            ("supports_join_request_queries", "bool:plain", true),
        ],
    )?;
    super::pin_field_kinds(
        "User",
        &contract_fields(contract, "User")?,
        &[
            ("id", "int", true),
            ("is_bot", "bool:plain", true),
            ("first_name", "string", true),
            ("last_name", "string", false),
            ("username", "string", false),
            ("language_code", "string", false),
            ("is_premium", "bool:true", false),
            ("added_to_attachment_menu", "bool:true", false),
        ],
    )?;
    // Own fields == contract BotFullInfo fields minus contract User fields.
    let own: BTreeSet<&str> = st.field_order.iter().skip(1).map(|s| s.as_str()).collect();
    let bot_fields = contract_field_names(contract, "BotFullInfo")?;
    let user_fields = contract_field_names(contract, "User")?;
    let user_set: BTreeSet<&str> = user_fields.iter().map(|s| s.as_str()).collect();
    let want: BTreeSet<&str> = bot_fields
        .iter()
        .map(|s| s.as_str())
        .filter(|n| !user_set.contains(n))
        .collect();
    if own != want {
        return Err(format!(
            "BotFullInfo: own fields {own:?} != contract BotFullInfo minus User fields {want:?}"
        ));
    }
    for m in [
        "username",
        "username_opt",
        "mention_opt",
        "tme_url_opt",
        "mention",
        "tme_url",
    ] {
        if !profile.method_docs.contains_key(m) {
            return Err(format!(
                "BotFullInfo: method doc for {m} missing in profile"
            ));
        }
    }
    if profile.alias_name != "Me" {
        return Err(format!(
            "BotFullInfo: alias pinned to Me, got {:?}",
            profile.alias_name
        ));
    }
    Ok(())
}

pub fn generate_bot_full_info_file(
    contract: &Contract,
    profile: &BotFullInfoProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_bot_full_info_version(contract, profile, rustfmt, rustfmt_toml, false)
}

/// Generate the BotFullInfo extensions of teloxide next at
/// `6ad132f3bdd05d926be0290bab08bd83ae2f900c` using the shared URL leaf.
pub fn generate_current_bot_full_info_file(
    contract: &Contract,
    profile: &BotFullInfoProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate_current_profile(profile)?;
    generate_bot_full_info_version(contract, profile, rustfmt, rustfmt_toml, true)
}

fn validate_current_profile(profile: &BotFullInfoProfile) -> Result<(), String> {
    let source = include_str!("../../tests/fixtures/teloxide-bot-full-info-profile.json");
    use sha2::Digest as _;
    if format!("{:x}", sha2::Sha256::digest(source.as_bytes()))
        != "104292b0f26dd2ba893b494f23b378b7f80cfad343ecb5247f1cbdede6e2db0b"
    {
        return Err("BotFullInfo current structural profile fingerprint changed".into());
    }
    let historical = parse_bot_full_info_profile(source)?;
    if profile != &historical {
        return Err(
            "BotFullInfo current structural profile differs from the reviewed profile".into(),
        );
    }
    Ok(())
}

fn generate_bot_full_info_version(
    contract: &Contract,
    profile: &BotFullInfoProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
    shared_url: bool,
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

    let st = &profile.r#struct;
    doc_lines(&mut out, "", &st.struct_doc);
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct BotFullInfo {\n");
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
        out.push_str(&format!("    pub {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    out.push_str("impl BotFullInfo {\n");
    let mdoc = |out: &mut String, key: &str| {
        if let Some(doc) = profile.method_docs.get(key) {
            doc_lines(out, "    ", doc);
        }
    };
    mdoc(&mut out, "username");
    out.push_str("    #[must_use]\n    pub fn username(&self) -> &str {\n        self.user.username.as_deref().expect(\"Bots must have usernames\")\n    }\n\n");
    mdoc(&mut out, "username_opt");
    out.push_str("    #[must_use]\n    pub fn username_opt(&self) -> Option<&str> {\n        self.user.username.as_deref()\n    }\n\n");
    mdoc(&mut out, "mention_opt");
    out.push_str("    #[must_use]\n    pub fn mention_opt(&self) -> Option<String> {\n        self.user.mention()\n    }\n\n");
    mdoc(&mut out, "tme_url_opt");
    out.push_str("    #[must_use]\n    pub fn tme_url_opt(&self) -> Option<reqwest::Url> {\n        self.user.tme_url()\n    }\n\n");
    mdoc(&mut out, "mention");
    out.push_str("    #[must_use]\n    pub fn mention(&self) -> String {\n        format!(\"@{}\", self.username())\n    }\n\n");
    mdoc(&mut out, "tme_url");
    out.push_str("    #[must_use]\n    pub fn tme_url(&self) -> reqwest::Url {\n");
    if shared_url {
        out.push_str(
            r#"        // Delegates to the teloxide-url leaf (#215). Bots must have valid
        // usernames (see `username()`), so the expect mirrors the previous
        // parse unwrap on the same invariant.
        teloxide_url::profile_url(self.username())
            .expect("BotFullInfo username must be a valid Telegram username")
"#,
        );
    } else {
        out.push_str(
            r#"        format!("https://t.me/{}", self.username()).parse().unwrap()
"#,
        );
    }
    out.push_str("    }\n}\n\n");

    out.push_str("impl Deref for BotFullInfo {\n    type Target = User;\n\n    fn deref(&self) -> &Self::Target {\n        &self.user\n    }\n}\n\n");
    doc_lines(&mut out, "", &profile.alias_doc);
    out.push_str(&format!("pub type {} = BotFullInfo;\n", profile.alias_name));
    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

#[cfg(test)]
mod current_profile_tests {
    use super::*;

    #[test]
    fn current_profile_rejects_wire_or_documentation_drift() {
        let source = include_str!("../../tests/fixtures/teloxide-bot-full-info-profile.json");
        let mut profile = parse_bot_full_info_profile(source).unwrap();
        validate_current_profile(&profile).unwrap();
        profile
            .r#struct
            .fields
            .get_mut("active_usernames")
            .unwrap()
            .ty = "Vec<String>".into();
        assert!(validate_current_profile(&profile).is_err());
        let mut profile = parse_bot_full_info_profile(source).unwrap();
        profile.method_docs.get_mut("tme_url").unwrap().push('!');
        assert!(validate_current_profile(&profile).is_err());
    }
}
