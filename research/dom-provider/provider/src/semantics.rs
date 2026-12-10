//! Semantic facts from the same parsed documentation; no second HTML pass.

use crate::Type;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldRule {
    RequiredUnlessEphemeralReply,
    MultipartReference,
    RequiredWhen(Condition),
    ArrayLengthWhen { len: usize, condition: Condition },
    StrictlyIncreasing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    MissingField(&'static str),
    MissingAll(&'static [&'static str]),
    PresentField(&'static str),
    BooleanField { name: &'static str, value: bool },
    DestinationIsDirectMessagesChat,
    HtmlInlineVideoResult,
    PaymentInTelegramStars,
}

fn contains_unnegated(lower: &str, phrase: &str) -> bool {
    // Sentence-local with a negation guard: "not required unless
    // ..." / "not required if ..." must not fire the positive rule.
    lower.split('.').any(|sentence| {
        let mut from = 0;
        while let Some(pos) = sentence[from..].find(phrase) {
            let pos = from + pos;
            let before = sentence[..pos].trim_end();
            let negated = before.ends_with("not")
                || before.ends_with("never")
                || before.ends_with("n't");
            if !negated {
                return true;
            }
            from = pos + phrase.len();
        }
        false
    })
}

fn contains_string_branch(ty: &Type) -> bool {
    match ty {
        Type::String { .. } => true,
        Type::Or(types) => types.iter().any(contains_string_branch),
        Type::Array(inner) => contains_string_branch(inner),
        _ => false,
    }
}

pub fn field_rules(ty: &Type, description: &str) -> Vec<FieldRule> {
    let mut rules = Vec::new();
    let clauses = description.to_ascii_lowercase();
    if contains_unnegated(
        &clauses,
        "required unless the message is sent as an ephemeral reply to a callback query",
    ) {
        rules.push(FieldRule::RequiredUnlessEphemeralReply);
    }
    // MultipartReference: sentence-local, unnegated, and only for
    // types with a String branch (incl. Or[String, ...]).
    let multipart = clauses.split('.').any(|sentence| {
        if !(sentence.contains("attach://") && sentence.contains("multipart/form-data")) {
            return false;
        }
        let first = ["attach://", "multipart/form-data"]
            .iter()
            .filter_map(|p| sentence.find(p))
            .min()
            .unwrap_or(0);
        let before = &sentence[..first];
        !before.contains("not ") && !before.contains("never") && !before.contains("n't")
    });
    if multipart && contains_string_branch(ty) {
        rules.push(FieldRule::MultipartReference);
    }
    // Match reviewed conditional clauses, not a generic "optional" hint.
    // These describe wire requirements; no Rust type or policy is chosen here.
    for field in [
        "ephemeral_message_id",
        "message_id",
        "inline_message_id",
        "user_id",
        "chat_id",
        "rich_message",
        "text",
    ] {
        if contains_unnegated(&clauses, &format!("required if {field} is not specified"))
            || contains_unnegated(&clauses, &format!("required if {field} isn't specified"))
        {
            rules.push(FieldRule::RequiredWhen(Condition::MissingField(field)));
        }
    }
    if contains_unnegated(&clauses, "required if chat_id and message_id are not specified") {
        rules.push(FieldRule::RequiredWhen(Condition::MissingAll(&[
            "chat_id",
            "message_id",
        ])));
    }
    if contains_unnegated(&clauses, "required if business_connection_id is specified") {
        rules.push(FieldRule::RequiredWhen(Condition::PresentField(
            "business_connection_id",
        )));
    }
    for (spelling, value) in [("true", true), ("false", false)] {
        if contains_unnegated(&clauses, &format!("required if ok is {spelling}")) {
            rules.push(FieldRule::RequiredWhen(Condition::BooleanField {
                name: "ok",
                value,
            }));
        }
    }
    // Both halves must co-occur in the same sentence.
    let dm_chat = clauses.split('.').any(|sentence| {
        sentence.contains("required if the message")
            && sentence.contains("to a direct messages chat")
    });
    if dm_chat {
        rules.push(FieldRule::RequiredWhen(
            Condition::DestinationIsDirectMessagesChat,
        ));
    }
    if contains_unnegated(
        &clauses,
        "required if inlinequeryresultvideo is used to send an html page as a result",
    ) {
        rules.push(FieldRule::RequiredWhen(Condition::HtmlInlineVideoResult));
    }
    if matches!(ty, Type::Array(_))
        && contains_unnegated(
            &clauses,
            "must contain exactly one item for payments in telegram stars",
        )
    {
        rules.push(FieldRule::ArrayLengthWhen {
            len: 1,
            condition: Condition::PaymentInTelegramStars,
        });
    }
    // Ordering requirement, not a historical observation: modality
    // and negation bind within the same sentence, and the rule
    // applies only to collections.
    let ordering_required = clauses.split('.').any(|sentence| {
        let negated = sentence.contains("need not")
            || sentence.contains("not required")
            || sentence.contains("never");
        !negated
            && (sentence.contains("must be specified in a strictly increasing order")
                || (sentence.contains("strictly increased")
                    && (sentence.contains("must") || sentence.contains("required"))))
    });
    if ordering_required && matches!(ty, Type::Array(_)) {
        rules.push(FieldRule::StrictlyIncreasing);
    }
    rules
}

/// Only the exact anchored literal clauses currently reviewed. A default is not a literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Bool(bool),
    Integer(i64),
    String(String),
}

pub fn literal(object: &str, field: &crate::Field) -> Option<Literal> {
    match (
        object,
        field.name.as_str(),
        &field.kind,
        field.description.as_str(),
    ) {
        ("BotFullInfo", "is_bot", Type::Bool { .. }, "Always True") => Some(Literal::Bool(true)),
        (
            "InaccessibleMessage",
            "date",
            Type::Integer { .. },
            "Always 0. The field can be used to differentiate regular and inaccessible messages.",
        ) => Some(Literal::Integer(0)),
        (_, _, Type::String { const_value: Some(value), .. }, _) => {
            Some(Literal::String(value.clone()))
        }
        _ => None,
    }
}

/// True when the object's prose says a plain String may be used
/// instead of the object (e.g. KeyboardButton text buttons). The
/// String alternative is a usage form, not a field of the object;
/// it must not be collapsed into a default or dropped.
pub fn string_alternative(object: &crate::Object) -> bool {
    object.description.contains("String can be used instead of this object")
}
