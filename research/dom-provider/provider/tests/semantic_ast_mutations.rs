//! Mutation detection over ASTs: each mutant's expected facts must
//! differ from the base AST's facts in the named component, and the
//! parser must produce the mutant's facts (detection), never the
//! base's (insensitivity) or a third wrong shape silently.

mod common;
use common::{doc_for, normalize, project, Ast};

fn project_ast(ast: &Ast) -> common::Expected {
    let mut rng = common::Rng::new(7);
    let (desc, field_type) = common::render(ast, &mut rng);
    let field_name = if matches!(ast, Ast::Const(_) | Ast::ConstWithExample(_, _)) { "type" } else { "target" };
    project(&doc_for(&desc, field_type, field_name))
}

#[test]
fn mutant_enum_branch_deletion_detected() {
    let base = Ast::Enumeration(vec!["a".into(), "b".into(), "c".into()]);
    let mutant = Ast::Enumeration(vec!["a".into(), "b".into()]);
    assert_eq!(project_ast(&mutant), normalize(&mutant));
    assert_ne!(project_ast(&mutant), normalize(&base));
}

#[test]
fn mutant_false_enum_item_via_example_detected() {
    let base = Ast::Enumeration(vec!["a".into(), "b".into()]);
    let mutant = Ast::EnumWithExample(vec!["a".into(), "b".into()], "zzz".into());
    assert_eq!(project_ast(&mutant), normalize(&mutant));
    // Detection: had the example leaked, one_of would contain "zzz"
    // and differ from both base and mutant expectations.
    let leaked = common::Expected { enum_strings: vec!["a".into(), "b".into(), "zzz".into()], ..Default::default() };
    assert_ne!(project_ast(&mutant), leaked);
}

#[test]
fn mutant_const_default_swap_detected() {
    let as_const = Ast::Const("photo".into());
    let as_default = Ast::Default("photo".into());
    assert_eq!(project_ast(&as_const), normalize(&as_const));
    assert_eq!(project_ast(&as_default), normalize(&as_default));
    assert_ne!(project_ast(&as_default), normalize(&as_const), "const/default swap must be visible in parser output");
}

#[test]
fn mutant_default_deleted_detected() {
    let with = Ast::EnumWithDefault(vec!["a".into(), "b".into()], "a".into());
    let without = Ast::Enumeration(vec!["a".into(), "b".into()]);
    assert_eq!(project_ast(&with), normalize(&with));
    assert_eq!(project_ast(&without), normalize(&without));
    assert_ne!(project_ast(&without), normalize(&with), "default deletion must be visible");
}

#[test]
fn mutant_condition_direction_if_vs_unless() {
    let if_form = Ast::ConditionalDefault {
        value: "a".into(),
        condition: "x is specified".into(),
        trailing: false,
    };
    let unless_form = Ast::UnlessDefault {
        value: "a".into(),
        condition: "x is specified".into(),
    };
    // Diagnostics must record the direction, so the two facts differ.
    let html_if = {
        let mut rng = common::Rng::new(9);
        let (d, t) = common::render(&if_form, &mut rng);
        doc_for(&d, t, "target")
    };
    let html_unless = {
        let mut rng = common::Rng::new(10);
        let (d, t) = common::render(&unless_form, &mut rng);
        doc_for(&d, t, "target")
    };
    let p_if = tba_parser::get(&html_if).unwrap();
    let p_unless = tba_parser::get(&html_unless).unwrap();
    let msg_if = p_if.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(";");
    let msg_unless =
        p_unless.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(";");
    for (parsed, msg, dir) in [(p_if, &msg_if, "if"), (p_unless, &msg_unless, "unless")] {
        assert!(parsed.diagnostics.iter().any(|d| d.kind == "unresolved-conditional"), "{msg:?}");
        assert!(msg.contains(&format!("({dir})")), "{msg:?} lacks direction {dir}");
        let fields = match &parsed.objects[0].data {
            tba_parser::ObjectData::Fields(f) => f,
            _ => panic!("fields"),
        };
        let tba_parser::Type::String { default, .. } = &fields[0].kind else { panic!("string") };
        assert_eq!(*default, None, "conditional default must stay unstructured");
    }
}

#[test]
fn mutant_negation_removed_changes_rule() {
    use tba_parser::semantics::{field_rules, FieldRule};
    let array_ty = tba_parser::Type::Array(Box::new(tba_parser::Type::Integer {
        default: None,
        min: None,
        max: None,
        one_of: vec![],
    }));
    let with_negation = "Values need not be specified in a strictly increasing order.";
    let without_negation = "Values must be specified in a strictly increasing order.";
    assert!(!field_rules(&array_ty, with_negation).contains(&FieldRule::StrictlyIncreasing));
    assert!(field_rules(&array_ty, without_negation).contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn mutant_scope_expansion_other_clause_negation_ignored() {
    use tba_parser::semantics::{field_rules, FieldRule};
    let array_ty = tba_parser::Type::Array(Box::new(tba_parser::Type::Integer {
        default: None,
        min: None,
        max: None,
        one_of: vec![],
    }));
    let desc = "Values must be specified in a strictly increasing order. The array need not contain ten elements.";
    assert!(field_rules(&array_ty, desc).contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn mutant_wrong_type_application_rejected() {
    use tba_parser::semantics::{field_rules, FieldRule};
    let scalar = tba_parser::Type::Integer { default: None, min: None, max: None, one_of: vec![] };
    let desc = "Values must be specified in a strictly increasing order.";
    assert!(!field_rules(&scalar, desc).contains(&FieldRule::StrictlyIncreasing));
}

#[test]
fn mutant_partial_arithmetic_is_diagnostic_not_operands() {
    let html = doc_for("Period; must be one of 9223372036854775807 * 2, or 7.", "Integer", "target");
    let parsed = tba_parser::get(&html).expect("invalid item must diagnose, not abort");
    assert!(
        parsed.diagnostics.iter().any(|d| d.kind == "invalid-numeric-enum"
            && d.message.contains("9223372036854775807 * 2")),
        "diagnostic names the item: {:?}",
        parsed.diagnostics
    );
}

#[test]
fn mutant_trailing_for_direction_is_pinned() {
    let html = doc_for(
        "Defaults to “true” for promotions of channel administrators.",
        "String",
        "target",
    );
    let parsed = tba_parser::get(&html).unwrap();
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.kind == "unresolved-conditional" && d.message.contains("(for)")),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn mutant_trailing_conditional_default_stays_unresolved() {
    // Real-doc shape (promoteChatMember.can_restrict_members):
    // "defaults to True for promotions of channel administrators"
    let ast = Ast::ConditionalDefault {
        value: "true".into(),
        condition: "promotions of channel administrators".into(),
        trailing: true,
    };
    assert_eq!(project_ast(&ast), normalize(&ast));
}
