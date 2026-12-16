// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `Update` generation for the teloxide backend (P3): the
//! segmented file model — parsed structs/enums regenerated from
//! the profile, impl/free-fn segments emitted verbatim from the
//! captured teloxide text (custom Deserialize visitor, kind
//! decoding, stored-update quarantining). Prefix lines
//! (docs/attrs/comments) are emitted verbatim before each
//! segment. Data comes from
//! `tests/fixtures/teloxide-update-profile.json` (extracted by
//! `research/p3_extract_segments.py` on update.rs).

use super::segment_model::Segment;
use serde::Deserialize;

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UpdateProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub segments: Vec<Segment>,
}

/// Pinned docs/attrs fingerprint over all segments (see
/// `segment_model::segment_docs_fingerprint`).
pub const UPDATE_DOCS_SHA256: &str =
    "623ed418bdc82aa3ad8a06616c1e148f923319284eb62f142d0ae38257554939";

pub fn parse_update_profile(text: &str) -> Result<UpdateProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn validate(contract: &crate::contract::Contract, profile: &UpdateProfile) -> Result<(), String> {
    {
        let fp = super::segment_model::segment_docs_fingerprint(
            &profile.segments,
            "Update",
            &profile.header_uses,
            &profile.header_blank_after,
        );
        if fp != UPDATE_DOCS_SHA256 {
            return Err(format!(
                "Update: docs fingerprint {fp} != pinned {UPDATE_DOCS_SHA256} (doc/attrs mutation)"
            ));
        }
    }
    if profile.header_uses.is_empty() {
        return Err("Message: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "Message: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let (n_struct, n_enum, n_raw) =
        profile
            .segments
            .iter()
            .fold((0, 0, 0), |(s, e, r), seg| match seg.kind.as_str() {
                "struct" => (s + 1, e, r),
                "enum" => (s, e + 1, r),
                _ => (s, e, r + 1),
            });
    if (n_struct, n_enum, n_raw) != (4, 2, 20) {
        return Err(format!(
            "Update: segment counts (struct={n_struct}, enum={n_enum}, raw={n_raw}) != pinned (4, 2, 20)"
        ));
    }
    let first = &profile.segments[0];
    if first.kind != "struct" || first.name != "Update" {
        return Err("Update: first segment must be the Update struct".into());
    }
    if first.field_order != ["id", "kind"] {
        return Err(format!(
            "Update: field order {:?} != [id, kind]",
            first.field_order
        ));
    }
    let id_f = first
        .fields
        .get("id")
        .ok_or_else(|| "Update: no id field".to_string())?;
    if id_f.ty != "UpdateId" || !id_f.attrs.iter().any(|a| a.contains("update_id")) {
        return Err("Update.id: must be UpdateId renamed to update_id".into());
    }
    let kind_f = first
        .fields
        .get("kind")
        .ok_or_else(|| "Update: no kind field".to_string())?;
    if kind_f.ty != "UpdateKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err("Update.kind: must be flattened UpdateKind (wire-critical)".into());
    }
    let kind_seg = profile
        .segments
        .iter()
        .find(|s| s.name == "UpdateKind")
        .ok_or_else(|| "Update: UpdateKind segment missing".to_string())?;
    super::segment_model::check_raw_no_cfg_test(&profile.segments, "Update")?;
    super::segment_model::check_segment_permutations(&profile.segments, "Update")?;
    // Contract agreement: update_id + UpdateKind variant wire names.
    {
        let obj = contract
            .objects
            .iter()
            .find(|o| o.name == "Update")
            .ok_or_else(|| "contract has no object Update".to_string())?;
        let crate::contract::ObjectKind::Struct(cfields) = &obj.kind else {
            return Err("Update is not a struct object in the contract".into());
        };
        super::pin_field_kinds(
            "Update",
            cfields,
            &[
                ("update_id", "int", true),
                ("message", "ref:Message", false),
                ("edited_message", "ref:Message", false),
                ("channel_post", "ref:Message", false),
                ("edited_channel_post", "ref:Message", false),
                ("business_connection", "ref:BusinessConnection", false),
                ("business_message", "ref:Message", false),
                ("edited_business_message", "ref:Message", false),
                (
                    "deleted_business_messages",
                    "ref:BusinessMessagesDeleted",
                    false,
                ),
                ("guest_message", "ref:Message", false),
                ("message_reaction", "ref:MessageReactionUpdated", false),
                (
                    "message_reaction_count",
                    "ref:MessageReactionCountUpdated",
                    false,
                ),
                ("inline_query", "ref:InlineQuery", false),
                ("chosen_inline_result", "ref:ChosenInlineResult", false),
                ("callback_query", "ref:CallbackQuery", false),
                ("widget_query", "ref:WidgetQuery", false),
                ("shared_widget_query", "ref:SharedWidgetQuery", false),
                ("shipping_query", "ref:ShippingQuery", false),
                ("pre_checkout_query", "ref:PreCheckoutQuery", false),
                ("purchased_paid_media", "ref:PaidMediaPurchased", false),
                ("poll", "ref:Poll", false),
                ("poll_answer", "ref:PollAnswer", false),
                ("my_chat_member", "ref:ChatMemberUpdated", false),
                ("chat_member", "ref:ChatMemberUpdated", false),
                ("chat_join_request", "ref:ChatJoinRequest", false),
                ("chat_boost", "ref:ChatBoostUpdated", false),
                ("removed_chat_boost", "ref:ChatBoostRemoved", false),
                ("managed_bot", "ref:ManagedBotUpdated", false),
                ("subscription", "ref:BotSubscriptionUpdated", false),
                (
                    "stopped_message_generation",
                    "ref:MessageGenerationStopped",
                    false,
                ),
            ],
        )?;
        super::pin_unbounded("Update", cfields, &["update_id"])?;
        let contract_names: std::collections::BTreeSet<&str> =
            cfields.iter().map(|f| f.name.as_str()).collect();
        for f in cfields.iter() {
            if f.name == "update_id"
                && !(f.required && matches!(&f.ty, crate::contract::Ty::Int { .. }))
            {
                return Err(format!(
                    "Update.update_id: contract must be required integer (required={}, ty={:?})",
                    f.required, f.ty
                ));
            }
        }
        let mut union: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        union.insert("update_id".to_string());
        for v in &kind_seg.variants {
            // Teloxide-internal error variants have no contract field.
            if matches!(v.variant.as_str(), "Error" | "Malformed") {
                continue;
            }
            let mut snake = String::new();
            for (i, c) in v.variant.chars().enumerate() {
                if c.is_ascii_uppercase() && i > 0 {
                    snake.push('_');
                }
                snake.push(c.to_ascii_lowercase());
            }
            union.insert(snake);
        }
        let union_refs: std::collections::BTreeSet<&str> =
            union.iter().map(|s| s.as_str()).collect();
        if union_refs != contract_names {
            return Err(format!(
                "Update: teloxide field union {union_refs:?} != contract fields {contract_names:?}"
            ));
        }
    }
    if kind_seg.variants.len() != 31 {
        return Err(format!(
            "UpdateKind: {} variants != pinned 31",
            kind_seg.variants.len()
        ));
    }
    Ok(())
}

pub fn generate_update_file(
    contract: &crate::contract::Contract,
    profile: &UpdateProfile,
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

    for (idx, seg) in profile.segments.iter().enumerate() {
        if idx > 0 && seg.blank_before {
            out.push('\n');
        }
        match seg.kind.as_str() {
            "struct" => {
                super::segment_model::emit_struct(&mut out, seg);
            }
            "enum" => {
                super::segment_model::emit_enum(&mut out, seg, true);
            }
            "raw" => {
                super::segment_model::emit_prefix(&mut out, seg);
                out.push_str(&seg.text);
                out.push('\n');
            }
            other => return Err(format!("unknown segment kind {other}")),
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
