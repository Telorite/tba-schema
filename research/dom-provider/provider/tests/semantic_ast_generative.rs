//! Generative oracle: parse(render(ast)) == normalize(ast) over
//! 100,000 distinct seeded inputs. Failures are collected (not
//! stopped at first) so the red baseline is enumerable.

mod common;
use common::{doc_for, generate_ast, normalize, project, render, Rng};

#[test]
fn generative_ast_roundtrip_100k_unique() {
    // Distinctness is enforced on the *normalized* oracle form:
    // generation repeats until 100,000 distinct normalized ASTs
    // have been accepted and round-tripped (collisions are
    // redrawn, never counted). Filler numbers come from the
    // attempt counter so HTML inputs are distinct by construction.
    let mut rng = Rng::new(0x5EED_1234);
    let mut failures: Vec<String> = Vec::new();
    let mut unique: std::collections::HashSet<String> = Default::default();
    let mut unique_asts: std::collections::HashSet<String> = Default::default();
    let mut unique_normalized: std::collections::HashSet<String> = Default::default();
    let mut unique_shapes: std::collections::HashSet<String> = Default::default();
    let mut coverage: std::collections::BTreeMap<String, usize> = Default::default();
    let mut sub_trailing = 0usize;
    let mut sub_sentinel_neg = 0usize;
    let mut sub_paren = 0usize;
    let mut sub_annotated = 0usize;
    let mut attempt = 0u32;
    let mut accepted = 0usize;
    // Acceptance: a case counts toward the 100k distinct
    // normalized ASTs when its normalized form is new; kinds
    // whose normalized space is tiny (direction-only diagnostics:
    // ConditionalDefault/UnlessDefault; boolean modality:
    // StrictlyIncreasingModality/RequiredUnlessEphemeral; few
    // spellings: IntOverflow/EnumWithSentinel) are additionally
    // accepted up to a per-kind quota so their render/value
    // diversity is covered.
    while unique_normalized.len() < 100_000
        || coverage.len() < 24
        || coverage.values().any(|c| *c < 200)
    {
        attempt += 1;
        assert!(attempt < 5_000_000, "normalized space exhausted before 100k distinct ASTs");
        let ast = generate_ast(&mut rng);
        let expected = normalize(&ast);
        let is_new_normalized = unique_normalized.insert(format!("{expected:?}"));
        let kind_pre = match &ast {
            common::Ast::Const(_) => "Const",
            common::Ast::Default(_) => "Default",
            common::Ast::ConditionalDefault { .. } => "ConditionalDefault",
            common::Ast::Enumeration(_) => "Enumeration",
            common::Ast::EnumWithDefault(_, _) => "EnumWithDefault",
            common::Ast::EnumWithExample(_, _) => "EnumWithExample",
            common::Ast::EnumWithSentinel { .. } => "EnumWithSentinel",
            common::Ast::IntArithmetic(_) => "IntArithmetic",
            common::Ast::ConstWithExample(_, _) => "ConstWithExample",
            common::Ast::EnumWithConditionalDefault(_, _, _) => "EnumWithConditionalDefault",
            common::Ast::UnlessDefault { .. } => "UnlessDefault",
            common::Ast::IntOverflow(_) => "IntOverflow",
            common::Ast::NegatedEnumFirst { .. } => "NegatedEnumFirst",
            common::Ast::NegatedAlways { .. } => "NegatedAlways",
            common::Ast::StringLengthRange { .. } => "StringLengthRange",
            common::Ast::IntRange { .. } => "IntRange",
            common::Ast::IntRangeWithDefault { .. } => "IntRangeWithDefault",
            common::Ast::EnumWithLength { .. } => "EnumWithLength",
            common::Ast::ConstWithLength { .. } => "ConstWithLength",
            common::Ast::UnquotedMultiwordEnum(_) => "UnquotedMultiwordEnum",
            common::Ast::UnquotedAndEnum(_) => "UnquotedAndEnum",
            common::Ast::TrailingNegationDefault(_) => "TrailingNegationDefault",
            common::Ast::StrictlyIncreasingModality { .. } => "StrictlyIncreasingModality",
            common::Ast::RequiredUnlessEphemeral { .. } => "RequiredUnlessEphemeral",
        };
        let quota_left = coverage.get(kind_pre).copied().unwrap_or(0) < 200;
        if !is_new_normalized && !quota_left {
            continue;
        }
        accepted += 1;
        let case = attempt;
        let kind_name = match &ast {
            common::Ast::Const(_) => "Const",
            common::Ast::Default(_) => "Default",
            common::Ast::ConditionalDefault { .. } => "ConditionalDefault",
            common::Ast::Enumeration(_) => "Enumeration",
            common::Ast::EnumWithDefault(_, _) => "EnumWithDefault",
            common::Ast::EnumWithExample(_, _) => "EnumWithExample",
            common::Ast::EnumWithSentinel { .. } => "EnumWithSentinel",
            common::Ast::IntArithmetic(_) => "IntArithmetic",
            common::Ast::ConstWithExample(_, _) => "ConstWithExample",
            common::Ast::EnumWithConditionalDefault(_, _, _) => "EnumWithConditionalDefault",
            common::Ast::UnlessDefault { .. } => "UnlessDefault",
            common::Ast::IntOverflow(_) => "IntOverflow",
            common::Ast::NegatedEnumFirst { .. } => "NegatedEnumFirst",
            common::Ast::NegatedAlways { .. } => "NegatedAlways",
            common::Ast::StringLengthRange { .. } => "StringLengthRange",
            common::Ast::IntRange { .. } => "IntRange",
            common::Ast::IntRangeWithDefault { .. } => "IntRangeWithDefault",
            common::Ast::EnumWithLength { .. } => "EnumWithLength",
            common::Ast::ConstWithLength { .. } => "ConstWithLength",
            common::Ast::UnquotedMultiwordEnum(_) => "UnquotedMultiwordEnum",
            common::Ast::UnquotedAndEnum(_) => "UnquotedAndEnum",
            common::Ast::TrailingNegationDefault(_) => "TrailingNegationDefault",
            common::Ast::StrictlyIncreasingModality { .. } => "StrictlyIncreasingModality",
            common::Ast::RequiredUnlessEphemeral { .. } => "RequiredUnlessEphemeral",
        };
        *coverage.entry(kind_name.to_string()).or_insert(0) += 1;
        match &ast {
            common::Ast::ConditionalDefault { trailing: true, .. } => sub_trailing += 1,
            common::Ast::EnumWithSentinel { sentinel: -1, .. } => sub_sentinel_neg += 1,
            common::Ast::IntArithmetic(items) => {
                if items.iter().any(|(e, _)| e.starts_with('(')) {
                    sub_paren += 1;
                }
                if items.iter().any(|(e, _)| e.contains("0x")) {
                    sub_annotated += 1;
                }
            }
            _ => {}
        }
        let (mut desc, field_type) = render(&ast, &mut rng);
        {
            // Semantically inert filler sentence: expands the input
            // space without changing facts. Numbered by attempt so
            // HTML inputs are distinct by construction.
            let mut filler = format!("Note {attempt}");
            for _ in 0..(1 + rng.below(3)) {
                filler.push(' ');
                filler.push_str(&common::random_word_public(&mut rng));
            }
            desc = format!("{filler}. {desc}");
        }
        let field_name =
            if matches!(ast, common::Ast::Const(_) | common::Ast::ConstWithExample(_, _)) {
                "type"
            } else {
                "target"
            };
        let html = doc_for(&desc, field_type, field_name);
        unique.insert(html.clone());
        unique_asts.insert(format!("{ast:?}"));
        unique_shapes.insert(shape_of(&ast));
        let actual = project(&html);
        if actual != expected {
            if failures.len() < 40 {
                failures.push(format!(
                    "case {case}: ast={ast:?} desc={desc:?}\n  expected={expected:?}\n  actual  ={actual:?}"
                ));
            } else {
                failures.push(String::new());
            }
        }
    }
    let total_failures = failures.len();
    let shown: Vec<String> = failures.into_iter().filter(|f| !f.is_empty()).take(12).collect();
    assert_eq!(unique.len(), accepted, "all generative inputs distinct");
    assert_eq!(
        unique_normalized.len(),
        100_000,
        "100,000 distinct normalized ASTs round-tripped"
    );
    eprintln!("generative coverage: {coverage:?}");
    eprintln!(
        "generative uniqueness: html={} distinct_normalized={} distinct_asts={} distinct_shapes={} accepted={} attempts={attempt}",
        unique.len(),
        unique_normalized.len(),
        unique_asts.len(),
        unique_shapes.len(),
        accepted
    );
    assert!(
        unique_shapes.len() >= 45,
        "distinct AST shapes (values abstracted): {}",
        unique_shapes.len()
    );
    assert_eq!(coverage.len(), 24, "all AST kinds covered: {coverage:?}");
    for (kind, count) in &coverage {
        assert!(*count >= 200, "kind {} underrepresented: {}", kind, count);
    }
    assert!(sub_trailing >= 50, "trailing conditional underrepresented: {sub_trailing}");
    assert!(sub_sentinel_neg >= 50, "negative sentinel underrepresented: {sub_sentinel_neg}");
    assert!(sub_paren >= 50, "parenthesized arithmetic underrepresented: {sub_paren}");
    assert!(sub_annotated >= 50, "annotated arithmetic underrepresented: {sub_annotated}");
    assert!(
        total_failures == 0,
        "generative failures ({total_failures}):\n{}",
        shown.join("\n")
    );
}

#[test]
fn minimizer_shrinks_synthetic_failure() {
    // Synthetic predicate independent of parser state: fails iff the
    // description still contains both marker tokens. The minimizer
    // must shrink to exactly the marker-bearing core.
    let desc = "alpha beta gamma delta epsilon zeta eta theta";
    let minimized = common::minimize(desc, |d: &str| {
        d.contains("gamma") && d.contains("zeta")
    });
    assert_eq!(minimized, "gamma zeta", "minimized={minimized:?}");
}

#[test]
fn counterexample_minimization_shrinks() {
    // Find the first seeded failure (if any) and shrink its prose by
    // greedy token deletion while the failure persists.
    let mut rng = Rng::new(0x5EED_1234);
    let mut found: Option<(String, String, &'static str)> = None;
    let mut found_ast = common::Ast::Const("placeholder".to_string());
    for _ in 0..2000 {
        let ast = generate_ast(&mut rng);
        let (desc, field_type) = render(&ast, &mut rng);
        let field_name =
            if matches!(ast, common::Ast::Const(_) | common::Ast::ConstWithExample(_, _)) {
                "type"
            } else {
                "target"
            };
        let html = doc_for(&desc, field_type, field_name);
        if project(&html) != normalize(&ast) {
            found = Some((desc, field_type.to_string(), field_name));
            found_ast = ast.clone();
            break;
        }
    }
    let Some((desc, field_type, field_name)) = found else {
        return;
    };
    let expected = normalize(&found_ast);
    let minimized = common::minimize(&desc, |d: &str| {
        project(&doc_for(d, &field_type, field_name)) != expected
    });
    assert!(minimized.len() < desc.len(), "minimized {minimized:?} < original {desc:?}");
    assert!(project(&doc_for(&minimized, &field_type, field_name)) != expected);
}


fn shape_of(ast: &common::Ast) -> String {
    match ast {
        common::Ast::Const(_) => "Const".into(),
        common::Ast::Default(_) => "Default".into(),
        common::Ast::ConditionalDefault { trailing, .. } => {
            format!("ConditionalDefault(trailing={trailing})")
        }
        common::Ast::Enumeration(v) => format!("Enumeration(n={})", v.len()),
        common::Ast::EnumWithDefault(v, _) => format!("EnumWithDefault(n={})", v.len()),
        common::Ast::EnumWithExample(v, _) => format!("EnumWithExample(n={})", v.len()),
        common::Ast::EnumWithSentinel { values, sentinel } => {
            format!("EnumWithSentinel(n={},sentinel={})", values.len(), sentinel)
        }
        common::Ast::IntArithmetic(items) => {
            let paren = items.iter().any(|(e, _)| e.starts_with('('));
            let annotated = items.iter().any(|(e, _)| e.contains("0x"));
            format!("IntArithmetic(n={},paren={paren},annotated={annotated})", items.len())
        }
        common::Ast::ConstWithExample(_, _) => "ConstWithExample".into(),
        common::Ast::EnumWithConditionalDefault(v, _, _) => {
            format!("EnumWithConditionalDefault(n={})", v.len())
        }
        common::Ast::UnlessDefault { .. } => "UnlessDefault".into(),
        common::Ast::IntOverflow(_) => "IntOverflow".into(),
        common::Ast::NegatedEnumFirst { negated, kept } => {
            format!("NegatedEnumFirst(n={},k={})", negated.len(), kept.len())
        }
        common::Ast::NegatedAlways { .. } => "NegatedAlways".into(),
        common::Ast::StringLengthRange { .. } => "StringLengthRange".into(),
        common::Ast::IntRange { min, .. } => format!("IntRange(negmin={})", *min < 0),
        common::Ast::IntRangeWithDefault { min, .. } => {
            format!("IntRangeWithDefault(negmin={})", *min < 0)
        }
        common::Ast::EnumWithLength { values, .. } => {
            format!("EnumWithLength(n={})", values.len())
        }
        common::Ast::ConstWithLength { .. } => "ConstWithLength".into(),
        common::Ast::UnquotedMultiwordEnum(v) => format!("UnquotedMultiwordEnum(n={})", v.len()),
        common::Ast::UnquotedAndEnum(v) => format!("UnquotedAndEnum(n={})", v.len()),
        common::Ast::TrailingNegationDefault(_) => "TrailingNegationDefault".into(),
        common::Ast::StrictlyIncreasingModality { positive } => {
            format!("StrictlyIncreasingModality(positive={positive})")
        }
        common::Ast::RequiredUnlessEphemeral { negated } => {
            format!("RequiredUnlessEphemeral(negated={negated})")
        }
    }
}
