//! Independent semantic regressions for IR facts that the sentence
//! enrichment used to lose or invent. Expected values are hand-written
//! from the frozen Bot API 10.5 HTML text, never derived from the
//! parser under test. Each test doc is a minimized slice of the real
//! pages (same table shapes).

use tba_parser::semantics::{field_rules, literal, FieldRule, Literal};
use tba_parser::{get, ObjectData, Parsed, Type};

fn doc_with_method_arg(arg_desc: &str, arg_type: &str) -> String {
    format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#poststory">postStory</a></h4>
<p>Posts a story. Returns <em>True</em> on success.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Required</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>{arg_type}</td><td>Yes</td><td>{arg_desc}</td></tr></tbody></table>"##
    )
}

fn doc_with_object_field(field_desc: &str, field_type: &str) -> String {
    format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>{field_type}</td><td>{field_desc}</td></tr></tbody></table>"##
    )
}

fn arg_kind(parsed: &Parsed) -> Type {
    let method = &parsed.methods[0];
    let tba_parser::MethodArgs::Yes(args) = &method.args else {
        panic!("expected arguments");
    };
    args[0].kind.clone()
}

fn field_of(parsed: &Parsed) -> (String, Vec<tba_parser::Field>) {
    let object = &parsed.objects[0];
    let ObjectData::Fields(fields) = &object.data else {
        panic!("expected fields object");
    };
    (object.name.clone(), fields.clone())
}

#[test]
fn active_period_arithmetic_enum_is_exact() {
    // Frozen HTML: "must be one of 6 * 3600, 12 * 3600, 86400, or 2 * 86400"
    let html = doc_with_method_arg(
        "Period after which the story is moved to the archive, in seconds; must be one of 6 * 3600, 12 * 3600, 86400, or 2 * 86400",
        "Integer",
    );
    let parsed = get(&html).unwrap();
    assert_eq!(
        arg_kind(&parsed),
        Type::Integer { default: None, min: None, max: None, one_of: vec![21600, 43200, 86400, 172800] }
    );
}

#[test]
fn denominator_zero_is_sentinel_not_default() {
    let html = doc_with_method_arg(
        "Denominator of the share. Must be one of 1, 10, 100, or 1000. Pass 0 to stop receiving chosen inline results.",
        "Integer",
    );
    let parsed = get(&html).unwrap();
    let Type::Integer { default, one_of, .. } = arg_kind(&parsed) else {
        panic!("expected integer");
    };
    assert_eq!(default, None, "0 is a sentinel value, never a default");
    assert!(one_of.contains(&0), "sentinel 0 must be accepted: {:?}", one_of);
    assert_eq!([one_of[0], one_of[1], one_of[2], one_of[3]], [1, 10, 100, 1000]);
    assert_eq!(one_of.len(), 5, "exactly the four enum values plus sentinel 0: {one_of:?}");
}

#[test]
fn sticker_type_enum_and_default_regular() {
    let html = doc_with_method_arg(
        "Type of stickers in the set, pass “regular”, “mask”, or “custom_emoji”. By default, a regular sticker set is created.",
        "String",
    );
    let parsed = get(&html).unwrap();
    let Type::String { default, one_of, .. } = arg_kind(&parsed) else {
        panic!("expected string");
    };
    assert_eq!(default.as_deref(), Some("regular"));
    assert_eq!(one_of, vec!["regular".to_string(), "mask".to_string(), "custom_emoji".to_string()]);
}

#[test]
fn codec_examples_do_not_form_closed_enum() {
    let html = doc_with_object_field(
        "Codec that was used to encode the video, for example, “h264”, “h265”, or “av01”",
        "String",
    );
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("expected string") };
    assert!(one_of.is_empty(), "examples must not become a closed enum: {:?}", one_of);
}

#[test]
fn quoted_numeric_list_label_is_kept() {
    let html = doc_with_object_field(
        "Optional. For ordered lists, the type of the item label; must be one of “a” for lowercase letters, “A” for uppercase letters, “i” for lowercase Roman numerals, “I” for uppercase Roman numerals, or “1” for decimal numbers",
        "String",
    );
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("expected string") };
    assert_eq!(one_of, &vec!["a", "A", "i", "I", "1"]);
}

#[test]
fn username_suffix_is_not_a_string_enum() {
    let html = doc_with_object_field(
        "Optional. Suggested username for the bot. The username must end with “bot”. If the user has Telegram Premium, then the username can also end with “agent”, “ai”, “app”, or “game”",
        "String",
    );
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("expected string") };
    assert!(one_of.is_empty(), "suffixes are not whole-string enum values: {:?}", one_of);
}

#[test]
fn discriminator_type_is_const_not_default() {
    let html = doc_with_object_field("Type of the message origin, always “user”", "String");
    let parsed = get(&html).unwrap();
    let (name, fields) = field_of(&parsed);
    let Type::String { default, one_of, .. } = &fields[0].kind else { panic!("expected string") };
    assert_eq!(*default, None, "const discriminator must not become a default");
    assert_eq!(one_of, &vec!["user".to_string()]);
    assert_eq!(literal(&name, &fields[0]), Some(Literal::String("user".to_string())));
}

#[test]
fn cached_and_uncached_type_consts_both_survive() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#a">InlineQueryResultCachedPhoto</a></h4>
<p>A cached photo.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>String</td><td>Type of the result, must be photo</td></tr></tbody></table>
<h4><a href="#b">InlineQueryResultPhoto</a></h4>
<p>A photo.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>String</td><td>Type of the result, must be photo</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    assert_eq!(parsed.objects.len(), 2, "both cached and uncached objects must remain");
    for object in &parsed.objects {
        let ObjectData::Fields(fields) = &object.data else { panic!("expected fields") };
        assert_eq!(
            literal(&object.name, &fields[0]),
            Some(Literal::String("photo".to_string())),
            "{}",
            object.name
        );
    }
}

#[test]
fn rich_text_keeps_string_array_and_object_branches() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#richtext">RichText</a></h4>
<p>This object represents a rich formatted text. Currently, it can be either a String for plain text, an Array of RichText, or any of the following types:</p>
<ul>
<li><a href="#richtextbold">RichTextBold</a></li>
<li><a href="#richtextcode">RichTextCode</a></li>
</ul>"##;
    let parsed = get(html).unwrap();
    let ObjectData::Elements(items) = &parsed.objects[0].data else {
        panic!("expected elements");
    };
    assert_eq!(
        *items,
        vec![
            Type::String { default: None, min_len: None, max_len: None, one_of: vec![], const_value: None },
            Type::Array(Box::new(Type::Object("RichText".to_string()))),
            Type::Object("RichTextBold".to_string()),
            Type::Object("RichTextCode".to_string()),
        ]
    );
}

#[test]
fn keyboard_button_string_alternative_is_recorded() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#keyboardbutton">KeyboardButton</a></h4>
<p>This object represents one button of the reply keyboard. For simple text buttons, String can be used instead of this object to specify the button text.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>text</td><td>String</td><td>Text of the button.</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    assert!(tba_parser::semantics::string_alternative(&parsed.objects[0]));
    let plain = doc_with_object_field("A plain object.", "String");
    let parsed_plain = get(&plain).unwrap();
    assert!(!tba_parser::semantics::string_alternative(&parsed_plain.objects[0]));
}

#[test]
fn metamorphic_strictly_increasing_wordings_match() {
    for wording in ["strictly increasing", "strictly increased"] {
        let desc = format!(
            "A JSON-serialized list of identifiers. The identifiers must be specified in a {wording} order."
        );
        let rules = field_rules(
            &Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] })),
            &desc,
        );
        assert!(
            rules.contains(&FieldRule::StrictlyIncreasing),
            "{wording}: {rules:?}"
        );
    }
}

#[test]
fn metamorphic_same_token_different_meaning() {
    // always “x” -> const; defaults to “x” -> default; for example “x” -> neither
    let cases: [(&str, Option<&str>, Vec<&str>); 3] = [
        ("Type of the thing, always “x”", None, vec!["x"]),
        ("Optional. Value. Defaults to “x”.", Some("x"), vec![]),
        ("Value, for example, “x”", None, vec![]),
    ];
    for (desc, expected_default, expected_one_of) in cases {
        let html = doc_with_object_field(desc, "String");
        let parsed = get(&html).unwrap();
        let (_, fields) = field_of(&parsed);
        let Type::String { default, one_of, .. } = &fields[0].kind else { panic!("expected string") };
        assert_eq!(default.as_deref(), expected_default, "{desc}");
        assert_eq!(one_of, &expected_one_of.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{desc}");
    }
}


#[test]
fn const_enum_overflow_is_invalid_not_fallback() {
    let html = doc_with_method_arg(
        "Period; must be one of 9223372036854775807 * 2, or 7.",
        "Integer",
    );
    let err = get(&html).unwrap_err().to_string();
    assert!(err.contains("9223372036854775807 * 2"), "diagnostic names the item: {err}");
}

#[test]
fn enum_before_example_clause_survives() {
    let html = doc_with_object_field(
        "Must be one of “a”, “b”, or “c”; for example, “a” is used for text.",
        "String",
    );
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("expected string") };
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string(), "c".to_string()]);
}

#[test]
fn strictly_increased_requires_array_and_requirement_modality() {
    let array_ty =
        Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    for desc in [
        "Values need not be strictly increased.",
        "Values were previously strictly increased.",
        "The counter is strictly increased after each call.",
    ] {
        let rules = field_rules(&array_ty, desc);
        assert!(
            !rules.contains(&FieldRule::StrictlyIncreasing),
            "{desc}: {rules:?}"
        );
    }
    let scalar_rules = field_rules(
        &Type::Integer { default: None, min: None, max: None, one_of: vec![] },
        "The identifiers must be specified in a strictly increasing order.",
    );
    assert!(!scalar_rules.contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn enum_window_at_sentence_start_does_not_panic_and_keeps_enum() {
    // Regression: offset -4 with match at position 0 underflowed usize.
    // The fix must preserve the enumeration, not merely avoid panic.
    let html = doc_with_object_field("“regular” or “quiz”", "String");
    let parsed = get(&html).expect("must not panic");
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, const_value, .. } = &fields[0].kind else {
        panic!("expected string")
    };
    assert_eq!(one_of, &vec!["regular".to_string(), "quiz".to_string()]);
    assert_eq!(*const_value, None);
}

#[test]
fn must_be_or_is_enumeration_not_constant() {
    let html = doc_with_object_field("The value must be “a” or “b”.", "String");
    let parsed = get(&html).unwrap();
    let (name, fields) = field_of(&parsed);
    let Type::String { default, one_of, const_value, .. } = &fields[0].kind else {
        panic!("expected string")
    };
    assert_eq!(*const_value, None, "must be or-form is an enum, not a const");
    assert_eq!(*default, None);
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string()]);
    assert_eq!(literal(&name, &fields[0]), None);
}

#[test]
fn plus_arithmetic_overflow_is_invalid_not_fallback() {
    let html = doc_with_method_arg("Period; must be one of 1 + 2, or 7.", "Integer");
    assert!(get(&html).is_err(), "unsupported arithmetic must be diagnosed");
}

#[test]
fn strictly_increased_modality_is_clause_local() {
    let array_ty =
        Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    // must in one sentence, increased in another: no requirement.
    let desc = "The array must contain two elements. Values were previously strictly increased.";
    assert!(!field_rules(&array_ty, desc).contains(&FieldRule::StrictlyIncreasing));
    // Real requirement survives unrelated negation in another sentence.
    let desc2 =
        "Values must be specified in a strictly increasing order. The array need not contain ten elements.";
    assert!(field_rules(&array_ty, desc2).contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn keyboard_button_string_alternative_reaches_summary_export() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#keyboardbutton">KeyboardButton</a></h4>
<p>This object represents one button. For simple text buttons, String can be used instead of this object to specify the button text.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>text</td><td>String</td><td>Text of the button.</td></tr></tbody></table>"##;
    struct TempGuard(std::path::PathBuf);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/test-tmp/kb-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = TempGuard(dir.clone());
    let html_path = dir.join("kb.html");
    let out_path = dir.join("kb-summary.json");
    std::fs::write(&html_path, html).unwrap();
    let bin = env!("CARGO_BIN_EXE_tba-parser");
    let status = std::process::Command::new(bin)
        .arg(&html_path)
        .arg(&out_path)
        .status()
        .unwrap();
    assert!(status.success());
    let summary: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    let kb = summary["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "KeyboardButton")
        .expect("KeyboardButton in summary");
    assert_eq!(kb["string_alternative"], serde_json::Value::Bool(true));
}
