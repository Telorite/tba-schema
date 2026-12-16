// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `Poll` family generation for the teloxide backend (P3):
//! `PollId` transparent newtype, `Poll`, `PollOption`, and
//! `Poll::mentioned_users`. Teloxide diverges from the documented
//! contract in two classified ways captured in the profile:
//! `Poll.type` is renamed to `poll_type: PollType`, and
//! `correct_option_id` is a fork-only field absent from the
//! documented IR. All data comes from the compatibility profile
//! (`tests/fixtures/teloxide-poll-profile.json`, extracted by
//! `research/p3_extract_poll.py`); `mentioned_users` body is fixed
//! scaffolding over profile-validated fields. The handwritten
//! `#[cfg(test)]` module is excluded by the harness.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PollProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    pub poll_id: PollIdEntry,
    pub poll: StructEntry,
    pub poll_option: StructEntry,
    #[serde(default)]
    pub mentioned_users_doc: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct PollIdEntry {
    pub inner_type: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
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

pub fn parse_poll_profile(text: &str) -> Result<PollProfile, String> {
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
        for part in a
            .trim_start_matches("#[serde(")
            .trim_end_matches(")]")
            .split(',')
        {
            let part = part.trim();
            if let Some(v) = part.strip_prefix("rename = \"") {
                return Some(v.trim_end_matches('"').to_string());
            }
        }
    }
    None
}

fn check_struct(
    contract: &Contract,
    type_name: &str,
    entry: &StructEntry,
    renames: &BTreeMap<String, String>,
    fork_only_allowed: &[&str],
) -> Result<(), String> {
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == type_name)
        .ok_or_else(|| format!("contract has no object {type_name}"))?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err(format!(
            "{type_name} is not a struct object in the contract"
        ));
    };
    match type_name {
        "Poll" => {
            super::pin_field_kinds(
                "Poll",
                cfields,
                &[
                    ("id", "string", true),
                    ("question", "string", true),
                    ("question_entities", "array:ref:MessageEntity", false),
                    ("options", "array:ref:PollOption", true),
                    ("total_voter_count", "int", true),
                    ("is_closed", "bool:plain", true),
                    ("is_anonymous", "bool:plain", true),
                    ("type", "string", true),
                    ("allows_multiple_answers", "bool:plain", true),
                    ("allows_revoting", "bool:plain", true),
                    ("members_only", "bool:plain", true),
                    ("country_codes", "array:string", false),
                    ("correct_option_ids", "array:int", false),
                    ("explanation", "string", false),
                    ("explanation_entities", "array:ref:MessageEntity", false),
                    ("explanation_media", "ref:PollMedia", false),
                    ("open_period", "int", false),
                    ("close_date", "int", false),
                    ("description", "string", false),
                    ("description_entities", "array:ref:MessageEntity", false),
                    ("media", "ref:PollMedia", false),
                ],
            )?;
            super::pin_string_one_of("Poll", cfields, "type", &["regular", "quiz"])?;
            super::pin_string_len("Poll", cfields, "question", Some(1), Some(300))?;
            super::pin_string_len("Poll", cfields, "explanation", Some(0), Some(200))?;
            // Profile-side width pins (contract pin_unbounded alone
            // does not stop a profile ty mutation).
            for (fname, expect_ty) in [
                ("total_voter_count", "u32"),
                ("correct_option_ids", "Option<Vec<u8>>"),
                ("correct_option_id", "Option<u8>"),
                ("open_period", "Option<Seconds>"),
                ("close_date", "Option<DateTime<Utc>>"),
            ] {
                let f = entry
                    .fields
                    .get(fname)
                    .ok_or_else(|| format!("Poll.{fname}: missing in profile"))?;
                if f.ty != expect_ty {
                    return Err(format!(
                        "Poll.{fname}: profile type pinned to {expect_ty}, got {}",
                        f.ty
                    ));
                }
            }
            super::pin_unbounded(
                "Poll",
                cfields,
                &[
                    "total_voter_count",
                    "correct_option_ids",
                    "open_period",
                    "close_date",
                ],
            )?;
        }
        "PollOption" => {
            super::pin_field_kinds(
                "PollOption",
                cfields,
                &[
                    ("persistent_id", "string", true),
                    ("text", "string", true),
                    ("text_entities", "array:ref:MessageEntity", false),
                    ("media", "ref:PollMedia", false),
                    ("voter_count", "int", true),
                    ("added_by_user", "ref:User", false),
                    ("added_by_chat", "ref:Chat", false),
                    ("addition_date", "int", false),
                ],
            )?;
            super::pin_string_len("PollOption", cfields, "text", Some(1), Some(100))?;
            super::pin_unbounded("PollOption", cfields, &["voter_count", "addition_date"])?;
            {
                let f = entry
                    .fields
                    .get("voter_count")
                    .ok_or_else(|| "PollOption.voter_count: missing in profile".to_string())?;
                if f.ty != "u32" {
                    return Err(format!(
                        "PollOption.voter_count: profile type pinned to u32, got {}",
                        f.ty
                    ));
                }
            }
        }
        _ => {}
    }
    let teloxide_of = |wire: &str| -> String {
        renames
            .get(wire)
            .cloned()
            .unwrap_or_else(|| wire.to_string())
    };
    let mut want: Vec<String> = cfields.iter().map(|f| teloxide_of(&f.name)).collect();
    for extra in fork_only_allowed {
        want.push(extra.to_string());
    }
    let got: std::collections::BTreeSet<&str> = entry.fields.keys().map(|s| s.as_str()).collect();
    let want_set: std::collections::BTreeSet<&str> = want.iter().map(|s| s.as_str()).collect();
    if got != want_set {
        return Err(format!(
            "{type_name}: profile fields {got:?} != contract (renamed) + fork-only {want_set:?}"
        ));
    }
    let order_set: std::collections::BTreeSet<&str> =
        entry.field_order.iter().map(|s| s.as_str()).collect();
    if order_set != got || entry.field_order.len() != got.len() {
        return Err(format!(
            "{type_name}: field_order is not a permutation of profile fields"
        ));
    }
    // Rename attrs in profile must agree with the rename map.
    for (wire, teloxide_name) in renames {
        let f = entry
            .fields
            .get(teloxide_name)
            .ok_or_else(|| format!("{type_name}: renamed field {teloxide_name} missing"))?;
        if rename_of(&f.attrs).as_deref() != Some(wire.as_str()) {
            return Err(format!(
                "{type_name}.{teloxide_name}: rename attr must be {wire:?}"
            ));
        }
    }
    Ok(())
}

fn validate(contract: &Contract, profile: &PollProfile) -> Result<(), String> {
    if profile.header_uses.is_empty() || !profile.header_uses[0].starts_with("use crate::types::") {
        return Err(
            "Poll: header_uses must be non-empty and start with the crate::types import".into(),
        );
    }
    if profile.poll_id.inner_type != "String"
        || !profile
            .poll_id
            .struct_attrs
            .iter()
            .any(|a| a == "#[serde(transparent)]")
    {
        return Err("PollId: must be transparent String newtype".into());
    }
    let mut poll_renames = BTreeMap::new();
    poll_renames.insert("type".to_string(), "poll_type".to_string());
    check_struct(
        contract,
        "Poll",
        &profile.poll,
        &poll_renames,
        &["correct_option_id"],
    )?;
    check_struct(
        contract,
        "PollOption",
        &profile.poll_option,
        &BTreeMap::new(),
        &[],
    )?;
    // mentioned_users scaffolding field references.
    for f in [
        "question_entities",
        "options",
        "explanation_entities",
        "description_entities",
    ] {
        if !profile.poll.fields.contains_key(f) {
            return Err(format!("Poll: mentioned_users needs field {f}"));
        }
    }
    for f in ["text_entities", "added_by_user"] {
        if !profile.poll_option.fields.contains_key(f) {
            return Err(format!("PollOption: mentioned_users needs field {f}"));
        }
    }
    if profile.mentioned_users_doc.is_empty() {
        return Err("Poll::mentioned_users doc missing in profile".into());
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

/// Poll wire compatibility selected from the explicitly pinned input checkout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PollWireMode {
    Legacy,
    SeparateReported,
}

/// Reject incoherent source layouts instead of silently reverting to legacy.
pub fn poll_wire_mode(existing: &BTreeMap<String, String>) -> Result<PollWireMode, String> {
    if existing.is_empty() {
        return Ok(PollWireMode::Legacy);
    }
    let parse = |path: &str| {
        let source = existing
            .get(path)
            .ok_or_else(|| format!("Poll wire mode: missing {path} in existing checkout"))?;
        syn::parse_file(source).map_err(|e| format!("Poll wire mode: cannot parse {path}: {e}"))
    };
    let poll = parse("types/poll.rs")?;
    let poll_type = parse("types/poll_type.rs")?;
    let poll_struct = poll
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Struct(item) if item.ident == "Poll" => Some(item),
            _ => None,
        })
        .ok_or_else(|| "Poll wire mode: missing Poll struct".to_string())?;
    let field = poll_struct
        .fields
        .iter()
        .find(|field| {
            field
                .ident
                .as_ref()
                .is_some_and(|ident| ident == "poll_type")
        })
        .ok_or_else(|| "Poll wire mode: missing Poll.poll_type".to_string())?;
    let syn::Type::Path(field_ty) = &field.ty else {
        return Err("Poll wire mode: expected Poll.poll_type path".into());
    };
    let has_enum = |name: &str| {
        poll_type
            .items
            .iter()
            .any(|item| matches!(item, syn::Item::Enum(item) if item.ident == name))
    };
    if !has_enum("PollType") {
        return Err("Poll wire mode: missing closed outgoing PollType enum".into());
    }
    if field_ty.qself.is_none() {
        if field_ty.path.is_ident("PollType") && !has_enum("ReportedPollType") {
            return Ok(PollWireMode::Legacy);
        }
        if field_ty.path.is_ident("ReportedPollType") && has_enum("ReportedPollType") {
            return Ok(PollWireMode::SeparateReported);
        }
    }
    Err("Poll wire mode: inconsistent Poll.poll_type / ReportedPollType shape".into())
}

pub fn generate_poll_file(
    contract: &Contract,
    profile: &PollProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_poll_file_for_mode(
        contract,
        profile,
        PollWireMode::Legacy,
        rustfmt,
        rustfmt_toml,
    )
}

pub fn generate_poll_file_for_mode(
    contract: &Contract,
    profile: &PollProfile,
    mode: PollWireMode,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut poll = profile.poll.clone();
    let mut uses = profile.header_uses.clone();
    let field = poll
        .fields
        .get_mut("poll_type")
        .expect("validated Poll.poll_type");
    if field.ty != "PollType" {
        return Err("Poll.poll_type: legacy profile must use the pinned PollType".into());
    }
    if mode == PollWireMode::SeparateReported {
        let mut changed = false;
        for line in &mut uses {
            if let Some((before, after)) = line.split_once(", PollType,") {
                if changed {
                    return Err("Poll.poll_type: duplicated PollType import in profile".into());
                }
                *line = format!("{before}, ReportedPollType,{after}");
                changed = true;
            }
        }
        if !changed {
            return Err("Poll.poll_type: missing pinned PollType import in profile".into());
        }
        field.ty = "ReportedPollType".into();
        field.doc =
            Some("Reported poll type; preserves tags not yet recognized by this library.".into());
    }
    let mut out = String::new();
    for (i, line) in uses.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if i == 0 && line.starts_with("use crate::types::") {
            out.push('\n');
        }
    }
    out.push('\n');

    // PollId newtype
    doc_lines(&mut out, "", &profile.poll_id.struct_doc);
    for a in &profile.poll_id.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!(
        "pub struct PollId(pub {});\n\n",
        profile.poll_id.inner_type
    ));

    emit_struct(&mut out, "Poll", &poll);
    out.push('\n');
    emit_struct(&mut out, "PollOption", &profile.poll_option);
    out.push('\n');

    // mentioned_users (fixed scaffolding over validated fields)
    out.push_str("impl Poll {\n");
    doc_lines(&mut out, "    ", &profile.mentioned_users_doc);
    out.push_str("    pub fn mentioned_users(&self) -> impl Iterator<Item = &User> {\n");
    out.push_str("        use crate::util::{flatten, mentioned_users_from_entities};\n\n");
    out.push_str(
        "        flatten(self.question_entities.as_deref().map(mentioned_users_from_entities))\n",
    );
    out.push_str("            .chain(self.options.iter().flat_map(|option| {\n");
    out.push_str("                flatten(option.text_entities.as_deref().map(mentioned_users_from_entities))\n");
    out.push_str("                    .chain(option.added_by_user.as_ref())\n");
    out.push_str("            }))\n");
    out.push_str("            .chain(flatten(self.explanation_entities.as_deref().map(mentioned_users_from_entities)))\n");
    out.push_str("            .chain(flatten(self.description_entities.as_deref().map(mentioned_users_from_entities)))\n");
    out.push_str("    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

#[cfg(test)]
mod tests {
    use super::{PollWireMode, poll_wire_mode};
    use std::collections::BTreeMap;

    #[test]
    fn checkout_poll_modes_require_coherent_types() {
        let f = |poll, types| {
            BTreeMap::from([
                ("types/poll.rs".into(), poll),
                ("types/poll_type.rs".into(), types),
            ])
        };
        let legacy = String::from("pub enum PollType { Quiz, Regular }");
        let current =
            format!("{legacy} pub enum ReportedPollType {{ Quiz, Regular, Unknown(String) }}");
        let p_legacy = String::from("pub struct Poll { pub poll_type: PollType }");
        let p_current = String::from("pub struct Poll { pub poll_type: ReportedPollType }");

        assert_eq!(
            poll_wire_mode(&BTreeMap::new()).unwrap(),
            PollWireMode::Legacy
        );
        assert_eq!(
            poll_wire_mode(&f(p_legacy.clone(), legacy.clone())).unwrap(),
            PollWireMode::Legacy
        );
        assert_eq!(
            poll_wire_mode(&f(p_current.clone(), current.clone())).unwrap(),
            PollWireMode::SeparateReported
        );
        assert!(poll_wire_mode(&f(p_current, legacy)).is_err());
        assert!(poll_wire_mode(&f(p_legacy, current)).is_err());
    }
}
