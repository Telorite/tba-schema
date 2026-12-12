// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Test-only validator for the reviewed, self-contained Draft 7 corpus.
use std::io::{self, BufRead};

// ---------------------------------------------------------------------------
// Exact decimal canonical form (shared policy with differential/run.py).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Canon {
    zero: bool,
    neg: bool,
    digits: String,
    e10: i128,
    overflow: bool,
}

/// Saturating exponent parser. Any nonzero mantissa with an exponent of more
/// than 38 significant digits is far outside every comparison domain, so the
/// exact value is unnecessary; the overflow flag makes the case Unsupported.
fn parse_exp(text: &str) -> (i128, bool) {
    let (neg, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return (0, true);
    }
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        return (0, false);
    }
    if trimmed.len() > 38 {
        return (if neg { i128::MIN } else { i128::MAX }, true);
    }
    let value: i128 = trimmed.parse().expect("<=38 digits fits i128");
    (if neg { -value } else { value }, false)
}

fn canon(token: &str) -> Canon {
    let neg = token.starts_with('-');
    let body = token.strip_prefix('-').unwrap_or(token);
    let (mantissa, exp_text) = match body.find(['e', 'E']) {
        Some(pos) => (&body[..pos], Some(&body[pos + 1..])),
        None => (body, None),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((a, b)) => (a, b),
        None => (mantissa, ""),
    };
    let digits = format!("{int_part}{frac_part}");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Canon {
            zero: true,
            neg: false,
            digits: String::new(),
            e10: 0,
            overflow: false,
        };
    }
    let (exp, overflow) = match exp_text {
        Some(text) => parse_exp(text),
        None => (0, false),
    };
    let mut e10 = exp.saturating_sub(frac_part.len() as i128);
    let trimmed = digits.trim_end_matches('0');
    let stripped = digits.len() - trimmed.len();
    e10 = e10.saturating_add(stripped as i128);
    Canon {
        zero: false,
        neg,
        digits: trimmed.to_owned(),
        e10,
        overflow,
    }
}

fn abs_ge_threshold(token: &str, threshold: &str) -> bool {
    let c = canon(token);
    if c.zero {
        return false;
    }
    if c.overflow {
        return true;
    }
    let adjusted = (c.digits.len() as i128).saturating_add(c.e10);
    if adjusted != threshold.len() as i128 {
        return adjusted > threshold.len() as i128;
    }
    if c.digits.len() >= threshold.len() {
        &c.digits[..threshold.len()] >= threshold
    } else {
        let mut padded = c.digits.clone();
        padded.push_str(&"0".repeat(threshold.len() - c.digits.len()));
        padded.as_str() >= threshold
    }
}

// ---------------------------------------------------------------------------
// Exact i128 guards over conjunctive schema positions.
// ---------------------------------------------------------------------------

fn int128_of(v: &serde_json::Value) -> Option<i128> {
    match v {
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i as i128)
            } else if let Some(u) = n.as_u64() {
                Some(u as i128)
            } else {
                n.to_string().parse::<i128>().ok()
            }
        }
        _ => None,
    }
}

fn multiple_violated(schema: &serde_json::Value, inst: &serde_json::Value) -> bool {
    if let (Some(i), Some(d)) = (
        int128_of(inst),
        schema.get("multipleOf").and_then(int128_of),
    ) {
        if d != 0 && i % d != 0 {
            return true;
        }
    }
    let Some(obj) = schema.as_object() else {
        return false;
    };
    if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
        if let Some(inst_obj) = inst.as_object() {
            for (k, sub) in props {
                if let Some(v) = inst_obj.get(k) {
                    if multiple_violated(sub, v) {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(items) = obj.get("items") {
        if let Some(arr) = inst.as_array() {
            match items {
                serde_json::Value::Array(tuple) => {
                    for (sub, v) in tuple.iter().zip(arr.iter()) {
                        if multiple_violated(sub, v) {
                            return true;
                        }
                    }
                    if let Some(add) = obj.get("additionalItems") {
                        if add.is_object() {
                            for v in arr.iter().skip(tuple.len()) {
                                if multiple_violated(add, v) {
                                    return true;
                                }
                            }
                        }
                    }
                }
                sub => {
                    for v in arr {
                        if multiple_violated(sub, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    let has_patterns = obj
        .get("patternProperties")
        .and_then(|v| v.as_object())
        .is_some_and(|p| !p.is_empty());
    if !has_patterns {
        if let Some(additional) = obj.get("additionalProperties") {
            if additional.is_object() {
                if let Some(inst_obj) = inst.as_object() {
                    let known: std::collections::HashSet<&String> = obj
                        .get("properties")
                        .and_then(|v| v.as_object())
                        .map(|p| p.keys().collect())
                        .unwrap_or_default();
                    for (k, v) in inst_obj {
                        if !known.contains(k) && multiple_violated(additional, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    if let Some(all) = obj.get("allOf").and_then(|v| v.as_array()) {
        for sub in all {
            if multiple_violated(sub, inst) {
                return true;
            }
        }
    }
    false
}

fn bound_violated(schema: &serde_json::Value, inst: &serde_json::Value) -> bool {
    if let Some(i) = int128_of(inst) {
        let le = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i <= b)
                .unwrap_or(true)
        };
        let ge = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i >= b)
                .unwrap_or(true)
        };
        let lt = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i < b)
                .unwrap_or(true)
        };
        let gt = |key: &str| {
            schema
                .get(key)
                .and_then(int128_of)
                .map(|b| i > b)
                .unwrap_or(true)
        };
        if !(le("maximum") && ge("minimum") && lt("exclusiveMaximum") && gt("exclusiveMinimum")) {
            return true;
        }
    }
    let Some(obj) = schema.as_object() else {
        return false;
    };
    if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
        if let Some(inst_obj) = inst.as_object() {
            for (k, sub) in props {
                if let Some(v) = inst_obj.get(k) {
                    if bound_violated(sub, v) {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(items) = obj.get("items") {
        if let Some(arr) = inst.as_array() {
            match items {
                serde_json::Value::Array(tuple) => {
                    for (sub, v) in tuple.iter().zip(arr.iter()) {
                        if bound_violated(sub, v) {
                            return true;
                        }
                    }
                    if let Some(add) = obj.get("additionalItems") {
                        if add.is_object() {
                            for v in arr.iter().skip(tuple.len()) {
                                if bound_violated(add, v) {
                                    return true;
                                }
                            }
                        }
                    }
                }
                sub => {
                    for v in arr {
                        if bound_violated(sub, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    // Draft 7: additionalProperties does not apply to properties matched by
    // patternProperties. Without a regex engine here, stay conservative: if
    // any patternProperties exist, delegate this level.
    let has_patterns = obj
        .get("patternProperties")
        .and_then(|v| v.as_object())
        .is_some_and(|p| !p.is_empty());
    if !has_patterns {
        if let Some(additional) = obj.get("additionalProperties") {
            if additional.is_object() {
                if let Some(inst_obj) = inst.as_object() {
                    let known: std::collections::HashSet<&String> = obj
                        .get("properties")
                        .and_then(|v| v.as_object())
                        .map(|p| p.keys().collect())
                        .unwrap_or_default();
                    for (k, v) in inst_obj {
                        if !known.contains(k) && bound_violated(additional, v) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    if let Some(all) = obj.get("allOf").and_then(|v| v.as_array()) {
        for sub in all {
            if bound_violated(sub, inst) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Stage 1.6 Unsupported policy.
// ---------------------------------------------------------------------------

const BOUND_KEYS: &[&str] = &["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"];
/// Keywords whose values are schemas (single / map / array positions).
/// Literal positions (const/enum/default/examples) and unknown keywords are
/// never traversed as schemas.
const SCHEMA_SINGLE_KEYS: &[&str] = &[
    "additionalItems",
    "additionalProperties",
    "contains",
    "propertyNames",
    "not",
    "if",
    "then",
    "else",
];
const SCHEMA_MAP_KEYS: &[&str] = &["properties", "patternProperties", "dependencies"];
const SCHEMA_ARRAY_KEYS: &[&str] = &["allOf", "anyOf", "oneOf"];
/// 2^127 - 2^75 (the f64 predecessor of 2^127).
const FLOAT_BAND_THRESHOLD: &str = "170141183460469193952755440758722396160";

fn walk_keys(v: &serde_json::Value) -> (bool, bool, bool, bool, bool) {
    type Flags = (bool, bool, bool, bool, bool);
    fn rec(v: &serde_json::Value, out: &mut Flags) {
        let Some(obj) = v.as_object() else {
            return;
        };
        for (k, val) in obj {
            if BOUND_KEYS.contains(&k.as_str()) {
                out.2 = true;
                if k.starts_with("exclusive") {
                    out.4 = true;
                }
                if let serde_json::Value::Number(n) = val {
                    if n.is_f64() {
                        out.1 = true;
                    }
                }
            }
            if k == "multipleOf" {
                out.3 = true;
                if let serde_json::Value::Number(n) = val {
                    if n.is_f64() {
                        out.1 = true;
                    }
                }
            }
            // Recurse only into actual subschema positions; literal values
            // and unknown keywords are not schemas.
            if SCHEMA_SINGLE_KEYS.contains(&k.as_str()) {
                rec(val, out);
            } else if SCHEMA_MAP_KEYS.contains(&k.as_str()) {
                if let Some(map) = val.as_object() {
                    for sub in map.values() {
                        rec(sub, out);
                    }
                }
            } else if k == "items" {
                match val {
                    serde_json::Value::Array(items) => {
                        for sub in items {
                            rec(sub, out);
                        }
                    }
                    _ => rec(val, out),
                }
            } else if SCHEMA_ARRAY_KEYS.contains(&k.as_str()) {
                if let Some(items) = val.as_array() {
                    for sub in items {
                        rec(sub, out);
                    }
                }
            }
        }
    }
    fn any_ref(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(m) => m.contains_key("$ref") || m.values().any(any_ref),
            serde_json::Value::Array(a) => a.iter().any(any_ref),
            _ => false,
        }
    }
    // Bound/multipleOf flags are schema-position aware (rec above). "$ref"
    // is deliberately document-wide: fastjsonschema's compiler scans the
    // whole schema document for references, including literal positions,
    // and tries to resolve them (external-validator limitation).
    let mut out = (any_ref(v), false, false, false, false);
    rec(v, &mut out);
    out
}

/// String-aware numeric token scan over raw JSON text: returns
/// (int_out_of_i128, int_outside_u64_i64, any_float_form,
///  underflow_or_band, int_at_least_2p53).
fn scan_numeric_tokens(text: &str) -> (bool, bool, bool, bool, bool) {
    let b = text.as_bytes();
    let mut out_int = false;
    let mut out_wide = false;
    let mut out_float = false;
    let mut out_band = false;
    let mut out_bigint = false;
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    while i < b.len() {
        let c = b[i] as char;
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            i += 1;
            continue;
        }
        let starts_number = c.is_ascii_digit()
            || (c == '-' && i + 1 < b.len() && (b[i + 1] as char).is_ascii_digit());
        if !starts_number {
            i += 1;
            continue;
        }
        let start = i;
        if c == '-' {
            i += 1;
        }
        while i < b.len() && (b[i] as char).is_ascii_digit() {
            i += 1;
        }
        let mut is_float = false;
        if i < b.len() && b[i] == b'.' {
            is_float = true;
            i += 1;
            while i < b.len() && (b[i] as char).is_ascii_digit() {
                i += 1;
            }
        }
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            is_float = true;
            i += 1;
            if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                i += 1;
            }
            while i < b.len() && (b[i] as char).is_ascii_digit() {
                i += 1;
            }
        }
        let tok = &text[start..i];
        if is_float {
            out_float = true;
            if !canon(tok).zero {
                let parsed = tok.parse::<f64>().ok();
                if parsed.is_none()
                    || parsed.is_some_and(|f| !f.is_finite() || f == 0.0)
                    || abs_ge_threshold(tok, FLOAT_BAND_THRESHOLD)
                {
                    out_band = true;
                }
            }
        } else {
            match tok.parse::<i128>() {
                Ok(v) => {
                    if v > u64::MAX as i128 || v < i64::MIN as i128 {
                        out_wide = true;
                    }
                    if v >= (1i128 << 53) || v <= -(1i128 << 53) {
                        out_bigint = true;
                    }
                }
                Err(_) => out_int = true,
            }
        }
    }
    (out_int, out_wide, out_float, out_band, out_bigint)
}

fn object_has_numeric_key(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    obj.keys()
        .any(|k| BOUND_KEYS.contains(&k.as_str()) || k == "multipleOf")
}

fn nonconjunctive_numeric(schema: &serde_json::Value) -> bool {
    fn walk(v: &serde_json::Value, conjunctive: bool) -> bool {
        match v {
            serde_json::Value::Object(obj) => {
                if !conjunctive && object_has_numeric_key(obj) {
                    return true;
                }
                let items = obj.get("items");
                for (k, val) in obj {
                    match k.as_str() {
                        "properties" => {
                            if let Some(props) = val.as_object() {
                                if props.values().any(|s| walk(s, conjunctive)) {
                                    return true;
                                }
                            }
                        }
                        "items" => match val {
                            serde_json::Value::Object(_) => {
                                if walk(val, conjunctive) {
                                    return true;
                                }
                            }
                            serde_json::Value::Array(branches) => {
                                if branches.iter().any(|s| walk(s, conjunctive)) {
                                    return true;
                                }
                            }
                            _ => {}
                        },
                        "additionalItems" => {
                            if val.is_object()
                                && matches!(items, Some(serde_json::Value::Array(_)))
                                && walk(val, conjunctive)
                            {
                                return true;
                            }
                        }
                        "allOf" => {
                            if let Some(branches) = val.as_array() {
                                if branches.iter().any(|s| walk(s, conjunctive)) {
                                    return true;
                                }
                            }
                        }
                        "additionalProperties" => {
                            if val.is_object() {
                                let has_patterns = obj
                                    .get("patternProperties")
                                    .and_then(|v| v.as_object())
                                    .is_some_and(|p| !p.is_empty());
                                if walk(val, conjunctive && !has_patterns) {
                                    return true;
                                }
                            }
                        }
                        "anyOf" | "oneOf" => {
                            if let Some(branches) = val.as_array() {
                                if branches.iter().any(|s| walk(s, false)) {
                                    return true;
                                }
                            }
                        }
                        "not" | "if" | "then" | "else" | "contains" => {
                            if val.is_object() && walk(val, false) {
                                return true;
                            }
                        }
                        "dependencies" => {
                            if let Some(deps) = val.as_object() {
                                if deps.values().any(|s| s.is_object() && walk(s, false)) {
                                    return true;
                                }
                            }
                        }
                        "patternProperties" => {
                            if let Some(patterns) = val.as_object() {
                                if patterns.values().any(|s| walk(s, false)) {
                                    return true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                false
            }
            serde_json::Value::Array(a) => a.iter().any(|x| walk(x, conjunctive)),
            _ => false,
        }
    }
    walk(schema, true)
}

fn collect_numbers(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Number(n) => out.push(n.to_string()),
        serde_json::Value::Array(a) => {
            for x in a {
                collect_numbers(x, out);
            }
        }
        serde_json::Value::Object(m) => {
            for x in m.values() {
                collect_numbers(x, out);
            }
        }
        _ => {}
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum ExactRepr {
    Null,
    Bool(bool),
    String(String),
    Number {
        neg: bool,
        digits: String,
        e10: i128,
    },
    Array(Vec<ExactRepr>),
    Object(Vec<(String, ExactRepr)>),
}

fn exact_repr(v: &serde_json::Value) -> Option<ExactRepr> {
    match v {
        serde_json::Value::Null => Some(ExactRepr::Null),
        serde_json::Value::Bool(b) => Some(ExactRepr::Bool(*b)),
        serde_json::Value::String(s) => Some(ExactRepr::String(s.clone())),
        serde_json::Value::Number(n) => {
            let c = canon(&n.to_string());
            if c.overflow {
                None
            } else if c.zero {
                Some(ExactRepr::Number {
                    neg: false,
                    digits: String::new(),
                    e10: 0,
                })
            } else {
                Some(ExactRepr::Number {
                    neg: c.neg,
                    digits: c.digits,
                    e10: c.e10,
                })
            }
        }
        serde_json::Value::Array(a) => {
            let mut items = Vec::with_capacity(a.len());
            for x in a {
                items.push(exact_repr(x)?);
            }
            Some(ExactRepr::Array(items))
        }
        serde_json::Value::Object(m) => {
            let mut items = Vec::with_capacity(m.len());
            for (k, x) in m {
                items.push((k.clone(), exact_repr(x)?));
            }
            items.sort_by(|a, b| a.0.cmp(&b.0));
            Some(ExactRepr::Object(items))
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum NumberHash {
    F64(u64),
    U64(u64),
    I64(i64),
    Unit,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum HashRepr {
    Null,
    Bool(bool),
    String(String),
    Number(NumberHash),
    Array(Vec<HashRepr>),
    Object(Vec<(String, HashRepr)>),
}

fn number_hash(n: &serde_json::Number) -> NumberHash {
    if let Some(f) = n.as_f64() {
        return NumberHash::F64(f.to_bits());
    }
    if let Some(u) = n.as_u64() {
        return NumberHash::U64(u);
    }
    if let Some(i) = n.as_i64() {
        return NumberHash::I64(i);
    }
    NumberHash::Unit
}

fn hash_repr(v: &serde_json::Value) -> HashRepr {
    match v {
        serde_json::Value::Null => HashRepr::Null,
        serde_json::Value::Bool(b) => HashRepr::Bool(*b),
        serde_json::Value::String(s) => HashRepr::String(s.clone()),
        serde_json::Value::Number(n) => HashRepr::Number(number_hash(n)),
        serde_json::Value::Array(a) => HashRepr::Array(a.iter().map(hash_repr).collect()),
        serde_json::Value::Object(m) => {
            let mut items: Vec<(String, HashRepr)> =
                m.iter().map(|(k, x)| (k.clone(), hash_repr(x))).collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            HashRepr::Object(items)
        }
    }
}

fn hash_split(elements: &[serde_json::Value]) -> bool {
    // Group by exact value instead of comparing every pair: only the first
    // hash contribution per exact value needs to be retained.
    let mut first_hash_by_exact: std::collections::HashMap<ExactRepr, HashRepr> =
        std::collections::HashMap::new();
    for element in elements {
        let Some(exact) = exact_repr(element) else {
            continue;
        };
        let hashed = hash_repr(element);
        match first_hash_by_exact.get(&exact) {
            Some(previous) => {
                if *previous != hashed {
                    return true;
                }
            }
            None => {
                first_hash_by_exact.insert(exact, hashed);
            }
        }
    }
    false
}

fn unique_hash_unsupported(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Array(items) => {
            if items.len() > 15 && hash_split(items) {
                return true;
            }
            items.iter().any(unique_hash_unsupported)
        }
        serde_json::Value::Object(map) => map.values().any(unique_hash_unsupported),
        _ => false,
    }
}

type ConstValues = Vec<(bool, Vec<String>)>;

fn collect_equality(schema: &serde_json::Value) -> (ConstValues, Vec<Vec<String>>, bool, bool) {
    fn rec(
        v: &serde_json::Value,
        consts: &mut ConstValues,
        enums: &mut Vec<Vec<String>>,
        unique: &mut bool,
        type_integer: &mut bool,
    ) {
        let Some(obj) = v.as_object() else {
            return;
        };
        for (k, val) in obj {
            match k.as_str() {
                "const" => {
                    match val {
                        serde_json::Value::Number(n) => {
                            consts.push((true, vec![n.to_string()]));
                        }
                        serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
                            let mut nums = Vec::new();
                            collect_numbers(val, &mut nums);
                            consts.push((false, nums));
                        }
                        _ => {}
                    }
                    continue;
                }
                "enum" => {
                    if let Some(values) = val.as_array() {
                        let mut nums = Vec::new();
                        for item in values {
                            collect_numbers(item, &mut nums);
                        }
                        enums.push(nums);
                    }
                    continue;
                }
                "uniqueItems" => {
                    if matches!(val, serde_json::Value::Bool(true)) {
                        *unique = true;
                    }
                }
                "type" => match val {
                    serde_json::Value::String(s) if s == "integer" => {
                        *type_integer = true;
                    }
                    serde_json::Value::Array(items)
                        if items.iter().any(
                            |x| matches!(x, serde_json::Value::String(s) if s == "integer"),
                        ) =>
                    {
                        *type_integer = true;
                    }
                    _ => {}
                },
                "default" | "examples" => continue,
                _ => {}
            }
            // Recurse only into actual subschema positions. Literal values,
            // propertyNames (key strings, not instance numbers), definitions,
            // and unknown keywords are not numeric-equality positions.
            if SCHEMA_SINGLE_KEYS.contains(&k.as_str()) && k != "propertyNames" {
                rec(val, consts, enums, unique, type_integer);
            } else if SCHEMA_MAP_KEYS.contains(&k.as_str()) {
                if let Some(map) = val.as_object() {
                    for sub in map.values() {
                        rec(sub, consts, enums, unique, type_integer);
                    }
                }
            } else if k == "items" {
                match val {
                    serde_json::Value::Array(items) => {
                        for sub in items {
                            rec(sub, consts, enums, unique, type_integer);
                        }
                    }
                    _ => rec(val, consts, enums, unique, type_integer),
                }
            } else if SCHEMA_ARRAY_KEYS.contains(&k.as_str()) {
                if let Some(items) = val.as_array() {
                    for sub in items {
                        rec(sub, consts, enums, unique, type_integer);
                    }
                }
            }
        }
    }
    let mut consts = Vec::new();
    let mut enums = Vec::new();
    let mut unique = false;
    let mut type_integer = false;
    rec(
        schema,
        &mut consts,
        &mut enums,
        &mut unique,
        &mut type_integer,
    );
    (consts, enums, unique, type_integer)
}

fn is_float_form(token: &str) -> bool {
    token.contains('.') || token.contains('e') || token.contains('E')
}

fn exact_eq(a: &str, b: &str) -> Option<bool> {
    let ca = canon(a);
    let cb = canon(b);
    if ca.overflow || cb.overflow {
        return None;
    }
    if ca.zero || cb.zero {
        return Some(ca.zero && cb.zero);
    }
    Some(ca.neg == cb.neg && ca.digits == cb.digits && ca.e10 == cb.e10)
}

/// CPython int/float comparison: the float is compared by its exact value.
fn py_int_eq_f64(integer: i128, value: f64) -> bool {
    if !value.is_finite() || value.fract() != 0.0 {
        return false;
    }
    if !(-(2f64.powi(127))..2f64.powi(127)).contains(&value) {
        return false;
    }
    (value as i128) == integer
}

fn py_eq(a: &str, b: &str) -> Option<bool> {
    let a_int = !is_float_form(a);
    let b_int = !is_float_form(b);
    if a_int && b_int {
        let va: i128 = a.parse().ok()?;
        let vb: i128 = b.parse().ok()?;
        return Some(va == vb);
    }
    if !a_int && !b_int {
        let fa: f64 = a.parse().ok()?;
        let fb: f64 = b.parse().ok()?;
        if !fa.is_finite() || !fb.is_finite() {
            return None;
        }
        return Some(fa == fb);
    }
    let (integer, value) = if a_int {
        (a.parse::<i128>().ok()?, b.parse::<f64>().ok()?)
    } else {
        (b.parse::<i128>().ok()?, a.parse::<f64>().ok()?)
    };
    if !value.is_finite() {
        return None;
    }
    Some(py_int_eq_f64(integer, value))
}

enum CmpValue {
    U64(u64),
    I64(i64),
    F64(f64),
}

fn cmp_value(token: &str) -> Option<CmpValue> {
    if !is_float_form(token) {
        let value: i128 = token.parse().ok()?;
        if !token.starts_with('-') && (0..=u64::MAX as i128).contains(&value) {
            return Some(CmpValue::U64(value as u64));
        }
        if token.starts_with('-') && (i64::MIN as i128..=0).contains(&value) {
            return Some(CmpValue::I64(value as i64));
        }
    }
    let f: f64 = token.parse().ok()?;
    if !f.is_finite() {
        return None;
    }
    Some(CmpValue::F64(f))
}

fn u64_eq_f64(integer: u64, value: f64) -> bool {
    value.is_finite()
        && value.fract() == 0.0
        && (0.0..2f64.powi(64)).contains(&value)
        && (value as u64) == integer
}

fn i64_eq_f64(integer: i64, value: f64) -> bool {
    value.is_finite()
        && value.fract() == 0.0
        && (-(2f64.powi(63))..2f64.powi(63)).contains(&value)
        && (value as i64) == integer
}

fn cmp_eq(a: &str, b: &str) -> Option<bool> {
    use CmpValue::{F64, I64, U64};
    match (cmp_value(a)?, cmp_value(b)?) {
        (U64(x), U64(y)) => Some(x == y),
        (I64(x), I64(y)) => Some(x == y),
        (U64(x), I64(y)) => Some(y >= 0 && x == y as u64),
        (I64(x), U64(y)) => Some(x >= 0 && x as u64 == y),
        (U64(x), F64(y)) => Some(u64_eq_f64(x, y)),
        (I64(x), F64(y)) => Some(i64_eq_f64(x, y)),
        (F64(x), U64(y)) => Some(u64_eq_f64(y, x)),
        (F64(x), I64(y)) => Some(i64_eq_f64(y, x)),
        (F64(x), F64(y)) => Some(x == y),
    }
}

fn scalar_eq(a: &str, b: &str) -> Option<bool> {
    let fa: f64 = a.parse().ok()?;
    let fb: f64 = b.parse().ok()?;
    if !fa.is_finite() || !fb.is_finite() {
        return None;
    }
    Some((fa - fb).abs() < f64::EPSILON)
}

fn unsafe_pair(a: &str, b: &str, scalar: bool) -> bool {
    let ca = canon(a);
    let cb = canon(b);
    if ca.overflow || cb.overflow {
        return true;
    }
    let exact = exact_eq(a, b);
    let python = py_eq(a, b);
    let rust = if scalar {
        scalar_eq(a, b)
    } else {
        cmp_eq(a, b)
    };
    match (exact, python, rust) {
        (Some(e), Some(p), Some(r)) => !(e == p && e == r),
        _ => true,
    }
}

fn equality_unsupported(schema: &serde_json::Value, instance: &serde_json::Value) -> bool {
    let (consts, enums, unique, type_integer) = collect_equality(schema);
    let mut instance_nums = Vec::new();
    collect_numbers(instance, &mut instance_nums);
    // Deduplicate raw tokens before pairwise simulation: identical tokens
    // have identical comparator outcomes, so repeats add no information.
    let mut instance_tokens = instance_nums.clone();
    instance_tokens.sort();
    instance_tokens.dedup();
    for (scalar, values) in &consts {
        let mut schema_tokens = values.clone();
        schema_tokens.sort();
        schema_tokens.dedup();
        for a in &schema_tokens {
            for b in &instance_tokens {
                if unsafe_pair(a, b, *scalar) {
                    return true;
                }
            }
        }
    }
    for values in &enums {
        let mut schema_tokens = values.clone();
        schema_tokens.sort();
        schema_tokens.dedup();
        for a in &schema_tokens {
            for b in &instance_tokens {
                if unsafe_pair(a, b, false) {
                    return true;
                }
            }
        }
    }
    if unique {
        for (idx, a) in instance_tokens.iter().enumerate() {
            for b in &instance_tokens[idx + 1..] {
                if unsafe_pair(a, b, false) {
                    return true;
                }
            }
        }
        if unique_hash_unsupported(instance) {
            return true;
        }
    }
    if type_integer {
        for token in &instance_tokens {
            if !is_float_form(token) {
                continue;
            }
            let c = canon(token);
            if c.overflow {
                return true;
            }
            let exact_integer = c.zero || c.e10 >= 0;
            let value: f64 = match token.parse() {
                Ok(v) => v,
                Err(_) => return true,
            };
            if !value.is_finite() || exact_integer != (value.fract() == 0.0) {
                return true;
            }
        }
    }
    false
}

fn numeric_unsupported(
    schema: &serde_json::Value,
    instance: &serde_json::Value,
    schema_line: &str,
    instance_line: &str,
) -> bool {
    let (has_ref, has_float_bound, has_bound, has_multiple, has_exclusive) = walk_keys(schema);
    if has_ref || has_float_bound {
        return true;
    }
    if nonconjunctive_numeric(schema) {
        return true;
    }
    let (s_int, s_wide, _s_float, s_band, _s_big) = scan_numeric_tokens(schema_line);
    let (i_int, i_wide, i_float, i_band, i_big) = scan_numeric_tokens(instance_line);
    if has_exclusive && (s_wide || i_wide) {
        return true;
    }
    if s_int || i_int || s_band || i_band {
        return true;
    }
    if has_multiple && i_big {
        return true;
    }
    if (has_bound || has_multiple) && i_float {
        return true;
    }
    equality_unsupported(schema, instance)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lock().lines();
    let schema_line = lines.next().ok_or("missing schema line")??;
    let instance_line = lines.next().ok_or("missing instance line")??;
    let schema: serde_json::Value = serde_json::from_str(&schema_line)?;
    let instance: serde_json::Value = serde_json::from_str(&instance_line)?;
    if lines.next().is_some() {
        return Err("unexpected input line".into());
    }
    if numeric_unsupported(&schema, &instance, &schema_line, &instance_line) {
        println!("unsupported");
        return Ok(());
    }
    if bound_violated(&schema, &instance) || multiple_violated(&schema, &instance) {
        println!("false");
        return Ok(());
    }
    // Draft 7 is enforced even when $schema is absent; auto-detection would
    // otherwise select 2020-12 and reject an items tuple.
    let validator = jsonschema::options()
        .with_draft(jsonschema::Draft::Draft7)
        .build(&schema)?;
    println!("{}", validator.is_valid(&instance));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponent_and_zero_are_exact_or_overflow() {
        assert!(canon("0e9223372036854775808").zero);
        assert!(!canon("0e9223372036854775808").overflow);
        assert!(canon("1e999999999999999999999999999999999999999").overflow);
        assert!(canon("1e-999999999999999999999999999999999999999").overflow);
        assert_eq!(canon("1E+2").digits, "1");
        assert_eq!(canon("1E+2").e10, 2);
        assert_eq!(exact_eq("1e2", "100"), Some(true));
        assert_eq!(exact_eq("1.0000000000000001", "1"), Some(false));
        assert_eq!(exact_eq("-0.0", "0"), Some(true));
    }

    #[test]
    fn threshold_boundaries_are_exact() {
        assert!(!abs_ge_threshold(
            "170141183460469193952755440758722396159.0",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(abs_ge_threshold(
            "170141183460469193952755440758722396160.0",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(abs_ge_threshold(
            "170141183460469193952755440758722396161.0",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(!abs_ge_threshold(
            "-170141183460469193952755440758722396159.0",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(abs_ge_threshold(
            "-170141183460469193952755440758722396160.0",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(!abs_ge_threshold("0e999", FLOAT_BAND_THRESHOLD));
        assert!(abs_ge_threshold("1e999", FLOAT_BAND_THRESHOLD));
        assert!(abs_ge_threshold(
            "170141183460469193952755440758722396160",
            FLOAT_BAND_THRESHOLD
        ));
        assert!(!abs_ge_threshold(
            "170141183460469193952755440758722396159",
            FLOAT_BAND_THRESHOLD
        ));
    }

    #[test]
    fn hash_partition_only_when_contributions_differ() {
        for text in [
            "[0.0,-0.0,100,101,102,103,104,105,106,107,108,109,110,111,112,113]",
            "[0,-0.0,100,101,102,103,104,105,106,107,108,109,110,111,112,113]",
            "[[-0.0],[0.0],100,101,102,103,104,105,106,107,108,109,110,111,112,113]",
        ] {
            let value: serde_json::Value = serde_json::from_str(text).unwrap();
            assert!(unique_hash_unsupported(&value), "{text}");
        }
        for text in [
            "[0,-0,100,101,102,103,104,105,106,107,108,109,110,111,112,113]",
            "[1,1.0,100,101,102,103,104,105,106,107,108,109,110,111,112,113]",
        ] {
            let value: serde_json::Value = serde_json::from_str(text).unwrap();
            assert!(!unique_hash_unsupported(&value), "{text}");
        }
    }

    #[test]
    fn literal_positions_are_not_schema_positions() {
        // Bound-shaped keys inside a const literal are instance data, not
        // schema keywords. "$ref" remains document-wide because
        // fastjsonschema scans the whole schema document for references.
        let literal: serde_json::Value =
            serde_json::from_str(r#"{"const":{"$ref":"x","minimum":1.5,"multipleOf":0.5}}"#)
                .unwrap();
        assert_eq!(walk_keys(&literal), (true, false, false, false, false));
        // The same keys at a real schema position are detected.
        let schema: serde_json::Value = serde_json::from_str(r#"{"not":{"minimum":1.5}}"#).unwrap();
        assert_eq!(walk_keys(&schema), (false, true, true, false, false));
        let with_ref: serde_json::Value = serde_json::from_str("{\"$ref\":\"#/x\"}").unwrap();
        assert!(walk_keys(&with_ref).0);
    }

    #[test]
    fn comparator_models_match_boundary_pairs() {
        assert_eq!(py_eq("1", "1.0"), Some(true));
        assert_eq!(py_eq("1.0000000000000001", "1"), Some(true));
        assert_eq!(cmp_eq("1", "1.0"), Some(true));
        assert_eq!(cmp_eq("9007199254740993", "9007199254740992"), Some(false));
        assert_eq!(scalar_eq("1", "1.0000000000000001"), Some(true));
        assert_eq!(scalar_eq("0.3", "0.30000000000000004"), Some(true));
        assert_eq!(scalar_eq("1", "2"), Some(false));
        assert!(unsafe_pair("1", "1.0000000000000001", true));
        assert!(!unsafe_pair("1", "1.0", true));
    }
}
