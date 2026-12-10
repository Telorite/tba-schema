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
    let parsed = get(&html).expect("invalid item must diagnose, not abort the parse");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-numeric-enum"
            && d.message.contains("9223372036854775807 * 2")),
        "diagnostic names the item: {:?}",
        parsed.diagnostics
    );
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
    let html = doc_with_method_arg(
        "Period; must be one of 9223372036854775807 + 1, or 7.",
        "Integer",
    );
    let parsed = get(&html).expect("overflowing sum must diagnose, not abort the parse");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-numeric-enum"),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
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

#[test]
fn conflicting_must_be_consts_are_diagnosed() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>String</td><td>The type must be “a”.
The type must be “b”.</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    let Type::String { const_value, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(*const_value, None, "conflicting consts must not silently pick first");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "conflicting-const"),
        "{:?}",
        parsed.diagnostics
    );
}

// ---- Invariant re-review round (counterexamples executed live) ----

fn field_kind(desc: &str, ty: &str) -> Type {
    let html = doc_with_object_field(desc, ty);
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    fields[0].kind.clone()
}

#[test]
fn minmax_between_form_and_negative_and_invalid() {
    let k = field_kind("Values between 1 and 100.", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(1), Some(100)));

    let k = field_kind("Values between -5 and 5.", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(-5), Some(5)));

    // Unparsable bounds diagnose instead of aborting the parse.
    let html = doc_with_object_field("Values between x-y characters.", "String");
    let parsed = get(&html).expect("x-y must not abort parse");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-minmax"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn code_strong_link_enum_items_are_harvested() {
    let k = field_kind(
        "Must be one of <code>a</code>, <code>b</code>, or <code>c</code>.",
        "String",
    );
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Can be <code>a</code> or <code>b</code>.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);

    let k = field_kind("Must be one of “a”, <code>b</code>, or “c”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);
}

#[test]
fn must_be_plain_word_predicates_and_scope_forms() {
    let k = field_kind("Type must be unique.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value, None, "predicate must not become const");

    let k = field_kind("Source must be valid.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value, None);

    let k = field_kind("Type of the result, must be photo for all media.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("photo"));

    let k = field_kind("Mode, must be <code>auto</code>.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("auto"));
}

#[test]
fn negation_scopes_per_fact_window() {
    let k = field_kind(
        "It need not be one of “a”, “b”, but must be one of “c” or “d”.",
        "String",
    );
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["c", "d"]);

    let k = field_kind("Type is not always “a”, but always “b”.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("b"));

    let k = field_kind("Defaults to “a” and never changes.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("a"));

    let k = field_kind(
        "Must be one of “a” or “b” and need not be specified.",
        "String",
    );
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);
}

#[test]
fn default_copula_and_multiword_forms() {
    let k = field_kind("By default, the mode is auto.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("auto"));

    let k = field_kind("Defaults to high quality.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("high quality"));
}

#[test]
fn enum_prose_triggers_do_not_harvest() {
    let k = field_kind("Either way, the “core” mode uses “x”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert!(one_of.is_empty(), "either-way prose: {one_of:?}");

    let k = field_kind("This is one of the “core” values, namely “x”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert!(one_of.is_empty(), "one-of-the prose: {one_of:?}");

    let k = field_kind("Uses “dashboard” “a” or “b”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);
}

#[test]
fn facts_reach_or_array_branches_and_float_diagnoses() {
    let k = field_kind("Defaults to “x”.", "String or Integer");
    let Type::Or(branches) = &k else { panic!("or: {k:?}") };
    assert!(
        branches.iter().any(|b| matches!(b, Type::String { default: Some(d), .. } if d == "x")),
        "string branch carries default: {branches:?}"
    );

    let k = field_kind("Values between 1-100.", "Array of Integer");
    let Type::Array(inner) = &k else { panic!("array: {k:?}") };
    let Type::Integer { min, max, .. } = **inner else { panic!("inner integer") };
    assert_eq!((min, max), (Some(1), Some(100)));

    let html = doc_with_object_field("Defaults to 1.5.", "Float");
    let parsed = get(&html).expect("float facts must not abort");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "facts-on-unsupported-type"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn field_rules_locality_and_type_gates() {
    let ty_str = Type::String { default: None, min_len: None, max_len: None, one_of: vec![], const_value: None };
    let rules = field_rules(&ty_str, "It is not required unless the message is sent as an ephemeral reply to a callback query.");
    assert!(!rules.contains(&FieldRule::RequiredUnlessEphemeralReply), "{rules:?}");

    let rules = field_rules(&ty_str, "It is not required if message_id is not specified.");
    assert!(rules.is_empty(), "{rules:?}");

    let rules = field_rules(&ty_str, "Required if the message goes elsewhere. Sent to a direct messages chat sometimes.");
    assert!(rules.is_empty(), "cross-sentence must not combine: {rules:?}");

    let rules = field_rules(&ty_str, "Do not use multipart/form-data with attach:// here.");
    assert!(!rules.contains(&FieldRule::MultipartReference), "{rules:?}");

    let or_ty = Type::Or(vec![ty_str.clone(), Type::Integer { default: None, min: None, max: None, one_of: vec![] }]);
    let rules = field_rules(&or_ty, "Use attach:// only in multipart/form-data requests.");
    assert!(rules.contains(&FieldRule::MultipartReference), "{rules:?}");
}

#[test]
fn example_before_enum_in_same_clause_keeps_enum() {
    let k = field_kind("For example “z”, must be one of “a” or “b”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);
}

#[test]
fn same_clause_conflicts_are_diagnosed() {
    let html = doc_with_object_field("Type, always “a”, always “b”.", "String");
    let parsed = get(&html).unwrap();
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "conflicting-const"),
        "{:?}",
        parsed.diagnostics
    );

    let html = doc_with_object_field("Defaults to “a”, defaults to “b”.", "String");
    let parsed = get(&html).unwrap();
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "conflicting-default"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn unquoted_enums_are_harvested() {
    let k = field_kind("Must be one of a, b, or c.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Can be 1, 2, or 3.", "Integer");
    let Type::Integer { one_of, .. } = k else { panic!("integer") };
    assert_eq!(one_of, vec![1, 2, 3]);
}

#[test]
fn absolute_href_heading_is_diagnostic_not_panic() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="https://example.com/thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>String</td><td>Level.</td></tr></tbody></table>"##;
    let parsed = get(html).expect("absolute href must diagnose, not abort the parse");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-docs-link"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn deep_nesting_does_not_overflow_stack() {
    let deep = "<div>".repeat(2000) + "x" + &"</div>".repeat(2000);
    let html = format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>{deep}<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>String</td><td>Level.</td></tr></tbody></table>"##
    );
    let _ = get(&html); // must return (Ok or Err), never abort the process
}

#[test]
fn li_inside_quoted_enum_value_does_not_split_quote() {
    let html = doc_with_object_field("Must be one of “a <li>b” or “c”.</li>", "String");
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(one_of, &vec!["a b".to_string(), "c".to_string()]);
}

#[test]
fn ul_list_items_are_visible_to_enum_harvest() {
    let html = doc_with_object_field(
        "Must be one of <ul><li>“a”</li><li>“b”</li></ul> or “c”.",
        "String",
    );
    let parsed = get(&html).unwrap();
    let (_, fields) = field_of(&parsed);
    let Type::String { one_of, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string(), "c".to_string()]);
}

#[test]
fn richtext_alternatives_position_based_case_insensitive() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#richtext">RichText</a></h4>
<p>either String for plain text, an Array of RichText, or any of the following types:</p>
<ul><li>Foo</li><li>Bar</li></ul>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>String</td><td>Level.</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    let ObjectData::Elements(items) = &parsed.objects[0].data else { panic!("elements") };
    assert_eq!(items.len(), 4, "{items:?}");
    assert!(matches!(items[0], Type::String { .. }), "{items:?}");
    assert!(matches!(items[1], Type::Array(_)), "{items:?}");

    // Reversed prose order is preserved (Array first).
    let html2 = html.replace(
        "either String for plain text, an Array of RichText, or any of the following types:",
        "an Array of RichText, or either a String, or any of the following types:",
    );
    let parsed = get(&html2).unwrap();
    let ObjectData::Elements(items) = &parsed.objects[0].data else { panic!("elements") };
    assert!(matches!(items[0], Type::Array(_)), "prose order kept: {items:?}");
    assert!(matches!(items[1], Type::String { .. }), "{items:?}");
}

#[test]
fn richtext_sniff_requires_following_types_marker() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>either a String may be used elsewhere, an Array of Thing too.</p>
<ul><li>Foo</li><li>Bar</li></ul>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>String</td><td>Level.</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    let ObjectData::Elements(items) = &parsed.objects[0].data else { panic!("elements") };
    assert_eq!(items.len(), 2, "unrelated prose must not be sniffed: {items:?}");
}

// ---- Invariant re-review round 2 ----

#[test]
fn invalid_const_enum_keeps_minmax_and_diagnoses_mixed_items() {
    let k = field_kind(
        "Values between 1 and 100. Must be one of 9223372036854775807 + 1, or 7.",
        "Integer",
    );
    let Type::Integer { min, max, one_of, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(1), Some(100)));
    assert!(one_of.is_empty());

    let html = doc_with_object_field("Must be one of x, or 7.", "Integer");
    let parsed = get(&html).unwrap();
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-numeric-enum"),
        "{:?}",
        parsed.diagnostics
    );

    let html = doc_with_object_field("Must be one of 9223372036854775807 + 1, or 7.", "Integer or Integer");
    let parsed = get(&html).unwrap();
    assert_eq!(
        parsed.diagnostics.iter().filter(|d| d.kind == "invalid-numeric-enum").count(),
        1,
        "deduped across Or branches: {:?}",
        parsed.diagnostics
    );
}

#[test]
fn minmax_type_aware_bounds_and_reversed_diag() {
    let html = doc_with_object_field("Values between -5 and 5.", "String");
    let parsed = get(&html).unwrap();
    assert!(parsed.diagnostics.iter().any(|d| d.kind == "invalid-minmax"), "{:?}", parsed.diagnostics);

    let html = doc_with_object_field("Values between 100 and 1.", "Integer");
    let parsed = get(&html).unwrap();
    assert!(parsed.diagnostics.iter().any(|d| d.kind == "invalid-minmax"), "{:?}", parsed.diagnostics);
}

#[test]
fn must_be_predicates_case_insensitive_and_always_plain_forms() {
    for desc in ["Type must be Unique.", "Type must be Valid.", "Type must be provided.", "Type must be greater.", "Type must be the as before."] {
        let k = field_kind(desc, "String");
        let Type::String { const_value, .. } = k else { panic!("string") };
        assert_eq!(const_value, None, "{desc}");
    }
    let k = field_kind("Type must always be auto.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("auto"));
    let k = field_kind("Type is always auto.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("auto"));
    let k = field_kind("It must be auto.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("auto"));
}

#[test]
fn negation_with_adverbs_and_contrast_boundary() {
    let k = field_kind("Must be one of “a” or “b”, but need not be one of “c” or “d”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);

    for desc in [
        "It need not ever be one of “a” or “b”.",
        "It is not explicitly one of “a” or “b”.",
        "It isn't one of “a” or “b”.",
    ] {
        let k = field_kind(desc, "String");
        let Type::String { one_of, .. } = k else { panic!("string") };
        assert!(one_of.is_empty(), "{desc}: {one_of:?}");
    }
}

#[test]
fn default_copula_variants() {
    let k = field_kind("By default, the current mode is auto.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("auto"));

    let k = field_kind("By default, the mode is set to auto.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("auto"));

    let k = field_kind("By default, the mode is not auto.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default, None);

    let k = field_kind("By default, the mode is a regular one.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("regular"));

    let k = field_kind("By default, all photos are shown.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default, None);

    let k = field_kind("Defaults to 1,000 items.", "Integer");
    let Type::Integer { default, .. } = k else { panic!("integer") };
    assert_eq!(default, Some(1000));
}

#[test]
fn enum_tail_boundaries_and_prose_windows() {
    let k = field_kind("Must be one of “a” or “b”, namely “x” or “y” are examples here today.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);

    let k = field_kind("Must be one of “a” or “b” for “premium” or “free” users.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);

    let k = field_kind("Either way, “a” or “b” are examples.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert!(one_of.is_empty(), "{one_of:?}");

    let k = field_kind("The mode is “x” “a” or “b”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);
}

#[test]
fn or_numeric_enum_does_not_leak_to_string_branch() {
    let k = field_kind("Must be one of 1, 2, or 3.", "Integer or String");
    let Type::Or(branches) = &k else { panic!("or") };
    for b in branches {
        match b {
            Type::Integer { one_of, .. } => assert_eq!(one_of, &vec![1, 2, 3]),
            Type::String { one_of, .. } => assert!(one_of.is_empty(), "leaked: {one_of:?}"),
            other => panic!("unexpected {other:?}"),
        }
    }

    let html = doc_with_object_field("Values between 1 and 10.", "Boolean");
    let parsed = get(&html).unwrap();
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "facts-on-unsupported-type"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn field_rules_round2_negation_and_segments() {
    let ty_str = Type::String { default: None, min_len: None, max_len: None, one_of: vec![], const_value: None };
    for desc in [
        "Never required if the message is sent to a direct messages chat.",
        "Required if the message is not sent to a direct messages chat.",
        "It is no longer required unless the message is sent as an ephemeral reply to a callback query.",
        "It is not necessarily required if message_id is not specified.",
        "It is false that it is required if message_id is not specified.",
    ] {
        let rules = field_rules(&ty_str, desc);
        assert!(rules.is_empty(), "{desc} -> {rules:?}");
    }

    let rules = field_rules(&ty_str, "attach:// URLs are not supported in multipart/form-data requests.");
    assert!(!rules.contains(&FieldRule::MultipartReference), "{rules:?}");
    let rules = field_rules(&ty_str, "Not only attach:// but also multipart/form-data can be used here today.");
    assert!(rules.contains(&FieldRule::MultipartReference), "{rules:?}");

    let array_ty = Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    let rules = field_rules(&array_ty, "Items must be strictly increased, and need not be sorted by time.");
    assert!(rules.contains(&FieldRule::StrictlyIncreasing), "{rules:?}");

    let or_array = Type::Or(vec![array_ty.clone(), Type::String { default: None, min_len: None, max_len: None, one_of: vec![], const_value: None }]);
    let rules = field_rules(&or_array, "Items must be specified in a strictly increasing order.");
    assert!(rules.contains(&FieldRule::StrictlyIncreasing), "{rules:?}");
}

#[test]
fn example_prefix_keeps_const_context_and_end_with_continues() {
    let k = field_kind("For example “z”, the type must be photo.", "String");
    let Type::String { const_value, .. } = k else { panic!("string") };
    assert_eq!(const_value.as_deref(), Some("photo"));

    let k = field_kind("Name must end with “bot” and must be one of “a” or “b”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);
}

#[test]
fn and_lists_and_plain_either_forms() {
    let k = field_kind("Must be one of a, b, and c.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Must be one of 1, 2, and 3.", "Integer");
    let Type::Integer { one_of, .. } = k else { panic!("integer") };
    assert_eq!(one_of, vec![1, 2, 3]);

    let k = field_kind("Can be 1, 2 and 3.", "Integer");
    let Type::Integer { one_of, .. } = k else { panic!("integer") };
    assert_eq!(one_of, vec![1, 2, 3]);

    let k = field_kind("Choose one of a, b, or c.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Mode can be either auto or manual.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["auto", "manual"]);
}

#[test]
fn li_kinds_and_containers_preserved() {
    let k = field_kind("Must be one of <ul><li><code>a</code></li><li><code>b</code></li></ul> or “c”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Must be one of <div><ul><li>“a”</li><li>“b”</li></ul></div> or “c”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b", "c"]);

    let k = field_kind("Must be one of <span>“a”</span> or <span>“b”</span>.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["a", "b"]);

    let k = field_kind("Must be one of “high<br>quality” or “low”.", "String");
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["high quality", "low"]);
}

#[test]
fn richtext_marker_exact_and_either_required() {
    let html = r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A String of letters is mentioned first, or any of the following typesetting rules:</p>
<ul><li>Foo</li><li>Bar</li></ul>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>target</td><td>String</td><td>Level.</td></tr></tbody></table>"##;
    let parsed = get(html).unwrap();
    let ObjectData::Elements(items) = &parsed.objects[0].data else { panic!("elements") };
    assert_eq!(items.len(), 2, "{items:?}");
}

// ---- Invariant re-review round 3 (near variants) ----

#[test]
fn negation_cannot_and_need_to_forms() {
    for desc in [
        "It cannot be one of “a” or “b”.",
        "It does not need to be one of “a” or “b”.",
        "It never needs to be one of “a” or “b”.",
    ] {
        let k = field_kind(desc, "String");
        let Type::String { one_of, .. } = k else { panic!("string") };
        assert!(one_of.is_empty(), "{desc}: {one_of:?}");
    }
}

#[test]
fn negative_thousands_and_copula_adverb() {
    let k = field_kind("Defaults to -1,000.", "Integer");
    let Type::Integer { default, .. } = k else { panic!("integer") };
    assert_eq!(default, Some(-1000));

    let k = field_kind("By default, the mode is currently auto.", "String");
    let Type::String { default, .. } = k else { panic!("string") };
    assert_eq!(default.as_deref(), Some("auto"));
}

#[test]
fn field_rules_round3_variants() {
    let array_ty =
        Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    let rules = field_rules(&array_ty, "Items must not be strictly increased.");
    assert!(!rules.contains(&FieldRule::StrictlyIncreasing), "{rules:?}");
    let rules = field_rules(&array_ty, "Items must be strictly increased and need not be sorted by time.");
    assert!(rules.contains(&FieldRule::StrictlyIncreasing), "{rules:?}");

    let ty_str = Type::String { default: None, min_len: None, max_len: None, one_of: vec![], const_value: None };
    let rules = field_rules(&ty_str, "Required if the message is not ever sent to a direct messages chat.");
    assert!(rules.is_empty(), "{rules:?}");
    let rules = field_rules(&ty_str, "Multipart/form-data requests cannot contain attach:// here.");
    assert!(!rules.contains(&FieldRule::MultipartReference), "{rules:?}");
    let rules = field_rules(&ty_str, "No attach:// references in multipart/form-data requests please.");
    assert!(!rules.contains(&FieldRule::MultipartReference), "{rules:?}");
}

#[test]
fn multiword_unquoted_enum_values_group_by_commas() {
    let k = field_kind(
        "Must be one of high quality, low quality, or standard.",
        "String",
    );
    let Type::String { one_of, .. } = k else { panic!("string") };
    assert_eq!(one_of, vec!["high quality", "low quality", "standard"]);
}

#[test]
fn integer_range_fallback_forms_from_html_audit() {
    let k = field_kind("The maximum allowed number of simultaneous HTTPS connections to the webhook for update delivery, 1-100. Defaults to 40.", "Integer");
    let Type::Integer { min, max, default, .. } = k else { panic!("integer") };
    assert_eq!((min, max, default), (Some(1), Some(100), Some(40)));

    let k = field_kind("For live locations, a direction in which the user is moving, in degrees. Must be between 1 and 360 if specified.", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(1), Some(360)));

    let k = field_kind("Optional. The number of shares; from -100 to 100; can be negative.", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(-100), Some(100)));

    let k = field_kind("Point in time when the poll will be automatically closed. Must be at least 5 and no more than 2628000 seconds in the future.", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(5), Some(2628000)));

    let k = field_kind("The minute's sequence number in a week; 0 - 7 * 24 * 60", "Integer");
    let Type::Integer { min, max, .. } = k else { panic!("integer") };
    assert_eq!((min, max), (Some(0), Some(10080)));

    let k = field_kind("Text of the query (up to 256 characters)", "String");
    let Type::String { min_len, max_len, .. } = k else { panic!("string") };
    assert_eq!((min_len, max_len), (None, Some(256)));
}

#[test]
fn integer_always_const_and_by_default_value() {
    let k = field_kind("The number of seconds the subscription will be active for before the next payment. Currently, it must always be 2592000 (30 days).", "Integer");
    let Type::Integer { one_of, .. } = k else { panic!("integer") };
    assert_eq!(one_of, vec![2592000]);

    let k = field_kind("Always 0. The field can be used to differentiate regular and inaccessible messages.", "Integer");
    let Type::Integer { one_of, .. } = k else { panic!("integer") };
    assert_eq!(one_of, vec![0]);

    let k = field_kind("The maximum amount of time in seconds that the public data may be cached client-side; 5-3600. If omitted, then the current value is kept, which is 30 by default.", "Integer");
    let Type::Integer { min, max, default, .. } = k else { panic!("integer") };
    assert_eq!((min, max, default), (Some(5), Some(3600), Some(30)));
}
