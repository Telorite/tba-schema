#[derive(Deserialize)]
struct InputPollOptionDeserializer {
    text: String,

    #[serde(default, deserialize_with = "optional_formatting")]
    text_parse_mode: Option<ParseMode>,

    #[serde(default, deserialize_with = "optional_formatting")]
    text_entities: Option<Vec<MessageEntity>>,

    #[serde(default, deserialize_with = "reject_media")]
    media: (),

    // Keep the existing flattened-map reader, including unquoted RON keys.
    // Unknown fields are still ignored, rather than borrowed for formatting.
    #[serde(flatten)]
    _remaining: IgnoredFields,
}

#[derive(Deserialize)]
struct IgnoredFields {}

// Friendly formats may encode a non-null value directly (e.g. RON arrays),
// not as an explicit Some(...). Buffer the value as before, but never let a
// known field's parse failure disappear into a flattened Option.
fn optional_formatting<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: de::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Optional<T> {
        Value(Option<T>),
    }

    let Optional::Value(value) = Optional::deserialize(deserializer)?;
    Ok(value)
}

// REJECT_MEDIA_FROM_PROFILE
impl<'de> Deserialize<'de> for InputPollOption {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        let InputPollOptionDeserializer { text, text_parse_mode, text_entities, media: (), .. } =
            InputPollOptionDeserializer::deserialize(deserializer)?;
        let formatting = match (text_parse_mode, text_entities) {
            (Some(_), Some(_)) => {
                return Err(de::Error::custom(
                    "text_parse_mode and text_entities are mutually exclusive",
                ));
            }
            (Some(mode), None) => Some(InputPollOptionFormatting::TextParseMode(mode)),
            (None, Some(entities)) => Some(InputPollOptionFormatting::TextEntities(entities)),
            (None, None) => None,
        };

        Ok(Self { text, formatting, media: None })
    }
}
