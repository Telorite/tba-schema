//! Generative/metamorphic tests: parse(render(ast)) == normalize(ast)
//! over seeded renderings, plus inverse-direction mutants.

use tba_parser::{get, ObjectData, Type};

fn object_doc(field_desc: &str) -> String {
    format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>type</td><td>String</td><td>{field_desc}</td></tr></tbody></table>"##
    )
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[(self.next() as usize) % options.len()]
    }
    fn coin(&mut self) -> bool {
        self.next() % 2 == 0
    }
}

fn parse_kind(desc: &str) -> Type {
    let parsed = get(&object_doc(desc)).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else { panic!("fields") };
    fields[0].kind.clone()
}

#[test]
fn generative_enum_renderings_preserve_facts() {
    let mut rng = Rng(0x5eed);
    for case in 0..120 {
        let values = ["alpha", "beta", "gamma"];
        let quote = rng.pick(&["“{}”", "\"{}\""]);
        let joiner = rng.pick(&[", ", ",  "]);
        let quoted: Vec<String> = values.iter().map(|v| quote.replace("{}", v)).collect();
        let mut desc = format!("Level. Must be one of {}{}{}.", quoted[0], joiner, format!("{}{}{}", quoted[1], ", or ", quoted[2]));
        // Independent clause order/measurement variants that must not
        // change the enumeration fact.
        if rng.coin() {
            desc = format!("Level. Must be one of {}{}{}. For example, {} is common.", quoted[0], joiner, format!("{}{}{}", quoted[1], ", or ", quoted[2]), quoted[0]);
        }
        if rng.coin() {
            // Inline nesting around one value.
            desc = desc.replace(&quoted[1], "<em>beta</em>");
        }
        let kind = parse_kind(&desc);
        let Type::String { one_of, const_value, .. } = &kind else {
            panic!("case {case}: expected string, got {kind:?} for {desc}");
        };
        assert_eq!(*const_value, None, "case {case}: {desc}");
        assert_eq!(
            one_of,
            &vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
            "case {case}: {desc}"
        );
    }
}

#[test]
fn generative_const_renderings_preserve_const() {
    let mut rng = Rng(0xC0FFEE);
    for case in 0..80 {
        let form = rng.pick(&[
            "Type of the media, must be photo.",       // real formulation
            "Type of the media, must be “photo”.",      // quoted
            "Type of the media, always “photo”.",       // always-form
            "Type of the media, must be <em>photo</em>.", // italic
        ]);
        let kind = parse_kind(form);
        let Type::String { const_value, default, .. } = &kind else {
            panic!("case {case}: expected string");
        };
        assert_eq!(*const_value, Some("photo".to_string()), "case {case}: {form}");
        assert_eq!(*default, None, "case {case}: {form}");
    }
}

#[test]
fn inverse_mutations_change_the_named_fact() {
    // const -> default: swapping the phrasing swaps the fact kind.
    let as_const = parse_kind("Type of the media, must be photo.");
    let as_default = parse_kind("Optional. Mode. Defaults to photo.");
    let Type::String { const_value: c1, default: d1, .. } = &as_const else { panic!() };
    let Type::String { const_value: c2, default: d2, .. } = &as_default else { panic!() };
    assert_eq!((c1.clone(), d1.clone()), (Some("photo".to_string()), None));
    assert_eq!((c2.clone(), d2.clone()), (None, Some("photo".to_string())));
    // enum branch deletion is visible.
    let fewer = parse_kind("Must be one of “a”, “b”.");
    let Type::String { one_of, .. } = &fewer else { panic!() };
    assert_eq!(one_of, &vec!["a".to_string(), "b".to_string()]);
}
