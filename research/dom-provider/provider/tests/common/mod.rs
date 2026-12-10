//! Independent semantic AST + renderer + oracle projection.
//! Expected facts come from `normalize(ast)` only — never from the
//! parser under test. Nothing here imports parser internals beyond
//! the public `get()` entry point and public IR types.

use tba_parser::{get, ObjectData, Type};

#[derive(Debug, Clone, PartialEq)]
pub enum Ast {
    Const(String),
    Default(String),
    ConditionalDefault { value: String, condition: String, trailing: bool },
    Enumeration(Vec<String>),
    EnumWithDefault(Vec<String>, String),
    EnumWithExample(Vec<String>, String),
    EnumWithSentinel { values: Vec<i64>, sentinel: i64 },
    IntArithmetic(Vec<(String, i64)>),
    ConstWithExample(String, String),
    EnumWithConditionalDefault(Vec<String>, String, String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Expected {
    pub const_value: Option<String>,
    pub default: Option<String>,
    pub enum_strings: Vec<String>,
    pub enum_ints: Vec<i64>,
    pub diagnostics: Vec<&'static str>,
}

pub fn normalize(ast: &Ast) -> Expected {
    match ast {
        Ast::Const(v) => Expected {
            const_value: Some(v.clone()),
            enum_strings: vec![v.clone()],
            ..Default::default()
        },
        Ast::Default(v) => Expected { default: Some(v.clone()), ..Default::default() },
        Ast::ConditionalDefault { .. } => Expected {
            diagnostics: vec!["unresolved-conditional"],
            ..Default::default()
        },
        Ast::Enumeration(values) => {
            Expected { enum_strings: values.clone(), ..Default::default() }
        }
        Ast::EnumWithDefault(values, default) => Expected {
            enum_strings: values.clone(),
            default: Some(default.clone()),
            ..Default::default()
        },
        Ast::EnumWithExample(values, _) => {
            Expected { enum_strings: values.clone(), ..Default::default() }
        }
        Ast::EnumWithSentinel { values, sentinel } => {
            let mut ints = values.clone();
            ints.push(*sentinel);
            Expected { enum_ints: ints, ..Default::default() }
        }
        Ast::IntArithmetic(items) => Expected {
            enum_ints: items.iter().map(|(_, v)| *v).collect(),
            ..Default::default()
        },
        Ast::ConstWithExample(v, _) => Expected {
            const_value: Some(v.clone()),
            enum_strings: vec![v.clone()],
            ..Default::default()
        },
        Ast::EnumWithConditionalDefault(values, _, _) => Expected {
            enum_strings: values.clone(),
            diagnostics: vec!["unresolved-conditional"],
            ..Default::default()
        },
    }
}

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    pub fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[(self.next() as usize) % options.len()]
    }
    pub fn coin(&mut self) -> bool {
        self.next() % 2 == 0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

fn quote(rng: &mut Rng, v: &str) -> String {
    match rng.below(3) {
        0 => format!("“{v}”"),
        1 => format!("\"{v}\""),
        _ => format!("<em>{v}</em>"),
    }
}

fn join_values(rng: &mut Rng, items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} or {}", items[0], items[1]),
        _ => {
            let head = items[..items.len() - 1].join(", ");
            format!("{head}, or {}", items[items.len() - 1])
        }
    }
}

/// Render an AST to prose. The field must be named `type` for Const
/// plain forms (discriminator fields in the real docs).
pub fn render(ast: &Ast, rng: &mut Rng) -> (String, &'static str) {
    // Returns (description, field_type)
    match ast {
        Ast::Const(v) => {
            let q = quote(rng, v);
            let desc = match rng.below(4) {
                0 => format!("Type of the media, must be {v}"),
                1 => format!("Type of the media, must be {q}"),
                2 => format!("Type of the media, always {q}"),
                _ => format!("The type is always {q}"),
            };
            (desc, "String")
        }
        Ast::Default(v) => {
            let q = quote(rng, v);
            let desc = match rng.below(3) {
                0 => format!("Optional. Mode. Defaults to {q}."),
                1 => format!("Optional. Mode. By default, a {} mode is used.", q.trim_matches(|c| c == '“' || c == '”' || c == '"')),
                _ => format!("Optional. Mode. Defaults to {}.", q),
            };
            (desc, "String")
        }
        Ast::ConditionalDefault { value, condition, trailing } => {
            let q = quote(rng, value);
            let desc = if *trailing {
                format!("Optional. Mode. Defaults to {q} when {condition}.")
            } else {
                format!("Optional. Mode. If {condition}, defaults to {q}.")
            };
            (desc, "String")
        }
        Ast::Enumeration(values) => {
            let items: Vec<String> = values.iter().map(|v| quote(rng, v)).collect();
            let lead = rng.pick(&["Must be one of", "must be one of", "Can be"]);
            (format!("Level. {lead} {}.", join_values(rng, &items)), "String")
        }
        Ast::EnumWithDefault(values, default) => {
            let items: Vec<String> = values.iter().map(|v| quote(rng, v)).collect();
            let dq = quote(rng, default);
            (
                format!("Level. Must be one of {}. Defaults to {}.", join_values(rng, &items), dq),
                "String",
            )
        }
        Ast::EnumWithExample(values, example) => {
            let items: Vec<String> = values.iter().map(|v| quote(rng, v)).collect();
            let eq = quote(rng, example);
            (
                format!(
                    "Level. Must be one of {}. For example, {} is common.",
                    join_values(rng, &items),
                    eq
                ),
                "String",
            )
        }
        Ast::EnumWithSentinel { values, sentinel } => {
            let nums: Vec<String> = values.iter().map(|v| v.to_string()).collect();
            (
                format!(
                    "Share. Must be one of {}. Pass {sentinel} to disable sharing.",
                    join_values(rng, &nums)
                ),
                "Integer",
            )
        }
        Ast::IntArithmetic(items) => {
            let exprs: Vec<String> = items.iter().map(|(e, _)| e.clone()).collect();
            (format!("Period; must be one of {}.", join_values(rng, &exprs)), "Integer")
        }
        Ast::ConstWithExample(v, example) => {
            let q = quote(rng, v);
            let eq = quote(rng, example);
            (
                format!("Type of the media, must be {v}. For example, {eq} is common."),
                "String",
            )
        }
        Ast::EnumWithConditionalDefault(values, value, condition) => {
            let items: Vec<String> = values.iter().map(|v| quote(rng, v)).collect();
            let q = quote(rng, value);
            (
                format!(
                    "Level. Must be one of {}. If {condition}, defaults to {}.",
                    join_values(rng, &items),
                    q
                ),
                "String",
            )
        }
    }
}

pub fn doc_for(description: &str, field_type: &str, field_name: &str) -> String {
    format!(
        r##"<h3>Recent changes</h3>
<h4>November 22, 2026</h4>
<p><strong>Bot API 10.5</strong></p>
<h3>Getting updates</h3>
<h4><a href="#thing">Thing</a></h4>
<p>A thing.</p>
<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead>
<tbody><tr><td>{field_name}</td><td>{field_type}</td><td>{description}</td></tr></tbody></table>"##
    )
}

/// Project the parser's public output onto comparable facts (I8:
/// only exported IR counts).
pub fn project(html: &str) -> Expected {
    let parsed = get(html).unwrap();
    let ObjectData::Fields(fields) = &parsed.objects[0].data else {
        panic!("expected fields object");
    };
    let mut out = Expected {
        diagnostics: parsed.diagnostics.iter().map(|d| d.kind).collect(),
        ..Default::default()
    };
    match &fields[0].kind {
        Type::String { default, one_of, const_value, .. } => {
            out.default = default.clone();
            out.const_value = const_value.clone();
            out.enum_strings = one_of.clone();
        }
        Type::Integer { default, one_of, .. } => {
            out.default = default.map(|d| d.to_string());
            out.enum_ints = one_of.clone();
        }
        other => panic!("unexpected kind {other:?}"),
    }
    out
}

const WORDS: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "omega", "simple", "photo", "video", "link", "default",
    "custom", "managed", "premium", "gifted",
];

pub fn generate_ast(rng: &mut Rng) -> Ast {
    let pick_word = |rng: &mut Rng| WORDS[rng.below(WORDS.len())].to_string();
    let pick_values = |rng: &mut Rng, n: usize| -> Vec<String> {
        let mut v = Vec::new();
        while v.len() < n {
            let w = pick_word(rng);
            if !v.contains(&w) {
                v.push(w);
            }
        }
        v
    };
    match rng.below(10) {
        0 => Ast::Const(pick_word(rng)),
        1 => Ast::Default(pick_word(rng)),
        2 => Ast::ConditionalDefault {
            value: pick_word(rng),
            condition: "the user is premium".to_string(),
            trailing: rng.coin(),
        },
        3 => { let n = 2 + rng.below(3); Ast::Enumeration(pick_values(rng, n)) }
        4 => {
            let n = 2 + rng.below(2);
            let values = pick_values(rng, n);
            let d = values[0].clone();
            Ast::EnumWithDefault(values, d)
        }
        5 => { let n = 2 + rng.below(2); let v = pick_values(rng, n); let e = pick_word(rng); Ast::EnumWithExample(v, e) }
        6 => Ast::EnumWithSentinel { values: vec![1, 10, 100], sentinel: 0 },
        7 => Ast::IntArithmetic(vec![
            ("6 * 3600".to_string(), 21600),
            ("86400".to_string(), 86400),
            ("2 * 86400".to_string(), 172800),
        ]),
        8 => Ast::ConstWithExample(pick_word(rng), pick_word(rng)),
        _ => Ast::EnumWithConditionalDefault(
            pick_values(rng, 2),
            pick_word(rng),
            "the bot is a premium user".to_string(),
        ),
    }
}
