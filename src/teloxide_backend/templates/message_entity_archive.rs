/// Metadata on an entity whose Bot API type is not recognized.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct UnknownMessageEntityKind {
    tag: String,
    extra: serde_json::Map<String, serde_json::Value>,
}

impl UnknownMessageEntityKind {
    /// The original Telegram type tag.
    #[must_use]
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The flat extension fields, excluding type, offset and length.
    #[must_use]
    pub fn extra(&self) -> &serde_json::Map<String, serde_json::Value> {
        &self.extra
    }
}

thread_local! {
    static STRICT_MESSAGE_ENTITIES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Only call around synchronous request serialization; never across an await.
pub(crate) fn with_strict_message_entities<T>(f: impl FnOnce() -> T) -> T {
    STRICT_MESSAGE_ENTITIES.with(|mode| {
        struct Reset<'a>(&'a std::cell::Cell<bool>, bool);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let _reset = Reset(mode, mode.replace(true));
        f()
    })
}

#[serde_with::skip_serializing_none]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
enum MessageEntityKindWire<
    Label = String,
    Link = reqwest::Url,
    UserPayload = User,
    Emoji = CustomEmojiId,
> {
    Mention,
    Hashtag,
    Cashtag,
    BotCommand,
    Url,
    Email,
    PhoneNumber,
    TonAddress,
    BankCardNumber,
    Bold,
    Blockquote,
    ExpandableBlockquote,
    Italic,
    Underline,
    Strikethrough,
    Spoiler,
    Code,
    Pre { language: Option<Label> },
    TextLink { url: Link },
    TextMention { user: UserPayload },
    CustomEmoji { custom_emoji_id: Emoji },
    DateTime { unix_time: Option<i64>, date_time_format: Option<Label> },
}

type BorrowedEntityWire<'a> =
    MessageEntityKindWire<&'a str, &'a reqwest::Url, &'a User, &'a CustomEmojiId>;

impl MessageEntityKind {
    fn from_wire(wire: MessageEntityKindWire) -> Self {
        match wire {
            MessageEntityKindWire::Mention => Self::Mention,
            MessageEntityKindWire::Hashtag => Self::Hashtag,
            MessageEntityKindWire::Cashtag => Self::Cashtag,
            MessageEntityKindWire::BotCommand => Self::BotCommand,
            MessageEntityKindWire::Url => Self::Url,
            MessageEntityKindWire::Email => Self::Email,
            MessageEntityKindWire::PhoneNumber => Self::PhoneNumber,
            MessageEntityKindWire::TonAddress => Self::TonAddress,
            MessageEntityKindWire::BankCardNumber => Self::BankCardNumber,
            MessageEntityKindWire::Bold => Self::Bold,
            MessageEntityKindWire::Blockquote => Self::Blockquote,
            MessageEntityKindWire::ExpandableBlockquote => Self::ExpandableBlockquote,
            MessageEntityKindWire::Italic => Self::Italic,
            MessageEntityKindWire::Underline => Self::Underline,
            MessageEntityKindWire::Strikethrough => Self::Strikethrough,
            MessageEntityKindWire::Spoiler => Self::Spoiler,
            MessageEntityKindWire::Code => Self::Code,
            MessageEntityKindWire::Pre { language } => Self::Pre { language },
            MessageEntityKindWire::TextLink { url } => Self::TextLink { url },
            MessageEntityKindWire::TextMention { user } => Self::TextMention { user },
            MessageEntityKindWire::CustomEmoji { custom_emoji_id } => {
                Self::CustomEmoji { custom_emoji_id }
            }
            MessageEntityKindWire::DateTime { unix_time, date_time_format } => {
                Self::DateTime { unix_time, date_time_format }
            }
        }
    }

    fn to_wire(&self) -> BorrowedEntityWire<'_> {
        match self {
            MessageEntityKind::Mention => MessageEntityKindWire::Mention,
            MessageEntityKind::Hashtag => MessageEntityKindWire::Hashtag,
            MessageEntityKind::Cashtag => MessageEntityKindWire::Cashtag,
            MessageEntityKind::BotCommand => MessageEntityKindWire::BotCommand,
            MessageEntityKind::Url => MessageEntityKindWire::Url,
            MessageEntityKind::Email => MessageEntityKindWire::Email,
            MessageEntityKind::PhoneNumber => MessageEntityKindWire::PhoneNumber,
            MessageEntityKind::TonAddress => MessageEntityKindWire::TonAddress,
            MessageEntityKind::BankCardNumber => MessageEntityKindWire::BankCardNumber,
            MessageEntityKind::Bold => MessageEntityKindWire::Bold,
            MessageEntityKind::Blockquote => MessageEntityKindWire::Blockquote,
            MessageEntityKind::ExpandableBlockquote => MessageEntityKindWire::ExpandableBlockquote,
            MessageEntityKind::Italic => MessageEntityKindWire::Italic,
            MessageEntityKind::Underline => MessageEntityKindWire::Underline,
            MessageEntityKind::Strikethrough => MessageEntityKindWire::Strikethrough,
            MessageEntityKind::Spoiler => MessageEntityKindWire::Spoiler,
            MessageEntityKind::Code => MessageEntityKindWire::Code,
            MessageEntityKind::Pre { language } => {
                MessageEntityKindWire::Pre { language: language.as_deref() }
            }
            MessageEntityKind::TextLink { url } => MessageEntityKindWire::TextLink { url },
            MessageEntityKind::TextMention { user } => MessageEntityKindWire::TextMention { user },
            MessageEntityKind::CustomEmoji { custom_emoji_id } => {
                MessageEntityKindWire::CustomEmoji { custom_emoji_id }
            }
            MessageEntityKind::DateTime { unix_time, date_time_format } => {
                MessageEntityKindWire::DateTime {
                    unix_time: *unix_time,
                    date_time_format: date_time_format.as_deref(),
                }
            }
            MessageEntityKind::Unknown(_) => unreachable!("known entities only"),
        }
    }
}

impl Serialize for MessageEntityKind {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            MessageEntityKind::Unknown(unknown) => {
                use serde::ser::{Error as _, SerializeMap as _};
                if STRICT_MESSAGE_ENTITIES.with(std::cell::Cell::get) {
                    return Err(S::Error::custom(
                        "cannot send an unrecognized Telegram message entity",
                    ));
                }
                let mut map = serializer.serialize_map(Some(unknown.extra.len() + 1))?;
                map.serialize_entry("type", &unknown.tag)?;
                for (key, value) in &unknown.extra {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
            known => known.to_wire().serialize(serializer),
        }
    }
}

type EntityObject = serde_json::Map<String, serde_json::Value>;

fn read_entity_object<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<EntityObject, D::Error> {
    use super::unique_json_value::{UniqueBinaryJsonValue, UniqueJsonValue};

    let value = if deserializer.is_human_readable() {
        UniqueJsonValue::deserialize(deserializer)?.0
    } else {
        UniqueBinaryJsonValue::deserialize(deserializer)?.0
    };
    match value {
        serde_json::Value::Object(object) => Ok(object),
        _ => Err(serde::de::Error::custom("expected a Telegram entity object")),
    }
}

impl<'de> Deserialize<'de> for MessageEntity {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        // Serde's flatten reader expects identifier keys even for a RON map.
        // Buffer the complete object once, accepting both structure identifiers
        // and string-keyed maps, then keep the range outside the kind payload.
        let mut object = read_entity_object(deserializer)?;
        let mut read_range = |key| {
            let value = object.remove(key).ok_or_else(|| D::Error::missing_field(key))?;
            serde_json::from_value::<usize>(value).map_err(D::Error::custom)
        };
        let offset = read_range("offset")?;
        let length = read_range("length")?;
        let kind = MessageEntityKind::from_entity_object(object)?;
        Ok(Self { kind, offset, length })
    }
}

impl<'de> Deserialize<'de> for MessageEntityKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_entity_object(read_entity_object(deserializer)?)
    }
}

impl MessageEntityKind {
    fn from_entity_object<E: serde::de::Error>(mut object: EntityObject) -> Result<Self, E> {
        let tag = object
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| serde::de::Error::missing_field("type"))?;
        match tag {
            "mention"
            | "hashtag"
            | "cashtag"
            | "bot_command"
            | "url"
            | "email"
            | "phone_number"
            | "ton_address"
            | "bank_card_number"
            | "bold"
            | "blockquote"
            | "expandable_blockquote"
            | "italic"
            | "underline"
            | "strikethrough"
            | "spoiler"
            | "code"
            | "pre"
            | "text_link"
            | "text_mention"
            | "custom_emoji"
            | "date_time" => {
                serde_json::from_value::<MessageEntityKindWire>(serde_json::Value::Object(object))
                    .map(MessageEntityKind::from_wire)
                    .map_err(serde::de::Error::custom)
            }
            _ => {
                let tag = tag.to_owned();
                object.remove("type");
                object.remove("offset");
                object.remove("length");
                Ok(Self::Unknown(UnknownMessageEntityKind { tag, extra: object }))
            }
        }
    }
}
