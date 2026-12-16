// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `PollType` enum generation for the teloxide backend (P3):
//! teloxide derives the `Poll.type` string as a lowercase-renamed
//! enum. Validated against the contract `Poll.type` one_of.
//! Data comes from `tests/fixtures/teloxide-poll-type-enum-profile.json`
//! (extracted by `research/p3_extract_poll_type_enum.py`).

use serde::Deserialize;

use super::poll::PollWireMode;
use crate::contract::{Contract, ObjectKind, Ty};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PollTypeEnumProfile {
    pub enum_name: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    pub variants: Vec<String>,
}

pub fn parse_poll_type_enum_profile(text: &str) -> Result<PollTypeEnumProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn validate(contract: &Contract, profile: &PollTypeEnumProfile) -> Result<(), String> {
    if profile.enum_name != "PollType" {
        return Err(format!(
            "poll type enum module is dedicated to PollType, got {:?}",
            profile.enum_name
        ));
    }
    if !profile
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"lowercase\")]")
    {
        return Err("PollType: missing rename_all lowercase (wire-critical)".into());
    }
    {
        let uniq: std::collections::BTreeSet<&str> =
            profile.variants.iter().map(|s| s.as_str()).collect();
        if uniq.len() != profile.variants.len() || profile.variants.is_empty() {
            return Err("PollType: variants empty or duplicated".into());
        }
    }
    let poll = contract
        .objects
        .iter()
        .find(|o| o.name == "Poll")
        .ok_or_else(|| "contract has no object Poll".to_string())?;
    let ObjectKind::Struct(cfields) = &poll.kind else {
        return Err("Poll is not a struct object in the contract".into());
    };
    let type_f = cfields
        .iter()
        .find(|f| f.name == "type")
        .ok_or_else(|| "Poll.type missing in contract".to_string())?;
    let one_of: &[String] = match &type_f.ty {
        Ty::Str { one_of, .. } => one_of,
        other => {
            return Err(format!(
                "Poll.type: contract type must be string enum, got {other:?}"
            ));
        }
    };
    let expect: Vec<String> = profile
        .variants
        .iter()
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let mut sorted_expect = expect.clone();
    sorted_expect.sort();
    let mut sorted_one_of: Vec<String> = one_of.to_vec();
    sorted_one_of.sort();
    if sorted_expect != sorted_one_of {
        return Err(format!(
            "PollType: lowercase variants {sorted_expect:?} != contract Poll.type one_of {sorted_one_of:?}"
        ));
    }
    Ok(())
}

pub fn generate_poll_type_enum_file(
    contract: &Contract,
    profile: &PollTypeEnumProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    generate_poll_type_enum_file_for_mode(
        contract,
        profile,
        PollWireMode::Legacy,
        rustfmt,
        rustfmt_toml,
    )
}

pub fn generate_poll_type_enum_file_for_mode(
    contract: &Contract,
    profile: &PollTypeEnumProfile,
    mode: PollWireMode,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let mut out = String::new();
    out.push_str("use serde::{Deserialize, Serialize};\n\n");
    for a in &profile.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str(&format!("pub enum {} {{\n", profile.enum_name));
    for v in &profile.variants {
        out.push_str(&format!("    {v},\n"));
    }
    out.push_str("}\n");
    let mut out = super::reformat(out, rustfmt, rustfmt_toml);
    if mode == PollWireMode::SeparateReported {
        // The conversion enumerates every known outgoing variant.
        if profile.variants != ["Quiz", "Regular"] {
            return Err("ReportedPollType: known variants must match Quiz and Regular".into());
        }
        out.push('\n');
        // This is a fixed, preformatted production template. Do not run
        // the one-line generator formatter over its migration doctests.
        out.push_str(include_str!("templates/reported_poll_type.rs"));
    }
    Ok(out)
}
