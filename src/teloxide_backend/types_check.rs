// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Generator for teloxide's `rust_types_check_tests.rs`, ported from
//! teloxide `codegen_schema_types_check`. The exceptions tables and
//! the DOM-IR subset helpers text are carried verbatim: they are
//! teloxide compatibility data, and the generated file is pinned
//! byte-for-byte by the harness. The checker runtime itself
//! (`check_object` & friends) stays in teloxide — this module only
//! emits the test file.

#[derive(Debug, Clone, PartialEq)]
pub enum Exception {
    RemoveObjectFromChecking {
        object: String,
    },
    RenameCheckingObject {
        api_object_name: String,
        rust_object_name: String,
    },
    IgnoreFieldName {
        field_name: String,
    },
    IgnoreObjectField {
        object: String,
        field_name: String,
    },
    ExpandTelegramReference {
        reference: String,
    },
    IgnoreFieldRequiredName {
        field_name: String,
    },
    IgnoreFieldRequiredObjectName {
        object: String,
        field_name: String,
    },
}

impl Exception {
    fn to_eval_rust(&self) -> String {
        match self {
            Self::RemoveObjectFromChecking { object } => {
                format!("Exception::RemoveObjectFromChecking {{ object: \"{object}\".to_owned() }}")
            }
            Self::RenameCheckingObject {
                api_object_name,
                rust_object_name,
            } => {
                format!(
                    "Exception::RenameCheckingObject {{ api_object_name: \
                     \"{api_object_name}\".to_owned(), rust_object_name: \
                     \"{rust_object_name}\".to_owned() }}"
                )
            }
            Self::IgnoreFieldName { field_name } => {
                format!("Exception::IgnoreFieldName {{ field_name: \"{field_name}\".to_owned() }}")
            }
            Self::IgnoreObjectField { object, field_name } => format!(
                "Exception::IgnoreObjectField {{ object: \"{object}\".to_owned(), field_name: \
                 \"{field_name}\".to_owned() }}"
            ),
            Self::ExpandTelegramReference { reference } => {
                format!(
                    "Exception::ExpandTelegramReference {{ reference: \"{reference}\".to_owned() \
                     }}"
                )
            }
            Self::IgnoreFieldRequiredName { field_name } => format!(
                "Exception::IgnoreFieldRequiredName {{ field_name: \"{field_name}\".to_owned() }}"
            ),
            Self::IgnoreFieldRequiredObjectName { object, field_name } => format!(
                "Exception::IgnoreFieldRequiredObjectName {{ object: \"{object}\".to_owned(), \
                 field_name: \"{field_name}\".to_owned() }}"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exceptions {
    exceptions: Vec<Exception>,
}

// The query helpers below are used by teloxide's checker runtime
// (`check_object` in teloxide), not by generation; kept verbatim
// with the ported data tables.
#[allow(dead_code)]
impl Exceptions {
    pub fn new(exceptions: Vec<Exception>) -> Self {
        Self { exceptions }
    }

    fn extend(&mut self, exceptions: Vec<Exception>) {
        self.exceptions.extend(exceptions);
    }

    fn is_field_ignored(&self, field_name: String) -> bool {
        self.exceptions
            .contains(&Exception::IgnoreFieldName { field_name })
    }

    fn is_object_field_ignored(&self, object: String, field_name: String) -> bool {
        self.exceptions
            .contains(&Exception::IgnoreObjectField { object, field_name })
    }

    fn is_object_field_required_ignored(&self, object: String, field_name: String) -> bool {
        self.exceptions
            .contains(&Exception::IgnoreFieldRequiredObjectName { object, field_name })
    }

    fn is_field_required_ignored(&self, field_name: String) -> bool {
        self.exceptions
            .contains(&Exception::IgnoreFieldRequiredName { field_name })
    }

    fn is_expand_reference(&self, reference: String) -> bool {
        self.exceptions
            .contains(&Exception::ExpandTelegramReference { reference })
    }

    fn is_object_removed_from_checking(&self, object: String) -> bool {
        self.exceptions
            .contains(&Exception::RemoveObjectFromChecking { object })
    }

    fn get_renamed(&self, api_object: String) -> Option<String> {
        for exception in self.exceptions.iter() {
            if let Exception::RenameCheckingObject {
                api_object_name,
                rust_object_name,
            } = exception
            {
                if *api_object_name == api_object {
                    return Some(rust_object_name.to_owned());
                }
            }
        }

        None
    }
}

const DOM_IR_SUBSET_HELPERS: &str = r#"

// ---- Parallel DOM-IR subset check (Bot API 10.5 DOM lane) ----
//
// Runs inside test_rust_objects alongside the legacy custom_v2.json
// check; neither replaces the other yet. The subset is chosen where
// the two pictures are known to diverge on the frozen 10.5 snapshot:
//   * Video.qualities, ReplyParameters.poll_option_id,
//     BotCommand.is_ephemeral, ChatJoinRequest.query_id are documented
//     in the HTML and present in the DOM IR, but absent from the legacy
//     mirror, so the old check cannot see them at all.
//   * BotFullInfo.is_bot is a `True` type cell in HTML: DOM IR carries
//     const:true + required. Rust exposes a plain bool (known #250
//     gap, pinned in tools/bot-api-dom); this check asserts the IR
//     side only and does not re-litigate the Rust shape here.
//   * User.is_bot is a plain Boolean (contrast with the row above) and
//     ChecklistTask.completed_by_chat is present in all three sources.

fn dom_ir_subset_wire(ty: &serde_json::Value) -> String {
    match ty.get("kind").and_then(serde_json::Value::as_str) {
        Some("bool") => {
            if ty.get("const") == Some(&serde_json::Value::Bool(true)) {
                "True".to_owned()
            } else {
                "Boolean".to_owned()
            }
        }
        Some("string") => "String".to_owned(),
        Some("integer") => "Integer".to_owned(),
        Some("float") => "Float".to_owned(),
        Some("reference") => ty["name"].as_str().unwrap_or("?").to_owned(),
        Some("array") => format!("Array of {}", dom_ir_subset_wire(&ty["items"])),
        Some("or") => ty["items"]
            .as_array()
            .map(|items| {
                items.iter().map(dom_ir_subset_wire).collect::<Vec<_>>().join(" or ")
            })
            .unwrap_or_default(),
        other => format!("{other:?}"),
    }
}

fn check_dom_ir_subset_on(ir: &serde_json::Value) -> Result<(), String> {
    // (object, field, required, wire type in the frozen HTML table)
    const EXPECTED: &[(&str, &str, bool, &str)] = &[
        ("BotFullInfo", "is_bot", true, "True"),
        ("User", "is_bot", true, "Boolean"),
        ("User", "is_premium", false, "True"),
        ("Video", "qualities", false, "Array of VideoQuality"),
        ("ReplyParameters", "poll_option_id", false, "String"),
        ("BotCommand", "is_ephemeral", false, "Boolean"),
        ("ChatJoinRequest", "query_id", false, "String"),
        ("ChecklistTask", "completed_by_chat", false, "Chat"),
    ];
    let objects = ir["objects"].as_array().ok_or("DOM IR: objects array missing")?;
    for &(object, field, required, wire) in EXPECTED {
        let obj = objects
            .iter()
            .find(|o| o["name"] == object)
            .ok_or_else(|| format!("DOM IR missing object {object}"))?;
        let found = obj["fields"]
            .as_array()
            .and_then(|fields| fields.iter().find(|f| f["name"] == field))
            .ok_or_else(|| format!("DOM IR missing documented field {object}.{field}"))?;
        if found["required"] != required {
            return Err(format!(
                "DOM IR {object}.{field}: required={} != documented {required}",
                found["required"]
            ));
        }
        let actual = dom_ir_subset_wire(&found["type"]);
        if actual != wire {
            return Err(format!(
                "DOM IR {object}.{field}: type {actual} != documented {wire}"
            ));
        }
    }
    Ok(())
}

fn dom_ir() -> serde_json::Value {
    // Embedded canonical IR: single source with schema::get().
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/codegen/bot_api_ir.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).expect("DOM IR golden parses")
}

fn dom_mirror_wire(info: &serde_json::Value) -> String {
    match info.get("type").and_then(serde_json::Value::as_str) {
        Some("reference") => {
            let name = info["reference"].as_str().unwrap_or("?");
            if name == "Recipient" {
                "Integer or String".to_owned()
            } else {
                name.to_owned()
            }
        }
        Some("array") => format!("Array of {}", dom_mirror_wire(&info["array"])),
        Some("any_of") => info["any_of"]
            .as_array()
            .map(|items| {
                items.iter().map(dom_mirror_wire).collect::<Vec<_>>().join(" or ")
            })
            .unwrap_or_default(),
        Some("bool") => {
            if info.get("default") == Some(&serde_json::Value::Bool(true)) {
                "True".to_owned()
            } else {
                "Boolean".to_owned()
            }
        }
        Some("integer") => "Integer".to_owned(),
        Some("float") => "Float".to_owned(),
        Some("string") => "String".to_owned(),
        Some("object") => "Object".to_owned(),
        Some("null") => "Null".to_owned(),
        other => format!("{other:?}"),
    }
}

fn dom_wire_set(wire: &str) -> Vec<String> {
    let normalized = wire.replace(", ", " or ").replace(" and ", " or ");
    let mut parts: Vec<String> = normalized
        .split(" or ")
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect();
    parts.sort();
    parts
}

/// Full object coverage: DOM IR vs the legacy mirror, pinned to the
/// same 196-entry debt list the Python audit uses
/// (docs/bot-api-10.5/legacy-object-field-debt.json). Any new or
/// resolved divergence fails until the pin is updated deliberately.
fn check_dom_ir_full_objects_on(
    ir: &serde_json::Value,
    mirror: &serde_json::Value,
    pinned: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let mut drift = std::collections::BTreeSet::new();
    let mirror_objects = mirror["objects"].as_array().ok_or("mirror objects missing")?;
    for object in ir["objects"].as_array().ok_or("DOM IR objects missing")? {
        if object["kind"] != "fields" {
            continue;
        }
        let name = object["name"].as_str().unwrap_or("?");
        let mobj = mirror_objects
            .iter()
            .find(|o| o["name"] == name);
        let shape = mobj.and_then(|o| o["type"].as_str()).unwrap_or("absent");
        if shape != "properties" {
            drift.insert(format!("{name}: object field table represented as {shape}"));
            continue;
        }
        let props = mobj.unwrap()["properties"].as_array().cloned().unwrap_or_default();
        for field in object["fields"].as_array().cloned().unwrap_or_default() {
            let fname = field["name"].as_str().unwrap_or("?");
            let key = format!("{name}.{fname}");
            let expected = dom_ir_subset_wire(&field["type"]);
            match props.iter().find(|p| p["name"] == fname) {
                None => {
                    let req = if field["required"] == serde_json::Value::Bool(true) {
                        "required"
                    } else {
                        "optional"
                    };
                    drift.insert(format!("{key}: missing {req} {expected} field"));
                }
                Some(prop) => {
                    if prop["required"] != field["required"] {
                        drift.insert(format!(
                            "{key}: requiredness differs from official HTML"
                        ));
                    }
                    let actual = dom_mirror_wire(&prop["type_info"]);
                    if dom_wire_set(&actual) != dom_wire_set(&expected) {
                        drift.insert(format!(
                            "{key}: type is {actual}, official HTML says {expected}"
                        ));
                    }
                }
            }
        }
    }
    if drift == *pinned {
        return Ok(());
    }
    let mut msg = String::from("DOM IR object drift pin changed:");
    for d in drift.difference(pinned).take(5) {
        msg.push_str(&format!("\n  new drift: {d}"));
    }
    for d in pinned.difference(&drift).take(5) {
        msg.push_str(&format!("\n  resolved drift (update pin): {d}"));
    }
    Err(msg)
}

fn check_dom_ir_subset() {
    let ir = dom_ir();
    if let Err(error) = check_dom_ir_subset_on(&ir) {
        panic!("DOM IR subset check failed: {error}");
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mirror: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("../../tools/bot-api-dom/legacy/custom_v2.json"))
            .expect("read legacy custom_v2.json snapshot"),
    )
    .expect("legacy custom_v2.json snapshot parses");
    let debt: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            root.join("../../docs/bot-api-10.5/legacy-object-field-debt.json"),
        )
        .expect("read legacy-object-field-debt.json"),
    )
    .expect("legacy debt pin parses");
    let pinned: std::collections::BTreeSet<String> = debt["drift"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if let Err(error) = check_dom_ir_full_objects_on(&ir, &mirror, &pinned) {
        panic!("{error}");
    }
}

#[test]
fn dom_subset_rejects_deleted_required_field() {
    // Deleting a documented required field must fail the NEW check
    // specifically, on the IR it actually reads.
    let mut ir = dom_ir();
    for object in ir["objects"].as_array_mut().unwrap() {
        if object["name"] == "BotFullInfo" {
            object["fields"].as_array_mut().unwrap().retain(|f| f["name"] != "is_bot");
        }
    }
    assert!(check_dom_ir_subset_on(&ir).is_err());
}

#[test]
fn dom_subset_rejects_deleted_optional_field() {
    let mut ir = dom_ir();
    for object in ir["objects"].as_array_mut().unwrap() {
        if object["name"] == "Video" {
            object["fields"].as_array_mut().unwrap().retain(|f| f["name"] != "qualities");
        }
    }
    assert!(check_dom_ir_subset_on(&ir).is_err());
}
"#;

fn exceptions_data() -> (Exceptions, Exceptions) {
    let mut exceptions = Exceptions::new(vec![
        // The `type` fields is usually a serde tag, and its messy
        Exception::IgnoreFieldName {
            field_name: "type".to_owned(),
        },
        Exception::IgnoreFieldName {
            field_name: "transaction_type".to_owned(),
        },
        Exception::IgnoreFieldName {
            field_name: "sticker_type".to_owned(),
        },
        Exception::IgnoreFieldName {
            field_name: "source".to_owned(),
        },
    ]);

    // Fields that usually have something different with Option<>
    exceptions.extend(vec![
        // file_size has a fallback
        Exception::IgnoreFieldRequiredName {
            field_name: "file_size".to_owned(),
        },
        // It is not a struct field: the wire value is the constant 0
        // discriminator
        Exception::IgnoreFieldRequiredObjectName {
            object: "MaybeInaccessibleMessage".to_owned(),
            field_name: "date".to_owned(),
        },
        // They have a default
        Exception::IgnoreFieldRequiredObjectName {
            object: "PreCheckoutQuery".to_owned(),
            field_name: "order_info".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "SuccessfulPayment".to_owned(),
            field_name: "order_info".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "KeyboardButtonRequestUsers".to_owned(),
            field_name: "max_quantity".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "KeyboardMarkup".to_owned(),
            field_name: "input_field_placeholder".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "TextQuote".to_owned(),
            field_name: "entities".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "InputSticker".to_owned(),
            field_name: "keywords".to_owned(),
        },
        Exception::IgnoreFieldRequiredObjectName {
            object: "File".to_owned(),
            field_name: "file_path".to_owned(),
        },
    ]);

    // Some fields in objects need to be ignored
    exceptions.extend(vec![
        // `User` has a separation with `Me`
        Exception::IgnoreObjectField {
            object: "User".to_owned(),
            field_name: "can_join_groups".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "User".to_owned(),
            field_name: "can_read_all_group_messages".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "User".to_owned(),
            field_name: "can_connect_to_business".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "User".to_owned(),
            field_name: "has_main_web_app".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "User".to_owned(),
            field_name: "supports_inline_queries".to_owned(),
        },
        // Date is the constant 0 wire discriminator, not a struct field
        Exception::IgnoreObjectField {
            object: "InaccessibleMessage".to_owned(),
            field_name: "date".to_owned(),
        },
        // Modelled as the InputRichMessageMediaContent enum; the
        // legacy checker cannot compare untagged content enums.
        Exception::IgnoreObjectField {
            object: "InputRichMessageMedia".to_owned(),
            field_name: "media".to_owned(),
        },
        // It has custom deser
        Exception::IgnoreObjectField {
            object: "PollAnswer".to_owned(),
            field_name: "voter_chat".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "PollAnswer".to_owned(),
            field_name: "user".to_owned(),
        },
        // Also a custom deser
        Exception::IgnoreObjectField {
            object: "MessageReactionUpdated".to_owned(),
            field_name: "actor_chat".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "MessageReactionUpdated".to_owned(),
            field_name: "user".to_owned(),
        },
        // Its a tag
        Exception::IgnoreObjectField {
            object: "ChatMember".to_owned(),
            field_name: "status".to_owned(),
        },
        // Schemars cannot express these custom-serde tagged block unions as
        // the named RichBlock/InputRichBlock references in Telegram's
        // schema.
        Exception::IgnoreObjectField {
            object: "RichBlockExpandableBlockQuotation".to_owned(),
            field_name: "blocks".to_owned(),
        },
        Exception::IgnoreObjectField {
            object: "InputRichBlockExpandableBlockQuotation".to_owned(),
            field_name: "blocks".to_owned(),
        },
    ]);

    // Some TBA types exist, but don't actually do anything
    exceptions.extend(vec![Exception::ExpandTelegramReference {
        reference: "InputFile".to_owned(),
    }]);

    // These are exceptions that apply to codegen
    let mut objects_exceptions = Exceptions::new(vec![
        // Modelling-only objects with no standalone Rust struct:
        // Link is a StoryAreaType/RichText variant, InputMediaLink
        // an InputMedia variant. Absent from the legacy mirror, so
        // they surface only with the DOM IR source.
        Exception::RemoveObjectFromChecking {
            object: "Link".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "InputMediaLink".to_owned(),
        },
        // State is a string enum with an Unknown(String) fallback;
        // the legacy oneOf checker panics on the mixed schemars
        // variants. Absent from the legacy mirror until the DOM swap.
        Exception::RemoveObjectFromChecking {
            object: "BotSubscriptionUpdated".to_owned(),
        },
        // Untagged enum whose variants carry const bool fields; the
        // legacy oneOf handling panics on them. Its RichText* element
        // objects are checked individually. Absent from the mirror.
        Exception::RemoveObjectFromChecking {
            object: "RichText".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "RichBlock".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "InputRichBlock".to_owned(),
        },
        // Update has custom serialization, and it probably won't be wrong
        // any time soon
        Exception::RemoveObjectFromChecking {
            object: "Update".to_owned(),
        },
        // They are in a single struct
        Exception::RemoveObjectFromChecking {
            object: "MessageOriginUser".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "MessageOriginHiddenUser".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "MessageOriginChat".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "MessageOriginChannel".to_owned(),
        },
        // They are checked in ChatMember
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberOwner".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberAdministrator".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberMember".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberRestricted".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberLeft".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ChatMemberBanned".to_owned(),
        },
        // They are a part of ReactionType
        Exception::RemoveObjectFromChecking {
            object: "ReactionTypeEmoji".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ReactionTypeCustomEmoji".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "ReactionTypePaid".to_owned(),
        },
        // They are a part of BotCommandScope
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeDefault".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeAllPrivateChats".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeAllGroupChats".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeAllChatAdministrators".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeChat".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeChatAdministrators".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "BotCommandScopeChatMember".to_owned(),
        },
        // They are a part of MenuButton
        Exception::RemoveObjectFromChecking {
            object: "MenuButtonCommands".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "MenuButtonWebApp".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "MenuButtonDefault".to_owned(),
        },
        // They are a part of RevenueWithdrawalState
        Exception::RemoveObjectFromChecking {
            object: "RevenueWithdrawalStatePending".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "RevenueWithdrawalStateFailed".to_owned(),
        },
        // They are a part of TransactionPartner
        Exception::RemoveObjectFromChecking {
            object: "TransactionPartnerTelegramAds".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "TransactionPartnerOther".to_owned(),
        },
        // They are checked with PassportElementError, and they don't have a
        // `message` field, which PassportElementError has
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorDataField".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorFrontSide".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorReverseSide".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorSelfie".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorFile".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorFiles".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorTranslationFile".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorTranslationFiles".to_owned(),
        },
        Exception::RemoveObjectFromChecking {
            object: "PassportElementErrorUnspecified".to_owned(),
        },
    ]);

    objects_exceptions.extend(vec![
        Exception::RenameCheckingObject {
            api_object_name: "ReplyKeyboardMarkup".to_owned(),
            rust_object_name: "KeyboardMarkup".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "ReplyKeyboardRemove".to_owned(),
            rust_object_name: "KeyboardRemove".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "InputTextMessageContent".to_owned(),
            rust_object_name: "InputMessageContentText".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "InputLocationMessageContent".to_owned(),
            rust_object_name: "InputMessageContentLocation".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "InputVenueMessageContent".to_owned(),
            rust_object_name: "InputMessageContentVenue".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "InputContactMessageContent".to_owned(),
            rust_object_name: "InputMessageContentContact".to_owned(),
        },
        Exception::RenameCheckingObject {
            api_object_name: "InputInvoiceMessageContent".to_owned(),
            rust_object_name: "InputMessageContentInvoice".to_owned(),
        },
    ]);
    (exceptions, objects_exceptions)
}

/// Generate `rust_types_check_tests.rs` contents (post-rustfmt).
/// Object iteration order and names come from the shared Contract
/// (mirroring teloxide's `get_api_schema()` object order).
pub fn generate_types_check_contents(
    contract: &crate::contract::Contract,
    rustfmt: &str,
    rustfmt_toml: &std::path::Path,
) -> String {
    let generator = "codegen_schema_types_check";
    let (exceptions, objects_exceptions) = exceptions_data();

    let mut string_exceptions = String::new();
    for exception in exceptions.exceptions {
        string_exceptions = format!("{}, {string_exceptions}", exception.to_eval_rust());
    }

    let mut string_check_objects = String::new();
    for object in &contract.objects {
        if objects_exceptions.is_object_removed_from_checking(object.name.clone()) {
            continue;
        }
        let mut rust_object_name = object.name.clone();
        if let Some(renamed) = objects_exceptions.get_renamed(object.name.clone()) {
            rust_object_name = renamed
        }
        string_check_objects = format!(
            "{string_check_objects}\n    check_object(api_schema.clone(), \
             schema_for!({rust_object_name}), \"{}\".to_owned(), &mut errors, &exceptions);",
            object.name
        )
    }

    let mut contents = format!(
        "
//! Generated by `{generator}`, do not edit by hand.

use crate::types::*;
use crate::codegen::schema_check::rust_types_check_codegen::*;
use crate::codegen::schema_check::api_schema::*;
use schemars::schema_for;

#[test]
fn test_rust_objects() {{
    let api_schema = get_api_schema();
    
    let exceptions = Exceptions::new(vec![{string_exceptions}]);
    
    let mut errors = vec![];
    
    {string_check_objects}

    if !errors.is_empty() {{
        let mut errors_string = String::new();
        for (i, error) in errors.iter().enumerate() {{
            errors_string = format!(\"{{errors_string}}\\n\\n{{}}. {{error}}\", i + 1);
        }}
        panic!(\"check schema does not match the rust types. The errors \
             are:\\n\\n{{errors_string}}\",);
    }}

    check_dom_ir_subset();
}}
"
    );
    contents.push_str(DOM_IR_SUBSET_HELPERS);
    super::reformat(contents, rustfmt, rustfmt_toml)
}
