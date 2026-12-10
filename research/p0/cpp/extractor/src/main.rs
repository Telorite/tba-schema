//! Independent semantic extractor for the official Telegram Bot API
//! C++ server (pinned sources). Produces an Observed IR JSON with
//! per-fact provenance from Clang AST dumps. No documented-IR data
//! is consulted during extraction.
//!
//! Pipeline: inventory (init_methods registrations) -> const table
//! (Client.h) -> helper classification (AST bodies) -> per-handler
//! facts (arg reads, rejects, delegates) -> Json* serializers.

use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

const SERVER_COMMIT: &str = "5df614c91dab8662cfbb24a501ec89949fdcfebb";
const TD_COMMIT: &str = "f10611ee1f03f91ddae8185483a1ccfd3d664668";
const CLIENT_CPP_SHA256: &str =
    "e9f7549116ac31fdfe7a66d49265aa482133c24309aea9aa088c7aa820f27cd6";

// ---------- generic AST walk helpers ----------

fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(_) => {
            out.push(v);
            if let Value::Object(m) = v {
                for x in m.values() {
                    walk(x, out);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                walk(x, out);
            }
        }
        _ => {}
    }
}

fn kind(v: &Value) -> &str {
    v.get("kind").and_then(|k| k.as_str()).unwrap_or("")
}

fn line_of(v: &Value) -> Option<u64> {
    v.get("range")?
        .get("begin")?
        .get("line")?
        .as_u64()
}

fn str_lit(v: &Value) -> Option<String> {
    let raw = v.get("value")?.as_str()?;
    Some(raw.trim_matches('"').to_string())
}

fn decl_ref_name(v: &Value) -> Option<String> {
    v.get("referencedDecl")?
        .get("name")?
        .as_str()
        .map(|s| s.to_string())
}

/// First DeclRefExpr name anywhere in subtree (callee resolution).
fn callee_name(call: &Value) -> Option<String> {
    let inner = call.get("inner")?.as_array()?;
    let first = inner.first()?;
    let mut nodes = Vec::new();
    walk(first, &mut nodes);
    for n in nodes {
        if kind(n) == "DeclRefExpr" {
            if let Some(name) = decl_ref_name(n) {
                return Some(name);
            }
        }
        if kind(n) == "MemberExpr" {
            if let Some(m) = n.get("member").and_then(|m| m.get("name")).and_then(|s| s.as_str()) {
                return Some(m.to_string());
            }
            if let Some(s) = n.get("name").and_then(|s| s.as_str()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// Compact positional-arg representation for a call argument node.
fn arg_repr(a: &Value) -> String {
    // Unary minus on a literal: "-1" is UnaryOperator(-) over
    // IntegerLiteral(1); without this the sign is lost.
    if kind(a) == "UnaryOperator"
        && a.get("opcode").and_then(|o| o.as_str()) == Some("-")
    {
        let mut sub = Vec::new();
        walk(a, &mut sub);
        if let Some(lit) = sub
            .iter()
            .find(|x| kind(x) == "IntegerLiteral")
            .and_then(|x| x.get("value").and_then(|v| v.as_str()))
        {
            return format!("int:-{lit}");
        }
    }
    let mut nodes = Vec::new();
    walk(a, &mut nodes);
    let mut parts: Vec<String> = Vec::new();
    for n in nodes {
        match kind(n) {
            "StringLiteral" => {
                if let Some(s) = str_lit(n) {
                    parts.push(format!("str:{s}"));
                }
            }
            "IntegerLiteral" => {
                if let Some(s) = n.get("value").and_then(|v| v.as_str()) {
                    parts.push(format!("int:{s}"));
                }
            }
            "FloatingLiteral" => {
                if let Some(s) = n.get("value").and_then(|v| v.as_str()) {
                    parts.push(format!("float:{s}"));
                }
            }
            "DeclRefExpr" => {
                if let Some(s) = decl_ref_name(n) {
                    parts.push(format!("ref:{s}"));
                }
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        kind(a).to_string()
    } else {
        parts.join("+")
    }
}

// ---------- compile DB / clang dumps ----------

fn compile_arguments(entry: &Value) -> Vec<String> {
    let argv: Vec<String> = if let Some(args) = entry.get("arguments").and_then(|a| a.as_array()) {
        args.iter().filter_map(|a| a.as_str().map(|s| s.to_string())).collect()
    } else if let Some(cmd) = entry.get("command").and_then(|c| c.as_str()) {
        // Minimal shell split sufficient for compile_commands entries
        // (no quoted tokens with spaces occur in this project DB).
        cmd.split_whitespace().map(|s| s.to_string()).collect()
    } else {
        vec![]
    };
    let mut result = Vec::new();
    let mut skip_next = false;
    for arg in argv {
        if skip_next {
            skip_next = false;
            continue;
        }
        match arg.as_str() {
            "-o" | "-MF" | "-MT" | "-MQ" => skip_next = true,
            "-c" | "-MD" | "-MMD" | "-MP" => {}
            _ => result.push(arg),
        }
    }
    result
}

struct Ctx {
    root: PathBuf,
    dump_dir: PathBuf,
    entry_dir: String,
    entry_args: Vec<String>,
    refresh: bool,
    line_starts: Vec<usize>,
}

impl Ctx {
    /// Line (1-based) for a node in Client.cpp: explicit `line`
    /// when Clang emitted it, else binary search on byte offset
    /// (Clang JSON omits unchanged line/col fields).
    fn line_at(&self, v: &Value) -> Option<u64> {
        let begin = v.get("range")?.get("begin")?;
        if let Some(line) = begin.get("line").and_then(|l| l.as_u64()) {
            return Some(line);
        }
        let offset = begin.get("offset")?.as_u64()? as usize;
        match self.line_starts.binary_search(&offset) {
            Ok(i) => Some(i as u64 + 1),
            Err(i) => Some(i as u64),
        }
    }

    fn dump(&self, filter: &str) -> Result<Vec<Value>, String> {
        let sanitized: String = filter
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
            .collect();
        let cache = self.dump_dir.join(format!("{sanitized}.json"));
        if cache.exists() && !self.refresh {
            let text = std::fs::read_to_string(&cache).map_err(|e| e.to_string())?;
            return Ok(serde_json::from_str(&text).map_err(|e| e.to_string())?);
        }
        let mut cmd = Command::new("/usr/bin/clang++");
        cmd.args(&self.entry_args)
            .args(["-Xclang", "-ast-dump=json", "-Xclang", &format!("-ast-dump-filter={filter}"), "-fsyntax-only"])
            .current_dir(&self.entry_dir);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "clang dump failed for {filter}: {}",
                String::from_utf8_lossy(&out.stderr)[..400.min(out.stderr.len())].to_string()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut objs = Vec::new();
        let mut stream = serde_json::Deserializer::from_str(&text).into_iter::<Value>();
        while let Some(v) = stream.next() {
            objs.push(v.map_err(|e| e.to_string())?);
        }
        std::fs::create_dir_all(&self.dump_dir).map_err(|e| e.to_string())?;
        std::fs::write(&cache, serde_json::to_string(&objs).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok(objs)
    }
}

// ---------- const table (Client.h textual, evaluated) ----------

fn eval_int_expr(expr: &str, consts: &BTreeMap<String, i64>, depth: usize) -> Option<i64> {
    if depth > 8 {
        return None;
    }
    let expr = expr.trim().trim_end_matches(';');
    // shifts (below additive in C++ precedence)
    {
        let mut parens = 0i32;
        let bytes: Vec<char> = expr.chars().collect();
        let mut i = bytes.len();
        while i >= 2 {
            i -= 1;
            match bytes[i] {
                '(' => parens += 1,
                ')' => parens -= 1,
                '<' | '>' if parens == 0 && bytes[i] == bytes[i + 1] => {
                    let l: String = bytes[..i].iter().collect();
                    let r: String = bytes[i + 2..].iter().collect();
                    if let (Some(a), Some(b)) = (
                        eval_int_expr(&l, consts, depth + 1),
                        eval_int_expr(&r, consts, depth + 1),
                    ) {
                        return Some(if bytes[i] == '<' { a << b } else { a >> b });
                    }
                    return None;
                }
                _ => {}
            }
        }
    }
    // lowest precedence: + -
    let mut level = None;
    let mut parens = 0i32;
    let bytes: Vec<char> = expr.chars().collect();
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            '(' => parens += 1,
            ')' => parens -= 1,
            '+' | '-' if parens == 0 && i > 0 => {
                level = Some((i, bytes[i]));
                break;
            }
            _ => {}
        }
    }
    if let Some((i, op)) = level {
        let l: String = bytes[..i].iter().collect();
        let r: String = bytes[i + 1..].iter().collect();
        let (a, b) = (
            eval_int_expr(&l, consts, depth + 1)?,
            eval_int_expr(&r, consts, depth + 1)?,
        );
        return Some(if op == '+' { a + b } else { a - b });
    }
    let mut level = None;
    let mut parens = 0i32;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            '(' => parens += 1,
            ')' => parens -= 1,
            '*' | '/' if parens == 0 => {
                level = Some((i, bytes[i]));
                break;
            }
            _ => {}
        }
    }
    if let Some((i, op)) = level {
        let l: String = bytes[..i].iter().collect();
        let r: String = bytes[i + 1..].iter().collect();
        let (a, b) = (
            eval_int_expr(&l, consts, depth + 1)?,
            eval_int_expr(&r, consts, depth + 1)?,
        );
        return Some(if op == '*' { a * b } else if b != 0 { a / b } else { return None });
    }
    let t = expr.trim();
    if t.starts_with('(') && t.ends_with(')') {
        return eval_int_expr(&t[1..t.len() - 1], consts, depth + 1);
    }
    if let Ok(v) = t.parse::<i64>() {
        return Some(v);
    }
    if t.starts_with("0x") {
        if let Ok(v) = i64::from_str_radix(&t[2..], 16) {
            return Some(v);
        }
    }
    consts.get(t).copied()
}

fn const_table(client_h: &Path, client_cpp: &Path) -> BTreeMap<String, i64> {
    let mut consts = BTreeMap::new();
    for path in [client_h, client_cpp] {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or(line).trim();
            // static constexpr <type> NAME = EXPR;
            if let Some(rest) = line.strip_prefix("static constexpr") {
                if let Some(eq) = rest.find('=') {
                    let lhs: Vec<&str> = rest[..eq].split_whitespace().collect();
                    if let Some(name) = lhs.last() {
                        if let Some(v) = eval_int_expr(&rest[eq + 1..], &consts, 0) {
                            consts.insert(name.to_string(), v);
                        }
                    }
                }
            }
            // enum entry: NAME = EXPR,
            if line.starts_with(|c: char| c.is_ascii_uppercase() || c == '_') {
                let cleaned = line.trim_end_matches(',');
                if let Some((name, expr)) = cleaned.split_once('=') {
                    let name = name.trim();
                    if !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                    {
                        if let Some(v) = eval_int_expr(expr, &consts, 0) {
                            consts.insert(name.to_string(), v);
                        }
                    }
                }
            }
        }
    }
    consts
}

fn resolve_arg_repr(repr: &str, consts: &BTreeMap<String, i64>) -> String {
    if let Some(name) = repr.strip_prefix("ref:") {
        if let Some(v) = consts.get(name) {
            return format!("{v}/*{name}*/");
        }
    }
    repr.to_string()
}

// ---------- IR output types ----------

#[derive(Serialize, Clone)]
struct Fact {
    field: String,
    helper: String,
    args: Vec<String>,
    line: Option<u64>,
    via: String,
}

#[derive(Serialize, Clone)]
struct RejectFact {
    line: Option<u64>,
    error_code: Option<String>,
    messages: Vec<String>,
}

#[derive(Serialize, Clone)]
struct MethodFact {
    registered_name: String,
    handler: String,
    provenance_line: Option<u64>,
    arg_reads: Vec<Fact>,
    downstream_arg_reads: Vec<Fact>,
    rejects: Vec<RejectFact>,
    delegates: Vec<String>,
}

#[derive(Serialize, Clone)]
struct HelperFact {
    name: String,
    kind: String,
    patterns: Vec<String>,
}

#[derive(Serialize, Clone)]
struct SerializerField {
    key: String,
    line: Option<u64>,
    conditions: Vec<u64>,
}

#[derive(Serialize, Clone)]
struct SerializerFact {
    class: String,
    fields: Vec<SerializerField>,
}

#[derive(Serialize)]
struct ObservedIr {
    source: BTreeMap<String, String>,
    consts: BTreeMap<String, i64>,
    helpers: Vec<HelperFact>,
    methods: Vec<MethodFact>,
    serializers: Vec<SerializerFact>,
    diagnostics: Vec<String>,
}

// ---------- extraction stages ----------

fn inventory(ctx: &Ctx) -> Result<Vec<(String, String, Option<u64>)>, String> {
    let objs = ctx.dump("Client::init_methods")?;
    let arr = Value::Array(objs);
    let mut nodes = Vec::new();
    walk(&arr, &mut nodes);
    let mut pairs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for n in nodes {
        if !matches!(kind(n), "CXXMemberCallExpr" | "CallExpr") {
            continue;
        }
        let mut sub = Vec::new();
        walk(n, &mut sub);
        let method = sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s));
        let handler = sub
            .iter()
            .filter(|x| kind(x) == "DeclRefExpr")
            .filter_map(|x| decl_ref_name(x))
            .find(|name| name.starts_with("process_"));
        if let (Some(m), Some(h)) = (method, handler) {
            if seen.insert(m.clone()) {
                pairs.push((m, h, ctx.line_at(n)));
            }
        }
    }
    pairs.sort();
    Ok(pairs)
}

fn classify_helper(ctx: &Ctx, name: &str, diagnostics: &mut Vec<String>) -> HelperFact {
    let filter = format!("Client::{name}");
    let objs = match ctx.dump(&filter) {
        Ok(o) => o,
        Err(e) => {
            diagnostics.push(format!("helper {name}: dump failed: {e}"));
            return HelperFact { name: name.into(), kind: "dump-failed".into(), patterns: vec![] };
        }
    };
    let arr = Value::Array(objs);
    let mut all_nodes = Vec::new();
    walk(&arr, &mut all_nodes);
    // Scope to the definition body of this helper only: filtered
    // dumps also contain neighbouring declarations/definitions
    // whose patterns must not leak into the classification.
    let mut nodes = Vec::new();
    let mut scoped = false;
    for n in &all_nodes {
        if kind(n) == "CXXMethodDecl"
            && n.get("name").and_then(|v| v.as_str()) == Some(name)
            && n.get("inner").and_then(|i| i.as_array()).is_some_and(|a| {
                a.iter().any(|c| kind(c) == "CompoundStmt")
            })
        {
            walk(n, &mut nodes);
            scoped = true;
        }
    }
    if !scoped {
        diagnostics.push(format!("helper {name}: definition body not found in dump"));
        return HelperFact { name: name.into(), kind: "no-definition".into(), patterns: vec![] };
    }
    let mut patterns: Vec<String> = Vec::new();
    let mut has = |label: &str, cond: bool, patterns: &mut Vec<String>| {
        if cond {
            patterns.push(label.to_string());
        }
    };
    let any_callee = |pred: &dyn Fn(&str) -> bool| {
        nodes.iter().any(|n| {
            matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXConstructExpr")
                && callee_name(n).is_some_and(|c| pred(&c))
        })
    };
    let any_kind_substr = |needle: &str| {
        let text = nodes.iter().map(|n| kind(n)).collect::<Vec<_>>().join(" ");
        text.contains(needle)
    };
    has("clamp", any_callee(&|c| c == "clamp"), &mut patterns);
    has("status-error", any_callee(&|c| c.contains("Error")), &mut patterns);
    has("empty-check", nodes.iter().any(|n| kind(n) == "MemberExpr" && n.get("name").and_then(|s| s.as_str()) == Some("empty")), &mut patterns);
    has("to-integer", any_callee(&|c| c.contains("to_integer")), &mut patterns);
    has("to-double", any_callee(&|c| c.contains("to_double")), &mut patterns);
    has("json-decode", any_callee(&|c| c.contains("json") || c.contains("Json")), &mut patterns);
    has("bool-literals", nodes.iter().any(|n| kind(n) == "StringLiteral" && str_lit(n).as_deref() == Some("true")), &mut patterns);
    let _ = any_kind_substr;
    let kind = if patterns.contains(&"clamp".to_string()) {
        "clamp"
    } else if patterns.contains(&"status-error".to_string()) && patterns.contains(&"empty-check".to_string()) {
        "reject-if-empty"
    } else if patterns.contains(&"status-error".to_string()) {
        "reject"
    } else if patterns.contains(&"empty-check".to_string()) {
        "default-if-empty"
    } else if patterns.contains(&"bool-literals".to_string()) {
        "coerce-bool"
    } else {
        "delegate-or-unknown"
    };
    if kind == "delegate-or-unknown" {
        diagnostics.push(format!("helper {name}: classification undetermined (patterns={patterns:?})"));
    }
    HelperFact { name: name.into(), kind: kind.into(), patterns }
}

fn discover_helpers(client_h: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(client_h) else { return vec![] };
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("static") {
            continue;
        }
        let Some(paren) = line.find('(') else { continue };
        let before = &line[..paren];
        let Some(name) = before.split_whitespace().last() else { continue };
        let name = name.trim_end_matches('*').trim_start_matches('*').trim();
        if name.starts_with("get_") || name.starts_with("check_") || name == "to_bool" {
            out.insert(name.to_string());
        }
    }
    out.into_iter().collect()
}

fn handler_facts(
    ctx: &Ctx,
    handler: &str,
    helpers: &HashMap<String, String>,
    consts: &BTreeMap<String, i64>,
) -> (Vec<Fact>, Vec<RejectFact>, Vec<String>, Vec<String>) {
    let filter = format!("Client::{handler}");
    let mut diagnostics: Vec<String> = Vec::new();
    let objs = match ctx.dump(&filter) {
        Ok(o) => o,
        Err(e) => {
            diagnostics.push(format!("handler {handler}: dump failed: {e}"));
            return (vec![], vec![], vec![], diagnostics);
        }
    };
    let arr = Value::Array(objs);
    let mut nodes = Vec::new();
    walk(&arr, &mut nodes);
    let mut arg_reads: Vec<Fact> = Vec::new();
    let mut rejects: Vec<RejectFact> = Vec::new();
    let mut delegates: BTreeSet<String> = BTreeSet::new();
    let mut seen = std::collections::HashSet::new();
    for n in nodes.iter().copied() {
        if !matches!(kind(n), "CallExpr" | "CXXMemberCallExpr") {
            continue;
        }
        let Some(callee) = callee_name(n) else { continue };
        let inner: Vec<&Value> = n.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
        let args: Vec<String> = inner.iter().skip(1).map(|a| {
            let r = arg_repr(a);
            let r = resolve_arg_repr(&r, consts);
            // Clang-materialized declaration defaults for
            // get_integer_arg bounds (numeric_limits min/max).
            if r == "ref:min" {
                "unbounded-min".to_string()
            } else if r == "ref:max" {
                "unbounded-max".to_string()
            } else {
                r
            }
        }).collect();
        let line = ctx.line_at(n);
        let first_is_query = args.first().is_some_and(|a| a.contains("query"));
        if helpers.contains_key(&callee) && first_is_query {
            // arg[1] (index 1 in args after query repr at 0, or field at 0 for direct calls)
            let field = inner
                .iter()
                .skip(1)
                .find_map(|a| {
                    let mut sub = Vec::new();
                    walk(a, &mut sub);
                    sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s))
                });
            if let Some(field) = field {
                let key = format!("{callee}:{field}:{:?}", args);
                if seen.insert(key) {
                    arg_reads.push(Fact { field, helper: callee.clone(), args, line, via: String::new() });
                }
                continue;
            }
        }
        if callee == "arg" {
            if let Some(field) = inner.iter().skip(1).find_map(|a| {
                let mut sub = Vec::new();
                walk(a, &mut sub);
                sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s))
            }) {
                let key = format!("direct:{field}");
                if seen.insert(key) {
                    arg_reads.push(Fact { field, helper: "direct-query-arg".into(), args, line, via: String::new() });
                }
            }
            continue;
        }
        if callee.starts_with("do_") || callee.starts_with("process_") {
            delegates.insert(callee.clone());
            continue;
        }
        // Query-derived parser helpers without a field literal
        // (get_input_message_text(query), get_formatted_text(...),
        // get_reply_parameters(...)) are delegation edges: their
        // own arg reads are collected by downstream expansion.
        if helpers.contains_key(&callee) {
            delegates.insert(callee.clone());
            continue;
        }
    }
    // Status::Error constructions anywhere in handler -> rejects.
    for n in nodes.iter() {
        if matches!(kind(n), "CallExpr" | "CXXMemberCallExpr" | "CXXConstructExpr") {
            if callee_name(n).is_some_and(|c| c.contains("Error")) {
                let mut sub = Vec::new();
                walk(n, &mut sub);
                let code = sub
                    .iter()
                    .find(|x| kind(x) == "IntegerLiteral")
                    .and_then(|x| x.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()));
                let messages: Vec<String> = sub
                    .iter()
                    .filter(|x| kind(x) == "StringLiteral")
                    .filter_map(|x| str_lit(x))
                    .collect();
                rejects.push(RejectFact { line: ctx.line_at(n), error_code: code, messages });
            }
        }
    }
    (arg_reads, rejects, delegates.into_iter().collect(), diagnostics)
}

fn serializer_fields(ctx: &Ctx, class: &str) -> (Vec<SerializerField>, Vec<String>) {
    let filter = format!("Client::{class}");
    let objs = match ctx.dump(&filter) {
        Ok(o) => o,
        Err(e) => {
            return (vec![], vec![format!("serializer {class}: dump failed: {e}")]);
        }
    };
    // Walk with an IfStmt condition stack (line numbers).
    fn walk_if(v: &Value, conds: &mut Vec<u64>, out: &mut Vec<SerializerField>, ctx: &Ctx) {
        match v {
            Value::Object(_) => {
                let k = kind(v);
                if k == "IfStmt" {
                    let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    if let Some(cond) = inner.first() {
                        conds.push(ctx.line_at(cond).unwrap_or(0));
                        for child in inner.iter().skip(1) {
                            walk_if(child, conds, out, ctx);
                        }
                        conds.pop();
                        return;
                    }
                }
                // object("key", v) is a call through the JsonObjectScope
                // lambda: CXXOperatorCallExpr to operator() returning
                // JsonObjectScope& (or a plain `object` declref).
                let is_object_write = matches!(k, "CallExpr" | "CXXMemberCallExpr" | "CXXOperatorCallExpr") && {
                    let inner0 = v.get("inner").and_then(|i| i.as_array()).and_then(|a| a.first());
                    match inner0 {
                        Some(cal) => {
                            let mut sub = Vec::new();
                            walk(cal, &mut sub);
                            sub.iter().any(|x| {
                                kind(x) == "DeclRefExpr"
                                    && (decl_ref_name(x).as_deref() == Some("object")
                                        || (decl_ref_name(x).as_deref() == Some("operator()")
                                            && x.get("type")
                                                .and_then(|t| t.get("qualType"))
                                                .and_then(|q| q.as_str())
                                                .is_some_and(|q| q.contains("JsonObjectScope"))))
                            })
                        }
                        None => false,
                    }
                };
                if is_object_write {
                    let inner: Vec<&Value> = v.get("inner").and_then(|i| i.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
                    if let Some(field) = inner.iter().skip(1).find_map(|a| {
                        let mut sub = Vec::new();
                        walk(a, &mut sub);
                        sub.iter().find(|x| kind(x) == "StringLiteral").and_then(|s| str_lit(s))
                    }) {
                        out.push(SerializerField { key: field, line: ctx.line_at(v), conditions: conds.clone() });
                    }
                }
                if let Value::Object(m) = v {
                    for x in m.values() {
                        walk_if(x, conds, out, ctx);
                    }
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk_if(x, conds, out, ctx);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    // Scope to the target class definition record only: the
    // filtered dump also contains neighbouring Json* records.
    let mut all_nodes: Vec<&Value> = Vec::new();
    for o in &objs {
        walk(o, &mut all_nodes);
    }
    let target = all_nodes
        .iter()
        .find(|n| {
            kind(n) == "CXXRecordDecl"
                && n.get("name").and_then(|v| v.as_str()) == Some(class)
                && n.get("inner")
                    .and_then(|i| i.as_array())
                    .is_some_and(|a| !a.is_empty())
        })
        .map(|n| (*n).clone());
    let mut diagnostics: Vec<String> = Vec::new();
    match target {
        Some(record) => walk_if(&record, &mut Vec::new(), &mut out, ctx),
        None => diagnostics.push(format!("serializer {class}: definition record not found in dump")),
    }
    (out, diagnostics)
}

fn serializer_classes(client_h: &Path, client_cpp: &Path) -> Vec<String> {
    let mut set = BTreeSet::new();
    for path in [client_h, client_cpp] {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for tok in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if tok.starts_with("Json") && tok.len() > 4 && tok.chars().nth(4).is_some_and(|c| c.is_ascii_uppercase()) {
                set.insert(tok.to_string());
            }
        }
    }
    set.into_iter().collect()
}

fn git_head(dir: &Path) -> String {
    Command::new("git")
        .args(["-C", &dir.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn parallel_map<T, R, F>(items: Vec<T>, workers: usize, f: F) -> Vec<R>
where
    T: Send + Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.is_empty() {
        return vec![];
    }
    let results: std::sync::Mutex<Vec<R>> = std::sync::Mutex::new(Vec::new());
    let chunk_size = items.len().div_ceil(workers.max(1)).max(1);
    std::thread::scope(|scope| {
        for chunk in items.chunks(chunk_size) {
            let results = &results;
            let f = &f;
            scope.spawn(move || {
                let mut local = Vec::new();
                for item in chunk {
                    local.push(f(item));
                }
                results.lock().unwrap().extend(local);
            });
        }
    });
    results.into_inner().unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get_arg = |flag: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    };
    let root = PathBuf::from(
        get_arg("--root").unwrap_or_else(|| "target/research/p0-cpp".into()),
    );
    let out_path = PathBuf::from(
        get_arg("--out").unwrap_or_else(|| root.join("observed-ir.json").to_string_lossy().into_owned()),
    );
    let only = get_arg("--only");
    let stage = get_arg("--stage").unwrap_or_else(|| "all".into());
    let refresh = args.iter().any(|a| a == "--refresh");

    let server = root.join("telegram-bot-api");
    let client_cpp = server.join("telegram-bot-api/Client.cpp");
    let client_h = server.join("telegram-bot-api/Client.h");
    let db_path = root.join("build-server/compile_commands.json");

    let mut diagnostics: Vec<String> = Vec::new();
    let server_head = git_head(&server);
    let td_head = git_head(&server.join("td"));
    if server_head != SERVER_COMMIT {
        diagnostics.push(format!("server pin mismatch: {server_head} != {SERVER_COMMIT}"));
    }
    if td_head != TD_COMMIT {
        diagnostics.push(format!("td pin mismatch: {td_head} != {TD_COMMIT}"));
    }
    let _ = CLIENT_CPP_SHA256; // verified externally against manifest; see README

    let db_text = std::fs::read_to_string(&db_path).expect("compile_commands.json missing");
    let db: Value = serde_json::from_str(&db_text).expect("compile_commands parse");
    let entry = db
        .as_array()
        .expect("compile_commands array")
        .iter()
        .find(|e| {
            e.get("file").and_then(|f| f.as_str()).is_some_and(|f| {
                f.ends_with("Client.cpp") && f.contains("/telegram-bot-api/telegram-bot-api/")
            })
        })
        .expect("Client.cpp entry in compile DB")
        .clone();
    let cpp_bytes = std::fs::read(&client_cpp).unwrap_or_default();
    let mut line_starts = vec![0usize];
    for (i, b) in cpp_bytes.iter().enumerate() {
        if *b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let ctx = Ctx {
        root: root.clone(),
        dump_dir: root.join("cpp-extract-dumps"),
        entry_dir: entry.get("directory").and_then(|d| d.as_str()).unwrap_or("").to_string(),
        entry_args: compile_arguments(&entry),
        refresh,
        line_starts,
    };

    let consts = const_table(&client_h, &client_cpp);
    println!("consts: {} {:?}", consts.len(), consts.keys().collect::<Vec<_>>());

    let mut inv = inventory(&ctx).expect("inventory extraction");
    // Special-cased methods dispatched by string compare in
    // Client::on_cmd (not in the methods_ table): textual scan
    // for `query->method() == "name"` with provenance line.
    {
        let text = std::fs::read_to_string(&client_cpp).unwrap_or_default();
        for (idx, line) in text.lines().enumerate() {
            for pat in ["query->method() == \"", "method() == \""] {
                if let Some(pos) = line.find(pat) {
                    let rest = &line[pos + pat.len()..];
                    if let Some(end) = rest.find('"') {
                        let name = &rest[..end];
                        if !name.is_empty()
                            && !inv.iter().any(|(n, _, _)| n == name)
                        {
                            inv.push((
                                name.to_string(),
                                format!("on_cmd-special-case:{name}"),
                                Some(idx as u64 + 1),
                            ));
                        }
                    }
                }
            }
        }
    }
    println!("inventory: {} registrations, {} unique handlers", inv.len(), inv.iter().map(|p| p.1.clone()).collect::<BTreeSet<_>>().len());
    if stage == "inventory" {
        return;
    }

    let helper_names = discover_helpers(&client_h);
    let mut helpers_list: Vec<HelperFact> = Vec::new();
    let mut helper_kind: HashMap<String, String> = HashMap::new();
    for h in &helper_names {
        let f = classify_helper(&ctx, h, &mut diagnostics);
        helper_kind.insert(f.name.clone(), f.kind.clone());
        helpers_list.push(f);
    }
    println!("helpers: {} classified {:?}", helpers_list.len(), helpers_list.iter().map(|h| h.kind.clone()).collect::<BTreeSet<_>>());
    if stage == "helpers" {
        return;
    }

    // Group registrations by handler.
    let mut by_handler: BTreeMap<String, Vec<(String, Option<u64>)>> = BTreeMap::new();
    for (name, handler, line) in &inv {
        by_handler.entry(handler.clone()).or_default().push((name.clone(), *line));
    }
    let mut methods: Vec<MethodFact> = Vec::new();
    let handler_filter: Vec<String> = by_handler
        .keys()
        .filter(|h| only.as_ref().is_none_or(|o| h.contains(o.as_str())))
        .cloned()
        .collect();
    println!("handlers to extract: {}", handler_filter.len());
    let handler_results = parallel_map(handler_filter.clone(), 8, |handler| {
        let (arg_reads, rejects, delegates, diags) =
            handler_facts(&ctx, handler, &helper_kind, &consts);
        (handler.clone(), arg_reads, rejects, delegates, diags)
    });
    for (handler, arg_reads, rejects, delegates, diags) in handler_results {
        diagnostics.extend(diags);
        for (reg_name, line) in &by_handler[&handler] {
            methods.push(MethodFact {
                registered_name: reg_name.clone(),
                handler: handler.clone(),
                provenance_line: *line,
                arg_reads: arg_reads.clone(),
                downstream_arg_reads: vec![],
                rejects: rejects.clone(),
                delegates: delegates.clone(),
            });
        }
    }
    // Downstream expansion (depth 2): arg reads performed by
    // delegated Client methods (do_*, get_input_*, process_* calls)
    // reachable from each handler, attributed via the chain.
    {
        use std::collections::HashMap as StdMap;
        let mut fn_cache: StdMap<String, (Vec<Fact>, Vec<String>)> = StdMap::new();
        let collect_delegates = |methods: &[MethodFact]| -> Vec<String> {
            let mut set = BTreeSet::new();
            for m in methods {
                for d in &m.delegates {
                    set.insert(d.clone());
                }
            }
            set.into_iter().collect()
        };
        for depth in 0..2 {
            let wanted: Vec<String> = {
                let mut set = BTreeSet::new();
                let mut srcs: Vec<&MethodFact> = Vec::new();
                if depth == 0 {
                    srcs = methods.iter().collect::<Vec<_>>();
                }
                for m in &srcs {
                    for d in &m.delegates {
                        if !fn_cache.contains_key(d) {
                            set.insert(d.clone());
                        }
                    }
                }
                if depth == 1 {
                    for (_, (_, dels)) in &fn_cache {
                        for d in dels {
                            if !fn_cache.contains_key(d) {
                                set.insert(d.clone());
                            }
                        }
                    }
                }
                set.into_iter().collect()
            };
            if wanted.is_empty() {
                break;
            }
            let results = parallel_map(wanted, 8, |callee| {
                let (reads, _rej, dels, diags) = handler_facts(&ctx, callee, &helper_kind, &consts);
                (callee.clone(), reads, dels, diags)
            });
            for (callee, reads, dels, diags) in results {
                diagnostics.extend(diags);
                fn_cache.insert(callee, (reads, dels));
            }
        }
        let _ = collect_delegates(&methods);
        for m in &mut methods {
            let mut downstream: Vec<Fact> = Vec::new();
            let mut seen_keys: BTreeSet<String> = m.arg_reads.iter().map(|f| f.field.clone()).collect();
            let mut queue: Vec<(String, String)> = m.delegates.iter().map(|d| (d.clone(), d.clone())).collect();
            let mut visited: BTreeSet<String> = BTreeSet::new();
            while let Some((callee, via)) = queue.pop() {
                if !visited.insert(callee.clone()) {
                    continue;
                }
                if let Some((reads, dels)) = fn_cache.get(&callee) {
                    for f in reads {
                        if seen_keys.insert(format!("{}|{}", f.field, via)) {
                            let mut nf = f.clone();
                            nf.via = via.clone();
                            downstream.push(nf);
                        }
                    }
                    for d in dels {
                        queue.push((d.clone(), format!("{via}->{d}")));
                    }
                }
            }
            m.downstream_arg_reads = downstream;
        }
        println!("downstream expansion done ({} delegate functions cached)", fn_cache.len());
    }
    methods.sort_by(|a, b| a.registered_name.cmp(&b.registered_name));
    let total_args: usize = methods.iter().map(|m| m.arg_reads.len()).sum();
    println!("methods emitted: {}, arg facts: {}", methods.len(), total_args);

    let mut serializers: Vec<SerializerFact> = Vec::new();
    if stage == "all" && only.is_none() {
        let classes = serializer_classes(&client_h, &client_cpp);
        println!("serializer classes: {}", classes.len());
        let results = parallel_map(classes, 8, |class| {
            let (fields, diags) = serializer_fields(&ctx, class);
            (class.clone(), fields, diags)
        });
        for (class, fields, diags) in results {
            diagnostics.extend(diags);
            if !fields.is_empty() {
                serializers.push(SerializerFact { class, fields });
            }
        }
        serializers.sort_by(|a, b| a.class.cmp(&b.class));
        println!("serializers with fields: {}", serializers.len());
    }

    let mut source = BTreeMap::new();
    source.insert("server_commit".into(), server_head);
    source.insert("td_commit".into(), td_head);
    source.insert("extractor".into(), "tba-cpp-extractor (Rust, Clang AST JSON dumps)".into());
    source.insert("client_cpp".into(), "telegram-bot-api/Client.cpp".into());

    let ir = ObservedIr {
        source,
        consts: consts.clone(),
        helpers: helpers_list,
        methods,
        serializers,
        diagnostics,
    };
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&out_path, serde_json::to_string_pretty(&ir).unwrap()).expect("write observed IR");
    println!("wrote {}", out_path.display());
}
