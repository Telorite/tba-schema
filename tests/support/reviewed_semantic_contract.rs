// Reviewed 10.5 facts used for current semantic-pin assertions only.
// Keep the historical checkout fixture and its provenance untouched.
pub fn reviewed_semantic_contract(text: &str) -> String {
    use serde_json::{json, Value};
    let mut ir: Value = serde_json::from_str(text).expect("archived Bot API IR parses");
    for (owners, fields, owner, name, key, value) in [
        (
            "methods",
            "args",
            "sendPoll",
            "type",
            "default",
            json!("regular"),
        ),
        (
            "methods",
            "args",
            "createNewStickerSet",
            "sticker_type",
            "default",
            json!("regular"),
        ),
        (
            "methods",
            "args",
            "createNewStickerSet",
            "sticker_type",
            "one_of",
            json!(["regular", "mask", "custom_emoji"]),
        ),
        (
            "objects",
            "fields",
            "InaccessibleMessage",
            "date",
            "one_of",
            json!([0]),
        ),
        (
            "objects",
            "fields",
            "RichBlockListItem",
            "type",
            "one_of",
            json!(["a", "A", "i", "I", "1"]),
        ),
        (
            "objects",
            "fields",
            "InputRichBlockListItem",
            "type",
            "one_of",
            json!(["a", "A", "i", "I", "1"]),
        ),
    ] {
        let obj = ir[owners]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|obj| obj["name"] == owner)
            .expect("fixture owner");
        let field = obj[fields]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|field| field["name"] == name)
            .expect("fixture field");
        field["type"][key] = value;
    }
    ir.to_string()
}
