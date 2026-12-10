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
    UnlessDefault { value: String, condition: String },
    IntOverflow(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Expected {
    pub const_value: Option<String>,
    pub default: Option<String>,
    pub enum_strings: Vec<String>,
    pub enum_ints: Vec<i64>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub min_len: Option<u64>,
    pub max_len: Option<u64>,
    pub diagnostics: Vec<&'static str>,
    pub diagnostic_messages: Vec<String>,
}

pub fn normalize(ast: &Ast) -> Expected {
    match ast {
        Ast::Const(v) => Expected {
            const_value: Some(v.clone()),
            enum_strings: vec![v.clone()],
            ..Default::default()
        },
        Ast::Default(v) => Expected { default: Some(v.clone()), ..Default::default() },
        Ast::ConditionalDefault { trailing, .. } => Expected {
            diagnostics: vec!["unresolved-conditional"],
            diagnostic_messages: vec![format!(
                "conditional default ({}) kept as prose, not a structured default",
                if *trailing { "when" } else { "if" }
            )],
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
            diagnostic_messages: vec![
                "conditional default (if) kept as prose, not a structured default".to_string(),
            ],
            ..Default::default()
        },
        Ast::UnlessDefault { .. } => Expected {
            diagnostics: vec!["unresolved-conditional"],
            diagnostic_messages: vec![
                "conditional default (unless) kept as prose, not a structured default"
                    .to_string(),
            ],
            ..Default::default()
        },
        Ast::IntOverflow(expr) => Expected {
            diagnostics: vec!["invalid-numeric-enum"],
            diagnostic_messages: vec![format!(
                "unparsable numeric enum item {:?}; kept unresolved",
                expr
            )],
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

fn join_values(_rng: &mut Rng, items: &[String]) -> String {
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
                1 => format!("Optional. Mode. By default, a {} mode is used.", v),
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
        Ast::UnlessDefault { value, condition } => {
            let q = quote(rng, value);
            (format!("Optional. Mode. Unless {condition}, defaults to {q}."), "String")
        }
        Ast::IntOverflow(expr) => {
            (format!("Period; must be one of {expr}, or 7."), "Integer")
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
    let parsed = match get(html) {
        Ok(p) => p,
        Err(_) => {
            return Expected { diagnostics: vec!["parse-error"], ..Default::default() };
        }
    };
    let ObjectData::Fields(fields) = &parsed.objects[0].data else {
        return Expected { diagnostics: vec!["parse-error"], ..Default::default() };
    };
    let mut out = Expected {
        diagnostics: parsed.diagnostics.iter().map(|d| d.kind).collect(),
        diagnostic_messages: parsed
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect(),
        ..Default::default()
    };
    match &fields[0].kind {
        Type::String { default, one_of, const_value, min_len, max_len, .. } => {
            out.default = default.clone();
            out.const_value = const_value.clone();
            out.enum_strings = one_of.clone();
            out.min_len = *min_len;
            out.max_len = *max_len;
        }
        Type::Integer { default, one_of, min, max, .. } => {
            out.default = default.map(|d| d.to_string());
            out.enum_ints = one_of.clone();
            out.min = *min;
            out.max = *max;
        }
        _ => {
            return Expected { diagnostics: vec!["parse-error"], ..Default::default() };
        }
    }
    out
}

pub fn random_word_public(rng: &mut Rng) -> String {
    random_word(rng)
}

fn random_word(rng: &mut Rng) -> String {
    const SYLLABLES: &[&str] = &[
        "al", "be", "cor", "da", "el", "fi", "gar", "he", "in", "jor", "ka", "lu", "men", "nor",
        "or", "pa", "quor", "ra", "sel", "tu", "um", "ve", "wo", "xa", "yo", "za",
    ];
    let n = 1 + (rng.next() as usize) % 3;
    let mut w = String::new();
    for _ in 0..n {
        w.push_str(SYLLABLES[(rng.next() as usize) % SYLLABLES.len()]);
    }
    w
}

pub fn generate_ast(rng: &mut Rng) -> Ast {
    let pick_word = |rng: &mut Rng| random_word(rng);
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
    match rng.below(12) {
        0 => Ast::Const(pick_word(rng)),
        1 => Ast::Default(pick_word(rng)),
        2 => Ast::ConditionalDefault {
            value: pick_word(rng),
            condition: rng
                .pick(&["the user is premium", "x is specified", "in private chats", "for channel admins"])
                .to_string(),
            trailing: rng.coin(),
        },
        3 => { let n = 2 + rng.below(4); Ast::Enumeration(pick_values(rng, n)) }
        4 => {
            let n = 2 + rng.below(3);
            let values = pick_values(rng, n);
            let d = values[rng.below(values.len())].clone();
            Ast::EnumWithDefault(values, d)
        }
        5 => {
            let n = 2 + rng.below(3);
            let values = pick_values(rng, n);
            let mut e = pick_word(rng);
            while values.contains(&e) {
                e = pick_word(rng);
            }
            Ast::EnumWithExample(values, e)
        }
        6 => {
            let base = [1i64, 2, 5, 10, 100, 1000];
            let start = rng.below(3);
            let count = 2 + rng.below(2);
            let values: Vec<i64> = base[start..start + count].to_vec();
            Ast::EnumWithSentinel { values, sentinel: rng.pick(&["0", "-1"]).parse::<i64>().unwrap() }
        }
        7 => {
            let factors = [60i64, 3600, 86400, 1000, 100];
            let mults = [1i64, 2, 6, 12, 24];
            let n = 2 + rng.below(3);
            let mut items = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            while items.len() < n {
                let (m, b) = (mults[rng.below(mults.len())], factors[rng.below(factors.len())]);
                let v = m * b;
                if seen.insert(v) {
                    let expr = match rng.below(3) {
                        0 => format!("{m} * {b}"),
                        1 => format!("({m} * {b})"),
                        _ => format!("{v} (0x{:X})", v),
                    };
                    items.push((expr, v));
                }
            }
            Ast::IntArithmetic(items)
        }
        8 => {
            let v = pick_word(rng);
            let mut e = pick_word(rng);
            while e == v {
                e = pick_word(rng);
            }
            Ast::ConstWithExample(v, e)
        }
        9 => {
            let n = 2 + rng.below(3);
            let values = pick_values(rng, n);
            let d = values[rng.below(values.len())].clone();
            Ast::EnumWithConditionalDefault(values, d, "the bot is a premium user".to_string())
        }
        10 => Ast::UnlessDefault {
            value: pick_word(rng),
            condition: "x is not specified".to_string(),
        },
        _ => Ast::IntOverflow(
            rng.pick(&["9223372036854775807 * 2", "3037000500 * 3037000500", "(9223372036854775807 * 2)"])
                .to_string(),
        ),
    }
}


/// Greedy token-deletion minimizer: keeps removing tokens while the
/// predicate (typically "still failing") holds. Predicate must be
/// failure-preserving by construction of the caller.
pub fn minimize<F: Fn(&str) -> bool>(desc: &str, still_fails: F) -> String {
    let mut tokens: Vec<&str> = desc.split_whitespace().collect();
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < tokens.len() {
            let mut trial = tokens.clone();
            trial.remove(i);
            let trial_desc = trial.join(" ");
            if still_fails(&trial_desc) {
                tokens = trial;
                changed = true;
            } else {
                i += 1;
            }
        }
    }
    tokens.join(" ")
}
