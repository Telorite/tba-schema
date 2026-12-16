// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `InlineKeyboardButton` generation for the teloxide backend
//! (P3): `text` plus a flattened kind enum over the contract's
//! mutually exclusive action fields, with per-kind constructors.
//! Data comes from `tests/fixtures/teloxide-ik-button-profile.json`
//! (extracted by `research/p3_extract_ik_button.py`); constructor
//! bodies are fixed scaffolding with profile-captured docs.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct IkButtonProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    pub kind_enum: KindEnumEntry,
    #[serde(default)]
    pub method_docs: BTreeMap<String, String>,
    #[serde(default)]
    pub method_order: Vec<String>,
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
pub struct KindEnumEntry {
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    pub payload: String,
    #[serde(default)]
    pub doc: Option<String>,
}

pub fn parse_ik_button_profile(text: &str) -> Result<IkButtonProfile, String> {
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

fn validate(contract: &Contract, profile: &IkButtonProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("InlineKeyboardButton: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "InlineKeyboardButton: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "InlineKeyboardButton")
        .ok_or_else(|| "contract has no object InlineKeyboardButton".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("InlineKeyboardButton is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "InlineKeyboardButton",
        cfields,
        &[
            ("text", "string", true),
            ("icon_custom_emoji_id", "string", false),
            ("style", "string", false),
            ("url", "string", false),
            ("callback_data", "string", false),
            ("web_app", "ref:WebAppInfo", false),
            ("login_url", "ref:LoginUrl", false),
            ("switch_inline_query", "string", false),
            ("switch_inline_query_current_chat", "string", false),
            (
                "switch_inline_query_chosen_chat",
                "ref:SwitchInlineQueryChosenChat",
                false,
            ),
            ("copy_text", "ref:CopyTextButton", false),
            ("callback_game", "ref:CallbackGame", false),
            ("pay", "bool:plain", false),
            ("disabled", "ref:DisabledButton", false),
        ],
    )?;
    super::pin_string_one_of(
        "InlineKeyboardButton",
        cfields,
        "style",
        &["danger", "success", "primary"],
    )?;
    let variant_snakes: Vec<String> = profile
        .kind_enum
        .variants
        .iter()
        .map(|v| snake_case(&v.variant))
        .collect();
    // Contract fields == {text, icon_custom_emoji_id, style} + kind alternatives.
    let mut want: BTreeSet<&str> = ["text", "icon_custom_emoji_id", "style"]
        .into_iter()
        .collect();
    for s in &variant_snakes {
        want.insert(s.as_str());
    }
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names != want {
        return Err(format!(
            "InlineKeyboardButton: contract fields {contract_names:?} != {{text, icon_custom_emoji_id, style}} + kind alternatives {want:?}"
        ));
    }
    let st = &profile.r#struct;
    if st.field_order != ["text", "kind", "icon_custom_emoji_id", "style"] {
        return Err(format!(
            "InlineKeyboardButton: field order {:?} != [text, kind, icon_custom_emoji_id, style]",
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
            return Err("InlineKeyboardButton: fields keys != field_order set".into());
        }
    }
    let kind_f = st
        .fields
        .get("kind")
        .ok_or_else(|| "InlineKeyboardButton: no kind field".to_string())?;
    if kind_f.ty != "InlineKeyboardButtonKind" || kind_f.attrs != ["#[serde(flatten)]"] {
        return Err(
            "InlineKeyboardButton.kind: must be flattened InlineKeyboardButtonKind (wire-critical)"
                .into(),
        );
    }
    for (fname, expect) in [
        ("text", "String"),
        ("icon_custom_emoji_id", "Option<CustomEmojiId>"),
        ("style", "Option<String>"),
    ] {
        if st.fields[fname].ty != expect {
            return Err(format!(
                "InlineKeyboardButton.{fname}: type pinned to {expect}"
            ));
        }
    }
    if !profile
        .kind_enum
        .attrs
        .iter()
        .any(|a| a == "#[serde(rename_all = \"snake_case\")]")
    {
        return Err("InlineKeyboardButtonKind: missing rename_all snake_case".into());
    }
    // Pinned payloads per variant, in exact order.
    let expect_variants: [(&str, &str); 11] = [
        ("Url", "reqwest::Url"),
        ("LoginUrl", "LoginUrl"),
        ("CallbackData", "String"),
        ("WebApp", "WebAppInfo"),
        ("SwitchInlineQuery", "String"),
        ("SwitchInlineQueryCurrentChat", "String"),
        ("SwitchInlineQueryChosenChat", "SwitchInlineQueryChosenChat"),
        ("CopyText", "CopyTextButton"),
        ("CallbackGame", "CallbackGame"),
        ("Pay", "True"),
        ("Disabled", "DisabledButton"),
    ];
    if profile.kind_enum.variants.len() != expect_variants.len() {
        return Err(format!(
            "InlineKeyboardButtonKind: {} variants != pinned {}",
            profile.kind_enum.variants.len(),
            expect_variants.len()
        ));
    }
    for (v, (expect_var, expect_payload)) in profile
        .kind_enum
        .variants
        .iter()
        .zip(expect_variants.iter())
    {
        if v.variant != *expect_var || v.payload != *expect_payload {
            return Err(format!(
                "InlineKeyboardButtonKind variant {}({:?}) != pinned {expect_var}({expect_payload:?})",
                v.variant, v.payload
            ));
        }
    }
    // Contract requiredness/type pins for always-present fields.
    for f in cfields.iter() {
        let expect_required = f.name == "text";
        if f.required != expect_required {
            return Err(format!(
                "InlineKeyboardButton.{}: contract required pinned to {expect_required}",
                f.name
            ));
        }
        if f.name == "text" && !matches!(&f.ty, crate::contract::Ty::Str { .. }) {
            return Err("InlineKeyboardButton.text: contract type must be string".into());
        }
    }
    // Methods pinned sequence.
    let expect_methods: [&str; 13] = [
        "new",
        "url",
        "login",
        "callback",
        "web_app",
        "switch_inline_query",
        "switch_inline_query_current_chat",
        "copy_text_button",
        "callback_game",
        "pay",
        "disabled",
        "style",
        "icon_custom_emoji_id",
    ];
    if profile.method_order.len() != expect_methods.len()
        || profile
            .method_order
            .iter()
            .zip(expect_methods.iter())
            .any(|(a, b)| a != b)
    {
        return Err(format!(
            "InlineKeyboardButton: method order {:?} != pinned sequence",
            profile.method_order
        ));
    }
    Ok(())
}

pub fn generate_ik_button_file(
    contract: &Contract,
    profile: &IkButtonProfile,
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
    out.push_str("pub struct InlineKeyboardButton {\n");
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

    for a in &profile.kind_enum.attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub enum InlineKeyboardButtonKind {\n");
    for (i, v) in profile.kind_enum.variants.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(doc) = &v.doc {
            doc_lines(&mut out, "    ", doc);
        }
        out.push_str(&format!("    {}({}),\n", v.variant, v.payload));
    }
    out.push_str("}\n\n");

    // constructors (fixed scaffolding, captured docs)
    out.push_str("impl InlineKeyboardButton {\n");
    let mdoc = |out: &mut String, key: &str| {
        if let Some(doc) = profile.method_docs.get(key) {
            doc_lines(out, "    ", doc);
        }
    };
    mdoc(&mut out, "new");
    out.push_str("    pub fn new<S>(text: S, kind: InlineKeyboardButtonKind) -> Self\n    where\n        S: Into<String>,\n    {\n        Self { text: text.into(), kind, icon_custom_emoji_id: None, style: None }\n    }\n\n");
    mdoc(&mut out, "url");
    out.push_str("    pub fn url<T>(text: T, url: reqwest::Url) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::Url(url))\n    }\n\n");
    mdoc(&mut out, "login");
    out.push_str("    pub fn login<T>(text: T, url: LoginUrl) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::LoginUrl(url))\n    }\n\n");
    mdoc(&mut out, "callback");
    out.push_str("    pub fn callback<T, C>(text: T, callback_data: C) -> Self\n    where\n        T: Into<String>,\n        C: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::CallbackData(callback_data.into()))\n    }\n\n");
    mdoc(&mut out, "web_app");
    out.push_str("    pub fn web_app<T>(text: T, info: WebAppInfo) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::WebApp(info))\n    }\n\n");
    mdoc(&mut out, "switch_inline_query");
    out.push_str("    pub fn switch_inline_query<T, Q>(text: T, switch_inline_query: Q) -> Self\n    where\n        T: Into<String>,\n        Q: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::SwitchInlineQuery(switch_inline_query.into()))\n    }\n\n");
    mdoc(&mut out, "switch_inline_query_current_chat");
    out.push_str("    pub fn switch_inline_query_current_chat<T, Q>(\n        text: T,\n        switch_inline_query_current_chat: Q,\n    ) -> Self\n    where\n        T: Into<String>,\n        Q: Into<String>,\n    {\n        Self::new(\n            text,\n            InlineKeyboardButtonKind::SwitchInlineQueryCurrentChat(\n                switch_inline_query_current_chat.into(),\n            ),\n        )\n    }\n\n");
    mdoc(&mut out, "copy_text_button");
    out.push_str("    pub fn copy_text_button<T>(text: T, copy_text_button: CopyTextButton) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::CopyText(copy_text_button))\n    }\n\n");
    mdoc(&mut out, "callback_game");
    out.push_str("    pub fn callback_game<T>(text: T, game: CallbackGame) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::CallbackGame(game))\n    }\n\n");
    mdoc(&mut out, "pay");
    out.push_str("    pub fn pay<T>(text: T) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::Pay(True))\n    }\n\n");
    mdoc(&mut out, "disabled");
    out.push_str("    pub fn disabled<T>(text: T) -> Self\n    where\n        T: Into<String>,\n    {\n        Self::new(text, InlineKeyboardButtonKind::Disabled(DisabledButton {}))\n    }\n\n");
    mdoc(&mut out, "style");
    out.push_str("    #[must_use]\n    pub fn style(mut self, style: impl Into<String>) -> Self {\n        self.style = Some(style.into());\n        self\n    }\n\n");
    mdoc(&mut out, "icon_custom_emoji_id");
    out.push_str("    #[must_use]\n    pub fn icon_custom_emoji_id(mut self, id: CustomEmojiId) -> Self {\n        self.icon_custom_emoji_id = Some(id);\n        self\n    }\n}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
