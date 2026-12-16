//! Downstream compile + behavior fixture for the generated
//! teloxide-core tree: exercises public API surface that a
//! downstream consumer would touch, with JSON differential
//! assertions (deserialize -> serialize -> compare wire fields).
//!
//! Preserved source (not built by this repo's workspace/CI — it
//! needs the generated overlay checkout, see docs/p0-ledger.md
//! P5). Executed locally as a scratch crate with
//! `teloxide-core = { path = "<overlay>/crates/teloxide-core" }`
//! and `serde_json = "1"`, nightly-2026-04-01 toolchain,
//! output: `downstream-fixture OK`.

use serde_json::{json, Value};
use teloxide_core::payloads::{SendPhoto, SendPhotoSetters};
use teloxide_core::types::{
    ChatId, InlineKeyboardButton, InlineKeyboardButtonKind, InputFile, Message, MessageEntity,
    MessageId, PassportElementErrorKind, Poll, Recipient, RichText, RichTextObject, TransactionPartner,
};
use teloxide_core::Bot;

fn main() {
    // Bot construction (no network I/O).
    let _bot = Bot::new("123456:ABC-DEF1234ghIkl-zyx57W2v1u123ew11");

    // MessageId newtype serde (wire form {"message_id": n} via Raw).
    let mid: MessageId =
        serde_json::from_value(json!({"message_id": 42})).expect("MessageId de");
    assert_eq!(mid, MessageId(42));
    assert_eq!(
        serde_json::to_value(mid).unwrap(),
        json!({"message_id": 42})
    );

    // Message JSON roundtrip (common fields + text + entities).
    let msg_json = json!({
        "message_id": 42,
        "date": 1700000000,
        "chat": {"id": 100, "type": "private"},
        "text": "hello",
        "entities": [{"type": "bold", "offset": 0, "length": 5}]
    });
    let msg: Message = serde_json::from_value(msg_json).expect("Message de");
    let v: Value = serde_json::to_value(&msg).expect("Message ser");
    assert_eq!(v["message_id"], json!(42));
    assert_eq!(v["date"], json!(1700000000));
    assert_eq!(v["chat"]["id"], json!(100));
    assert_eq!(v["text"], json!("hello"));
    assert_eq!(v["entities"][0]["type"], json!("bold"));
    assert_eq!(v["entities"][0]["length"], json!(5));

    // MessageEntity with unknown `type`: teloxide-frozen behavior
    // collapses to serde(other) Unknown and reserializes as
    // "unknown" (documented upstream loss, pinned on purpose).
    let ent: MessageEntity =
        serde_json::from_value(json!({"type": "future_kind", "offset": 0, "length": 2}))
            .expect("entity de");
    let ev: Value = serde_json::to_value(&ent).expect("entity ser");
    assert_eq!(ev["type"], json!("unknown"), "teloxide Unknown collapse pinned: {ev}");

    // Poll JSON roundtrip (width-pinned counts stay numeric).
    let poll_json = json!({
        "id": "12345",
        "question": "Q?",
        "options": [{"persistent_id": "0", "text": "A", "voter_count": 3}],
        "total_voter_count": 3,
        "is_closed": false,
        "is_anonymous": true,
        "type": "regular",
        "allows_multiple_answers": false,
        "allows_revoting": false,
        "members_only": false
    });
    let poll: Poll = serde_json::from_value(poll_json).expect("Poll de");
    let pv: Value = serde_json::to_value(&poll).expect("Poll ser");
    assert_eq!(pv["total_voter_count"], json!(3));
    assert_eq!(pv["options"][0]["voter_count"], json!(3));

    // PassportElementErrorKind data_field variant via wrapper JSON.
    let pe_json = json!({
        "source": "data",
        "message": "bad data",
        "type": "passport",
        "field_name": "passport",
        "data_hash": "abc123"
    });
    let pe: teloxide_core::types::PassportElementError =
        serde_json::from_value(pe_json).expect("PassportElementError de");
    assert!(matches!(pe.kind, PassportElementErrorKind::DataField(_)));
    let pev: Value = serde_json::to_value(&pe).expect("PassportElementError ser");
    assert_eq!(pev["source"], json!("data"));
    assert_eq!(pev["data_hash"], json!("abc123"));

    // TransactionPartner::Chat JSON roundtrip.
    let tp_json = json!({"type": "chat", "chat": {"id": 5, "type": "group"}});
    let tp: TransactionPartner = serde_json::from_value(tp_json).expect("TransactionPartner de");
    let tv: Value = serde_json::to_value(&tp).expect("TransactionPartner ser");
    assert_eq!(tv["type"], json!("chat"));
    assert_eq!(tv["chat"]["id"], json!(5));

    // InlineKeyboardButton: constructor + JSON roundtrip.
    let btn = InlineKeyboardButton::new(
        "OK",
        InlineKeyboardButtonKind::CallbackData("x1".to_string()),
    );
    let bv: Value = serde_json::to_value(&btn).expect("button ser");
    assert_eq!(bv["text"], json!("OK"));
    assert_eq!(bv["callback_data"], json!("x1"));
    let btn2: InlineKeyboardButton =
        serde_json::from_value(json!({"text": "Go", "url": "https://example.com"}))
            .expect("button de");
    assert_eq!(btn2.text, "Go");

    // RichText bold roundtrip (typed path: Bold wraps RichText::Text(String)).
    let rich_json = json!({"type": "bold", "text": "hi"});
    let rich: RichText = serde_json::from_value(rich_json).expect("RichText de");
    assert!(matches!(rich, RichText::Object(RichTextObject::Bold(_))), "bold must take typed path: {rich:?}");
    let rv: Value = serde_json::to_value(&rich).expect("RichText ser");
    assert_eq!(rv["type"], json!("bold"));
    assert_eq!(rv["text"], json!("hi"));

    // SendPhoto payload with multipart InputFile (construction only;
    // multipart wire encoding is teloxide's serde_multipart, covered
    // by teloxide's own integration tests in the generated tree).
    let photo = InputFile::memory(vec![1u8, 2, 3]).file_name("x.bin");
    let payload = SendPhoto::new(photo).chat_id(Recipient::Id(ChatId(-100)));
    let dbg = format!("{payload:?}");
    assert!(dbg.contains("SendPhoto"), "payload debug: {dbg}");

    println!("downstream-fixture OK");
}
