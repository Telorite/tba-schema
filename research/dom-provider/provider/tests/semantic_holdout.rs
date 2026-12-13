//! Holdout corpus: constructions written from the task spec, not used
//! while developing the extraction heuristics. Expectations are
//! hand-labelled from the prose.

use tba_parser::semantics::{field_rules, FieldRule};
use tba_parser::{get, ObjectData, Type};

fn object_doc(field_desc: &str, field_type: &str) -> String {
    format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>{field_type}</td><td>{field_desc}</td></tr></tbody></table>"##
    )
}

fn kind_of(html: &str) -> Type {
    let parsed = get(html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    fields[0].kind.clone()
}

#[test]
fn holdout_enum_default_sentinel_composition() {
    // Enum + default + sentinel in one description (integer family).
    let kind = kind_of(&object_doc(
        "Share denominator. Must be one of 2, 4, or 8. Defaults to 8. Pass 0 to disable sharing.",
        "Integer",
    ));
    assert_eq!(
        kind,
        Type::Integer { default: Some(8), min: None, max: None, one_of: vec![2, 4, 8, 0] }
    );
}

#[test]
fn holdout_const_with_unrelated_negation() {
    let kind = kind_of(&object_doc(
        "Type of the media, must be photo. The preview need not be shown.",
        "String",
    ));
    let Type::String { const_value, default, one_of, .. } = &kind else { panic!("string") };
    assert_eq!(*const_value, Some("photo".to_string()));
    assert_eq!(*default, None, "no default may be invented");
    assert_eq!(one_of, &vec!["photo".to_string()], "const representation is a single-element one_of, nothing more");
}

#[test]
fn holdout_historical_observation_vs_requirement() {
    let array_ty =
        Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    let desc = "Identifiers were previously strictly increased in logs. The array must contain two elements.";
    assert!(!field_rules(&array_ty, desc).contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn holdout_example_before_enum_does_not_block_enum() {
    let kind = kind_of(&object_doc(
        "Level, for example “trivial”. Must be one of “low”, “high”, or “auto”.",
        "String",
    ));
    let Type::String { const_value, default, one_of, .. } = &kind else { panic!("string") };
    assert_eq!(one_of, &vec!["low".to_string(), "high".to_string(), "auto".to_string()]);
    assert_eq!(*const_value, None, "enum must not collapse to a const");
    assert_eq!(*default, None, "no default may be invented");
}
