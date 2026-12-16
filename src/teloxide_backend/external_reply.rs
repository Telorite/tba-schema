// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! `ExternalReplyInfo` generation for the teloxide backend (P3):
//! recognized content fields collapse into an optional flattened
//! kind enum (via the `reply_content!` macro with companion-group
//! semantics), unrecognized fields are retained in
//! `ExternalReplyInfoApiKwargs`, and a hand-written visitor
//! decodes `message_id` typed before buffering. Data comes from
//! `tests/fixtures/teloxide-external-reply-profile.json`
//! (extracted by `research/p3_extract_external_reply.py`);
//! visitor/macro/helper bodies are fixed scaffolding.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::contract::{Contract, ObjectKind};

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ExternalReplyProfile {
    #[serde(default)]
    pub header_uses: Vec<String>,
    #[serde(default)]
    pub header_blank_after: Vec<usize>,
    pub r#struct: StructEntry,
    pub content_entries: Vec<ContentEntry>,
}

#[derive(Debug, Deserialize, Clone, Default)]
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

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ContentEntry {
    pub key: String,
    pub variant: String,
    pub payload: String,
}

pub fn parse_external_reply_profile(text: &str) -> Result<ExternalReplyProfile, String> {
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

fn validate(contract: &Contract, profile: &ExternalReplyProfile) -> Result<(), String> {
    use std::collections::BTreeSet;
    if profile.header_uses.is_empty() {
        return Err("ExternalReplyInfo: header_uses must be non-empty".into());
    }
    {
        let mut prev: Option<usize> = None;
        for &i in &profile.header_blank_after {
            if i >= profile.header_uses.len() || prev.is_some_and(|p| i <= p) {
                return Err(format!(
                    "ExternalReplyInfo: header_blank_after {i} out of range or unsorted"
                ));
            }
            prev = Some(i);
        }
    }
    let st = &profile.r#struct;
    if st.field_order
        != [
            "origin",
            "chat",
            "message_id",
            "link_preview_options",
            "has_media_spoiler",
            "kind",
            "api_kwargs",
        ]
    {
        return Err(format!(
            "ExternalReplyInfo: field order {:?} != pinned shape",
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
            return Err("ExternalReplyInfo: fields keys != field_order set".into());
        }
    }
    for (fname, expect_ty) in [
        ("origin", "MessageOrigin"),
        ("chat", "Option<Chat>"),
        ("message_id", "Option<MessageId>"),
        ("link_preview_options", "Option<LinkPreviewOptions>"),
        ("has_media_spoiler", "bool"),
        ("kind", "Option<ExternalReplyInfoKind>"),
        ("api_kwargs", "ExternalReplyInfoApiKwargs"),
    ] {
        if st.fields[fname].ty != expect_ty {
            return Err(format!(
                "ExternalReplyInfo.{fname}: type pinned to {expect_ty}"
            ));
        }
    }
    // Exact attrs (incl. the test-only schemars companions).
    for (fname, expect_attrs) in [
        (
            "kind",
            [
                "#[serde(flatten)]",
                "#[cfg_attr(test, schemars(schema_with = \"external_reply_content_schema\"))]",
            ]
            .as_slice(),
        ),
        (
            "api_kwargs",
            ["#[serde(flatten)]", "#[cfg_attr(test, schemars(skip))]"].as_slice(),
        ),
    ] {
        if st.fields[fname].attrs != expect_attrs {
            return Err(format!(
                "ExternalReplyInfo.{fname}: attrs pinned exactly to {expect_attrs:?}, got {:?} (wire-critical)",
                st.fields[fname].attrs
            ));
        }
    }
    if !st.fields["message_id"]
        .attrs
        .iter()
        .any(|a| a.contains("option_msg_id_as_int::serialize"))
    {
        return Err("ExternalReplyInfo.message_id: missing msg_id_as_int serialize attr".into());
    }
    // Contract fields == struct fields (minus kind/api_kwargs) + content keys.
    let obj = contract
        .objects
        .iter()
        .find(|o| o.name == "ExternalReplyInfo")
        .ok_or_else(|| "contract has no object ExternalReplyInfo".to_string())?;
    let ObjectKind::Struct(cfields) = &obj.kind else {
        return Err("ExternalReplyInfo is not a struct object in the contract".into());
    };
    super::pin_field_kinds(
        "ExternalReplyInfo",
        cfields,
        &[
            ("origin", "ref:MessageOrigin", true),
            ("chat", "ref:Chat", false),
            ("message_id", "int", false),
            ("link_preview_options", "ref:LinkPreviewOptions", false),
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
            ("has_media_spoiler", "bool:true", false),
            ("checklist", "ref:Checklist", false),
            ("contact", "ref:Contact", false),
            ("dice", "ref:Dice", false),
            ("game", "ref:Game", false),
            ("giveaway", "ref:Giveaway", false),
            ("giveaway_winners", "ref:GiveawayWinners", false),
            ("invoice", "ref:Invoice", false),
            ("location", "ref:Location", false),
            ("poll", "ref:Poll", false),
            ("venue", "ref:Venue", false),
        ],
    )?;
    super::pin_unbounded("ExternalReplyInfo", cfields, &["message_id"])?;
    let mut want: BTreeSet<&str> = [
        "origin",
        "chat",
        "message_id",
        "link_preview_options",
        "has_media_spoiler",
    ]
    .into_iter()
    .collect();
    for e in &profile.content_entries {
        want.insert(e.key.as_str());
    }
    let contract_names: BTreeSet<&str> = cfields.iter().map(|f| f.name.as_str()).collect();
    if contract_names != want {
        return Err(format!(
            "ExternalReplyInfo: contract fields {contract_names:?} != struct+content keys {want:?}"
        ));
    }
    // Content entries: exact ordered (key, variant, payload) list -
    // order is semantic (companion-group precedence in take_from).
    let expect_entries: [(&str, &str, &str); 22] = [
        ("animation", "Animation", "Animation"),
        ("audio", "Audio", "Audio"),
        ("contact", "Contact", "Contact"),
        ("dice", "Dice", "Dice"),
        ("document", "Document", "Document"),
        ("paid_media", "PaidMedia", "PaidMediaInfo"),
        ("game", "Game", "Game"),
        ("venue", "Venue", "Venue"),
        ("location", "Location", "Location"),
        ("photo", "Photo", "Vec<PhotoSize>"),
        ("live_photo", "LivePhoto", "LivePhoto"),
        ("poll", "Poll", "Poll"),
        ("checklist", "Checklist", "Checklist"),
        ("sticker", "Sticker", "Sticker"),
        ("story", "Story", "Story"),
        ("giveaway", "Giveaway", "Giveaway"),
        ("giveaway_winners", "GiveawayWinners", "GiveawayWinners"),
        ("video", "Video", "Video"),
        ("video_note", "VideoNote", "VideoNote"),
        ("voice", "Voice", "Voice"),
        ("invoice", "Invoice", "Invoice"),
        ("widget", "Widget", "Widget"),
    ];
    if profile.content_entries.len() != expect_entries.len() {
        return Err(format!(
            "ExternalReplyInfo: {} content entries != pinned 22",
            profile.content_entries.len()
        ));
    }
    for (got, expect) in profile.content_entries.iter().zip(expect_entries.iter()) {
        if (got.key.as_str(), got.variant.as_str(), got.payload.as_str()) != *expect {
            return Err(format!(
                "ExternalReplyInfo content entry {} => {}({}) != pinned {:?}",
                got.key, got.variant, got.payload, expect
            ));
        }
    }
    Ok(())
}

const API_KWARGS_BLOCK: &str = r#"/// Opaque additional fields preserved as JSON values, not original bytes.
/// They may be metadata or content; the reply has no separate discriminator.
/// Only decoded unrecognized fields are stored here, so they cannot override
/// typed fields when serializing. Debug output reveals only the field count.
#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ExternalReplyInfoApiKwargs(Map<String, Value>);

impl ExternalReplyInfoApiKwargs {
    /// Returns the preserved, read-only top-level fields.
    #[must_use]
    pub fn as_map(&self) -> &Map<String, Value> {
        &self.0
    }
}

impl fmt::Debug for ExternalReplyInfoApiKwargs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExternalReplyInfoApiKwargs")
            .field("field_count", &self.0.len())
            .finish()
    }
}

"#;

const VISITOR_BLOCK: &str = r#"impl<'de> Deserialize<'de> for ExternalReplyInfo {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ReplyMap;

        impl<'de> de::Visitor<'de> for ReplyMap {
            type Value = ExternalReplyInfo;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an external reply object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: de::MapAccess<'de>,
            {
                let mut seen = std::collections::HashSet::new();
                let mut fields = Map::new();
                // The typed identifier is decoded before any `Value` buffering:
                // an object shaped like serde_json's arbitrary-precision number
                // marker must stay an object here and be rejected by `i32`.
                let mut message_id = None;

                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(de::Error::custom("duplicate decoded JSON object key"));
                    }
                    if key == "message_id" {
                        message_id = map.next_value::<Option<i32>>()?.map(MessageId);
                    } else {
                        let UniqueJsonValue(value) = map.next_value::<UniqueJsonValue>()?;
                        fields.insert(key, value);
                    }
                }

                let origin = take::<_, A::Error>(&mut fields, "origin")?
                    .ok_or_else(|| de::Error::missing_field("origin"))?;
                let chat = take(&mut fields, "chat")?.flatten();
                let link_preview_options = take(&mut fields, "link_preview_options")?.flatten();
                let has_media_spoiler = take(&mut fields, "has_media_spoiler")?.unwrap_or_default();
                check_reply_companions::<A::Error>(&fields)?;
                let kind = ExternalReplyInfoKind::take_from(&mut fields)?;

                Ok(ExternalReplyInfo {
                    origin,
                    chat,
                    message_id,
                    link_preview_options,
                    has_media_spoiler,
                    kind,
                    api_kwargs: ExternalReplyInfoApiKwargs(fields),
                })
            }
        }

        deserializer.deserialize_map(ReplyMap)
    }
}

fn take<T, E>(fields: &mut Map<String, Value>, key: &'static str) -> Result<Option<T>, E>
where
    T: de::DeserializeOwned,
    E: de::Error,
{
    fields
        .remove(key)
        .map(|value| {
            serde_json::from_value(value)
                .map_err(|error| E::custom(format_args!("external reply {key}: {error}")))
        })
        .transpose()
}

"#;

const MACRO_BLOCK: &str = r#"macro_rules! reply_content {
    ($($key:literal => $variant:ident($payload:ty)),* $(,)?) => {
        /// Recognized content of a message referred to by an external reply.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(test, derive(schemars::JsonSchema))]
        #[allow(clippy::large_enum_variant)]
        pub enum ExternalReplyInfoKind {
            $(#[serde(rename = $key)] $variant($payload)),*
        }

        impl ExternalReplyInfoKind {
            fn take_from<E>(fields: &mut Map<String, Value>) -> Result<Option<Self>, E>
            where
                E: de::Error,
            {
                let mut selected = None;
                $(
                    if let Some(value) = take(fields, $key)? {
                        match &selected {
                            None => selected = Some((Self::$variant(value), $key)),
                            // Preserve precedence for historical dual keys; both
                            // payloads must decode, regardless of map key order.
                            Some((_, first)) if reply_content_group(first) == reply_content_group($key) => {}
                            Some((_, first)) => return Err(E::custom(format_args!(
                                "conflicting external reply content fields `{first}` and `{}`", $key
                            ))),
                        }
                    }
                )*
                Ok(selected.map(|(kind, _)| kind))
            }
        }

        // An optional flattened enum's derived schema still requires one
        // alternative. Model optional content and the two companion groups
        // explicitly, using the same keys and payload types as the decoder.
        #[cfg(test)]
        fn external_reply_content_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
            use serde_json::json;

            let mut groups = std::collections::BTreeMap::<_, Map<String, Value>>::new();
            $(
                groups.entry(reply_content_group($key)).or_default()
                    .insert($key.to_owned(), json!(generator.subschema_for::<$payload>()));
            )*

            let mut presence = Vec::new();
            let mut alternatives = Vec::new();
            for properties in groups.into_values() {
                let key_present: Vec<_> =
                    properties.keys().map(|key| json!({"required": [key]})).collect();
                let present = json!({"anyOf": key_present});
                alternatives.push(json!({
                    "type": "object",
                    "properties": properties,
                    "allOf": [present],
                }));
                presence.push(present);
            }
            let empty = json!({"not": {"anyOf": presence}});
            alternatives.push(json!({"type": "object", "allOf": [empty]}));
            presence.push(empty);
            // Count present groups independently of payload validity; a valid
            // branch must not mask a malformed key from another branch.
            schemars::json_schema!({
                "oneOf": alternatives,
                "allOf": [{
                    "description": "At most one content group. Companion fields must represent the same data.",
                    "oneOf": presence,
                }],
            })
        }
    };
}

"#;

const HELPERS_BLOCK: &str = r#"// These are compatibility groups, not wire names: the first field in each
// group is the canonical one when both fields are present.
fn reply_content_group(key: &str) -> &str {
    match key {
        "document" => "animation",
        "location" => "venue",
        _ => key,
    }
}

// These three fields are f64 in Location. Compare them in the same domain as
// the decoder (e.g. 1 and 1.0), without relaxing equality of unknown fields.
fn same_reply_location(left: &Value, right: &Value) -> bool {
    left.as_object().zip(right.as_object()).is_some_and(|(left, right)| {
        left.len() == right.len()
            && left.iter().all(|(key, value)| {
                right.get(key).is_some_and(|other| {
                    value == other
                        || (matches!(
                            key.as_str(),
                            "latitude" | "longitude" | "horizontal_accuracy"
                        ) && value.as_f64().zip(other.as_f64()).is_some_and(|(a, b)| a == b))
                })
            })
    })
}

// The ordinary Message writer renders each alias from the same source
// object. The external-reply writer does not emit aliases. Accept consistent
// historical pairs without silently discarding data from a different object.
fn check_reply_companions<E>(fields: &Map<String, Value>) -> Result<(), E>
where
    E: de::Error,
{
    if let (Some(venue), Some(location)) = (fields.get("venue"), fields.get("location")) {
        if !venue.get("location").is_some_and(|nested| same_reply_location(nested, location)) {
            return Err(E::custom("external reply venue and location disagree"));
        }
    }

    if let (Some(animation), Some(document)) = (fields.get("animation"), fields.get("document")) {
        let same_common_properties =
            animation.as_object().zip(document.as_object()).is_some_and(|(animation, document)| {
                let is_common = |key: &str| !matches!(key, "duration" | "width" | "height");
                animation
                    .iter()
                    .filter(|(key, _)| is_common(key))
                    .all(|(key, value)| document.get(key) == Some(value))
                    && document.keys().all(|key| is_common(key) && animation.contains_key(key))
            });
        if !same_common_properties {
            return Err(E::custom("external reply animation and document disagree"));
        }
    }

    Ok(())
}

// The pinned external-reply writer emits venue OR location, animation OR
// document. Accept these two historical companion pairs with the more
// specific object taking precedence, not arbitrary conflicting content.
"#;

pub fn generate_external_reply_file(
    contract: &Contract,
    profile: &ExternalReplyProfile,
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
    for a in &st.struct_attrs {
        out.push_str(&format!("{a}\n"));
    }
    out.push_str("pub struct ExternalReplyInfo {\n");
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

    out.push_str(API_KWARGS_BLOCK);
    out.push_str(VISITOR_BLOCK);
    out.push_str(MACRO_BLOCK);
    out.push_str(HELPERS_BLOCK);
    out.push_str("reply_content! {\n");
    for e in &profile.content_entries {
        out.push_str(&format!(
            "    {:?} => {}({}),\n",
            e.key, e.variant, e.payload
        ));
    }
    out.push_str("}\n");

    Ok(super::reformat(out, rustfmt, rustfmt_toml))
}
