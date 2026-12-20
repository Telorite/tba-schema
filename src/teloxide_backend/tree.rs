// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Teloxide-tree generation (P0-06): assembles every generated
//! production artifact of the teloxide backend (272 files at the
//! pinned commit: all payloads, the generated types, requester,
//! macros, types-check) into one path->contents map (paths
//! relative to the crate `src/` root) for overlay onto a full
//! teloxide checkout — it is not a complete crate tree (239
//! handwritten files are not generated). Includes a sha256
//! manifest for staged/check verification. This is the single
//! production entrypoint the CLI drives; it does not switch
//! teloxide's own build (integrator-gated).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{
    bot_full_info, chat, chat_full, chat_member, chat_permissions, encrypted_passport,
    external_reply, file, ik_button, inaccessible, input_media, input_poll_option, input_rich,
    iq_button, keyboard_button, message, message_entity, poll, poll_answer, poll_type,
    poll_type_enum, reaction, response_params, rich, sticker, sticker_set, transaction,
    unique_gift, update,
};
use crate::contract::Contract;

pub struct TeloxideTreeInputs<'a> {
    pub contract: &'a Contract,
    pub profile: &'a super::TeloxideProfile,
    pub object_profile: &'a super::objects::ObjectProfile,
    pub input_media_profile: &'a input_media::InputMediaProfile,
    pub passport_profile: &'a super::passport::PassportProfile,
    pub poll_type_profile: &'a poll_type::PollTypeProfile,
    pub file_profile: &'a file::FileProfile,
    pub poll_profile: &'a poll::PollProfile,
    pub unique_gift_profile: &'a unique_gift::UniqueGiftProfile,
    pub input_poll_option_profile: &'a input_poll_option::InputPollOptionProfile,
    pub inaccessible_profile: &'a inaccessible::InaccessibleProfile,
    pub poll_answer_profile: &'a poll_answer::PollAnswerProfile,
    pub reaction_profile: &'a reaction::ReactionProfile,
    pub iq_button_profile: &'a iq_button::IqButtonProfile,
    pub ik_button_profile: &'a ik_button::IkButtonProfile,
    pub keyboard_button_profile: &'a keyboard_button::KeyboardButtonProfile,
    pub bot_full_info_profile: &'a bot_full_info::BotFullInfoProfile,
    pub sticker_set_profile: &'a sticker_set::StickerSetProfile,
    pub sticker_profile: &'a sticker::StickerProfile,
    pub external_reply_profile: &'a external_reply::ExternalReplyProfile,
    pub transaction_profile: &'a transaction::TransactionProfile,
    pub encrypted_passport_profile: &'a encrypted_passport::EncryptedPassportProfile,
    pub chat_permissions_profile: &'a chat_permissions::ChatPermissionsProfile,
    pub response_params_profile: &'a response_params::ResponseParamsProfile,
    pub poll_type_enum_profile: &'a poll_type_enum::PollTypeEnumProfile,
    pub message_id_profile: &'a super::message_id::MessageIdProfile,
    pub rich_profile: &'a rich::RichProfile,
    pub input_rich_profile: &'a input_rich::InputRichProfile,
    pub chat_profile: &'a chat::ChatProfile,
    pub chat_full_profile: &'a chat_full::ChatFullProfile,
    pub chat_member_profile: &'a chat_member::ChatMemberProfile,
    pub message_entity_profile: &'a message_entity::MessageEntityProfile,
    pub message_profile: &'a message::MessageProfile,
    pub update_profile: &'a update::UpdateProfile,
    pub existing_payload_mods: &'a str,
    pub existing_requester: &'a str,
    pub existing_macros: &'a str,
    /// Existing teloxide `types/*.rs` contents by artifact path
    /// (`types/<file>`), used to preserve upstream `#[cfg(test)]`
    /// items in generated type files. Empty map disables.
    pub existing_type_files: &'a BTreeMap<String, String>,
    pub rustfmt: &'a str,
    pub rustfmt_toml: &'a Path,
}

/// Extract top-level `#[cfg(test)]`-implying items (verbatim text)
/// from an existing teloxide type file, syn-span based (fail-closed
/// on unparseable input). Used to preserve upstream handwritten
/// test modules in generated type files: production generation
/// strips them, preservation appends them back at the end of the
/// generated file (module position is semantically irrelevant,
/// and appending after all items keeps macro visibility intact).
pub fn extract_cfg_test_items(text: &str) -> Result<Vec<String>, String> {
    Ok(cfg_test_ranges(text)?
        .into_iter()
        .map(|range| text[range].trim_end().to_owned())
        .collect())
}

fn cfg_test_ranges(text: &str) -> Result<Vec<std::ops::Range<usize>>, String> {
    use syn::spanned::Spanned;
    let file =
        syn::parse_file(text).map_err(|e| format!("extract_cfg_test_items: parse failed: {e}"))?;
    let line_starts: Vec<usize> = {
        let mut v = vec![0usize];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                v.push(i + 1);
            }
        }
        v
    };
    let offset = |line: usize, col: usize| -> usize {
        let start = line_starts[line - 1];
        let line_text = &text[start..];
        match line_text.char_indices().nth(col) {
            Some((byte_off, _)) => start + byte_off,
            None => start + line_text.len(),
        }
    };
    // Nested cfg(test) items (inside prod mods/impls/traits or on
    // fields/variants) cannot be preserved by appending at EOF:
    // fail closed instead of silently dropping them. (cfg(test)
    // inside macro_rules bodies is invisible to the item walk and
    // is compensated by generator templates, e.g. external_reply.)
    fn check_nested(items: &[syn::Item], ctx: &str, depth: usize) -> Result<(), String> {
        for item in items {
            // Any cfg(test) item below the crate root (inside a prod
            // mod or fn-body-adjacent container) cannot be preserved
            // by EOF appending: fail closed.
            if depth > 0 {
                let attrs: Option<&[syn::Attribute]> = match item {
                    syn::Item::Mod(m) => Some(&m.attrs),
                    syn::Item::Fn(f) => Some(&f.attrs),
                    syn::Item::Struct(st) => Some(&st.attrs),
                    syn::Item::Enum(e) => Some(&e.attrs),
                    syn::Item::Impl(im) => Some(&im.attrs),
                    syn::Item::Const(c) => Some(&c.attrs),
                    syn::Item::Static(st) => Some(&st.attrs),
                    syn::Item::Type(t) => Some(&t.attrs),
                    syn::Item::Use(u) => Some(&u.attrs),
                    syn::Item::Macro(m) => Some(&m.attrs),
                    syn::Item::Trait(t) => Some(&t.attrs),
                    syn::Item::Union(u) => Some(&u.attrs),
                    syn::Item::TraitAlias(t) => Some(&t.attrs),
                    syn::Item::ExternCrate(e) => Some(&e.attrs),
                    syn::Item::ForeignMod(f) => Some(&f.attrs),
                    _ => None,
                };
                if let Some(attrs) = attrs {
                    if super::attrs_imply_cfg_test(attrs) {
                        return Err(format!(
                            "extract_cfg_test_items: nested #[cfg(test)] item in {ctx} is not preservable"
                        ));
                    }
                }
            }
            match item {
                syn::Item::Mod(m) => {
                    if let Some((_, inner)) = &m.content {
                        check_nested(inner, &format!("mod {}", m.ident), depth + 1)?;
                    }
                }
                syn::Item::Impl(im) => {
                    for it in &im.items {
                        let attrs: &[syn::Attribute] = match it {
                            syn::ImplItem::Fn(f) => &f.attrs,
                            syn::ImplItem::Const(c) => &c.attrs,
                            syn::ImplItem::Type(t) => &t.attrs,
                            syn::ImplItem::Macro(m) => &m.attrs,
                            _ => continue,
                        };
                        if super::attrs_imply_cfg_test(attrs) {
                            return Err(format!(
                                "extract_cfg_test_items: nested #[cfg(test)] impl item in {ctx} is not preservable"
                            ));
                        }
                    }
                }
                syn::Item::Trait(t) => {
                    for it in &t.items {
                        let attrs: &[syn::Attribute] = match it {
                            syn::TraitItem::Fn(f) => &f.attrs,
                            syn::TraitItem::Const(c) => &c.attrs,
                            syn::TraitItem::Type(ty) => &ty.attrs,
                            syn::TraitItem::Macro(m) => &m.attrs,
                            _ => continue,
                        };
                        if super::attrs_imply_cfg_test(attrs) {
                            return Err(format!(
                                "extract_cfg_test_items: nested #[cfg(test)] trait item in {ctx} is not preservable"
                            ));
                        }
                    }
                }
                syn::Item::Struct(st) => {
                    let fields: Vec<&syn::Field> = match &st.fields {
                        syn::Fields::Named(n) => n.named.iter().collect(),
                        syn::Fields::Unnamed(u) => u.unnamed.iter().collect(),
                        syn::Fields::Unit => vec![],
                    };
                    if fields.iter().any(|f| super::attrs_imply_cfg_test(&f.attrs)) {
                        return Err(format!(
                            "extract_cfg_test_items: #[cfg(test)] field in {ctx} is not preservable"
                        ));
                    }
                }
                syn::Item::Enum(e) => {
                    if e.variants
                        .iter()
                        .any(|v| super::attrs_imply_cfg_test(&v.attrs))
                    {
                        return Err(format!(
                            "extract_cfg_test_items: #[cfg(test)] variant in {ctx} is not preservable"
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    check_nested(&file.items, "(crate root)", 0)?;
    let mut out = Vec::new();
    for item in &file.items {
        let (attrs, span): (&[syn::Attribute], proc_macro2::Span) = match item {
            syn::Item::Mod(m) => (&m.attrs, m.span()),
            syn::Item::Fn(f) => (&f.attrs, f.span()),
            syn::Item::Struct(st) => (&st.attrs, st.span()),
            syn::Item::Enum(e) => (&e.attrs, e.span()),
            syn::Item::Impl(im) => (&im.attrs, im.span()),
            syn::Item::Const(c) => (&c.attrs, c.span()),
            syn::Item::Static(st) => (&st.attrs, st.span()),
            syn::Item::Type(t) => (&t.attrs, t.span()),
            syn::Item::Use(u) => (&u.attrs, u.span()),
            syn::Item::Macro(m) => (&m.attrs, m.span()),
            // syn 2.0 has no Macro2 item (macro 2.0 parses as
            // Verbatim): cfg(test) macro-2.0 items are a documented
            // preservation limitation (zero instances upstream).
            syn::Item::Trait(t) => (&t.attrs, t.span()),
            syn::Item::Union(u) => (&u.attrs, u.span()),
            syn::Item::TraitAlias(t) => (&t.attrs, t.span()),
            syn::Item::ExternCrate(e) => (&e.attrs, e.span()),
            syn::Item::ForeignMod(f) => (&f.attrs, f.span()),
            _ => continue,
        };
        if super::attrs_imply_cfg_test(attrs) {
            let a = offset(span.start().line, span.start().column);
            let b = offset(span.end().line, span.end().column);
            out.push(a..b);
        }
    }
    Ok(out)
}

/// Keep existing test items in their original position relative to
/// production items. Appending them unconditionally would move the
/// Message tests across later declarations. If the production anchor
/// changed, fail closed rather than relocating a test arbitrarily.
fn keep_current_test_positions(
    existing: &str,
    generated: String,
    rustfmt: &str,
    toml: &Path,
) -> Result<String, String> {
    use syn::spanned::Spanned;

    let ranges = cfg_test_ranges(existing)?;
    if ranges.is_empty() {
        return Ok(generated);
    }
    let generated = super::reformat_with_layout(generated, rustfmt, toml, false);
    fn item_ranges(source: &str) -> Result<Vec<std::ops::Range<usize>>, String> {
        let file = syn::parse_file(source).map_err(|error| error.to_string())?;
        let mut lines = vec![0];
        lines.extend(
            source
                .bytes()
                .enumerate()
                .filter_map(|(i, b)| (b == b'\n').then_some(i + 1)),
        );
        let byte_offset = |line: usize, column: usize| {
            let start = lines[line - 1];
            source[start..]
                .char_indices()
                .nth(column)
                .map_or(source.len(), |(offset, _)| start + offset)
        };
        Ok(file
            .items
            .iter()
            .map(|item| {
                let span = item.span();
                byte_offset(span.start().line, span.start().column)
                    ..byte_offset(span.end().line, span.end().column)
            })
            .collect())
    }

    let existing_production: Vec<_> = item_ranges(existing)?
        .into_iter()
        .filter(|item| !ranges.iter().any(|test| test == item))
        .collect();
    let generated_production = item_ranges(&generated)?;
    let mut insertions = BTreeMap::<usize, Vec<&str>>::new();
    for test in &ranges {
        let following = existing_production
            .iter()
            .position(|item| item.start > test.start);
        let location = if let Some(index) = following {
            let existing_anchor = &existing[existing_production[index].clone()];
            let new_anchor = generated_production
                .get(index)
                .ok_or("missing generated test anchor")?;
            if generated[new_anchor.clone()] != *existing_anchor {
                return Err("generated test anchor differs from the checked-in item".into());
            }
            new_anchor.start
        } else {
            generated.len()
        };
        insertions
            .entry(location)
            .or_default()
            .push(existing[test.clone()].trim_end());
    }
    let mut result = generated;
    for (offset, tests) in insertions.into_iter().rev() {
        let block = if offset == result.len() {
            format!("\n{}\n", tests.join("\n\n"))
        } else {
            format!("{}\n\n", tests.join("\n\n"))
        };
        result.insert_str(offset, &block);
    }
    Ok(result)
}

/// Generate the complete teloxide backend artifact map.
pub fn generate_teloxide_tree(
    inputs: &TeloxideTreeInputs,
) -> Result<BTreeMap<String, String>, String> {
    generate_teloxide_tree_with_type_layout(inputs, false)
}

/// Use normal checkout formatting for type modules in the current layout.
/// Historical type fixtures and the method formatter remain byte-stable.
pub fn generate_teloxide_tree_with_type_layout(
    inputs: &TeloxideTreeInputs,
    current_types: bool,
) -> Result<BTreeMap<String, String>, String> {
    if !inputs.profile.strict_pins {
        return Err(
            "teloxide tree generation requires a strict_pins profile (production entrypoint must enforce pin existence/consumption)"
                .to_string(),
        );
    }
    let (schema, fallbacks) = super::get_schema(inputs.contract, inputs.profile)?;
    if !fallbacks.is_empty() {
        return Err(format!(
            "teloxide tree generation: schema fallbacks present: {fallbacks:?}"
        ));
    }
    let rustfmt = inputs.rustfmt;
    let toml = inputs.rustfmt_toml;
    let c = inputs.contract;
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut collision: Option<String> = None;
    let mut add = |path: &str, contents: String| {
        if out.contains_key(path) && collision.is_none() {
            collision = Some(path.to_string());
        }
        out.insert(path.to_string(), contents);
    };

    add(
        "payloads/setters.rs",
        super::generate_setters_contents(&schema, rustfmt, toml),
    );
    add(
        "payloads.rs",
        super::generate_payload_mods_contents(&schema, inputs.existing_payload_mods, rustfmt, toml),
    );
    for (name, contents) in super::payloads::generate_payload_files(&schema, rustfmt, toml) {
        add(&format!("payloads/{name}"), contents);
    }
    add(
        "requests/requester.rs",
        super::requester::generate_requester_methods_contents(
            &schema,
            inputs.existing_requester,
            rustfmt,
            toml,
        ),
    );
    add(
        "local_macros.rs",
        super::requester::generate_requester_forward_contents(
            &schema,
            inputs.existing_macros,
            rustfmt,
            toml,
        ),
    );
    add(
        "codegen/schema_check/rust_types_check_tests.rs",
        super::types_check::generate_types_check_contents(c, rustfmt, toml),
    );

    let poll_wire_mode = poll::poll_wire_mode(inputs.existing_type_files)?;
    // Handwritten-shaped type files (one per generator module).
    add(
        "types/input_media.rs",
        if current_types {
            input_media::generate_current_input_media_file(
                c,
                inputs.input_media_profile,
                rustfmt,
                toml,
            )?
        } else {
            input_media::generate_input_media_file(c, inputs.input_media_profile, rustfmt, toml)?
        },
    );
    add(
        "types/passport_element_error.rs",
        if current_types {
            super::passport::generate_passport_current_file(
                c,
                inputs.passport_profile,
                rustfmt,
                toml,
            )?
        } else {
            super::passport::generate_passport_file(c, inputs.passport_profile, rustfmt, toml)?
        },
    );
    add(
        "types/keyboard_button_poll_type.rs",
        poll_type::generate_poll_type_file(c, inputs.poll_type_profile, rustfmt, toml)?,
    );
    add(
        "types/file.rs",
        file::generate_file_file(c, inputs.file_profile, rustfmt, toml)?,
    );
    add(
        "types/poll.rs",
        poll::generate_poll_file_for_mode(c, inputs.poll_profile, poll_wire_mode, rustfmt, toml)?,
    );
    add(
        "types/unique_gift_info.rs",
        unique_gift::generate_unique_gift_file(c, inputs.unique_gift_profile, rustfmt, toml)?,
    );
    add(
        "types/input_poll_option.rs",
        input_poll_option::generate_input_poll_option_file_with_layout(
            c,
            inputs.input_poll_option_profile,
            rustfmt,
            toml,
            current_types,
        )?,
    );
    add(
        "types/inaccessible_message.rs",
        inaccessible::generate_inaccessible_file_for_layout(
            c,
            inputs.inaccessible_profile,
            rustfmt,
            toml,
            current_types,
        )?,
    );
    add(
        "types/poll_answer.rs",
        poll_answer::generate_poll_answer_file(c, inputs.poll_answer_profile, rustfmt, toml)?,
    );
    add(
        "types/message_reaction_updated.rs",
        reaction::generate_reaction_file(c, inputs.reaction_profile, rustfmt, toml)?,
    );
    add(
        "types/inline_query_results_button.rs",
        iq_button::generate_iq_button_file(c, inputs.iq_button_profile, rustfmt, toml)?,
    );
    add(
        "types/inline_keyboard_button.rs",
        ik_button::generate_ik_button_file(c, inputs.ik_button_profile, rustfmt, toml)?,
    );
    add(
        "types/keyboard_button.rs",
        keyboard_button::generate_keyboard_button_file(
            c,
            inputs.keyboard_button_profile,
            rustfmt,
            toml,
        )?,
    );
    add(
        "types/bot_full_info.rs",
        if current_types {
            bot_full_info::generate_current_bot_full_info_file(
                c,
                inputs.bot_full_info_profile,
                rustfmt,
                toml,
            )?
        } else {
            bot_full_info::generate_bot_full_info_file(
                c,
                inputs.bot_full_info_profile,
                rustfmt,
                toml,
            )?
        },
    );
    add(
        "types/sticker_set.rs",
        sticker_set::generate_sticker_set_file(c, inputs.sticker_set_profile, rustfmt, toml)?,
    );
    add(
        "types/sticker.rs",
        sticker::generate_sticker_file(c, inputs.sticker_profile, rustfmt, toml)?,
    );
    add(
        "types/external_reply_info.rs",
        external_reply::generate_external_reply_file(
            c,
            inputs.external_reply_profile,
            rustfmt,
            toml,
        )?,
    );
    add(
        "types/transaction_partner.rs",
        transaction::generate_transaction_file(c, inputs.transaction_profile, rustfmt, toml)?,
    );
    add(
        "types/encrypted_passport_element.rs",
        if current_types {
            encrypted_passport::generate_encrypted_passport_current_file(
                c,
                inputs.encrypted_passport_profile,
                rustfmt,
                toml,
            )?
        } else {
            encrypted_passport::generate_encrypted_passport_file(
                c,
                inputs.encrypted_passport_profile,
                rustfmt,
                toml,
            )?
        },
    );
    for (name, contents) in chat_permissions::generate_chat_permissions_files(
        c,
        inputs.chat_permissions_profile,
        rustfmt,
        toml,
    )? {
        add(&format!("types/{name}"), contents);
    }
    add(
        "types/response_parameters.rs",
        response_params::generate_response_params_file(
            c,
            inputs.response_params_profile,
            rustfmt,
            toml,
        )?,
    );
    add(
        "types/poll_type.rs",
        poll_type_enum::generate_poll_type_enum_file_for_mode(
            c,
            inputs.poll_type_enum_profile,
            poll_wire_mode,
            rustfmt,
            toml,
        )?,
    );
    add(
        "types/message_id.rs",
        super::message_id::generate_message_id_file(c, inputs.message_id_profile, rustfmt, toml)?,
    );
    add(
        "types/rich_message.rs",
        rich::generate_rich_file_for_layout(c, inputs.rich_profile, rustfmt, toml, current_types)?,
    );
    add(
        "types/input_rich_message.rs",
        input_rich::generate_input_rich_file_for_layout(
            c,
            inputs.input_rich_profile,
            rustfmt,
            toml,
            current_types,
        )?,
    );
    add(
        "types/chat.rs",
        chat::generate_chat_file(c, inputs.chat_profile, rustfmt, toml)?,
    );
    add(
        "types/chat_full_info.rs",
        if current_types {
            chat_full::generate_current_chat_full_file(c, inputs.chat_full_profile, rustfmt, toml)?
        } else {
            chat_full::generate_chat_full_file(c, inputs.chat_full_profile, rustfmt, toml)?
        },
    );
    add(
        "types/chat_member.rs",
        chat_member::generate_chat_member_file(c, inputs.chat_member_profile, rustfmt, toml)?,
    );
    add(
        "types/message_entity.rs",
        if current_types {
            message_entity::generate_current_message_entity_file(
                c,
                inputs.message_entity_profile,
                rustfmt,
                toml,
            )?
        } else {
            message_entity::generate_message_entity_file(
                c,
                inputs.message_entity_profile,
                rustfmt,
                toml,
            )?
        },
    );
    add(
        "types/message.rs",
        if current_types {
            message::generate_release_message_file(c, inputs.message_profile, rustfmt, toml)?
        } else {
            message::generate_message_file(c, inputs.message_profile, rustfmt, toml)?
        },
    );
    add(
        "types/update.rs",
        update::generate_update_file(c, inputs.update_profile, rustfmt, toml)?,
    );

    // Object-profile member files (discriminator-omitted + flatten + plain).
    for name in inputs.object_profile.objects.keys() {
        let entry = &inputs.object_profile.objects[name];
        let contents =
            super::objects::generate_member_file(c, inputs.object_profile, name, rustfmt, toml)?;
        add(&format!("types/{}", entry.file), contents);
    }

    if inputs.profile.jiff_timestamps {
        if !current_types {
            return Err("the Jiff timestamp binding requires the current Rust layout".into());
        }
        // Project production tokens before inserting tests from current
        // checkout. The RON/IR DateTime and archived Rust stay unchanged.
        for (path, contents) in &mut out {
            if let Some(projected) = super::timestamp_binding::project(contents)
                .map_err(|error| format!("{path}: {error}"))?
            {
                *contents = super::reformat_with_layout(
                    projected,
                    rustfmt,
                    toml,
                    !path.starts_with("types/"),
                );
            }
        }
    }

    // Preservation: append upstream #[cfg(test)] items extracted
    // from the existing checkout to generated type files, then
    // reformat the whole file. Empty existing map = production-only.
    {
        let paths: Vec<String> = out
            .keys()
            .filter(|p| p.starts_with("types/"))
            .cloned()
            .collect();
        for path in paths {
            if inputs.existing_type_files.is_empty() {
                break;
            }
            let Some(existing) = inputs.existing_type_files.get(&path) else {
                return Err(format!(
                    "teloxide tree generation: preservation map has no existing file for generated {path} (stale or incomplete existing tree)"
                ));
            };
            if current_types {
                let contents = out.remove(&path).expect("path from keys");
                let positioned = keep_current_test_positions(existing, contents, rustfmt, toml)
                    .map_err(|error| format!("{path}: {error}"))?;
                out.insert(path, positioned);
            } else {
                let items = extract_cfg_test_items(existing)?;
                if !items.is_empty() {
                    let mut contents = out.get(&path).expect("path from keys").clone();
                    for item in &items {
                        contents.push('\n');
                        contents.push_str(item);
                        contents.push('\n');
                    }
                    let formatted = super::reformat(contents, rustfmt, toml);
                    out.insert(path, formatted);
                }
            }
        }
    }
    if let Some(path) = collision {
        return Err(format!(
            "teloxide tree generation: duplicate artifact path {path} (generator collision)"
        ));
    }
    if current_types {
        apply_mentioned_user_docs(&mut out)?;
        for (path, contents) in &mut out {
            if path.starts_with("types/") {
                *contents =
                    super::reformat_with_layout(std::mem::take(contents), rustfmt, toml, false);
            }
        }
    }
    Ok(out)
}

// Current Rustdoc is a description of the audited runtime traversal, not
// a reflection of every User reachable through the neutral field schema.
// Keep archived generated source and the actual iterator methods unchanged.
fn apply_mentioned_user_docs(files: &mut BTreeMap<String, String>) -> Result<(), String> {
    const METHOD: &str = "    pub fn mentioned_users(&self) -> impl Iterator<Item = &User> {";
    const DOCS: &[(&str, &str, &str)] = &[
        (
            "types/message.rs",
            r#"    /// Returns all users that are "contained" in this `Message` structure.
    ///
    /// This might be useful to track information about users.
    ///
    /// Note that this function may return quite a few users as it scans
    /// replies, message entities and more. Also note that this
    /// function can return duplicate users.
    ///
    /// Direct user fields are yielded after `from`/`via_bot` in the order
    /// `sender_business_bot`, `receiver_user`,
    /// `direct_messages_topic.user`. Nested service payloads (e.g.
    /// checklist completion users) are intentionally not traversed.
    ///
    /// In earlier versions of the `teloixde-core`, this function
    /// returned mentioned users in [`chat`] from which the Message was
    /// forwarded. E.g. from pinned messages in the chat. This functionality
    /// was lost with the TBA 7.3 update.
    ///
    /// [`chat`]: Self::forward_from_chat
"#,
            r"    /// Iterates over users in the supported message sources, retaining
    /// duplicates.
    ///
    /// Yields `from`, `via_bot`, `sender_business_bot`, `receiver_user`, and
    /// `direct_messages_topic.user` when present. Then visits ordinary replies
    /// in the same order before yielding each message's remaining sources:
    /// user forward origins, supported service events, and user mentions from
    /// supported message text, captions, games and polls.
    ///
    /// This is not a recursive scan of every field. It does not follow guest
    /// callers, the nested message in a pin event, external replies, quotes,
    /// checklist users, or bare user IDs.
",
        ),
        (
            "types/chat_full_info.rs",
            r#"    /// Returns all users that are "contained" in this `Chat`
    /// structure.
    ///
    /// This might be useful to track information about users.
    ///
    /// Note that this function can return duplicate users.
    ///
    /// Yields the pinned message's users first, then `guard_bot` (the
    /// only other direct `User` field).
"#,
            r"    /// Yields users from the pinned message, then `guard_bot`, when present.
    ///
    /// The pinned message uses
    /// [`Message::mentioned_users`](crate::types::Message::mentioned_users)
    /// and duplicate users are retained. Other chat fields are not traversed.
",
        ),
        (
            "types/update.rs",
            r#"    /// Returns all users that are "contained" in this `Update` structure.
    ///
    /// This might be useful to track information about users.
    ///
    /// Note that this function may return quite a few users as it scans
    /// replies, pinned messages, message entities, "via bot" fields and more.
    /// Also note that this function can return duplicate users.
"#,
            r"    /// Yields typed users from the supported sources for this update kind,
    /// retaining duplicates.
    ///
    /// Message-bearing updates use
    /// [`Message::mentioned_users`](crate::types::Message::mentioned_users).
    /// Callback queries, polls and chat-member updates use their own
    /// traversal. Other supported updates yield typed users from direct
    /// fields or from the reaction actor, poll voter or boost source.
    /// Join requests also yield the invite-link creator when present.
    ///
    /// This does not recursively scan every payload: chat actors, bare IDs,
    /// and opaque errors or quarantined updates do not yield users.
",
        ),
    ];
    for &(path, before, after) in DOCS {
        let source = files
            .get_mut(path)
            .ok_or_else(|| format!("{path}: missing generated user traversal"))?;
        let mut methods = source.match_indices(METHOD);
        let (end, _) = methods
            .next()
            .ok_or_else(|| format!("{path}: missing mentioned_users anchor"))?;
        if methods.next().is_some() || !source[..end].ends_with(before) {
            return Err(format!("{path}: unexpected mentioned_users Rustdoc"));
        }
        source.replace_range(end - before.len()..end, after);
    }
    Ok(())
}

/// sha256 manifest text (sorted `path  hex` lines).
pub fn manifest_text(files: &BTreeMap<String, String>) -> String {
    use sha2::Digest;
    let mut out = String::new();
    for (path, contents) in files {
        let mut h = sha2::Sha256::new();
        h.update(contents.as_bytes());
        use std::fmt::Write as _;
        let mut hex = String::with_capacity(64);
        for b in h.finalize() {
            let _ = write!(hex, "{b:02x}");
        }
        out.push_str(&format!("{hex}  {path}\n"));
    }
    out
}

/// (missing, extra, differing) relative paths from `check_tree`.
pub type TreeDiff = (Vec<String>, Vec<String>, Vec<String>);

/// Compare production artifacts against a checkout without requiring
/// handwritten files to be generated. An omitted generated payload is
/// still a failure, even if no emitted file differs byte-for-byte.
pub fn compare_teloxide_sources(
    src: &Path,
    files: &BTreeMap<String, String>,
) -> Result<TreeDiff, String> {
    let mut missing = Vec::new();
    let mut differing = Vec::new();
    for (rel, expected) in files {
        let path = Path::new(rel);
        if path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("invalid generated artifact path {rel}"));
        }
        match std::fs::read(src.join(path)) {
            Ok(bytes) if bytes != expected.as_bytes() => differing.push(rel.clone()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing.push(rel.clone()),
            Err(error) => return Err(format!("cannot read {rel}: {error}")),
        }
    }

    let mut extra = Vec::new();
    let payloads = src.join("payloads");
    for entry in std::fs::read_dir(&payloads)
        .map_err(|error| format!("cannot list {}: {error}", payloads.display()))?
    {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let relative = format!("payloads/{}", path.file_name().unwrap().to_string_lossy());
        if bytes.starts_with(b"//! Generated by `codegen_payloads`,")
            && !files.contains_key(&relative)
        {
            extra.push(relative);
        }
    }
    extra.sort();
    Ok((missing, extra, differing))
}

/// Compare a generated map against an existing directory tree.
/// Returns (missing, extra, differing) relative paths.
pub fn check_tree(root: &Path, files: &BTreeMap<String, String>) -> Result<TreeDiff, String> {
    let mut missing = Vec::new();
    let mut differing = Vec::new();
    for (path, contents) in files {
        match std::fs::read_to_string(root.join(path)) {
            Ok(existing) => {
                if existing != *contents {
                    differing.push(path.clone());
                }
            }
            Err(_) => missing.push(path.clone()),
        }
    }
    let mut extra = Vec::new();
    fn walk(
        dir: &Path,
        root: &Path,
        out: &mut Vec<String>,
        visited: &mut std::collections::HashSet<PathBuf>,
    ) -> Result<(), String> {
        // Symlink-cycle guard: a crafted --check target must fail
        // closed instead of recursing until stack overflow.
        if let Ok(canon) = dir.canonicalize() {
            if !visited.insert(canon) {
                return Err(format!(
                    "check_tree: repeated directory {} (symlink cycle?)",
                    dir.display()
                ));
            }
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return Ok(()),
        };
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out, visited)?;
            } else if path.extension().is_some_and(|x| x == "rs") {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        Ok(())
    }
    let mut on_disk = Vec::new();
    let mut visited = std::collections::HashSet::new();
    walk(root, root, &mut on_disk, &mut visited)?;
    for p in on_disk {
        if !files.contains_key(&p) {
            extra.push(p);
        }
    }
    extra.sort();
    Ok((missing, extra, differing))
}

#[cfg(test)]
mod tests {
    use super::{compare_teloxide_sources, extract_cfg_test_items};
    use std::{collections::BTreeMap, fs};

    #[test]
    fn checkout_verification_rejects_changes_and_omissions_but_ignores_handwritten_files() {
        let root = std::env::temp_dir().join(format!(
            "tba-checkout-parity-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        fs::create_dir(&root).unwrap();
        let _cleanup = Cleanup(root.clone());
        fs::create_dir(root.join("payloads")).unwrap();
        let source = "//! Generated by `codegen_payloads`, do not edit by hand.\npub struct A;\n";
        let files = BTreeMap::from([("payloads/a.rs".to_string(), source.to_string())]);
        fs::write(root.join("payloads/a.rs"), source).unwrap();
        fs::write(root.join("payloads/codegen.rs"), "// handwritten\n").unwrap();
        assert_eq!(
            compare_teloxide_sources(&root, &files).unwrap(),
            (vec![], vec![], vec![])
        );

        fs::write(root.join("payloads/a.rs"), "pub struct Unexpected;\n").unwrap();
        fs::write(root.join("payloads/omitted.rs"), source).unwrap();
        assert_eq!(
            compare_teloxide_sources(&root, &files).unwrap(),
            (
                vec![],
                vec!["payloads/omitted.rs".into()],
                vec!["payloads/a.rs".into()]
            )
        );
        fs::remove_file(root.join("payloads/a.rs")).unwrap();
        assert_eq!(
            compare_teloxide_sources(&root, &files).unwrap(),
            (
                vec!["payloads/a.rs".into()],
                vec!["payloads/omitted.rs".into()],
                vec![]
            )
        );

        let escaping = BTreeMap::from([("../outside.rs".to_string(), String::new())]);
        assert!(compare_teloxide_sources(&root, &escaping).is_err());
    }

    #[test]
    fn extract_cfg_test_items_shapes() {
        // trailing test module preserved verbatim
        let src = "pub struct A;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n";
        let items = extract_cfg_test_items(src).expect("extract");
        assert_eq!(items.len(), 1);
        assert!(
            items[0].contains("mod tests") && items[0].contains("fn t() {}"),
            "{}",
            items[0]
        );
        assert!(
            items[0].contains("#[cfg(test)]"),
            "attr included: {}",
            items[0]
        );
        // unicode on the same line before the item: offsets must align
        let src_u = "pub const S: &str = \"héllo\"; #[cfg(test)]\nmod tests { fn t() {} }\n";
        let items_u = extract_cfg_test_items(src_u).expect("extract unicode");
        assert_eq!(items_u.len(), 1);
        assert!(items_u[0].starts_with("#[cfg(test)]"), "{}", items_u[0]);
        // nested cfg(test) inside a prod impl: fail closed, not dropped
        let src_n = "struct S;\nimpl S {\n    #[cfg(test)]\n    fn helper(&self) {}\n}\n";
        assert!(extract_cfg_test_items(src_n).is_err());
        // nested cfg(test) inside a prod mod: fail closed, not dropped
        let src_n2 = "pub mod prod {\n    #[cfg(test)]\n    fn helper() {}\n}\n";
        assert!(extract_cfg_test_items(src_n2).is_err());
        // marker inside a raw string is not an item
        let src2 = "const S: &str = r#\"#[cfg(test)] mod fake {\"#;\npub struct A;\n";
        assert!(extract_cfg_test_items(src2).expect("extract").is_empty());
        // cfg(not(test)) is production: not extracted
        let src3 = "#[cfg(not(test))]\npub struct Prod;\n";
        assert!(extract_cfg_test_items(src3).expect("extract").is_empty());
        // no test items at all
        assert!(
            extract_cfg_test_items("pub struct A;\n")
                .expect("extract")
                .is_empty()
        );
        // unparseable input fails closed
        assert!(extract_cfg_test_items("pub struct {").is_err());
    }
}
