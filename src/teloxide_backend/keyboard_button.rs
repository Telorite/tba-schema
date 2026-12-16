// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `KeyboardButton` generation for the teloxide backend (P3):
//! `text` plus a flattened optional `ButtonRequest` with a
//! hand-written visitor (mutually exclusive request fields,
//! duplicate/null rejection) and a raw helper struct for the
//! request enum's (de)serialization. Data comes from
//! `tests/fixtures/teloxide-keyboard-button-profile.json`
//! (extracted by `research/p3_extract_keyboard_button.py`);
//! visitor/conversion bodies are fixed scaffolding over
//! profile-validated field/variant lists.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct KeyboardButtonProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    pub request_enum: EnumEntry,
    pub raw: RawEntry,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct StructEntry {
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct RawEntry {
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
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

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct EnumEntry {
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
}

pub fn parse_keyboard_button_profile(text: &str) -> Result<KeyboardButtonProfile, String> {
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

/// (variant, raw field, wire name, payload type or None for True-unit)
const REQUEST_MAP: [(&str, &str, &str, Option<&str>); 7] = [
    ("Location", "location", "request_location", None),
    ("Contact", "contact", "request_contact", None),
    (
        "RequestChat",
        "chat",
        "request_chat",
        Some("KeyboardButtonRequestChat"),
    ),
    (
        "RequestUsers",
        "users",
        "request_users",
        Some("KeyboardButtonRequestUsers"),
    ),
    (
        "RequestManagedBot",
        "managed_bot",
        "request_managed_bot",
        Some("KeyboardButtonRequestManagedBot"),
    ),
    (
        "Poll",
        "poll",
        "request_poll",
        Some("KeyboardButtonPollType"),
    ),
    ("WebApp", "web_app", "web_app", Some("WebAppInfo")),
];

fn validate(contract: &Contract, profile: &KeyboardButtonProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("KeyboardButton: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "KeyboardButton: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "KeyboardButton")
        .ok_or_else(|| "contract has no object KeyboardButton".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("KeyboardButton is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "KeyboardButton",
        cfields,
        &[
            ("text", "string", true),
            ("icon_custom_emoji_id", "string", false),
            ("style", "string", false),
            ("request_users", "ref:KeyboardButtonRequestUsers", false),
            ("request_chat", "ref:KeyboardButtonRequestChat", false),
            (
                "request_managed_bot",
                "ref:KeyboardButtonRequestManagedBot",
                false,
            ),
            ("request_contact", "bool:plain", false),
            ("request_location", "bool:plain", false),
            ("request_poll", "ref:KeyboardButtonPollType", false),
            ("web_app", "ref:WebAppInfo", false),
        ],
    )?;
    super::pin_string_one_of(
        "KeyboardButton",
        cfields,
        "style",
        &["danger", "success", "primary"],
    )?;
    let mut want: BTreeSet<&str> = ["text", "icon_custom_emoji_id", "style"]
        .into_iter()
        .collect();
    for (_, _, wire, _) in &REQUEST_MAP {
        want.insert(wire);
    }
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names != want {
        return Err(format!(
            "KeyboardButton: contract fields {contract_names:?} != expected {{text, icon, style}} + request wires {want:?}"
        ));
    }
    for f in cfields.iter() {
        let expect_required = f.name == "text";
        if f.required != expect_required {
            return Err(format!(
                "KeyboardButton.{}: contract required pinned to {expect_required}",
                f.name
            ));
        }
        if f.name == "text" && !matches!(&f.ty, crate::contract::Ty::Str { .. }) {
            return Err("KeyboardButton.text: contract type must be string".into());
        }
    }
    let st = &profile.r#struct;
    if st.field_order != ["text", "request", "icon_custom_emoji_id", "style"] {
        return Err(format!(
            "KeyboardButton: field order {:?} != [text, request, icon_custom_emoji_id, style]",
            st.field_order
        ));
    }
    {
        let keys: BTreeSet<&str> = st.fields.keys().map(|s| s.as_str()).collect();
        if keys
            != st
                .field_order
                .iter()
                .map(|s| s.as_str())
                .collect::<BTreeSet<_>>()
        {
            return Err("KeyboardButton: fields keys != field_order set".into());
        }
    }
    let req_f = st
        .fields
        .get("request")
        .ok_or_else(|| "KeyboardButton: no request field".to_string())?;
    if req_f.ty != "Option<ButtonRequest>" || req_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "KeyboardButton.request: must be flattened Option<ButtonRequest> (wire-critical)"
                .into(),
        );
    }
    for (fname, expect) in [
        ("text", "String"),
        ("icon_custom_emoji_id", "Option<CustomEmojiId>"),
        ("style", "Option<String>"),
    ] {
        if st.fields[fname].ty != expect {
            return Err(format!("KeyboardButton.{fname}: type pinned to {expect}"));
        }
    }
    // Request enum variants pinned (name + payload).
    if profile.request_enum.variants.len() != REQUEST_MAP.len() {
        return Err(format!(
            "ButtonRequest: {} variants != pinned {}",
            profile.request_enum.variants.len(),
            REQUEST_MAP.len()
        ));
    }
    for (v, (expect_var, _, _, expect_payload)) in
        profile.request_enum.variants.iter().zip(REQUEST_MAP.iter())
    {
        let got_payload = v.payload.as_deref();
        if v.variant != *expect_var || got_payload != *expect_payload {
            return Err(format!(
                "ButtonRequest variant {}({got_payload:?}) != pinned {expect_var}({expect_payload:?})",
                v.variant
            ));
        }
    }
    // Raw fields pinned order + types + renames.
    let expect_raw: [&str; 7] = [
        "contact",
        "location",
        "chat",
        "users",
        "managed_bot",
        "poll",
        "web_app",
    ];
    if profile.raw.field_order.len() != expect_raw.len()
        || profile
            .raw
            .field_order
            .iter()
            .zip(expect_raw.iter())
            .any(|(a, b)| a != b)
    {
        return Err(format!(
            "RawRequest: field order {:?} != pinned {expect_raw:?}",
            profile.raw.field_order
        ));
    }
    for (_variant, raw_name, wire, payload) in &REQUEST_MAP {
        let f = profile
            .raw
            .fields
            .get(*raw_name)
            .ok_or_else(|| format!("RawRequest: no field {raw_name}"))?;
        let expect_ty_owned: String = match payload {
            None => "Option<True>".to_string(),
            Some(p) => format!("Option<{p}>"),
        };
        if f.ty != expect_ty_owned {
            return Err(format!(
                "RawRequest.{raw_name}: type pinned to {expect_ty_owned}, got {:?}",
                f.ty
            ));
        }
        if *wire != *raw_name {
            let expect_attr = format!("#[serde(rename = \"{wire}\")]");
            if !f.attrs.iter().any(|a| a == &expect_attr) {
                return Err(format!(
                    "RawRequest.{raw_name}: missing rename attr {expect_attr}"
                ));
            }
        }
    }
    Ok(())
}

pub fn generate_keyboard_button_file(
    contract: &Contract,
    profile: &KeyboardButtonProfile,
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

    let st = &profile.r#struct;
    doc_lines(&mut out, "", &st.struct_doc);
    if !st.official_link.is_empty() && !st.struct_doc.contains("[The official docs](") {
        out.push_str("///\n");
        out.push_str(&format!("/// [The official docs]({}).\n", st.official_link));
    }
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct KeyboardButton {\n");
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

    // Visitor Deserialize (fixed scaffolding)
    out.push_str("impl<'de> Deserialize<'de> for KeyboardButton {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        // Decode recognized request fields directly. A flattened Option would\n        // discard malformed requests, and a JSON intermediary would change\n        // the accepted representations on other Serde backends.\n        struct KeyboardButtonVisitor;\n\n        impl<'de> de::Visitor<'de> for KeyboardButtonVisitor {\n            type Value = KeyboardButton;\n\n            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n                formatter.write_str(\"a keyboard button object\")\n            }\n\n            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>\n            where\n                A: de::MapAccess<'de>,\n            {\n                let mut text: Option<String> = None;\n                let mut icon_custom_emoji_id = None;\n                let mut style = None;\n                let mut request = None;\n\n                while let Some(key) = map.next_key::<String>()? {\n                    match key.as_str() {\n                        \"text\" => {\n                            if text.is_some() {\n                                return Err(de::Error::duplicate_field(\"text\"));\n                            }\n                            text = Some(map.next_value()?);\n                        }\n                        \"icon_custom_emoji_id\" => {\n                            if icon_custom_emoji_id.is_some() {\n                                return Err(de::Error::duplicate_field(\"icon_custom_emoji_id\"));\n                            }\n                            icon_custom_emoji_id = Some(map.next_value::<Option<CustomEmojiId>>()?);\n                        }\n                        \"style\" => {\n                            if style.is_some() {\n                                return Err(de::Error::duplicate_field(\"style\"));\n                            }\n                            style = Some(map.next_value::<Option<String>>()?);\n                        }\n");
    // request wires arm header
    out.push_str("                        \"request_contact\"\n                        | \"request_location\"\n                        | \"request_chat\"\n                        | \"request_users\"\n                        | \"request_managed_bot\"\n                        | \"request_poll\"\n                        | \"web_app\" => {\n                            if request.is_some() {\n                                return Err(de::Error::custom(\n                                    \"keyboard button request fields are mutually exclusive and \\\n                                     may not be repeated\",\n                                ));\n                            }\n                            // The shared serializer uses Option fields, which are\n                            // explicit in RON even though JSON emits a bare value.\n                            request = match key.as_str() {\n");
    // Visitor arms follow wire-name order (contact first), not enum order.
    let wire_order: [&str; 7] = [
        "request_contact",
        "request_location",
        "request_chat",
        "request_users",
        "request_managed_bot",
        "request_poll",
        "web_app",
    ];
    for wire in &wire_order {
        let (variant, _, _, payload) = REQUEST_MAP.iter().find(|r| r.2 == *wire).unwrap();
        match payload {
            None => {
                out.push_str(&format!(
                    "                                \"{wire}\" => map\n                                    .next_value::<Option<True>>()?\n                                    .map(|True| ButtonRequest::{variant}),\n"
                ));
            }
            Some(_) => {
                out.push_str(&format!(
                    "                                \"{wire}\" => {{\n                                    map.next_value::<Option<_>>()?.map(ButtonRequest::{variant})\n                                }}\n"
                ));
            }
        }
    }
    out.push_str("                                _ => unreachable!(\"checked request field\"),\n                            };\n                            if request.is_none() {\n                                return Err(de::Error::custom(\n                                    \"keyboard button request field cannot be null\",\n                                ));\n                            }\n                        }\n                        _ => {\n                            let _ = map.next_value::<de::IgnoredAny>()?;\n                        }\n                    }\n                }\n\n                let text = text.ok_or_else(|| de::Error::missing_field(\"text\"))?;\n                Ok(KeyboardButton {\n                    text,\n                    request,\n                    icon_custom_emoji_id: icon_custom_emoji_id.flatten(),\n                    style: style.flatten(),\n                })\n            }\n        }\n\n        deserializer.deserialize_map(KeyboardButtonVisitor)\n    }\n}\n\n");

    // impl KeyboardButton { new, request }
    out.push_str("impl KeyboardButton {\n    #[must_use]\n    pub fn new<T>(text: T) -> Self\n    where\n        T: Into<String>,\n    {\n        Self { text: text.into(), request: None, icon_custom_emoji_id: None, style: None }\n    }\n\n    #[must_use]\n    pub fn request<T>(mut self, val: T) -> Self\n    where\n        T: Into<ButtonRequest>,\n    {\n        self.request = Some(val.into());\n        self\n    }\n}\n\n");

    // ButtonRequest enum
    doc_lines(&mut out, "", &profile.request_enum.doc);
    for a in &profile.request_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum ButtonRequest {\n");
    for (i, v) in profile.request_enum.variants.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &v.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        match &v.payload {
            Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
            None => out.push_str(&format!("    {},\n", v.variant)),
        }
    }
    out.push_str("}\n\n");

    // RawRequest
    doc_lines(&mut out, "", &profile.raw.doc);
    for a in &profile.raw.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("struct RawRequest {\n");
    for (i, fname) in profile.raw.field_order.iter().enumerate() {
        let f = &profile.raw.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            doc_lines(&mut out, "    ", doc);
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        out.push_str(&format!("    {fname}: {},\n", f.ty));
    }
    out.push_str("}\n\n");

    // Deserialize for ButtonRequest (fixed scaffolding over pinned mapping)
    out.push_str("impl<'de> Deserialize<'de> for ButtonRequest {\n    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>\n    where\n        D: Deserializer<'de>,\n    {\n        let raw = RawRequest::deserialize(deserializer)?;\n        match raw {\n");
    out.push_str("            RawRequest { contact, location, chat, users, managed_bot, poll, web_app }\n                if 1 < (contact.is_some() as u8\n                    + location.is_some() as u8\n                    + chat.is_some() as u8\n                    + users.is_some() as u8\n                    + managed_bot.is_some() as u8\n                    + poll.is_some() as u8\n                    + web_app.is_some() as u8) =>\n            {\n                Err(D::Error::custom(\n                    \"`request_contact`, `request_location`, `request_chat`, `request_users`, \\\n                     `request_managed_bot`, `request_poll` and `web_app` fields are mutually \\\n                     exclusive\",\n                ))\n            }\n");
    out.push_str("            RawRequest { contact: Some(True), .. } => Ok(Self::Contact),\n");
    out.push_str("            RawRequest { location: Some(True), .. } => Ok(Self::Location),\n");
    out.push_str("            RawRequest { chat: Some(request_chat), .. } => Ok(Self::RequestChat(request_chat)),\n");
    out.push_str("            RawRequest { users: Some(request_users), .. } => Ok(Self::RequestUsers(request_users)),\n");
    out.push_str("            RawRequest { managed_bot: Some(request_managed_bot), .. } => {\n                Ok(Self::RequestManagedBot(request_managed_bot))\n            }\n");
    out.push_str(
        "            RawRequest { poll: Some(poll_type), .. } => Ok(Self::Poll(poll_type)),\n",
    );
    out.push_str(
        "            RawRequest { web_app: Some(web_app), .. } => Ok(Self::WebApp(web_app)),\n\n",
    );
    out.push_str("            RawRequest {\n                contact: None,\n                location: None,\n                chat: None,\n                users: None,\n                managed_bot: None,\n                poll: None,\n                web_app: None,\n            } => Err(D::Error::custom(\n                \"Either one of `request_contact`, `request_chat`, `request_users`, \\\n                 `request_managed_bot`, `request_location`, `request_poll` and `web_app` fields \\\n                 is required\",\n            )),\n        }\n    }\n}\n\n");

    // Serialize for ButtonRequest
    out.push_str("impl Serialize for ButtonRequest {\n    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>\n    where\n        S: Serializer,\n    {\n        let mut raw = RawRequest {\n            contact: None,\n            location: None,\n            chat: None,\n            users: None,\n            managed_bot: None,\n            poll: None,\n            web_app: None,\n        };\n\n        match self {\n");
    out.push_str("            Self::Contact => raw.contact = Some(True),\n");
    out.push_str("            Self::Location => raw.location = Some(True),\n");
    out.push_str(
        "            Self::RequestChat(request_chat) => raw.chat = Some(request_chat.clone()),\n",
    );
    out.push_str("            Self::RequestUsers(request_users) => raw.users = Some(request_users.clone()),\n");
    out.push_str("            Self::RequestManagedBot(request_managed_bot) => {\n                raw.managed_bot = Some(request_managed_bot.clone());\n            }\n");
    out.push_str("            Self::Poll(poll_type) => raw.poll = Some(poll_type.clone()),\n");
    out.push_str("            Self::WebApp(web_app) => raw.web_app = Some(web_app.clone()),\n");
    out.push_str("        };\n\n        raw.serialize(serializer)\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
