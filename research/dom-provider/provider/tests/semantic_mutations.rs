//! Mutation detection: each mutant input must be caught by the named
//! semantic assertion (not by compilation), and each forbidden fact
//! must be absent.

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
<tbody><tr><td>target</td><td>{field_type}</td><td>{field_desc}</td></tr></tbody></table>"##
    )
}

fn kind_of(html: &str) -> Type {
    let parsed = get(html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    fields[0].kind.clone()
}

#[test]
fn mutant_enum_branch_removed_is_visible() {
    let kind = kind_of(&object_doc("Must be one of “a”, “b”.", "String"));
    let Type::String { one_of, .. } = &kind else { panic!() };
    assert_eq!(one_of.len(), 2, "branch removal changes the fact");
    assert!(!one_of.contains(&"c".to_string()));
}

#[test]
fn mutant_false_enum_via_example_is_rejected() {
    let kind = kind_of(&object_doc("Value, for example, “x”, “y”, or “z”", "String"));
    let Type::String { one_of, .. } = &kind else { panic!() };
    assert!(one_of.is_empty(), "example values must not enter enum: {one_of:?}");
}

#[test]
fn mutant_enum_turned_const_is_rejected() {
    let html = object_doc("The value must be “a” or “b”.", "String");
    let parsed = get(&html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!() };
    let Type::String { const_value, one_of, .. } = &fields[0].kind else { panic!() };
    assert_eq!(*const_value, None);
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn mutant_default_deleted_is_visible() {
    let kind = kind_of(&object_doc("Optional. Mode. Defaults to “auto”.", "String"));
    let Type::String { default, .. } = &kind else { panic!() };
    assert_eq!(*default, Some("auto".to_string()));
    let kind2 = kind_of(&object_doc("Optional. Mode.", "String"));
    let Type::String { default: d2, .. } = &kind2 else { panic!() };
    assert_eq!(*d2, None);
}

#[test]
fn mutant_condition_inverted_between_if_and_unless() {
    // Both conditional defaults stay unresolved (no structured default
    // invented in either direction); diagnostics present.
    for desc in [
        "Must be one of “a”, “b”. If X is specified, defaults to “a”.",
        "Must be one of “a”, “b”. Unless X is specified, defaults to “a”.",
    ] {
        let parsed = get(&object_doc(desc, "String")).unwrap();
        let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!() };
        let Type::String { default, .. } = &fields[0].kind else { panic!() };
        assert_eq!(*default, None, "{desc}");
        assert!(parsed
            .diagnostics
            .iter()
            .any(|d| d.kind == "unresolved-conditional"), "{desc}");
    }
}

#[test]
fn mutant_scope_expanded_negation_is_caught() {
    use tba_parser::semantics::{field_rules, FieldRule};
    let array_ty =
        Type::Array(Box::new(Type::Integer { default: None, min: None, max: None, one_of: vec![] }));
    let desc = "Values must be specified in a strictly increasing order. They need not be sorted by name.";
    // Negation in another clause must not suppress the requirement.
    assert!(field_rules(&array_ty, desc).contains(&FieldRule::StrictlyIncreasing));
    let desc2 = "Values need not be specified in a strictly increasing order.";
    assert!(!field_rules(&array_ty, desc2).contains(&FieldRule::StrictlyIncreasing));
}
