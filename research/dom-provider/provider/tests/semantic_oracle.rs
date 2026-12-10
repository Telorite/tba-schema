//! Independent semantic oracle: hand-labelled constructions.
//! Expected facts are written from the frozen HTML prose by hand;
//! forbidden facts are asserted absent. Not derived from parser output.

use tba_parser::semantics::literal;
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

fn target_kind(html: &str) -> Type {
    let parsed = get(html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else {
        panic!("expected fields");
    };
    fields[0].kind.clone()
}

#[test]
fn enum_plus_default_coexist() {
    let kind = target_kind(&object_doc(
        "Style of the button. Must be one of “danger”, “success”, or “primary”. Defaults to “primary”.",
        "String",
    ));
    assert_eq!(
        kind,
        Type::String {
            default: Some("primary".to_string()),
            min_len: None,
            max_len: None,
            one_of: vec!["danger".to_string(), "success".to_string(), "primary".to_string()],
            const_value: None,
        }
    );
}

#[test]
fn enum_plus_example_clause_keeps_enum_only() {
    let kind = target_kind(&object_doc(
        "Must be one of “a”, “b”, or “c”. For example, “a” is used for text.",
        "String",
    ));
    let parsed = get(&object_doc(
        "Must be one of “a”, “b”, or “c”. For example, “a” is used for text.",
        "String",
    ))
    .unwrap();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let Type::String { one_of, const_value, default, .. } = &kind else { panic!("string") };
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string(), "c".to_string()]);
    assert_eq!(*const_value, None);
    assert_eq!(*default, None, "no default invented from example clause");
}

#[test]
fn conditional_default_is_unresolved_not_structured() {
    let html = object_doc(
        "Must be one of “a”, “b”. If X is specified, defaults to “a”.",
        "String",
    );
    let parsed = get(&html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    let Type::String { default, one_of, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string()]);
    assert_eq!(*default, None, "conditional default must not become unconditional");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "unresolved-conditional"),
        "expected unresolved-conditional diagnostic: {:?}",
        parsed.diagnostics
    );
}

#[test]
fn const_plus_example_keeps_const() {
    let html = object_doc("Type of the media, must be photo. For example, “photo” is common.", "String");
    let parsed = get(&html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    assert_eq!(literal("Thing", &fields[0]), Some(tba_parser::semantics::Literal::String("photo".to_string())));
    let Type::String { const_value, one_of, default, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(*const_value, Some("photo".to_string()));
    assert_eq!(one_of, &vec!["photo".to_string()], "example must not leak into enum");
    assert_eq!(*default, None);
}

#[test]
fn const_vs_enum_conflict_is_diagnosed_not_guessed() {
    let html = object_doc("Type of the thing, always “x”. Must be one of “x”, “y”.", "String");
    let parsed = get(&html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    let Type::String { const_value, one_of, .. } = &fields[0].kind else { panic!("string") };
    assert_eq!(*const_value, None, "conflicting const must not win silently");
    assert_eq!(one_of, &vec!["x".to_string(), "y".to_string()]);
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "const-enum-conflict"),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn arithmetic_parentheses_and_annotations() {
    let html = object_doc(
        "Period in seconds; must be one of (6 * 3600), 7322096 (0x6FB9F0), or 2 * 86400",
        "Integer",
    );
    let parsed = get(&html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    assert_eq!(
        fields[0].kind,
        Type::Integer { default: None, min: None, max: None, one_of: vec![21600, 7322096, 172800] }
    );
}
