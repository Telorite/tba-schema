//! Generative oracle: parse(render(ast)) == normalize(ast), seeded.

mod common;
use common::{doc_for, generate_ast, normalize, project, render, Rng};

#[test]
fn generative_ast_roundtrip_seeded() {
    let mut rng = Rng::new(0x5EED_1234);
    let mut failures: Vec<String> = Vec::new();
    for case in 0..300 {
        let ast = generate_ast(&mut rng);
        let (desc, field_type) = render(&ast, &mut rng);
        let field_name = if matches!(ast, common::Ast::Const(_) | common::Ast::ConstWithExample(_, _)) { "type" } else { "target" };
        let html = doc_for(&desc, field_type, field_name);
        let expected = normalize(&ast);
        let actual = project(&html);
        if actual != expected {
            failures.push(format!(
                "case {case}: ast={ast:?} desc={desc:?}\n  expected={expected:?}\n  actual  ={actual:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "generative failures ({}):\n{}",
        failures.len(),
        failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}
