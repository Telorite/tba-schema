// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `Message` generation for the teloxide backend (P3): the
//! segmented file model — parsed structs/enums regenerated from
//! the profile, impl/free-fn segments emitted verbatim from the
//! captured teloxide text (their bodies are handwritten extension
//! logic: custom Debug, content classification, media kind
//! decoding, accessors). Prefix lines (docs/attrs/comments) are
//! emitted verbatim before each segment. Data comes from
//! `tests/fixtures/teloxide-message-profile.json` (extracted by
//! `research/p3_extract_segments.py`).

use super::segment_model::Segment;
use serde::Deserialize;

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MessageProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub segments: Vec<Segment>,
}

/// Pinned docs/attrs fingerprint over all segments (see
/// `segment_model::segment_docs_fingerprint`).
pub const MESSAGE_DOCS_SHA256: &str =
    "793699858e0df428dce1e1e46d61d6037191fb4f669249399b25e3101293462a";

pub fn parse_message_profile(text: &str) -> Result<MessageProfile, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn validate(contract: &crate::contract::Contract, profile: &MessageProfile) -> Result<(), String> {
    {
        let fp = super::segment_model::segment_docs_fingerprint(
            &profile.segments,
            "Message",
            &profile.header_uses,
            &profile.header_blank_after,
        );
        if fp != MESSAGE_DOCS_SHA256 {
            return Err(format!(
                "Message: docs fingerprint {fp} != pinned {MESSAGE_DOCS_SHA256} (doc/attrs mutation)"
            ));
        }
    }
    use std::collections::BTreeSet;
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
    if (n_struct, n_enum, n_raw) != (85, 4, 41) {
        return Err(format!(
            "Message: segment counts (struct={n_struct}, enum={n_enum}, raw={n_raw}) != pinned (85, 4, 41)"
        ));
    }
    let first = &profile.segments[0];
    if first.kind != "struct" || first.name != "Message" {
        return Err("Message: first segment must be the Message struct".into());
    }
    // Message wrapper pins.
    if first.field_order.first().map(|s| s.as_str()) != Some("id")
        || first.field_order.last().map(|s| s.as_str()) != Some("kind")
    {
        return Err(format!(
            "Message: field order {:?} must start id / end kind",
            first.field_order
        ));
    }
    for (fname, expect_ty) in [("id", "MessageId"), ("kind", "MessageKind")] {
        let f = first
            .fields
            .get(fname)
            .ok_or_else(|| format!("Message: no {fname} field"))?;
        if f.ty != expect_ty || f.attrs != ["#[serde(flatten)]"] {
            return Err(format!(
                "Message.{fname}: must be flattened {expect_ty} (wire-critical)"
            ));
        }
    }
    let keys: BTreeSet<&str> = first.fields.keys().map(|s| s.as_str()).collect();
    let order_set: BTreeSet<&str> = first.field_order.iter().map(|s| s.as_str()).collect();
    if keys != order_set || first.field_order.len() != keys.len() {
        return Err("Message: fields keys != field_order set".into());
    }
    // MessageKind untagged pin.
    let kind_seg = profile
        .segments
        .iter()
        .find(|s| s.name == "MessageKind")
        .ok_or_else(|| "Message: MessageKind segment missing".to_string())?;
    if kind_seg.kind != "enum" || !kind_seg.attrs.iter().any(|a| a == "#[serde(untagged)]") {
        return Err("MessageKind: must be untagged enum (wire-critical)".into());
    }
    if kind_seg.variants.len() != 62 {
        return Err(format!(
            "MessageKind: {} variants != pinned 62",
            kind_seg.variants.len()
        ));
    }
    if kind_seg.variants.last().map(|v| v.variant.as_str()) != Some("Unknown") {
        return Err("MessageKind: last variant must be Unknown".into());
    }
    if !kind_seg
        .prefix
        .iter()
        .any(|l| l.trim() == "#[serde(untagged)]")
    {
        return Err("MessageKind: prefix missing #[serde(untagged)] (emitted copy)".into());
    }
    super::segment_model::check_raw_no_cfg_test(&profile.segments, "Message")?;
    super::segment_model::check_segment_permutations(&profile.segments, "Message")?;
    // Strictness parity with the pre-unification profile schema:
    // `inline` variants are an Update-only form; any presence in
    // the message profile is rejected (deny_unknown_fields did).
    for seg in &profile.segments {
        for v in &seg.variants {
            if v.inline.is_some() {
                return Err(format!(
                    "Message enum {}.{}: inline variant key not allowed in message profile",
                    seg.name, v.variant
                ));
            }
        }
    }
    // Contract union agreement: own (mapped) + MessageCommon + kind payload fields.
    {
        let obj = contract
            .objects
            .iter()
            .find(|o| o.name == "Message")
            .ok_or_else(|| "contract has no object Message".to_string())?;
        let crate::contract::ObjectKind::Struct(cfields) = &obj.kind else {
            return Err("Message is not a struct object in the contract".into());
        };
        super::pin_field_kinds(
            "Message",
            cfields,
            &[
                ("message_id", "int", true),
                ("message_thread_id", "int", false),
                ("direct_messages_topic", "ref:DirectMessagesTopic", false),
                ("from", "ref:User", false),
                ("sender_chat", "ref:Chat", false),
                ("sender_boost_count", "int", false),
                ("sender_business_bot", "ref:User", false),
                ("sender_tag", "string", false),
                ("receiver_user", "ref:User", false),
                ("ephemeral_message_id", "int", false),
                ("date", "int", true),
                ("guest_query_id", "string", false),
                ("business_connection_id", "string", false),
                ("chat", "ref:Chat", true),
                ("forward_origin", "ref:MessageOrigin", false),
                ("is_topic_message", "bool:true", false),
                ("is_automatic_forward", "bool:true", false),
                ("reply_to_message", "ref:Message", false),
                ("external_reply", "ref:ExternalReplyInfo", false),
                ("quote", "ref:TextQuote", false),
                ("reply_to_story", "ref:Story", false),
                ("reply_to_checklist_task_id", "int", false),
                ("reply_to_poll_option_id", "string", false),
                ("via_bot", "ref:User", false),
                ("guest_bot_caller_user", "ref:User", false),
                ("guest_bot_caller_chat", "ref:Chat", false),
                ("edit_date", "int", false),
                ("has_protected_content", "bool:true", false),
                ("is_from_offline", "bool:true", false),
                ("is_paid_post", "bool:true", false),
                ("media_group_id", "string", false),
                ("author_signature", "string", false),
                ("paid_star_count", "int", false),
                ("text", "string", false),
                ("entities", "array:ref:MessageEntity", false),
                ("link_preview_options", "ref:LinkPreviewOptions", false),
                ("suggested_post_info", "ref:SuggestedPostInfo", false),
                ("effect_id", "string", false),
                ("rich_message", "ref:RichMessage", false),
                ("animation", "ref:Animation", false),
                ("audio", "ref:Audio", false),
                ("document", "ref:Document", false),
                ("live_photo", "ref:LivePhoto", false),
                ("paid_media", "ref:PaidMediaInfo", false),
                ("photo", "array:ref:PhotoSize", false),
                ("sticker", "ref:Sticker", false),
                ("story", "ref:Story", false),
                ("video", "ref:Video", false),
                ("video_note", "ref:VideoNote", false),
                ("voice", "ref:Voice", false),
                ("widget", "ref:Widget", false),
                ("caption", "string", false),
                ("caption_entities", "array:ref:MessageEntity", false),
                ("show_caption_above_media", "bool:true", false),
                ("has_media_spoiler", "bool:true", false),
                ("checklist", "ref:Checklist", false),
                ("contact", "ref:Contact", false),
                ("dice", "ref:Dice", false),
                ("game", "ref:Game", false),
                ("poll", "ref:Poll", false),
                ("venue", "ref:Venue", false),
                ("location", "ref:Location", false),
                ("new_chat_members", "array:ref:User", false),
                ("left_chat_member", "ref:User", false),
                ("chat_owner_left", "ref:ChatOwnerLeft", false),
                ("chat_owner_changed", "ref:ChatOwnerChanged", false),
                ("new_chat_title", "string", false),
                ("new_chat_photo", "array:ref:PhotoSize", false),
                ("delete_chat_photo", "bool:true", false),
                ("group_chat_created", "bool:true", false),
                ("supergroup_chat_created", "bool:true", false),
                ("channel_chat_created", "bool:true", false),
                (
                    "message_auto_delete_timer_changed",
                    "ref:MessageAutoDeleteTimerChanged",
                    false,
                ),
                ("migrate_to_chat_id", "int", false),
                ("migrate_from_chat_id", "int", false),
                ("pinned_message", "ref:MaybeInaccessibleMessage", false),
                ("invoice", "ref:Invoice", false),
                ("successful_payment", "ref:SuccessfulPayment", false),
                ("refunded_payment", "ref:RefundedPayment", false),
                ("users_shared", "ref:UsersShared", false),
                ("chat_shared", "ref:ChatShared", false),
                ("gift", "ref:GiftInfo", false),
                ("unique_gift", "ref:UniqueGiftInfo", false),
                ("gift_upgrade_sent", "ref:GiftInfo", false),
                ("connected_website", "string", false),
                ("write_access_allowed", "ref:WriteAccessAllowed", false),
                ("passport_data", "ref:PassportData", false),
                (
                    "proximity_alert_triggered",
                    "ref:ProximityAlertTriggered",
                    false,
                ),
                ("boost_added", "ref:ChatBoostAdded", false),
                ("chat_background_set", "ref:ChatBackground", false),
                ("checklist_tasks_done", "ref:ChecklistTasksDone", false),
                ("checklist_tasks_added", "ref:ChecklistTasksAdded", false),
                ("community_chat_added", "ref:CommunityChatAdded", false),
                ("community_chat_joined", "ref:CommunityChatJoined", false),
                ("community_chat_removed", "ref:CommunityChatRemoved", false),
                (
                    "direct_message_price_changed",
                    "ref:DirectMessagePriceChanged",
                    false,
                ),
                ("forum_topic_created", "ref:ForumTopicCreated", false),
                ("forum_topic_edited", "ref:ForumTopicEdited", false),
                ("forum_topic_closed", "ref:ForumTopicClosed", false),
                ("forum_topic_reopened", "ref:ForumTopicReopened", false),
                (
                    "general_forum_topic_hidden",
                    "ref:GeneralForumTopicHidden",
                    false,
                ),
                (
                    "general_forum_topic_unhidden",
                    "ref:GeneralForumTopicUnhidden",
                    false,
                ),
                ("giveaway_created", "ref:GiveawayCreated", false),
                ("giveaway", "ref:Giveaway", false),
                ("giveaway_winners", "ref:GiveawayWinners", false),
                ("giveaway_completed", "ref:GiveawayCompleted", false),
                ("managed_bot_created", "ref:ManagedBotCreated", false),
                (
                    "paid_message_price_changed",
                    "ref:PaidMessagePriceChanged",
                    false,
                ),
                ("paid_messages_waived", "ref:PaidMessagesWaived", false),
                ("poll_option_added", "ref:PollOptionAdded", false),
                ("poll_option_deleted", "ref:PollOptionDeleted", false),
                (
                    "suggested_post_approved",
                    "ref:SuggestedPostApproved",
                    false,
                ),
                (
                    "suggested_post_approval_failed",
                    "ref:SuggestedPostApprovalFailed",
                    false,
                ),
                (
                    "suggested_post_declined",
                    "ref:SuggestedPostDeclined",
                    false,
                ),
                ("suggested_post_paid", "ref:SuggestedPostPaid", false),
                (
                    "suggested_post_refunded",
                    "ref:SuggestedPostRefunded",
                    false,
                ),
                ("ton_wallet_transfer", "ref:TonWalletTransfer", false),
                ("video_chat_scheduled", "ref:VideoChatScheduled", false),
                ("video_chat_started", "ref:VideoChatStarted", false),
                ("video_chat_ended", "ref:VideoChatEnded", false),
                (
                    "video_chat_participants_invited",
                    "ref:VideoChatParticipantsInvited",
                    false,
                ),
                ("web_app_data", "ref:WebAppData", false),
                ("reply_markup", "ref:InlineKeyboardMarkup", false),
            ],
        )?;
        super::pin_unbounded(
            "Message",
            cfields,
            &[
                "message_id",
                "message_thread_id",
                "sender_boost_count",
                "ephemeral_message_id",
                "date",
                "reply_to_checklist_task_id",
                "edit_date",
                "paid_star_count",
                "migrate_to_chat_id",
                "migrate_from_chat_id",
            ],
        )?;
        let contract_names: std::collections::BTreeSet<&str> =
            cfields.iter().map(|f| f.name.as_str()).collect();
        // Own-field type/requiredness pins.
        for f in cfields.iter() {
            let ok = match f.name.as_str() {
                "message_id" | "message_thread_id" | "date" => {
                    matches!(&f.ty, crate::contract::Ty::Int { .. })
                        && (f.name != "message_thread_id" || !f.required)
                        && (f.name == "message_thread_id" || f.required)
                }
                "chat" => f.required && matches!(&f.ty, crate::contract::Ty::Ref(n) if n == "Chat"),
                _ => true,
            };
            if !ok {
                return Err(format!(
                    "Message.{}: contract type/requiredness drift (required={}, ty={:?})",
                    f.name, f.required, f.ty
                ));
            }
        }
        let mut union: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for f in &first.field_order {
            match f.as_str() {
                "id" => {
                    union.insert("message_id");
                }
                "thread_id" => {
                    union.insert("message_thread_id");
                }
                "kind" => {}
                other => {
                    union.insert(other);
                }
            }
        }
        let common = profile
            .segments
            .iter()
            .find(|s| s.name == "MessageCommon")
            .ok_or_else(|| "Message: MessageCommon segment missing".to_string())?;
        for f in &common.field_order {
            // api_kwargs/media_kind are teloxide-internal flattened
            // helpers, not contract fields; media_kind expands below.
            if !matches!(f.as_str(), "api_kwargs" | "media_kind") {
                union.insert(f.as_str());
            }
        }
        // Expand MediaKind payload structs into the union.
        if let Some(mk) = profile.segments.iter().find(|s| s.name == "MediaKind") {
            for v in &mk.variants {
                if let Some(p) = &v.payload {
                    let base = p
                        .strip_prefix("Box<")
                        .and_then(|s| s.strip_suffix('>'))
                        .unwrap_or(p);
                    if base == "ChatMigration" {
                        union.insert("migrate_to_chat_id");
                        union.insert("migrate_from_chat_id");
                        continue;
                    }
                    if let Some(seg) = profile.segments.iter().find(|s| s.name == base) {
                        for f in &seg.field_order {
                            union.insert(f.as_str());
                        }
                    }
                }
            }
        }
        for v in &kind_seg.variants {
            if let Some(p) = &v.payload {
                let base = p
                    .strip_prefix("Box<")
                    .and_then(|s| s.strip_suffix('>'))
                    .unwrap_or(p);
                if base == "MessageCommon" {
                    continue;
                }
                if base == "MessageChatMigration" {
                    // ChatMigration enum variants carry the renames.
                    union.insert("migrate_to_chat_id");
                    union.insert("migrate_from_chat_id");
                    continue;
                }
                if let Some(seg) = profile.segments.iter().find(|s| s.name == base) {
                    for f in &seg.field_order {
                        // MessagePinned.pinned is contract pinned_message.
                        if f == "pinned" {
                            union.insert("pinned_message");
                        } else {
                            union.insert(f.as_str());
                        }
                    }
                }
            }
        }
        if union != contract_names {
            return Err(format!(
                "Message: teloxide field union {union:?} != contract fields {contract_names:?}"
            ));
        }
    }
    Ok(())
}

const CURRENT_MESSAGE_EDITS: &str = include_str!("message_current_6ad.json");
const CURRENT_MESSAGE_EDITS_SHA256: &str =
    "8422bdcd7d41458a3e009db6ccaec9577dabc2a8ba5217a810a7fb3e38623822";

// Reviewed handwritten traversal from Teloxide 48756757c41c. Only the
// iterator implementation changes; the Bot API contract and archived
// structural profile stay pinned.
const MESSAGE_USER_EDITS: &str = include_str!("message_users_iterative.json");
const MESSAGE_USER_EDITS_SHA256: &str =
    "3e0b8ea62fa0532b7de124809085fa28bb58408c49c6ebd991ab3df4ceed692f";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrentRawSegment {
    index: usize,
    before: String,
    after: String,
    edits: Vec<CurrentRawEdit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrentRawEdit {
    start: usize,
    end: usize,
    replacement: String,
}

fn sha256(text: &str) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(text.as_bytes()))
}

fn current_raw_segments(
    profile: &MessageProfile,
    raw_edits: &str,
) -> Result<std::collections::BTreeMap<usize, String>, String> {
    apply_raw_segment_edits(
        profile,
        raw_edits,
        CURRENT_MESSAGE_EDITS_SHA256,
        &[119, 121],
        Default::default(),
    )
}

fn apply_raw_segment_edits(
    profile: &MessageProfile,
    raw_edits: &str,
    expected_sha: &str,
    expected_indices: &[usize],
    mut out: std::collections::BTreeMap<usize, String>,
) -> Result<std::collections::BTreeMap<usize, String>, String> {
    if sha256(raw_edits) != expected_sha {
        return Err("Message current raw-segment overlay fingerprint changed".into());
    }
    let updates: Vec<CurrentRawSegment> =
        serde_json::from_str(raw_edits).map_err(|e| format!("Message current overlay: {e}"))?;
    if updates.iter().map(|u| u.index).collect::<Vec<_>>() != expected_indices {
        return Err("Message current overlay must name exactly the reviewed raw segments".into());
    }
    for update in updates {
        let source = profile
            .segments
            .get(update.index)
            .filter(|s| s.kind == "raw")
            .ok_or_else(|| {
                format!(
                    "Message current overlay: missing raw segment {}",
                    update.index
                )
            })?;
        let source = out.get(&update.index).unwrap_or(&source.text);
        if sha256(source) != update.before {
            return Err(format!(
                "Message current overlay: raw segment {} no longer matches historical source",
                update.index
            ));
        }
        let mut cursor = 0;
        let mut updated = String::new();
        for edit in update.edits {
            if cursor > edit.start
                || edit.start > edit.end
                || !source.is_char_boundary(edit.start)
                || !source.is_char_boundary(edit.end)
            {
                return Err(format!(
                    "Message current overlay: invalid edit in segment {}",
                    update.index
                ));
            }
            updated.push_str(&source[cursor..edit.start]);
            updated.push_str(&edit.replacement);
            cursor = edit.end;
        }
        updated.push_str(&source[cursor..]);
        if sha256(&updated) != update.after {
            return Err(format!(
                "Message current overlay: updated segment {} hash differs",
                update.index
            ));
        }
        out.insert(update.index, updated);
    }
    Ok(out)
}

pub fn generate_message_file(
    contract: &crate::contract::Contract,
    profile: &MessageProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    generate_message_with_raw_segments(profile, &Default::default(), false, rustfmt, rustfmt_toml)
}

/// Generate the Message shape and handwritten extensions of
/// teloxide next at `6ad132f3bdd05d926be0290bab08bd83ae2f900c`.
///
/// The existing structural profile and its fingerprints remain mandatory.
/// Only the reviewed getter and URL/link impl spans are overlaid.
pub fn generate_current_message_file(
    contract: &crate::contract::Contract,
    profile: &MessageProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let raw = current_raw_segments(profile, CURRENT_MESSAGE_EDITS)?;
    generate_message_with_raw_segments(profile, &raw, false, rustfmt, rustfmt_toml)
}

/// Generate the release layout while retaining both older replay modes.
pub fn generate_release_message_file(
    contract: &crate::contract::Contract,
    profile: &MessageProfile,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
    validate(contract, profile)?;
    let raw = current_raw_segments(profile, CURRENT_MESSAGE_EDITS)?;
    let raw = apply_raw_segment_edits(
        profile,
        MESSAGE_USER_EDITS,
        MESSAGE_USER_EDITS_SHA256,
        &[121, 123],
        raw,
    )?;
    let generated = generate_message_with_raw_segments(profile, &raw, true, rustfmt, rustfmt_toml)?;
    apply_release_clone_route_layout(generated)
}

// The release Message uses handwritten typed Clone and route selection,
// including the Rust projection for Telegram's typed invoice and dice replies.
// Keep these edits constrained to exact generated Message spans; the
// structural profile, legacy modes and existing test-position verifier
// remain unmodified.
fn apply_release_clone_route_layout(mut generated: String) -> Result<String, String> {
    const LAYOUT: &str = include_str!("message_clone_route_release.json");
    const LAYOUT_SHA256: &str = "dd1aaae0576aae429ba5e61e2b356d1fb4750795eb7f8f186bd6ff0d6546f3eb";
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Edit {
        before: String,
        after: String,
    }

    if sha256(LAYOUT) != LAYOUT_SHA256 {
        return Err("Message clone/route release overlay fingerprint is stale".into());
    }
    let edits: Vec<Edit> = serde_json::from_str(LAYOUT)
        .map_err(|error| format!("Message clone/route layout: {error}"))?;
    for (index, edit) in edits.into_iter().enumerate() {
        if edit.before.is_empty() || generated.matches(&edit.before).count() != 1 {
            return Err(format!(
                "Message clone/route edit {index} has no unique generated anchor"
            ));
        }
        generated = generated.replacen(&edit.before, &edit.after, 1);
    }
    Ok(generated)
}

fn generate_message_with_raw_segments(
    profile: &MessageProfile,
    raw: &std::collections::BTreeMap<usize, String>,
    copy_user_sources: bool,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> Result<String, String> {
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
                if copy_user_sources && idx == 122 {
                    if seg.name != "MessageUserSources"
                        || seg.prefix.get(1).map(String::as_str) != Some("#[derive(Default)]")
                    {
                        return Err("MessageUserSources: pinned derive anchor changed".into());
                    }
                    let mut seg = seg.clone();
                    seg.prefix[1] = "#[derive(Clone, Copy, Default)]".into();
                    super::segment_model::emit_struct(&mut out, &seg);
                } else {
                    super::segment_model::emit_struct(&mut out, seg);
                }
            }
            "enum" => {
                super::segment_model::emit_enum(&mut out, seg, false);
            }
            "raw" => {
                super::segment_model::emit_prefix(&mut out, seg);
                out.push_str(raw.get(&idx).map_or(seg.text.as_str(), String::as_str));
                out.push('\n');
            }
            other => return Err(format!("unknown segment kind {other}")),
        }
    }

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}

#[cfg(test)]
mod current_profile_tests {
    use super::*;

    #[test]
    fn release_overlay_rejects_drift_after_current_overlay() {
        let profile = parse_message_profile(include_str!(
            "../../tests/fixtures/teloxide-message-profile.json"
        ))
        .unwrap();
        let mut current = current_raw_segments(&profile, CURRENT_MESSAGE_EDITS).unwrap();
        let release = apply_raw_segment_edits(
            &profile,
            MESSAGE_USER_EDITS,
            MESSAGE_USER_EDITS_SHA256,
            &[121, 123],
            current.clone(),
        )
        .unwrap();
        assert_eq!(release.keys().copied().collect::<Vec<_>>(), [119, 121, 123]);
        assert!(release[&121].contains("struct MentionedMessageUsers"));
        assert!(release[&121].contains("fn size_hint"));
        assert!(!release[&121].contains("mentioned_users_rec"));
        assert!(release[&123].contains("fn remaining_users"));
        current.get_mut(&121).unwrap().push(' ');
        assert!(
            apply_raw_segment_edits(
                &profile,
                MESSAGE_USER_EDITS,
                MESSAGE_USER_EDITS_SHA256,
                &[121, 123],
                current,
            )
            .unwrap_err()
            .contains("historical source")
        );
    }

    #[test]
    fn current_overlay_fails_closed_on_overlay_or_raw_source_drift() {
        let mut profile = parse_message_profile(include_str!(
            "../../tests/fixtures/teloxide-message-profile.json"
        ))
        .unwrap();
        let delta = current_raw_segments(&profile, CURRENT_MESSAGE_EDITS).unwrap();
        assert_eq!(delta.keys().copied().collect::<Vec<_>>(), [119, 121]);
        assert!(delta[&119].contains("reply_to_message"));
        assert!(delta[&121].contains("teloxide_url::"));
        let changed_overlay = format!("{CURRENT_MESSAGE_EDITS} ");
        assert!(
            current_raw_segments(&profile, &changed_overlay)
                .unwrap_err()
                .contains("fingerprint")
        );
        profile.segments[119].text.push(' ');
        assert!(
            current_raw_segments(&profile, CURRENT_MESSAGE_EDITS)
                .unwrap_err()
                .contains("historical source")
        );
    }
}
