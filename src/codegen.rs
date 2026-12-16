// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Target lowering and emission: resolved contract -> structured Rust
//! type representations -> Teloxide-flavoured Rust source.
//!
//! The lowering layer knows nothing about HTML/C++/TDLib/Teloxide
//! internals; the backend emits plain serde types, payload structs and
//! Payload/Requester trait declarations plus a Transport-pluggable
//! Client (transport implementation itself is caller's).

use crate::contract::{Contract, Field, ObjectKind, Ty};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Structural Rust type representation (no string-built types).
#[derive(Debug, Clone, PartialEq)]
pub enum RsType {
    Named(String),
    Generic(String, Vec<RsType>),
}

impl std::fmt::Display for RsType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // Type references are escaped like definitions, so a
            // keyword-named type compiles at every use site.
            RsType::Named(name) => write!(f, "{}", escape_ident(name)),
            RsType::Generic(base, args) => {
                write!(f, "{}<", escape_ident(base))?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, ">")
            }
        }
    }
}

fn option(t: RsType) -> RsType {
    RsType::Generic("Option".to_string(), vec![t])
}

fn vec_of(t: RsType) -> RsType {
    RsType::Generic("Vec".to_string(), vec![t])
}

fn boxed(t: RsType) -> RsType {
    RsType::Generic("Box".to_string(), vec![t])
}

#[derive(Debug, Clone)]
struct AuxEnum {
    name: String,
    untagged: bool,
    variants: Vec<(String, String, RsType)>, // (variant ident, serde rename, type)
    // Non-empty for integer-literal enums: manual i64 Serialize/Deserialize
    // impls are emitted instead of derived string-rename serde.
    int_literals: Vec<i64>,
}

#[derive(Default)]
struct Lower {
    aux_enums: Vec<AuxEnum>,
    aux_by_name: BTreeMap<String, usize>,
    /// (owner, referenced) edges that participate in a reference cycle
    /// and therefore must be boxed to break infinite-size recursion.
    boxed_edges: std::collections::BTreeSet<(String, String)>,
    /// Top-level type names already taken by objects/payloads; auxiliary
    /// enum names must not collide with them.
    reserved: std::collections::BTreeSet<String>,
}

fn collect_ref_edges(ty: &Ty, owner: &str, out: &mut std::collections::BTreeSet<(String, String)>) {
    match ty {
        Ty::Ref(name) => {
            out.insert((owner.to_string(), name.clone()));
        }
        Ty::Array(_) => {}
        Ty::Or(items) => {
            for i in items {
                collect_ref_edges(i, owner, out);
            }
        }
        _ => {}
    }
}

fn cycle_edges(contract: &Contract) -> std::collections::BTreeSet<(String, String)> {
    let mut edges: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for object in &contract.objects {
        match &object.kind {
            ObjectKind::Struct(fields) => {
                for f in fields {
                    collect_ref_edges(&f.ty, &object.name, &mut edges);
                }
            }
            ObjectKind::Union(variants) => {
                for v in variants {
                    collect_ref_edges(v, &object.name, &mut edges);
                }
            }
            ObjectKind::TaggedUnion { variants, .. } => {
                for (_, target) in variants {
                    edges.insert((object.name.clone(), target.clone()));
                }
            }
            ObjectKind::Unsupported { .. } => {}
        }
    }
    for (a, b) in &edges {
        adj.entry(a.clone()).or_default().push(b.clone());
    }
    fn reaches(adj: &BTreeMap<String, Vec<String>>, from: &str, target: &str) -> bool {
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            if n == target {
                return true;
            }
            if !seen.insert(n) {
                continue;
            }
            if let Some(next) = adj.get(n) {
                for m in next {
                    stack.push(m.as_str());
                }
            }
        }
        false
    }
    edges
        .into_iter()
        .filter(|(a, b)| a == b || reaches(&adj, b, a))
        .collect()
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while", "yield", "try", "gen", "abstract", "become", "do",
    "final", "macro", "override", "priv", "typeof", "unsized", "virtual",
];

fn escape_ident(name: &str) -> String {
    // `self`/`Self`/`crate`/`super` cannot be raw identifiers; resolve
    // rejects them upstream and variant_ident maps `Self` away.
    if RUST_KEYWORDS.contains(&name) && !matches!(name, "self" | "Self" | "crate" | "super") {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

fn pascal_case(s: &str) -> String {
    if s.chars().any(|c| !c.is_ascii_alphanumeric()) {
        let mut out = String::new();
        for seg in s.split(|c: char| !c.is_ascii_alphanumeric()) {
            if seg.is_empty() {
                continue;
            }
            let mut chars = seg.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
        }
        out
    } else if let Some(first) = s.chars().next() {
        let mut out: String = first.to_uppercase().collect();
        out.push_str(&s[first.len_utf8()..]);
        out
    } else {
        s.to_string()
    }
}

fn variant_ident(raw: &str) -> String {
    let mut v = pascal_case(raw);
    if v.is_empty() || v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        v = format!("V{v}");
    }
    if v == "Self" {
        v = "SelfValue".to_string();
    }
    escape_ident(&v)
}

/// Variant identifiers for untagged union members, in declaration
/// order with collision suffixes. Shared by the enum definition and
/// the generated collect match arms so the two always agree.
fn union_variant_idents(variants: &[Ty]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (i, variant) in variants.iter().enumerate() {
        let base = match variant {
            Ty::Ref(name) => {
                if pascal_case(name).is_empty() {
                    format!("Ref{i}")
                } else {
                    variant_ident(name)
                }
            }
            Ty::Str { .. } => "Text".to_string(),
            Ty::Int { .. } => "Int".to_string(),
            Ty::Bool { .. } => "Bool".to_string(),
            Ty::Float => "Float".to_string(),
            Ty::Array(_) => "Items".to_string(),
            Ty::Or(_) => format!("Alt{i}"),
            Ty::Unsupported(_) => format!("Other{i}"),
        };
        let mut ident = base;
        let stem = ident.clone();
        let mut n = 2;
        while seen.contains(&ident) {
            ident = format!("{stem}{n}");
            n += 1;
        }
        seen.push(ident.clone());
        out.push(ident);
    }
    out
}

fn str_enum_variant_names(values: &[String]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for value in values {
        let mut ident = variant_ident(value);
        let base = ident.clone();
        let mut n = 2;
        while seen.contains(&ident) {
            ident = format!("{base}{n}");
            n += 1;
        }
        seen.push(ident.clone());
        out.push(ident);
    }
    out
}

impl Lower {
    fn register_enum(
        &mut self,
        name: &str,
        untagged: bool,
        variants: Vec<(String, String, RsType)>,
        int_literals: Vec<i64>,
    ) -> RsType {
        // Same name + identical variants reuses the enum (including a
        // previously suffixed candidate); different variants or a
        // reserved top-level name derive the next free suffixed name.
        let mut candidate = name.to_string();
        let mut n = 2;
        loop {
            if self.reserved.contains(&candidate) {
                candidate = format!("{name}{n}");
                n += 1;
                continue;
            }
            match self.aux_by_name.get(&candidate) {
                None => break,
                Some(&idx)
                    if self.aux_enums[idx].variants == variants
                        && self.aux_enums[idx].untagged == untagged
                        && self.aux_enums[idx].int_literals == int_literals =>
                {
                    return RsType::Named(candidate);
                }
                Some(_) => {
                    candidate = format!("{name}{n}");
                    n += 1;
                }
            }
        }
        self.aux_by_name
            .insert(candidate.clone(), self.aux_enums.len());
        self.aux_enums.push(AuxEnum {
            name: candidate.clone(),
            untagged,
            variants,
            int_literals,
        });
        RsType::Named(candidate)
    }

    fn lower(&mut self, ty: &Ty, owner: Option<&str>, ctx_name: &str) -> RsType {
        match ty {
            Ty::Bool {
                const_value: Some(true),
                ..
            } => RsType::Named("True".to_string()),
            Ty::Bool {
                const_value: Some(false),
                ..
            } => RsType::Named("False".to_string()),
            Ty::Bool { .. } => RsType::Named("bool".to_string()),
            Ty::Int { literals, .. } if !literals.is_empty() => {
                let mut dedup: Vec<i64> = Vec::new();
                for n in literals {
                    if !dedup.contains(n) {
                        dedup.push(*n);
                    }
                }
                let variants = dedup
                    .iter()
                    .map(|n| {
                        let ident = if *n >= 0 {
                            format!("V{n}")
                        } else {
                            format!("Neg{}", n.unsigned_abs())
                        };
                        (ident, n.to_string(), RsType::Named("()".to_string()))
                    })
                    .collect();
                self.register_enum(ctx_name, false, variants, dedup)
            }
            Ty::Int { .. } => RsType::Named("i64".to_string()),
            Ty::Float => RsType::Named("f64".to_string()),
            Ty::Str { one_of, .. } if one_of.is_empty() => RsType::Named("String".to_string()),
            Ty::Str { one_of, .. } => {
                let names = str_enum_variant_names(one_of);
                let variants = one_of
                    .iter()
                    .cloned()
                    .zip(names)
                    .map(|(value, ident)| (ident, value, RsType::Named("()".to_string())))
                    .collect();
                self.register_enum(ctx_name, false, variants, Vec::new())
            }
            Ty::Ref(name) => {
                let named = RsType::Named(name.clone());
                let cyclic = owner.is_some_and(|o| {
                    o == name.as_str() || self.boxed_edges.contains(&(o.to_string(), name.clone()))
                });
                if cyclic { boxed(named) } else { named }
            }
            Ty::Array(inner) => vec_of(self.lower(inner, owner, ctx_name)),
            Ty::Or(items) => {
                let mut variants = Vec::new();
                let mut seen: Vec<String> = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    let mut ident = match item {
                        Ty::Ref(name) if !pascal_case(name).is_empty() => variant_ident(name),
                        _ => format!("V{i}"),
                    };
                    let base = ident.clone();
                    let mut n = 2;
                    while seen.contains(&ident) {
                        ident = format!("{base}{n}");
                        n += 1;
                    }
                    seen.push(ident.clone());
                    let inner_ctx = format!("{ctx_name}V{i}");
                    let lowered = self.lower(item, owner, &inner_ctx);
                    variants.push((ident, String::new(), lowered));
                }
                if variants.len() == 1 {
                    // A single-alternative or-type is just that type.
                    return variants.into_iter().next().unwrap().2;
                }
                self.register_enum(ctx_name, true, variants, Vec::new())
            }
            Ty::Unsupported(_) => RsType::Named("serde_json::Value".to_string()),
        }
    }
}

fn field_type(lower: &mut Lower, field: &Field, owner: &str, ctx_name: &str) -> RsType {
    let base = lower.lower(&field.ty, Some(owner), ctx_name);
    // Const-string fields keep their literal in the contract; lowering
    // is String (recorded in the report), discriminator typing is a
    // later backend refinement.
    if field.required { base } else { option(base) }
}

fn doc_lines(out: &mut String, description: &str) {
    let collapsed = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return;
    }
    let _ = writeln!(out, "/// {collapsed}");
}

fn serde_attrs(field: &Field, payload: bool) -> String {
    if field.required {
        format!("#[serde(rename = {:?})]", field.name)
    } else if payload {
        format!(
            "#[serde(rename = {:?}, skip_serializing_if = \"Option::is_none\")]",
            field.name
        )
    } else {
        format!(
            "#[serde(rename = {:?}, default, skip_serializing_if = \"Option::is_none\")]",
            field.name
        )
    }
}

/// Any default literal anywhere in the type, including nested
/// inside array/or types (which emission cannot lower).
fn ty_has_any_default(ty: &Ty) -> bool {
    match ty {
        Ty::Bool { default, .. } => default.is_some(),
        Ty::Int { default, .. } => default.is_some(),
        Ty::Str { default, .. } => default.is_some(),
        Ty::Array(inner) => ty_has_any_default(inner),
        Ty::Or(items) => items.iter().any(ty_has_any_default),
        _ => false,
    }
}

fn default_literal(field: &Field, lowered: &RsType, lower: &Lower) -> Option<String> {
    let literal = match &field.ty {
        // A const restricts the value *when present*; it does not
        // require presence. Only a required const arg trivially
        // defaults to its literal — an optional const without an
        // explicit default must stay absent (None), never Some(True).
        Ty::Bool {
            const_value: Some(true),
            ..
        } if field.required => Some("True".to_string()),
        Ty::Bool {
            const_value: Some(false),
            ..
        } if field.required => Some("False".to_string()),
        Ty::Bool {
            default: Some(b), ..
        } => Some(b.to_string()),
        Ty::Int {
            default: Some(v),
            literals,
            ..
        } => {
            if literals.is_empty() {
                Some(v.to_string())
            } else {
                // Integer-literal enum: default is the variant whose
                // literal matches, resolved like string-literal enums.
                let enum_name = match lowered {
                    RsType::Named(n) => Some(n.clone()),
                    RsType::Generic(_, args) if args.len() == 1 => match &args[0] {
                        RsType::Named(n) => Some(n.clone()),
                        _ => None,
                    },
                    _ => None,
                }?;
                let aux = lower.aux_enums.get(*lower.aux_by_name.get(&enum_name)?)?;
                let variant = aux
                    .variants
                    .iter()
                    .find(|(_, rename, _)| rename == &v.to_string())
                    .map(|(ident, _, _)| ident.clone())?;
                Some(format!("{}::{}", aux.name, variant))
            }
        }
        Ty::Str {
            default: Some(s),
            one_of,
            ..
        } => {
            if one_of.is_empty() {
                Some(format!("{}.to_string()", serde_json::to_string(s).ok()?))
            } else {
                // String-literal enum: default is the variant, not a string.
                let enum_name = match lowered {
                    RsType::Named(n) => Some(n.clone()),
                    RsType::Generic(_, args) if args.len() == 1 => match &args[0] {
                        RsType::Named(n) => Some(n.clone()),
                        _ => None,
                    },
                    _ => None,
                }?;
                let aux = lower.aux_enums.get(*lower.aux_by_name.get(&enum_name)?)?;
                let variant = aux
                    .variants
                    .iter()
                    .find(|(_, rename, _)| rename == s)
                    .map(|(ident, _, _)| ident.clone())?;
                Some(format!("{}::{}", aux.name, variant))
            }
        }
        _ => None,
    }?;
    // Optional fields are Option<T>: the default must be wrapped.
    Some(if field.required {
        literal
    } else {
        format!("Some({literal})")
    })
}

fn emit_struct(
    out: &mut String,
    lower: &mut Lower,
    name: &str,
    description: &str,
    fields: &[Field],
    payload: bool,
    skip_field: Option<&str>,
) -> Vec<RsType> {
    doc_lines(out, description);
    if payload {
        let _ = writeln!(out, "#[derive(Clone, Debug, PartialEq, Serialize)]");
    } else {
        let _ = writeln!(
            out,
            "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]"
        );
    }
    let _ = writeln!(out, "pub struct {} {{", escape_ident(name));
    let mut lowered_types = Vec::new();
    for field in fields
        .iter()
        .filter(|f| Some(f.name.as_str()) != skip_field)
    {
        let ctx = format!("{name}{}", pascal_case(&field.name));
        let ty = field_type(lower, field, name, &ctx);
        let _ = writeln!(out, "    {}", serde_attrs(field, payload));
        doc_lines(out, &field.description);
        let _ = writeln!(out, "    pub {}: {},", escape_ident(&field.name), ty);
        lowered_types.push(ty);
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    lowered_types
}

const INPUT_FILE_CODE: &str = r#"/// Contents of a file to be sent: an existing file_id, a URL, a local
/// path, or in-memory bytes. Path/byte variants serialize as
/// `attach://<name>` placeholders and are only meaningful when the
/// payload is sent as multipart/form-data (see `MultipartPayload`).
#[derive(Clone, Debug, PartialEq)]
pub enum InputFile {
    FileId(String),
    Url(String),
    Path(std::path::PathBuf),
    Bytes { name: String, data: Vec<u8> },
}

impl InputFile {
    pub fn file_id(file_id: impl Into<String>) -> Self {
        InputFile::FileId(file_id.into())
    }

    pub fn url(url: impl Into<String>) -> Self {
        InputFile::Url(url.into())
    }

    pub fn path(path: impl Into<std::path::PathBuf>) -> Self {
        InputFile::Path(path.into())
    }

    pub fn bytes(name: impl Into<String>, data: Vec<u8>) -> Self {
        InputFile::Bytes { name: name.into(), data }
    }

    pub fn attachment_name(&self) -> Option<String> {
        match self {
            InputFile::Path(p) => p.file_name().and_then(|n| n.to_str()).map(str::to_string),
            InputFile::Bytes { name, .. } => {
                // Basename only: an attach name must never smuggle path
                // separators into the multipart reference.
                let base = name.rsplit(['/', '\\']).next().unwrap_or("");
                if base.is_empty() {
                    None
                } else {
                    Some(base.to_string())
                }
            }
            InputFile::FileId(_) | InputFile::Url(_) => None,
        }
    }
}

impl serde::Serialize for InputFile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            InputFile::FileId(id) | InputFile::Url(id) => serializer.serialize_str(id),
            InputFile::Path(_) | InputFile::Bytes { .. } => {
                let name = self.attachment_name().unwrap_or_else(|| "file".to_string());
                serializer.serialize_str(&format!("attach://{name}"))
            }
        }
    }
}

impl InputFileCollect for InputFile {
    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>) {
        out.push((prefix.to_string(), self.clone()));
    }
}

impl<'de> serde::Deserialize<'de> for InputFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = <String as serde::Deserialize>::deserialize(deserializer)?;
        if s.starts_with("attach://") {
            return Err(serde::de::Error::custom(
                "attach:// references require separately supplied multipart bytes",
            ));
        }
        let is_url = (s.starts_with("http://") && s.split('/').nth(2).is_some_and(|h| !h.is_empty()))
            || (s.starts_with("https://") && s.split('/').nth(2).is_some_and(|h| !h.is_empty()));
        if is_url {
            Ok(InputFile::Url(s))
        } else if s.is_empty() {
            Err(serde::de::Error::custom("empty InputFile string"))
        } else {
            Ok(InputFile::FileId(s))
        }
    }
}

"#;

const BOOL_CONST_CODE: &str = r#"/// Literal `true` returned by methods whose documented result type
/// is exactly `True`. Deserialization accepts only `true`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct True;

impl serde::Serialize for True {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(true)
    }
}

impl<'de> serde::Deserialize<'de> for True {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = True;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("true")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<True, E> {
                if v { Ok(True) } else { Err(E::custom("expected true")) }
            }
        }
        deserializer.deserialize_bool(Visitor)
    }
}

/// Literal `false` result type. Deserialization accepts only `false`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct False;

impl serde::Serialize for False {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(false)
    }
}

impl<'de> serde::Deserialize<'de> for False {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = False;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("false")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<False, E> {
                if v { Err(E::custom("expected false")) } else { Ok(False) }
            }
        }
        deserializer.deserialize_bool(Visitor)
    }
}

"#;

#[derive(Debug, Serialize)]
pub struct Report {
    pub api_version: String,
    pub ir_format: Option<String>,
    pub source_html_sha256: Option<String>,
    pub source_provider_ref: Option<String>,
    pub recent_changes: Option<String>,
    pub input_diagnostics: Vec<crate::contract::DocDiagnostic>,
    pub objects: usize,
    pub methods: usize,
    pub unsupported_objects: Vec<String>,
    pub diagnostics: Vec<String>,
    pub const_fields: usize,
    pub int_literal_sets: usize,
    pub defaults: usize,
    pub defaults_emitted: usize,
    pub payloads_without_default_impl: Vec<String>,
    pub bounded_fields: usize,
    pub multipart_methods: Vec<String>,
    pub tagged_unions: Vec<String>,
    pub string_alternative_objects: Vec<String>,
}

fn ty_contains_file(ty: &Ty, containing: &std::collections::BTreeSet<String>) -> bool {
    match ty {
        // Seeding is the caller's decision: `containing` includes
        // "InputFile" only when this backend emits its InputFile enum.
        Ty::Ref(name) => containing.contains(name),
        Ty::Array(inner) => ty_contains_file(inner, containing),
        Ty::Or(items) => items.iter().any(|i| ty_contains_file(i, containing)),
        _ => false,
    }
}

fn rs_contains_file(ty: &RsType, containing: &std::collections::BTreeSet<String>) -> bool {
    match ty {
        RsType::Named(name) => containing.contains(name),
        RsType::Generic(_, args) => args.iter().any(|a| rs_contains_file(a, containing)),
    }
}

/// Collection statements for `collect_named_files`. Convention: a local
/// `__path: String` (the dotted/indexed field path of `place`) is in
/// scope at every call site; Vec loops rebind it per element.
fn collect_named_stmts(
    ty: &RsType,
    place: &str,
    containing: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    match ty {
        RsType::Named(name) if name == "InputFile" && containing.contains(name) => {
            vec![format!("out.push((__path.clone(), (*{place}).clone()));")]
        }
        RsType::Named(name) if containing.contains(name) => {
            // Parenthesize: `&self.field.collect_named_files(..)` would
            // parse as `&(self.field.collect_named_files(..))`.
            vec![format!("({place}).collect_named_files(&__path, out);")]
        }
        RsType::Named(_) => Vec::new(),
        RsType::Generic(base, args) if base == "Box" && args.len() == 1 => match &args[0] {
            RsType::Named(n) if n == "InputFile" && containing.contains(n) => {
                vec![format!("out.push((__path.clone(), (*{place}).clone()));")]
            }
            inner => collect_named_stmts(inner, place, containing),
        },
        RsType::Generic(base, args) if base == "Option" && args.len() == 1 => {
            let inner = collect_named_stmts(&args[0], "v", containing);
            if inner.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "if let Some(v) = {place} {{ {} }}",
                    inner.join(" ")
                )]
            }
        }
        RsType::Generic(base, args) if base == "Vec" && args.len() == 1 => {
            let inner = collect_named_stmts(&args[0], "item", containing);
            if inner.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "for (i, item) in ({place}).iter().enumerate() {{ let __path = format!(\"{{__path}}[{{i}}]\"); {} }}",
                    inner.join(" ")
                )]
            }
        }
        RsType::Generic(_, args) => args
            .iter()
            .flat_map(|a| collect_named_stmts(a, place, containing))
            .collect(),
    }
}

/// Wrap a field's collection statements with its `__path` binding:
/// root fields are bare wire names, nested fields extend the prefix.
fn collect_named_field_stmts(
    ty: &RsType,
    place: &str,
    wire_name: &str,
    containing: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    let inner = collect_named_stmts(ty, place, containing);
    if inner.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "{{ let __path = if prefix.is_empty() {{ \"{wire_name}\".to_string() }} else {{ format!(\"{{prefix}}.{wire_name}\") }}; {} }}",
        inner.join(" ")
    )]
}

#[derive(Debug)]
pub struct EmitOutput {
    pub files: Vec<(String, String)>,
    pub report: Report,
}

/// Emit the first (Teloxide-flavoured) backend: one `lib.rs` with
/// response types, union enums, string-literal enums, and method
/// payload structs. Deterministic for a given contract.
pub fn emit(contract: &Contract) -> EmitOutput {
    let mut reserved: std::collections::BTreeSet<String> =
        contract.objects.iter().map(|o| o.name.clone()).collect();
    reserved.extend(contract.methods.iter().map(|m| pascal_case(&m.name)));
    reserved.extend(
        contract
            .methods
            .iter()
            .map(|m| format!("{}Return", pascal_case(&m.name))),
    );
    // Generated trait names are top-level definitions too: auxiliary
    // enums must never claim them.
    reserved.extend(
        [
            "Payload",
            "MultipartPayload",
            "Requester",
            "InputFileCollect",
            "InputFile",
            "MultipartField",
            "Transport",
            "Client",
            "CallError",
            "True",
            "False",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    let mut lower = Lower {
        boxed_edges: cycle_edges(contract),
        reserved,
        ..Lower::default()
    };
    let mut defaults_emitted: usize = 0;
    let mut payloads_without_default_impl: Vec<String> = Vec::new();
    let mut body = String::new();
    let mut payloads = String::new();
    // Member structs of tagged unions omit the discriminator field
    // ONLY when consumed exclusively through tagged unions: serde's
    // internally-tagged representation carries the tag at the enum
    // level. Members also referenced directly, via untagged unions,
    // arrays/or-types, method args or returns keep their required tag
    // field, and the tagged union then uses inline struct variants.
    fn collect_external_refs(ty: &Ty, out: &mut std::collections::BTreeSet<String>) {
        match ty {
            Ty::Ref(name) => {
                out.insert(name.clone());
            }
            Ty::Array(inner) => collect_external_refs(inner, out),
            Ty::Or(items) => {
                for i in items {
                    collect_external_refs(i, out);
                }
            }
            _ => {}
        }
    }
    let mut external_targets: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    for object in &contract.objects {
        match &object.kind {
            ObjectKind::Struct(fields) => {
                for f in fields {
                    collect_external_refs(&f.ty, &mut external_targets);
                }
            }
            ObjectKind::Union(variants) => {
                for v in variants {
                    collect_external_refs(v, &mut external_targets);
                }
            }
            ObjectKind::TaggedUnion { .. } | ObjectKind::Unsupported { .. } => {}
        }
    }
    for m in &contract.methods {
        for f in &m.args {
            collect_external_refs(&f.ty, &mut external_targets);
        }
        collect_external_refs(&m.return_ty, &mut external_targets);
    }
    // Strip decision is per (member, tag field): a member struct's tag
    // field is omitted only when every tagged union referencing it uses
    // that same tag field and it has no external uses. Members in unions
    // with different tags keep all fields and those unions inline them.
    let mut tags_by_target: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for object in &contract.objects {
        if let ObjectKind::TaggedUnion {
            tag_field,
            variants,
        } = &object.kind
        {
            for (_, target) in variants {
                let entry = tags_by_target.entry(target.clone()).or_default();
                if !entry.contains(tag_field) {
                    entry.push(tag_field.clone());
                }
            }
        }
    }
    let mut tag_fields: BTreeMap<String, String> = BTreeMap::new();
    for (target, tags) in &tags_by_target {
        if tags.len() == 1 && !external_targets.contains(target) {
            tag_fields.insert(target.clone(), tags[0].clone());
        }
    }

    // InputFile backend mode: the backend enum is emitted when the IR
    // has no InputFile object (synthetic, so trait/collect signatures
    // always compile) or when InputFile is an unknown-kind object. If
    // the IR defines InputFile as a real struct/union, file collection
    // for it is disabled and diagnosed in the report.
    let input_file_object = contract.objects.iter().find(|o| o.name == "InputFile");
    let input_file_backend = match input_file_object {
        None => true,
        Some(o) => matches!(o.kind, ObjectKind::Unsupported { .. }),
    };
    let input_file_wrong_kind: Option<&'static str> =
        input_file_object.and_then(|o| match &o.kind {
            ObjectKind::Struct(_) => Some("fields"),
            ObjectKind::Union(_) => Some("elements"),
            ObjectKind::TaggedUnion { .. } => Some("tagged-union"),
            ObjectKind::Unsupported { .. } => None,
        });
    if input_file_object.is_none() {
        body.push_str(INPUT_FILE_CODE);
    }
    body.push_str(BOOL_CONST_CODE);

    for object in &contract.objects {
        match &object.kind {
            ObjectKind::Struct(fields) => {
                emit_struct(
                    &mut body,
                    &mut lower,
                    &object.name,
                    &object.description,
                    fields,
                    false,
                    tag_fields.get(&object.name).map(|s| s.as_str()),
                );
            }
            ObjectKind::Union(variants) => {
                doc_lines(&mut body, &object.description);
                let _ = writeln!(
                    body,
                    "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]"
                );
                let _ = writeln!(body, "#[serde(untagged)]");
                let _ = writeln!(body, "pub enum {} {{", escape_ident(&object.name));
                let idents = union_variant_idents(variants);
                for (variant, ident) in variants.iter().zip(&idents) {
                    let ctx = format!("{}{}", object.name, pascal_case(ident));
                    let ty = lower.lower(variant, Some(&object.name), &ctx);
                    let _ = writeln!(body, "    {}({}),", ident, ty);
                }
                let _ = writeln!(body, "}}");
                let _ = writeln!(body);
            }
            ObjectKind::TaggedUnion {
                tag_field,
                variants,
            } => {
                doc_lines(&mut body, &object.description);
                let _ = writeln!(
                    body,
                    "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]"
                );
                let _ = writeln!(body, "#[serde(tag = {:?})]", tag_field);
                let _ = writeln!(body, "pub enum {} {{", escape_ident(&object.name));
                let mut seen: Vec<String> = Vec::new();
                for (literal, target) in variants {
                    let mut ident = variant_ident(target);
                    let stem = ident.clone();
                    let mut n = 2;
                    while seen.contains(&ident) {
                        ident = format!("{stem}{n}");
                        n += 1;
                    }
                    seen.push(ident.clone());
                    let _ = writeln!(body, "    #[serde(rename = {:?})]", literal);
                    if tag_fields.get(target).is_some_and(|t| t == tag_field) {
                        // Union-only member: tag field stripped from the
                        // struct, newtype variant carries it at enum level.
                        let named = RsType::Named(target.clone());
                        let ty = if lower
                            .boxed_edges
                            .contains(&(object.name.clone(), target.clone()))
                        {
                            boxed(named)
                        } else {
                            named
                        };
                        let _ = writeln!(body, "    {}({}),", ident, ty);
                    } else if let Some(member) = contract
                        .objects
                        .iter()
                        .find(|o| &o.name == target)
                        .and_then(|o| match &o.kind {
                            ObjectKind::Struct(fields) => Some(fields),
                            _ => None,
                        })
                    {
                        // Member also used standalone: keep its struct
                        // intact and inline its non-tag fields as a
                        // struct variant (serde supplies the tag).
                        let _ = writeln!(body, "    {ident} {{");
                        for field in member.iter().filter(|f| f.name != *tag_field) {
                            let ctx = format!("{}{}", target, pascal_case(&field.name));
                            let ty = field_type(&mut lower, field, target, &ctx);
                            let _ = writeln!(body, "        {}", serde_attrs(field, false));
                            let _ =
                                writeln!(body, "        {}: {},", escape_ident(&field.name), ty);
                        }
                        let _ = writeln!(body, "    }},");
                    } else {
                        let named = RsType::Named(target.clone());
                        let _ = writeln!(body, "    {}({}),", ident, named);
                    }
                }
                let _ = writeln!(body, "}}");
                let _ = writeln!(body);
            }
            ObjectKind::Unsupported { .. } if object.name == "InputFile" => {
                doc_lines(&mut body, &object.description);
                body.push_str(INPUT_FILE_CODE);
            }
            ObjectKind::Unsupported { kind } => {
                doc_lines(&mut body, &object.description);
                let _ = writeln!(
                    body,
                    "/// Unsupported object kind `{kind}` in the resolved contract; placeholder pending a dedicated lowering."
                );
                let _ = writeln!(
                    body,
                    "pub type {} = serde_json::Value;",
                    escape_ident(&object.name)
                );
                let _ = writeln!(body);
            }
        }
    }

    fn snake_case(s: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = s.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if c.is_uppercase() && i > 0 {
                let prev = chars[i - 1];
                let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
                if prev.is_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_uppercase() && next_lower)
                {
                    out.push('_');
                }
            }
            out.extend(c.to_lowercase());
        }
        out
    }
    struct MethodInfo {
        payload: String,
        method: String,
        ret: RsType,
        multipart: bool,
        required: Vec<(String, RsType)>,
    }
    let mut method_infos: Vec<MethodInfo> = Vec::new();
    for method in &contract.methods {
        let payload_name = pascal_case(&method.name);
        let field_tys = emit_struct(
            &mut payloads,
            &mut lower,
            &payload_name,
            &method.description,
            &method.args,
            true,
            None,
        );
        let literals: Vec<Option<String>> = method
            .args
            .iter()
            .zip(&field_tys)
            .map(|(f, ty)| default_literal(f, ty, &lower))
            .collect();
        // Default impl only when every field is defaulted or optional.
        let can_default = method
            .args
            .iter()
            .zip(&literals)
            .all(|(f, lit)| !f.required || lit.is_some());
        let any_literal = literals.iter().any(|l| l.is_some());
        if can_default && any_literal {
            let _ = writeln!(
                payloads,
                "impl Default for {} {{",
                escape_ident(&payload_name)
            );
            let _ = writeln!(payloads, "    fn default() -> Self {{");
            let _ = writeln!(payloads, "        Self {{");
            for (field, lit) in method.args.iter().zip(&literals) {
                let value = match lit {
                    Some(v) => {
                        defaults_emitted += 1;
                        v.clone()
                    }
                    None => "Default::default()".to_string(),
                };
                let _ = writeln!(
                    payloads,
                    "            {}: {},",
                    escape_ident(&field.name),
                    value
                );
            }
            let _ = writeln!(payloads, "        }}");
            let _ = writeln!(payloads, "    }}");
            let _ = writeln!(payloads, "}}");
            let _ = writeln!(payloads);
        } else if method.args.iter().any(|f| ty_has_any_default(&f.ty)) {
            payloads_without_default_impl.push(payload_name.clone());
        }
        if can_default
            && any_literal
            && method
                .args
                .iter()
                .zip(&literals)
                .any(|(f, lit)| lit.is_none() && ty_has_any_default(&f.ty))
        {
            // A Default impl was emitted, but nested defaults inside
            // array/or arg types were not lowered into it; list the
            // payload so the drop is visible in the report.
            payloads_without_default_impl.push(payload_name.clone());
        }
        // Return-type alias: method returns are part of the contract,
        // never silently dropped. The lowering context is suffixed
        // `ReturnType` so auxiliary enums never collide with the alias.
        let ret_ctx = format!("{payload_name}ReturnType");
        let ret_ty = lower.lower(&method.return_ty, None, &ret_ctx);
        let _ = writeln!(
            payloads,
            "pub type {}Return = {};",
            escape_ident(&payload_name),
            ret_ty
        );
        let _ = writeln!(payloads);
        // Payload constructor from required fields (mirrors the fork's
        // impl_payload `new`): optional fields start unset.
        let required: Vec<(String, RsType)> = method
            .args
            .iter()
            .zip(&field_tys)
            .filter(|(f, _)| f.required)
            .map(|(f, ty)| (f.name.clone(), ty.clone()))
            .collect();
        {
            let params = required
                .iter()
                .map(|(n, ty)| format!("{}: {}", escape_ident(n), ty))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(payloads, "impl {} {{", escape_ident(&payload_name));
            let _ = writeln!(payloads, "    pub fn new({params}) -> Self {{");
            let _ = writeln!(payloads, "        Self {{");
            for (field, ty) in method.args.iter().zip(&field_tys) {
                if field.required {
                    let _ = writeln!(
                        payloads,
                        "            {}: {},",
                        escape_ident(&field.name),
                        escape_ident(&field.name)
                    );
                } else {
                    let _ = ty;
                    let _ = writeln!(payloads, "            {}: None,", escape_ident(&field.name));
                }
            }
            let _ = writeln!(payloads, "        }}");
            let _ = writeln!(payloads, "    }}");
            let _ = writeln!(payloads, "}}");
            let _ = writeln!(payloads);
        }
        method_infos.push(MethodInfo {
            payload: payload_name,
            method: method.name.clone(),
            ret: ret_ty,
            multipart: method.multipart,
            required,
        });
    }

    // Payload/Requester traits (experimental backend surface).
    let mut traits = String::new();
    let _ = writeln!(
        traits,
        "/// Payload of a Telegram Bot API method (experimental backend)."
    );
    let _ = writeln!(traits, "pub trait Payload {{");
    let _ = writeln!(traits, "    type Output;");
    let _ = writeln!(traits, "    const NAME: &'static str;");
    let _ = writeln!(traits, "}}");
    let _ = writeln!(traits);
    traits.push_str(
        r#"/// Collects every InputFile contained in a value, with dotted field
/// paths (generated per type; Vec elements use `[i]` suffixes).
pub trait InputFileCollect {
    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>);
    fn collect_files(&self, out: &mut Vec<InputFile>) {
        let mut named = Vec::new();
        self.collect_named_files("", &mut named);
        out.extend(named.into_iter().map(|(_, f)| f));
    }
}

/// One part of a multipart/form-data payload.
#[derive(Clone, Debug, PartialEq)]
pub enum MultipartField {
    Text(String),
    File(InputFile),
}

/// Payloads sent as multipart/form-data (file-carrying methods).
pub trait MultipartPayload: Payload + InputFileCollect {
    fn files(&self) -> Vec<InputFile> {
        let mut out = Vec::new();
        self.collect_files(&mut out);
        out
    }

    /// Form parts for a multipart body builder (transport reads Path
    /// variants from disk): serialized non-file fields as text (plain
    /// strings unquoted, complex values JSON-encoded; any top-level
    /// string starting with `attach://` is dropped as a presumed file
    /// reference — `multipart_body` fails closed unless a collected
    /// file part carries that attachment name), then one File part per collected Path/Bytes
    /// InputFile under its field path. FileId/Url files ride along as
    /// ordinary text fields.
    fn form_fields(&self) -> Vec<(String, MultipartField)>
    where
        Self: Serialize,
    {
        let mut out = Vec::new();
        if let Ok(serde_json::Value::Object(map)) = serde_json::to_value(self) {
            for (key, value) in map {
                match &value {
                    serde_json::Value::String(s) if s.starts_with("attach://") => {}
                    serde_json::Value::String(s) => {
                        out.push((key, MultipartField::Text(s.clone())))
                    }
                    other => out.push((
                        key,
                        MultipartField::Text(
                            serde_json::to_string(other).unwrap_or_default(),
                        ),
                    )),
                }
            }
        }
        let mut named = Vec::new();
        self.collect_named_files("", &mut named);
        for (path, file) in named {
            if matches!(file, InputFile::Path(_) | InputFile::Bytes { .. }) {
                out.push((path, MultipartField::File(file)));
            }
        }
        out
    }

    /// Renders `form_fields()` as a multipart/form-data body with the
    /// given boundary (reading Path variants from disk). Opposite of
    /// `files()`: this is the byte-level encoding a transport sends;
    /// no HTTP client is involved. Fail-closed: the boundary must be
    /// 1-70 RFC 2046 boundary characters and must not appear inside
    /// any part content; part/file names must be non-empty and free of
    /// quotes, backslashes, CR/LF and control characters. Caller still
    /// owns choosing an unguessable boundary.
    fn multipart_body(&self, boundary: &str) -> Result<Vec<u8>, std::io::Error>
    where
        Self: Serialize,
    {
        fn esc(s: &str) -> Result<String, std::io::Error> {
            if s.is_empty()
                || s.chars()
                    .any(|c| c == '"' || c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f)
            {
                Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "unsafe multipart name",
                ))
            } else {
                Ok(s.to_string())
            }
        }
        fn invalid(msg: &'static str) -> std::io::Error {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, msg)
        }
        if boundary.is_empty()
            || boundary.len() > 70
            || boundary.ends_with(' ')
            || !boundary.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '\'' | '(' | ')' | '+' | '_' | ',' | '-' | '.' | '/' | ':' | '=' | '?' | ' ')
            })
        {
            return Err(invalid("unsafe multipart boundary"));
        }
        let marker = format!("--{boundary}");
        fn contains_marker(data: &[u8], marker: &[u8]) -> bool {
            !marker.is_empty()
                && data
                    .windows(marker.len())
                    .any(|w| w == marker)
        }
        let fields = self.form_fields();
        // Fail closed on unresolved attach:// references: every
        // whole-string `attach://<name>` value anywhere in the
        // serialized payload (top-level or nested in JSON text
        // parts) must match a collected Path/Bytes file part by
        // attachment name. String-typed media fields (e.g.
        // InputMedia*.media) can carry attach:// references the
        // collector cannot originate; without this check they
        // would vanish from text parts or dangle silently.
        {
            fn collect_attach_refs(v: &serde_json::Value, out: &mut Vec<String>) {
                match v {
                    serde_json::Value::String(s) if s.starts_with("attach://") => {
                        out.push(s["attach://".len()..].to_string())
                    }
                    serde_json::Value::Array(items) => {
                        for i in items {
                            collect_attach_refs(i, out);
                        }
                    }
                    serde_json::Value::Object(map) => {
                        for (key, val) in map {
                            if key.starts_with("attach://") {
                                out.push(key["attach://".len()..].to_string());
                            }
                            collect_attach_refs(val, out);
                        }
                    }
                    _ => {}
                }
            }
            let mut file_names: Vec<String> = Vec::new();
            for (_, part) in &fields {
                if let MultipartField::File(f) = part {
                    match f.attachment_name() {
                        Some(n) => file_names.push(n),
                        None => return Err(invalid("file has no usable attachment name")),
                    }
                }
            }
            let mut refs = Vec::new();
            let serialized = serde_json::to_value(self)
                .map_err(|_| invalid("payload serialization failed"))?;
            collect_attach_refs(&serialized, &mut refs);
            for r in refs {
                if !file_names.iter().any(|n| n == &r) {
                    return Err(invalid("unresolved attach:// reference"));
                }
            }
        }
        let mut body = Vec::new();
        for (name, part) in fields {
            match part {
                MultipartField::Text(value) => {
                    if contains_marker(value.as_bytes(), marker.as_bytes()) {
                        return Err(invalid("boundary appears in part content"));
                    }
                    body.extend_from_slice(
                        format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n",
                            esc(&name)?
                        )
                        .as_bytes(),
                    );
                }
                MultipartField::File(file) => {
                    let (fname, data) = match &file {
                        InputFile::Bytes { data, .. } => (
                            file.attachment_name()
                                .ok_or_else(|| invalid("file has no usable attachment name"))?,
                            data.clone(),
                        ),
                        InputFile::Path(path) => {
                            let fname = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(str::to_string)
                                .ok_or_else(|| invalid("path has no usable file name"))?;
                            (fname, std::fs::read(path)?)
                        }
                        _ => {
                            return Err(invalid(
                                "FileId/Url cannot be a multipart file part",
                            ));
                        }
                    };
                    if contains_marker(&data, marker.as_bytes()) {
                        return Err(invalid("boundary appears in part content"));
                    }
                    body.extend_from_slice(
                        format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
                            esc(&name)?,
                            esc(&fname)?
                        )
                        .as_bytes(),
                    );
                    body.extend_from_slice(&data);
                    body.extend_from_slice(b"\r\n");
                }
            }
        }
        body.extend_from_slice(format!("{marker}--\r\n").as_bytes());
        Ok(body)
    }
}
"#,
    );
    for info in &method_infos {
        let _ = writeln!(
            traits,
            "impl Payload for {} {{",
            escape_ident(&info.payload)
        );
        let _ = writeln!(traits, "    type Output = {};", info.ret);
        let _ = writeln!(traits, "    const NAME: &'static str = {:?};", info.method);
        let _ = writeln!(traits, "}}");
        if info.multipart {
            let _ = writeln!(
                traits,
                "impl MultipartPayload for {} {{}}",
                escape_ident(&info.payload)
            );
        }
    }
    let _ = writeln!(traits);
    let _ = writeln!(
        traits,
        "/// Method dispatch surface (experimental; transport is out of scope)."
    );
    let _ = writeln!(traits, "pub trait Requester {{");
    let _ = writeln!(traits, "    type Err: std::error::Error + Send;");
    for info in &method_infos {
        let params = info
            .required
            .iter()
            .map(|(n, ty)| format!("{}: {}", escape_ident(n), ty))
            .collect::<Vec<_>>()
            .join(", ");
        let sep = if params.is_empty() { "" } else { ", " };
        let _ = writeln!(
            traits,
            "    fn {}(&self{sep}{params}) -> {};",
            escape_ident(&snake_case(&info.method)),
            escape_ident(&info.payload)
        );
    }
    let _ = writeln!(traits, "}}");
    let _ = writeln!(traits);

    traits.push_str(
        r#"/// Synchronous transport the generated `Client` dispatches through.
/// Implementations own authentication and the actual HTTP exchange;
/// the generated code never sees tokens.
pub trait Transport {
    type Err: std::error::Error + Send + 'static;
    fn post_json(&self, method: &str, body: &str) -> Result<String, Self::Err>;
    fn post_multipart(
        &self,
        method: &str,
        boundary: &str,
        body: Vec<u8>,
    ) -> Result<String, Self::Err>;
}

/// Errors returned by `Client` calls.
#[derive(Debug)]
pub enum CallError<E> {
    Transport(E),
    Api { error_code: i64, description: String },
    Decode(String),
    Encode(std::io::Error),
}

impl<E: std::fmt::Debug> std::fmt::Display for CallError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::Transport(e) => write!(f, "transport error: {e:?}"),
            CallError::Api { error_code, description } => {
                write!(f, "telegram api error {error_code}: {description}")
            }
            CallError::Decode(m) => write!(f, "decode error: {m}"),
            CallError::Encode(e) => write!(f, "encode error: {e}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for CallError<E> {}

/// Experimental client: builds payloads through `Requester` and
/// dispatches them through a `Transport`, decoding the standard
/// `{ok, result}` / `{ok:false, error_code, description}` envelope.
pub struct Client<T: Transport> {
    transport: T,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T) -> Self {
        Client { transport }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn parse_envelope<P: Payload>(
        resp: String,
    ) -> Result<P::Output, CallError<T::Err>>
    where
        P::Output: serde::de::DeserializeOwned,
    {
        let v: serde_json::Value = serde_json::from_str(&resp)
            .map_err(|e| CallError::Decode(e.to_string()))?;
        match v.get("ok").and_then(|x| x.as_bool()) {
            Some(true) => {
                let result = v
                    .get("result")
                    .ok_or_else(|| CallError::Decode("missing result".to_string()))?;
                serde_json::from_value(result.clone())
                    .map_err(|e| CallError::Decode(e.to_string()))
            }
            Some(false) => {
                let error_code = match v.get("error_code") {
                    None => 0,
                    Some(x) => match x.as_i64() {
                        Some(n) => n,
                        None => {
                            return Err(CallError::Decode(
                                "invalid error_code".to_string(),
                            ))
                        }
                    },
                };
                let description = match v.get("description") {
                    None => String::new(),
                    Some(x) => match x.as_str() {
                        Some(s) => s.to_string(),
                        None => {
                            return Err(CallError::Decode(
                                "invalid description".to_string(),
                            ))
                        }
                    },
                };
                Err(CallError::Api { error_code, description })
            }
            None => Err(CallError::Decode(
                if v.get("ok").is_some() {
                    "invalid ok".to_string()
                } else {
                    "missing ok".to_string()
                },
            )),
        }
    }

    /// JSON dispatch. Payloads carrying Path/Bytes upload files are
    /// rejected (`CallError::Encode`) because JSON cannot carry their
    /// bytes — use `call_multipart` for those. FileId/Url files ride
    /// along as ordinary string fields.
    pub fn call<P>(&self, payload: &P) -> Result<P::Output, CallError<T::Err>>
    where
        P: Payload + Serialize + InputFileCollect,
        P::Output: serde::de::DeserializeOwned,
    {
        let mut uploads = Vec::new();
        payload.collect_files(&mut uploads);
        if uploads
            .iter()
            .any(|f| matches!(f, InputFile::Path(_) | InputFile::Bytes { .. }))
        {
            return Err(CallError::Encode(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "payload carries upload files; use call_multipart",
            )));
        }
        let body = serde_json::to_string(payload).map_err(|e| {
            CallError::Encode(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                e.to_string(),
            ))
        })?;
        let resp = self
            .transport
            .post_json(P::NAME, &body)
            .map_err(CallError::Transport)?;
        Self::parse_envelope::<P>(resp)
    }

    pub fn call_multipart<P>(
        &self,
        payload: &P,
        boundary: &str,
    ) -> Result<P::Output, CallError<T::Err>>
    where
        P: MultipartPayload + Serialize,
        P::Output: serde::de::DeserializeOwned,
    {
        let body = payload
            .multipart_body(boundary)
            .map_err(CallError::Encode)?;
        let resp = self
            .transport
            .post_multipart(P::NAME, boundary, body)
            .map_err(CallError::Transport)?;
        Self::parse_envelope::<P>(resp)
    }

    /// Like `call_multipart` with a deterministic boundary derived
    /// from the payload's JSON form (FNV-1a hash). Retries with a
    /// suffixed boundary when the derived one collides with part
    /// content (the scan in `multipart_body` rejects it first).
    pub fn call_multipart_auto<P>(
        &self,
        payload: &P,
    ) -> Result<P::Output, CallError<T::Err>>
    where
        P: MultipartPayload + Serialize,
        P::Output: serde::de::DeserializeOwned,
    {
        let basis = serde_json::to_string(payload).map_err(|e| {
            CallError::Encode(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                e.to_string(),
            ))
        })?;
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in basis.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        let mut attempt = 0u32;
        loop {
            let boundary = format!("----tba-{hash:016x}-{attempt}");
            match self.call_multipart(payload, &boundary) {
                Ok(v) => return Ok(v),
                Err(CallError::Encode(e))
                    if e.to_string().contains("boundary appears") && attempt < 16 =>
                {
                    attempt += 1;
                }
                Err(other) => return Err(other),
            }
        }
    }
}

"#,
    );
    let _ = writeln!(traits, "impl<T: Transport> Requester for Client<T> {{");
    let _ = writeln!(traits, "    type Err = CallError<T::Err>;");
    for info in &method_infos {
        let params = info
            .required
            .iter()
            .map(|(n, ty)| format!("{}: {}", escape_ident(n), ty))
            .collect::<Vec<_>>()
            .join(", ");
        let sep = if params.is_empty() { "" } else { ", " };
        let args = info
            .required
            .iter()
            .map(|(n, _)| escape_ident(n))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            traits,
            "    fn {}(&self{sep}{params}) -> {} {{ {}::new({args}) }}",
            escape_ident(&snake_case(&info.method)),
            escape_ident(&info.payload),
            escape_ident(&info.payload)
        );
    }
    let _ = writeln!(traits, "}}");
    let _ = writeln!(traits);

    // InputFileCollect impls, generated from the containing-type fixpoint.
    let mut containing: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if input_file_backend {
        containing.insert("InputFile".to_string());
    }
    loop {
        let mut changed = false;
        for object in &contract.objects {
            if containing.contains(&object.name) {
                continue;
            }
            let hit = match &object.kind {
                ObjectKind::Struct(fields) => {
                    fields.iter().any(|f| ty_contains_file(&f.ty, &containing))
                }
                ObjectKind::Union(variants) => {
                    variants.iter().any(|v| ty_contains_file(v, &containing))
                }
                ObjectKind::TaggedUnion { variants, .. } => {
                    variants.iter().any(|(_, t)| containing.contains(t))
                }
                ObjectKind::Unsupported { .. } => false,
            };
            if hit {
                containing.insert(object.name.clone());
                changed = true;
            }
        }
        for aux in &lower.aux_enums {
            if !containing.contains(&aux.name)
                && aux
                    .variants
                    .iter()
                    .any(|(_, _, ty)| rs_contains_file(ty, &containing))
            {
                containing.insert(aux.name.clone());
                changed = true;
            }
        }
        for m in &contract.methods {
            let payload = pascal_case(&m.name);
            if !containing.contains(&payload)
                && m.args.iter().any(|f| ty_contains_file(&f.ty, &containing))
            {
                containing.insert(payload);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut collect_impls = String::new();
    for object in &contract.objects {
        match &object.kind {
            ObjectKind::Struct(fields) if containing.contains(&object.name) => {
                let _ = writeln!(
                    collect_impls,
                    "impl InputFileCollect for {} {{",
                    escape_ident(&object.name)
                );
                let _ = writeln!(
                    collect_impls,
                    "    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>) {{"
                );
                for field in fields.iter().filter(|f| {
                    tag_fields.get(&object.name).map(|s| s.as_str()) != Some(f.name.as_str())
                }) {
                    let ctx = format!("{}{}", object.name, pascal_case(&field.name));
                    let ty = field_type(&mut lower, field, &object.name, &ctx);
                    for stmt in collect_named_field_stmts(
                        &ty,
                        &format!("&self.{}", escape_ident(&field.name)),
                        &field.name,
                        &containing,
                    ) {
                        let _ = writeln!(collect_impls, "        {stmt}");
                    }
                }
                let _ = writeln!(collect_impls, "    }}");
                let _ = writeln!(collect_impls, "}}");
                let _ = writeln!(collect_impls);
            }
            ObjectKind::Union(variants) if containing.contains(&object.name) => {
                let _ = writeln!(
                    collect_impls,
                    "impl InputFileCollect for {} {{",
                    escape_ident(&object.name)
                );
                let _ = writeln!(
                    collect_impls,
                    "    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>) {{"
                );
                let _ = writeln!(collect_impls, "        let __path = prefix.to_string();");
                let _ = writeln!(collect_impls, "        match self {{");
                let idents = union_variant_idents(variants);
                for (variant, ident) in variants.iter().zip(&idents) {
                    let ctx = format!("{}{}", object.name, pascal_case(ident));
                    let ty = lower.lower(variant, Some(&object.name), &ctx);
                    let stmts = collect_named_stmts(&ty, "v", &containing);
                    if stmts.is_empty() {
                        let _ = writeln!(collect_impls, "            Self::{ident}(_) => {{}}");
                    } else {
                        let _ = writeln!(
                            collect_impls,
                            "            Self::{ident}(v) => {{ {} }}",
                            stmts.join(" ")
                        );
                    }
                }
                let _ = writeln!(collect_impls, "        }}");
                let _ = writeln!(collect_impls, "    }}");
                let _ = writeln!(collect_impls, "}}");
                let _ = writeln!(collect_impls);
            }
            ObjectKind::TaggedUnion {
                tag_field,
                variants,
            } if containing.contains(&object.name) => {
                let _ = writeln!(
                    collect_impls,
                    "impl InputFileCollect for {} {{",
                    escape_ident(&object.name)
                );
                let _ = writeln!(
                    collect_impls,
                    "    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>) {{"
                );
                let _ = writeln!(collect_impls, "        let __path = prefix.to_string();");
                let _ = writeln!(collect_impls, "        match self {{");
                let mut seen: Vec<String> = Vec::new();
                for (_, target) in variants {
                    let mut ident = variant_ident(target);
                    let stem = ident.clone();
                    let mut n = 2;
                    while seen.contains(&ident) {
                        ident = format!("{stem}{n}");
                        n += 1;
                    }
                    seen.push(ident.clone());
                    if tag_fields.get(target).is_some_and(|t| t == tag_field) {
                        if containing.contains(target) {
                            let _ = writeln!(
                                collect_impls,
                                "            Self::{ident}(v) => v.collect_named_files(&__path, out),"
                            );
                        } else {
                            // Member carries no files: no collect impl to call.
                            let _ = writeln!(collect_impls, "            Self::{ident}(_) => {{}}");
                        }
                    } else if let Some(member) = contract
                        .objects
                        .iter()
                        .find(|o| &o.name == target)
                        .and_then(|o| match &o.kind {
                            ObjectKind::Struct(fields) => Some(fields),
                            _ => None,
                        })
                    {
                        // Member fields named like the collector's own
                        // identifiers (`out`, `prefix`, `__path`) would
                        // shadow them in the pattern; bind those under
                        // generated aliases instead.
                        let alias_for = |field_name: &str| -> String {
                            let ident = escape_ident(field_name);
                            if ["out", "prefix", "__path"].contains(&ident.as_str()) {
                                let mut alias = format!("__collect_{ident}");
                                let mut n = 2;
                                while member.iter().any(|f| escape_ident(&f.name) == alias) {
                                    alias = format!("__collect_{ident}{n}");
                                    n += 1;
                                }
                                alias
                            } else {
                                ident
                            }
                        };
                        let mut stmts: Vec<String> = Vec::new();
                        for field in member.iter().filter(|f| f.name != *tag_field) {
                            let ctx = format!("{}{}", target, pascal_case(&field.name));
                            let ty = field_type(&mut lower, field, target, &ctx);
                            stmts.extend(collect_named_field_stmts(
                                &ty,
                                &alias_for(&field.name),
                                &field.name,
                                &containing,
                            ));
                        }
                        if stmts.is_empty() {
                            let _ = writeln!(
                                collect_impls,
                                "            Self::{ident} {{ .. }} => {{}}"
                            );
                        } else {
                            let names: Vec<String> = member
                                .iter()
                                .filter(|f| f.name != *tag_field)
                                .map(|f| {
                                    let ident = escape_ident(&f.name);
                                    let alias = alias_for(&f.name);
                                    if alias == ident {
                                        ident
                                    } else {
                                        format!("{ident}: {alias}")
                                    }
                                })
                                .collect();
                            let _ = writeln!(
                                collect_impls,
                                "            Self::{ident} {{ {} }} => {{ {} }}",
                                names.join(", "),
                                stmts.join(" ")
                            );
                        }
                    } else {
                        let _ = writeln!(collect_impls, "            Self::{ident}(_) => {{}}");
                    }
                }
                let _ = writeln!(collect_impls, "        }}");
                let _ = writeln!(collect_impls, "    }}");
                let _ = writeln!(collect_impls, "}}");
                let _ = writeln!(collect_impls);
            }
            _ => {}
        }
    }
    for aux in &lower.aux_enums {
        if !containing.contains(&aux.name) {
            continue;
        }
        let _ = writeln!(
            collect_impls,
            "impl InputFileCollect for {} {{",
            escape_ident(&aux.name)
        );
        let _ = writeln!(
            collect_impls,
            "    fn collect_named_files(&self, prefix: &str, out: &mut Vec<(String, InputFile)>) {{"
        );
        let _ = writeln!(collect_impls, "        let __path = prefix.to_string();");
        let _ = writeln!(collect_impls, "        match self {{");
        for (ident, _, ty) in &aux.variants {
            let stmts = collect_named_stmts(ty, "v", &containing);
            if stmts.is_empty() {
                let _ = writeln!(collect_impls, "            Self::{ident}(_) => {{}}");
            } else {
                let _ = writeln!(
                    collect_impls,
                    "            Self::{ident}(v) => {{ {} }}",
                    stmts.join(" ")
                );
            }
        }
        let _ = writeln!(collect_impls, "        }}");
        let _ = writeln!(collect_impls, "    }}");
        let _ = writeln!(collect_impls, "}}");
        let _ = writeln!(collect_impls);
    }
    for method in &contract.methods {
        let payload_name = pascal_case(&method.name);
        let mut stmts: Vec<String> = Vec::new();
        for field in &method.args {
            let ctx = format!("{}{}", payload_name, pascal_case(&field.name));
            let ty = field_type(&mut lower, field, &payload_name, &ctx);
            stmts.extend(collect_named_field_stmts(
                &ty,
                &format!("&self.{}", escape_ident(&field.name)),
                &field.name,
                &containing,
            ));
        }
        // Every payload gets an InputFileCollect impl (empty when it
        // carries no files) so Client::call can uniformly inspect
        // payloads for upload files.
        let (prefix_param, param) = if stmts.is_empty() {
            ("_prefix", "_out")
        } else {
            ("prefix", "out")
        };
        let _ = writeln!(
            collect_impls,
            "impl InputFileCollect for {} {{",
            escape_ident(&payload_name)
        );
        let _ = writeln!(
            collect_impls,
            "    fn collect_named_files(&self, {prefix_param}: &str, {param}: &mut Vec<(String, InputFile)>) {{"
        );
        for stmt in &stmts {
            let _ = writeln!(collect_impls, "        {stmt}");
        }
        let _ = writeln!(collect_impls, "    }}");
        let _ = writeln!(collect_impls, "}}");
        let _ = writeln!(collect_impls);
    }

    let mut lib = String::new();
    let _ = writeln!(
        lib,
        "//! Generated by `tba-codegen` from the resolved Bot API contract, do not edit by hand."
    );
    let _ = writeln!(lib, "//!");
    let _ = writeln!(
        lib,
        "//! Experimental backend output: response types, method payloads,"
    );
    let _ = writeln!(
        lib,
        "//! Payload/Requester traits, a Transport-pluggable Client, and"
    );
    let _ = writeln!(
        lib,
        "//! multipart payload markers. See docs/codegen.md for boundaries."
    );
    let _ = writeln!(lib);
    let _ = writeln!(lib, "use serde::{{Deserialize, Serialize}};");
    let _ = writeln!(lib);
    for aux in &lower.aux_enums {
        doc_lines(
            &mut lib,
            &format!("Generated from the `{}` contract type.", aux.name),
        );
        let is_int = !aux.int_literals.is_empty();
        let _ = writeln!(
            lib,
            "#[derive(Clone, Debug, PartialEq{})]",
            if is_int {
                ""
            } else {
                ", Serialize, Deserialize"
            }
        );
        if aux.untagged {
            let _ = writeln!(lib, "#[serde(untagged)]");
        }
        let _ = writeln!(lib, "pub enum {} {{", escape_ident(&aux.name));
        for (ident, rename, ty) in &aux.variants {
            if aux.untagged {
                let _ = writeln!(lib, "    {}({}),", ident, ty);
            } else if is_int {
                let _ = writeln!(lib, "    {},", ident);
            } else {
                let _ = writeln!(lib, "    #[serde(rename = {:?})]", rename);
                let _ = writeln!(lib, "    {},", ident);
            }
        }
        let _ = writeln!(lib, "}}");
        if is_int {
            let ename = escape_ident(&aux.name);
            let _ = writeln!(lib, "impl {} {{", ename);
            let _ = writeln!(lib, "    pub fn value(&self) -> i64 {{");
            let _ = writeln!(lib, "        match self {{");
            for (ident, rename, _) in &aux.variants {
                let _ = writeln!(lib, "            {}::{} => {},", ename, ident, rename);
            }
            let _ = writeln!(lib, "        }}");
            let _ = writeln!(lib, "    }}");
            let _ = writeln!(lib, "}}");
            let _ = writeln!(lib, "impl Serialize for {} {{", ename);
            let _ = writeln!(
                lib,
                "    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {{"
            );
            let _ = writeln!(lib, "        serializer.serialize_i64(self.value())");
            let _ = writeln!(lib, "    }}");
            let _ = writeln!(lib, "}}");
            let _ = writeln!(lib, "impl<'de> Deserialize<'de> for {} {{", ename);
            let _ = writeln!(
                lib,
                "    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>"
            );
            let _ = writeln!(lib, "    where");
            let _ = writeln!(lib, "        D: serde::Deserializer<'de>,");
            let _ = writeln!(lib, "    {{");
            let _ = writeln!(lib, "        struct V;");
            let _ = writeln!(lib, "        impl<'de> serde::de::Visitor<'de> for V {{");
            let _ = writeln!(lib, "            type Value = {};", ename);
            let _ = writeln!(
                lib,
                "            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {{"
            );
            let _ = writeln!(
                lib,
                "                write!(f, \"one of the documented integer literals\")"
            );
            let _ = writeln!(lib, "            }}");
            let _ = writeln!(
                lib,
                "            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<{}, E> {{",
                ename
            );
            let _ = writeln!(lib, "                match v {{");
            for (ident, rename, _) in &aux.variants {
                let _ = writeln!(
                    lib,
                    "                    {} => Ok({}::{}),",
                    rename, ename, ident
                );
            }
            let _ = writeln!(
                lib,
                "                    _ => Err(serde::de::Error::custom(\"unexpected integer literal\")),"
            );
            let _ = writeln!(lib, "                }}");
            let _ = writeln!(lib, "            }}");
            let _ = writeln!(
                lib,
                "            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<{}, E> {{",
                ename
            );
            let _ = writeln!(lib, "                match v {{");
            for (ident, rename, _) in &aux.variants {
                if let Ok(n) = rename.parse::<i64>() {
                    if n >= 0 {
                        let _ = writeln!(
                            lib,
                            "                    {}u64 => Ok({}::{}),",
                            n, ename, ident
                        );
                    }
                }
            }
            let _ = writeln!(
                lib,
                "                    _ => Err(serde::de::Error::custom(\"unexpected integer literal\")),"
            );
            let _ = writeln!(lib, "                }}");
            let _ = writeln!(lib, "            }}");
            let _ = writeln!(lib, "        }}");
            let _ = writeln!(lib, "        deserializer.deserialize_i64(V)");
            let _ = writeln!(lib, "    }}");
            let _ = writeln!(lib, "}}");
        }
        let _ = writeln!(lib);
    }
    lib.push_str(&body);
    lib.push_str(&payloads);
    lib.push_str(&traits);
    lib.push_str(&collect_impls);

    // InputFile is lowered by this backend to its own enum (see
    // INPUT_FILE_CODE), so it must not be reported as a placeholder.
    let input_file_implemented = input_file_backend
        && contract
            .objects
            .iter()
            .any(|o| o.name == "InputFile" && matches!(o.kind, ObjectKind::Unsupported { .. }));
    let mut report_diagnostics: Vec<String> = contract
        .diagnostics
        .iter()
        .filter(|d| {
            !(input_file_implemented && d.starts_with("InputFile: unsupported object kind"))
        })
        .cloned()
        .collect();
    if let Some(kind) = input_file_wrong_kind {
        report_diagnostics.push(format!(
            "InputFile: object kind {kind:?} is not lowered to the backend InputFile enum; file collection for InputFile-typed fields is disabled"
        ));
    }
    EmitOutput {
        files: vec![("lib.rs".to_string(), lib)],
        report: Report {
            api_version: contract.api_version.clone(),
            ir_format: contract.ir_format.clone(),
            source_html_sha256: contract.source_html_sha256.clone(),
            source_provider_ref: contract.source_provider_ref.clone(),
            recent_changes: contract.recent_changes.clone(),
            input_diagnostics: contract.input_diagnostics.clone(),
            objects: contract.objects.len(),
            methods: contract.methods.len(),
            unsupported_objects: contract
                .unsupported_objects
                .iter()
                .map(|(n, _)| n.clone())
                .filter(|n| !(input_file_implemented && n == "InputFile"))
                .collect(),
            diagnostics: report_diagnostics,
            const_fields: contract.const_fields,
            int_literal_sets: contract.int_literal_sets,
            defaults: contract.defaults,
            defaults_emitted,
            payloads_without_default_impl,
            bounded_fields: contract.bounded_fields,
            multipart_methods: contract.multipart_methods.clone(),
            tagged_unions: contract.tagged_unions.clone(),
            string_alternative_objects: contract.string_alternative_objects.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{DocumentedIr, resolve};

    #[test]
    fn emit_preserves_required_optional_and_recursion_boxing() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"sendThing","return_type":{"kind":"bool"},"args":[
              {"name":"chat_id","required":true,"type":{"kind":"integer"}},
              {"name":"note","required":false,"type":{"kind":"string"}}
            ]}],
            "objects":[{"name":"Node","data":{"kind":"fields","fields":[
              {"name":"next","required":false,"type":{"kind":"reference","name":"Node"}},
              {"name":"kind","required":true,"type":{"kind":"string","one_of":["left","right"]}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub struct Node"), "{lib}");
        assert!(
            lib.contains("pub next: Option<Box<Node>>"),
            "recursive ref boxed: {lib}"
        );
        assert!(lib.contains("pub struct SendThing"), "{lib}");
        assert!(lib.contains("pub chat_id: i64"), "{lib}");
        assert!(lib.contains("pub note: Option<String>"), "{lib}");
        assert!(lib.contains("enum NodeKind"), "{lib}");
        assert!(lib.contains("#[serde(rename = \"left\")]"), "{lib}");
    }

    #[test]
    fn emit_sanitizes_enum_variant_names() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Doc","data":{"kind":"fields","fields":[
              {"name":"mime","required":true,"type":{"kind":"string","one_of":["image/jpeg","text/plain"]}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("ImageJpeg"), "{lib}");
        assert!(lib.contains("#[serde(rename = \"image/jpeg\")]"), "{lib}");
    }

    #[test]
    fn emit_escapes_keyword_type_references_and_reserved_fields() {
        // Keyword-named types are escaped at definition AND at every
        // reference site; reserved keywords are escaped as fields.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"type","data":{"kind":"fields","fields":[
                {"name":"macro","required":true,"type":{"kind":"string"}}]}},
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"t","required":true,"type":{"kind":"reference","name":"type"}}]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub struct r#type"), "{lib}");
        assert!(lib.contains("pub t: r#type,"), "{lib}");
        assert!(lib.contains("pub r#macro: String,"), "{lib}");
    }

    #[test]
    fn emit_guards_or_and_union_variant_names() {
        // `_1abc` pascal-cases to digit-led `1abc`; guards must keep
        // generated variant identifiers valid at or/union sites too.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"_1abc","data":{"kind":"fields","fields":[]}},
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"choice","required":true,"type":{"kind":"or","items":[
                  {"kind":"reference","name":"_1abc"},{"kind":"string"}]}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("V1abc("), "{lib}");
        assert!(!lib.contains(" 1abc("), "{lib}");
    }

    #[test]
    fn nested_arg_defaults_are_listed_not_silently_dropped() {
        // A default nested inside an array arg type cannot be lowered
        // into the payload Default impl; the payload must be listed.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"sendBatch","return_type":{"kind":"bool"},"args":[
              {"name":"values","required":true,"type":{"kind":"array","items":{"kind":"integer","default":7}}}
            ]}],"objects":[]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        assert_eq!(out.report.defaults, 1, "{:?}", out.report);
        assert_eq!(out.report.defaults_emitted, 0);
        assert_eq!(out.report.payloads_without_default_impl, vec!["SendBatch"]);
        // Mixed scalar + nested: impl emitted, still listed.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"sendBatch","return_type":{"kind":"bool"},"args":[
              {"name":"limit","required":false,"type":{"kind":"integer","default":3}},
              {"name":"values","required":false,"type":{"kind":"array","items":{"kind":"integer","default":7}}}
            ]}],"objects":[]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("impl Default for SendBatch"), "{lib}");
        assert_eq!(out.report.defaults_emitted, 1);
        assert_eq!(out.report.payloads_without_default_impl, vec!["SendBatch"]);
    }

    #[test]
    fn emit_bool_const_lowers_to_true_literal_type() {
        // A `True`-cell return must lower to the literal `True`
        // type (rejects `false`), not to unrestricted `bool`.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"setFlag","return_type":{"kind":"bool","const":true},"args":[
              {"name":"enabled","required":true,"type":{"kind":"bool","const":true}}
            ]},{"name":"optFlag","return_type":{"kind":"bool"},"args":[
              {"name":"enabled","required":false,"type":{"kind":"bool","const":true}},
              {"name":"limit","required":false,"type":{"kind":"integer","default":3}}
            ]}],
            "objects":[{"name":"Info","data":{"kind":"fields","fields":[
              {"name":"is_bot","required":true,"type":{"kind":"bool","const":true}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub struct True;"), "{lib}");
        assert!(lib.contains("pub type SetFlagReturn = True;"), "{lib}");
        assert!(lib.contains("pub is_bot: True"), "{lib}");
        assert!(lib.contains("pub enabled: True"), "{lib}");
        // Required const arg lowers to a Default literal (True), so
        // the payload gets a Default impl instead of silently none.
        assert!(lib.contains("impl Default for SetFlag"), "{lib}");
        assert!(lib.contains("enabled: True,"), "{lib}");
        // Optional const without a default stays absent: the const
        // restricts the value when present, it must not manufacture
        // Some(True) in the Default impl.
        assert!(lib.contains("impl Default for OptFlag"), "{lib}");
        assert!(lib.contains("enabled: Default::default(),"), "{lib}");
        assert!(!lib.contains("enabled: Some(True)"), "{lib}");
        assert_eq!(out.report.const_fields, 4);
    }

    #[test]
    fn emit_boxes_mutual_recursion_and_wraps_defaults() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"getLim","return_type":{"kind":"bool"},"args":[
              {"name":"limit","required":false,"type":{"kind":"integer","default":100}}
            ]}],
            "objects":[
              {"name":"A","data":{"kind":"fields","fields":[
                {"name":"b","required":true,"type":{"kind":"reference","name":"B"}}]}},
              {"name":"B","data":{"kind":"fields","fields":[
                {"name":"a","required":true,"type":{"kind":"reference","name":"A"}}]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(
            lib.contains("pub b: Box<B>"),
            "mutual recursion boxed: {lib}"
        );
        assert!(
            lib.contains("pub a: Box<A>"),
            "mutual recursion boxed: {lib}"
        );
        assert!(
            lib.contains("limit: Some(100)"),
            "optional default wrapped: {lib}"
        );
    }

    #[test]
    fn emit_aux_collision_suffixes_and_enum_defaults() {
        // Two fields whose context names collide (a_b and a__b both
        // pascal-case to AB) with different literal sets must get
        // distinct auxiliary enums; a string-enum default must emit
        // the variant, not a string literal.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[{"name":"sendThing","return_type":{"kind":"bool"},"args":[
              {"name":"kind","required":false,"type":{"kind":"string","one_of":["a","b"],"default":"a"}}
            ]}],
            "objects":[{"name":"Foo","data":{"kind":"fields","fields":[
              {"name":"a_b","required":true,"type":{"kind":"string","one_of":["x","y"]}},
              {"name":"a__b","required":true,"type":{"kind":"string","one_of":["p","q"]}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub enum FooAB {"), "{lib}");
        assert!(
            lib.contains("pub enum FooAB2 {"),
            "colliding aux name suffixed: {lib}"
        );
        assert!(lib.contains("a_b: FooAB"), "{lib}");
        assert!(lib.contains("a__b: FooAB2"), "{lib}");
        assert!(
            lib.contains("Some(SendThingKind::A)"),
            "enum default is a variant: {lib}"
        );
        assert_eq!(out.report.defaults_emitted, 1);
    }

    #[test]
    fn emit_three_way_aux_collision_reuses_suffixed_enum() {
        // AB{c:[x,y]} -> ABC, AB{C:[p,q]} -> ABC2, A{bC:[p,q]} must
        // reuse ABC2 (identical variants), never emit a second ABC2.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"AB","data":{"kind":"fields","fields":[
                {"name":"c","required":true,"type":{"kind":"string","one_of":["x","y"]}},
                {"name":"C","required":true,"type":{"kind":"string","one_of":["p","q"]}}
              ]}},
              {"name":"A","data":{"kind":"fields","fields":[
                {"name":"bC","required":true,"type":{"kind":"string","one_of":["p","q"]}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert_eq!(lib.matches("pub enum ABC2 {").count(), 1, "{lib}");
        assert!(lib.contains("pub enum ABC {"), "{lib}");
        assert!(lib.contains("bC: ABC2"), "{lib}");
    }

    #[test]
    fn emit_tagged_union_uses_internally_tagged_serde() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"OriginU","data":{"kind":"elements","items":[
                {"kind":"reference","name":"OriginUser"},
                {"kind":"reference","name":"OriginChat"}
              ]}},
              {"name":"OriginUser","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"user"}}
              ]}},
              {"name":"OriginChat","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"chat"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("#[serde(tag = \"type\")]"), "{lib}");
        assert!(lib.contains("#[serde(rename = \"user\")]"), "{lib}");
        assert!(lib.contains("#[serde(rename = \"chat\")]"), "{lib}");
        assert_eq!(out.report.tagged_unions, vec!["OriginU".to_string()]);
    }

    #[test]
    fn emit_tagged_member_with_external_use_keeps_tag_field() {
        // Member `A` is both a tagged-union variant and a direct field
        // type on Holder: its struct must keep the required tag field,
        // and the union uses an inline struct variant instead.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"U","data":{"kind":"elements","items":[
                {"kind":"reference","name":"A"},
                {"kind":"reference","name":"B"}
              ]}},
              {"name":"A","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"a"}},
                {"name":"x","required":true,"type":{"kind":"integer"}}
              ]}},
              {"name":"B","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"b"}}
              ]}},
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"a","required":true,"type":{"kind":"reference","name":"A"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        // Standalone A keeps its tag field (aux enum for its type).
        assert!(lib.contains("pub struct A {"), "{lib}");
        let a_start = lib.find("pub struct A {").expect("A struct");
        let a_block = &lib[a_start..];
        assert!(
            a_block.contains("pub r#type:"),
            "standalone A keeps tag: {a_block}"
        );
        // Union uses an inline struct variant for A (no boxed newtype),
        // while union-only B uses the stripped newtype form.
        assert!(lib.contains("A {\n"), "inline struct variant for A: {lib}");
        assert!(
            lib.contains("B(B),"),
            "stripped newtype variant for B: {lib}"
        );
    }

    #[test]
    fn emit_member_in_two_tagged_unions_with_different_tags_keeps_fields() {
        // Shared is a variant of U1 (tag kind) and U2 (tag type):
        // stripping either field globally would break one union, so
        // Shared keeps both fields and both unions inline it.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"U1","data":{"kind":"elements","items":[
                {"kind":"reference","name":"Shared"},{"kind":"reference","name":"O1"}]}},
              {"name":"U2","data":{"kind":"elements","items":[
                {"kind":"reference","name":"Shared"},{"kind":"reference","name":"O2"}]}},
              {"name":"Shared","data":{"kind":"fields","fields":[
                {"name":"kind","required":true,"type":{"kind":"string","const":"s1"}},
                {"name":"type","required":true,"type":{"kind":"string","const":"x1"}},
                {"name":"v","required":true,"type":{"kind":"integer"}}
              ]}},
              {"name":"O1","data":{"kind":"fields","fields":[
                {"name":"kind","required":true,"type":{"kind":"string","const":"o1"}}
              ]}},
              {"name":"O2","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"x2"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        let shared_start = lib.find("pub struct Shared {").expect("Shared struct");
        let shared_block = &lib[shared_start..];
        assert!(
            shared_block.contains("pub kind:"),
            "Shared keeps kind: {shared_block}"
        );
        assert!(
            shared_block.contains("pub r#type:"),
            "Shared keeps type: {shared_block}"
        );
        assert!(lib.contains("#[serde(tag = \"kind\")]"), "{lib}");
        assert!(lib.contains("#[serde(tag = \"type\")]"), "{lib}");
        // Inline variants for Shared in both unions (no Shared(Shared) newtype).
        assert_eq!(lib.matches("Shared(Shared)").count(), 0, "{lib}");
    }

    #[test]
    fn emit_payload_and_requester_traits_with_constructors() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendThing","return_type":{"kind":"bool"},"hasMultipart":true,"args":[
                {"name":"chat_id","required":true,"type":{"kind":"integer"}},
                {"name":"note","required":false,"type":{"kind":"string"}}
              ]},
              {"name":"getMe","return_type":{"kind":"bool"},"args":[]}
            ],"objects":[]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub trait Payload"), "{lib}");
        assert!(lib.contains("type Output = bool"), "{lib}");
        assert!(
            lib.contains("const NAME: &'static str = \"sendThing\""),
            "{lib}"
        );
        assert!(lib.contains("impl MultipartPayload for SendThing"), "{lib}");
        assert!(
            lib.contains("fn send_thing(&self, chat_id: i64) -> SendThing;"),
            "{lib}"
        );
        assert!(lib.contains("fn get_me(&self) -> GetMe;"), "{lib}");
        assert!(
            lib.contains("pub fn new() -> Self"),
            "zero-required payloads also get new(): {lib}"
        );
        assert!(lib.contains("pub fn new(chat_id: i64) -> Self"), "{lib}");
        assert!(lib.contains("note: None"), "{lib}");
    }

    #[test]
    fn emit_aux_name_never_claims_generated_trait_names() {
        // Object Multipart + field payload -> aux ctx would be
        // MultipartPayload, which is a generated trait name: the aux
        // enum must be suffixed instead of colliding with the trait.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Multipart","data":{"kind":"fields","fields":[
              {"name":"payload","required":true,"type":{"kind":"string","one_of":["a","b"]}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub trait MultipartPayload"), "{lib}");
        assert!(
            lib.contains("pub enum MultipartPayload2 {"),
            "aux suffixed away from trait: {lib}"
        );
        assert!(!lib.contains("pub enum MultipartPayload {"), "{lib}");
    }

    #[test]
    fn emit_input_file_enum_and_collect_impls() {
        // InputFile arrives as an unknown-kind object in the IR and must
        // lower to the backend's own enum (not a Value placeholder);
        // containing types/payloads get InputFileCollect impls.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendPhoto","return_type":{"kind":"bool"},"hasMultipart":true,"args":[
                {"name":"chat_id","required":true,"type":{"kind":"integer"}},
                {"name":"photo","required":true,"type":{"kind":"reference","name":"InputFile"}}
              ]}
            ],"objects":[
              {"name":"InputFile","data":{"kind":"unknown"}},
              {"name":"Album","data":{"kind":"fields","fields":[
                {"name":"files","required":true,"type":{"kind":"array","items":{"kind":"reference","name":"InputFile"}}}
              ]}},
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"album","required":true,"type":{"kind":"reference","name":"Album"}},
                {"name":"thumb","required":false,"type":{"kind":"reference","name":"InputFile"}},
                {"name":"n","required":true,"type":{"kind":"integer"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub enum InputFile {"), "{lib}");
        assert!(lib.contains("attach://"), "attach serialization: {lib}");
        assert!(
            !lib.contains("pub type InputFile = serde_json::Value;"),
            "no placeholder for InputFile: {lib}"
        );
        assert!(
            lib.contains("impl InputFileCollect for SendPhoto"),
            "payload collect impl: {lib}"
        );
        assert!(
            lib.contains("impl InputFileCollect for Holder"),
            "struct collect impl: {lib}"
        );
        assert!(
            lib.contains("(&self.album).collect_named_files(&__path, out);"),
            "parenthesized receiver in collect stmts: {lib}"
        );
        assert!(
            !lib.contains("&self.album.collect_files(out);")
                && !lib.contains("&self.album.collect_named_files(out);"),
            "unparenthesized receiver would parse as borrow of result: {lib}"
        );
        assert!(
            !out.report
                .unsupported_objects
                .iter()
                .any(|n| n == "InputFile"),
            "InputFile must not be reported unsupported: {:?}",
            out.report.unsupported_objects
        );
        assert!(
            !out.report
                .diagnostics
                .iter()
                .any(|d| d.starts_with("InputFile: unsupported object kind")),
            "no placeholder diagnostic for InputFile: {:?}",
            out.report.diagnostics
        );
    }

    #[test]
    fn emit_tagged_collect_guards_mixed_members_and_out_field() {
        // TU mixes a file-carrying member (TA, externally used so it is
        // inlined, with a field literally named `out`) and a file-free
        // stripped member (TB). The collect impl must not call
        // collect_files on TB (no such impl) and must not let the `out`
        // pattern binding shadow the collector parameter.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"InputFile","data":{"kind":"unknown"}},
              {"name":"TU","data":{"kind":"elements","items":[
                {"kind":"reference","name":"TA"},{"kind":"reference","name":"TB"}
              ]}},
              {"name":"TA","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"a"}},
                {"name":"out","required":true,"type":{"kind":"reference","name":"InputFile"}}
              ]}},
              {"name":"TB","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"b"}},
                {"name":"x","required":true,"type":{"kind":"integer"}}
              ]}},
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"ta","required":true,"type":{"kind":"reference","name":"TA"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(
            !lib.contains("Self::TB(v) => v.collect_named_files(&__path, out)"),
            "file-free stripped member must not be called: {lib}"
        );
        assert!(
            lib.contains("Self::TB(_) => {}"),
            "empty arm for file-free member: {lib}"
        );
        assert!(
            lib.contains("out: __collect_out"),
            "out field bound under alias: {lib}"
        );
        assert!(
            lib.contains("out.push((__path.clone(), (*__collect_out).clone()));"),
            "alias used in collect stmt: {lib}"
        );
    }

    #[test]
    fn emit_synthetic_input_file_when_absent_and_diagnoses_wrong_kind() {
        // No InputFile object in the IR: the backend enum is emitted
        // synthetically so trait/collect signatures still compile.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendThing","return_type":{"kind":"bool"},"hasMultipart":true,"args":[]}
            ],"objects":[]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(
            lib.contains("pub enum InputFile {"),
            "synthetic enum: {lib}"
        );
        assert!(
            lib.contains("impl InputFileCollect for SendThing"),
            "multipart payload collect impl: {lib}"
        );

        // InputFile defined as a real struct: backend enum is NOT
        // emitted and the limitation is diagnosed in the report.
        let doc2: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"InputFile","data":{"kind":"fields","fields":[
                {"name":"x","required":true,"type":{"kind":"integer"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract2 = resolve(&doc2).expect("resolve");
        let out2 = emit(&contract2);
        let lib2 = &out2.files[0].1;
        assert!(!lib2.contains("pub enum InputFile {"), "{lib2}");
        assert!(lib2.contains("pub struct InputFile {"), "{lib2}");
        assert!(
            out2.report
                .diagnostics
                .iter()
                .any(|d| d.starts_with("InputFile: object kind \"fields\"")),
            "wrong-kind diagnostic: {:?}",
            out2.report.diagnostics
        );
    }

    #[test]
    fn contract_and_emit_seeded_fuzz_invariants_hold() {
        // Deterministic seeded structured fuzz over small IR documents
        // (mirrors the extractor TL fuzz): resolve must either fail
        // closed with errors or emit a structurally sound crate text
        // (unique top-level definitions, balanced braces, impl targets
        // defined, deterministic). Panics are failures.
        fn xr(state: &mut u64) -> u64 {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            *state
        }
        fn pick<'a>(pool: &[&'a str], state: &mut u64) -> &'a str {
            pool[(xr(state) as usize) % pool.len()]
        }
        fn ty_json(names: &[String], state: &mut u64, depth: usize) -> String {
            if depth == 0 {
                return match xr(state) % 5 {
                    0 => r#"{"kind":"string"}"#.to_string(),
                    1 => r#"{"kind":"integer"}"#.to_string(),
                    2 => r#"{"kind":"bool"}"#.to_string(),
                    3 => r#"{"kind":"float"}"#.to_string(),
                    _ => {
                        let target = if xr(state) % 10 == 0 {
                            "Missing".to_string()
                        } else {
                            pick(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), state)
                                .to_string()
                        };
                        format!(r#"{{"kind":"reference","name":"{target}"}}"#)
                    }
                };
            }
            match xr(state) % 10 {
                0 => r#"{"kind":"string","const":"a"}"#.to_string(),
                1 => r#"{"kind":"string","one_of":["a","b"]}"#.to_string(),
                8 => r#"{"kind":"string","one_of":["a","b"],"default":"a"}"#.to_string(),
                9 => r#"{"kind":"integer","min":0,"max":10,"default":3}"#.to_string(),
                2 => format!(
                    r#"{{"kind":"array","items":{}}}"#,
                    ty_json(names, state, depth - 1)
                ),
                3 => format!(
                    r#"{{"kind":"or","items":[{},{}]}}"#,
                    ty_json(names, state, depth - 1),
                    ty_json(names, state, depth - 1)
                ),
                _ => ty_json(names, state, 0),
            }
        }
        let mut state: u64 = 0x243f6a8885a308d3;
        let mut ok_cases = 0usize;
        let mut tagged_cases = 0usize;
        for case in 0..300u64 {
            let nobj = (xr(&mut state) % 5) as usize + 1;
            let obj_names: Vec<String> = (0..nobj).map(|i| format!("Obj{i}")).collect();
            // Reference pool additionally includes the backend InputFile
            // (emitted as an unknown-kind object below), exercising the
            // InputFileCollect fixpoint paths under fuzz.
            let mut ref_pool = obj_names.clone();
            ref_pool.push("InputFile".to_string());
            // Coordinated tagged-union mode: all but the last object are
            // members carrying distinct required `type` consts, the
            // last is their elements union (exercises TaggedUnion
            // lowering under fuzz, previously only unit-tested).
            let tagged_mode = nobj >= 3 && xr(&mut state) % 4 == 0;
            let mut objects = r#"{"name":"InputFile","data":{"kind":"unknown"}},"#.to_string();
            for (oi, name) in obj_names.iter().enumerate() {
                let is_tagged_union = tagged_mode && oi == nobj - 1;
                let is_tagged_member = tagged_mode && oi < nobj - 1;
                if is_tagged_union {
                    let items: Vec<String> = obj_names[..nobj - 1]
                        .iter()
                        .map(|t| format!(r#"{{"kind":"reference","name":"{t}"}}"#))
                        .collect();
                    objects.push_str(&format!(
                        r#"{{"name":"{name}","data":{{"kind":"elements","items":[{}]}}}},"#,
                        items.join(",")
                    ));
                } else if is_tagged_member {
                    let nf = (xr(&mut state) % 3) as usize;
                    let mut fields = format!(
                        r#"{{"name":"type","required":true,"type":{{"kind":"string","const":"t{oi}"}}}},"#
                    );
                    for j in 0..nf {
                        let req = xr(&mut state) % 2 == 0;
                        fields.push_str(&format!(
                            r#"{{"name":"f{j}","required":{req},"type":{}}},"#,
                            ty_json(&ref_pool, &mut state, 2)
                        ));
                    }
                    if fields.ends_with(',') {
                        fields.pop();
                    }
                    objects.push_str(&format!(
                        r#"{{"name":"{name}","data":{{"kind":"fields","fields":[{fields}]}}}},"#
                    ));
                } else if xr(&mut state) % 10 < 3 {
                    // elements union of references
                    let n = (xr(&mut state) % 3) as usize + 1;
                    let items: Vec<String> = (0..n)
                        .map(|_| {
                            let t = pick(
                                &ref_pool.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                                &mut state,
                            );
                            format!(r#"{{"kind":"reference","name":"{t}"}}"#)
                        })
                        .collect();
                    objects.push_str(&format!(
                        r#"{{"name":"{name}","data":{{"kind":"elements","items":[{}]}}}},"#,
                        items.join(",")
                    ));
                } else {
                    let nf = (xr(&mut state) % 4) as usize;
                    let mut fields = String::new();
                    for j in 0..nf {
                        let req = xr(&mut state) % 2 == 0;
                        fields.push_str(&format!(
                            r#"{{"name":"f{j}","required":{req},"type":{}}},"#,
                            ty_json(&ref_pool, &mut state, 2)
                        ));
                    }
                    if fields.ends_with(',') {
                        fields.pop();
                    }
                    objects.push_str(&format!(
                        r#"{{"name":"{name}","data":{{"kind":"fields","fields":[{fields}]}}}},"#
                    ));
                }
            }
            if objects.ends_with(',') {
                objects.pop();
            }
            let nmeth = (xr(&mut state) % 3) as usize;
            let mut methods = String::new();
            for i in 0..nmeth {
                let na = (xr(&mut state) % 3) as usize;
                let mut args = String::new();
                for j in 0..na {
                    let req = xr(&mut state) % 2 == 0;
                    args.push_str(&format!(
                        r#"{{"name":"a{j}","required":{req},"type":{}}},"#,
                        ty_json(&ref_pool, &mut state, 1)
                    ));
                }
                if args.ends_with(',') {
                    args.pop();
                }
                let ret = ty_json(&ref_pool, &mut state, 1);
                let multipart = if xr(&mut state) % 4 == 0 {
                    r#""hasMultipart":true,"#
                } else {
                    ""
                };
                methods.push_str(&format!(
                    r#"{{"name":"meth{i}case{case}",{multipart}"return_type":{ret},"args":[{args}]}},"#
                ));
            }
            if methods.ends_with(',') {
                methods.pop();
            }
            let text = format!(r#"{{"version":"0","methods":[{methods}],"objects":[{objects}]}}"#);
            let doc: DocumentedIr = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("case {case}: fixture must parse: {e}: {text}"));
            match resolve(&doc) {
                Err(errors) => {
                    assert!(!errors.is_empty(), "case {case}: empty error list");
                }
                Ok(contract) => {
                    ok_cases += 1;
                    if !contract.tagged_unions.is_empty() {
                        tagged_cases += 1;
                    }
                    let out1 = emit(&contract);
                    let out2 = emit(&contract);
                    assert_eq!(out1.files, out2.files, "case {case}: deterministic");
                    let lib = &out1.files[0].1;
                    let opens = lib.matches('{').count();
                    let closes = lib.matches('}').count();
                    assert_eq!(opens, closes, "case {case}: balanced braces\n{lib}");
                    fn def_name(rest: &str) -> String {
                        let rest = rest.strip_prefix("r#").unwrap_or(rest);
                        rest.chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .collect()
                    }
                    let mut defs: std::collections::BTreeSet<String> =
                        std::collections::BTreeSet::new();
                    for line in lib.lines() {
                        for kw in ["pub struct ", "pub enum ", "pub type ", "pub trait "] {
                            if let Some(rest) = line.strip_prefix(kw) {
                                let name = def_name(rest);
                                assert!(
                                    defs.insert(name.clone()),
                                    "case {case}: duplicate top-level def {name}\n{lib}"
                                );
                            }
                        }
                    }
                    let mut impls: std::collections::BTreeSet<String> =
                        std::collections::BTreeSet::new();
                    for line in lib.lines() {
                        for prefix in [
                            "impl Payload for ",
                            "impl MultipartPayload for ",
                            "impl InputFileCollect for ",
                            "impl Default for ",
                        ] {
                            if let Some(rest) = line.strip_prefix(prefix) {
                                let name = def_name(rest);
                                assert!(
                                    defs.contains(&name),
                                    "case {case}: {prefix}{name} target not defined\n{lib}"
                                );
                                assert!(
                                    impls.insert(format!("{prefix}{name}")),
                                    "case {case}: duplicate impl {prefix}{name}\n{lib}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(
            ok_cases >= 150,
            "structured fuzz must resolve many cases, got {ok_cases}"
        );
        assert!(
            tagged_cases >= 10,
            "structured fuzz must exercise tagged unions, got {tagged_cases}"
        );
    }

    #[test]
    fn emit_multipart_form_fields_surface() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendPhoto","return_type":{"kind":"bool"},"hasMultipart":true,"args":[
                {"name":"chat_id","required":true,"type":{"kind":"integer"}},
                {"name":"photo","required":true,"type":{"kind":"reference","name":"InputFile"}}
              ]}
            ],"objects":[{"name":"InputFile","data":{"kind":"unknown"}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let out = emit(&contract);
        let lib = &out.files[0].1;
        assert!(lib.contains("pub enum MultipartField"), "{lib}");
        assert!(lib.contains("fn form_fields(&self)"), "{lib}");
        assert!(
            lib.contains("fn collect_named_files(&self, prefix: &str"),
            "{lib}"
        );
        assert!(
            lib.contains("fn collect_files(&self, out: &mut Vec<InputFile>)"),
            "default collect_files retained: {lib}"
        );
        assert!(
            lib.contains("format!(\"{prefix}.photo\")"),
            "dotted path join: {lib}"
        );
        assert!(
            lib.contains("attach://"),
            "attach skip in form_fields: {lib}"
        );
        assert!(
            lib.contains("fn multipart_body(&self, boundary: &str)"),
            "{lib}"
        );
        assert!(lib.contains("Content-Disposition: form-data;"), "{lib}");
        assert!(lib.contains("application/octet-stream"), "{lib}");
    }

    #[test]
    fn emit_tagged_inline_aliases_prefix_and_path_fields() {
        // Inline member fields named `prefix`/`__path` must not shadow
        // the collector's own identifiers in the pattern.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[
              {"name":"InputFile","data":{"kind":"unknown"}},
              {"name":"TU","data":{"kind":"elements","items":[
                {"kind":"reference","name":"IA"},{"kind":"reference","name":"IB"}
              ]}},
              {"name":"IA","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"a"}},
                {"name":"prefix","required":true,"type":{"kind":"reference","name":"InputFile"}},
                {"name":"__path","required":true,"type":{"kind":"reference","name":"InputFile"}}
              ]}},
              {"name":"IB","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"b"}}
              ]}},
              {"name":"Holder2","data":{"kind":"fields","fields":[
                {"name":"ia","required":true,"type":{"kind":"reference","name":"IA"}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let lib = &emit(&contract).files[0].1;
        assert!(lib.contains("prefix: __collect_prefix"), "{lib}");
        assert!(lib.contains("__path: __collect___path"), "{lib}");
        assert!(lib.contains("(*__collect_prefix).clone()"), "{lib}");
        assert!(lib.contains("(*__collect___path).clone()"), "{lib}");
    }

    #[test]
    fn emit_aux_name_never_claims_multipart_field() {
        // Object Multipart + field `field` -> aux ctx MultipartField,
        // which is the generated backend enum: must suffix away.
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"Multipart","data":{"kind":"fields","fields":[
              {"name":"field","required":true,"type":{"kind":"string","one_of":["a","b"]}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let lib = &emit(&contract).files[0].1;
        assert!(lib.contains("pub enum MultipartField {"), "{lib}");
        assert!(lib.contains("pub enum MultipartField2 {"), "{lib}");
    }

    #[test]
    fn emit_client_transport_surface() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendThing","return_type":{"kind":"bool"},"hasMultipart":true,"args":[
                {"name":"chat_id","required":true,"type":{"kind":"integer"}}
              ]},
              {"name":"getMe","return_type":{"kind":"bool"},"args":[]}
            ],"objects":[]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let lib = &emit(&contract).files[0].1;
        assert!(lib.contains("pub trait Transport {"), "{lib}");
        assert!(lib.contains("pub struct Client<T: Transport>"), "{lib}");
        assert!(lib.contains("pub enum CallError<E>"), "{lib}");
        assert!(
            lib.contains("impl<T: Transport> Requester for Client<T>"),
            "{lib}"
        );
        assert!(
            lib.contains(
                "fn send_thing(&self, chat_id: i64) -> SendThing { SendThing::new(chat_id) }"
            ),
            "{lib}"
        );
        assert!(
            lib.contains("fn get_me(&self) -> GetMe { GetMe::new() }"),
            "{lib}"
        );
        assert!(lib.contains("pub fn call_multipart<P>("), "{lib}");
        assert!(lib.contains("missing ok"), "{lib}");
        assert!(lib.contains("pub fn call_multipart_auto<P>("), "{lib}");
        assert!(lib.contains("0xcbf29ce484222325"), "fnv basis: {lib}");
        assert!(
            lib.contains("payload carries upload files; use call_multipart"),
            "{lib}"
        );
        assert!(
            lib.contains("impl InputFileCollect for GetMe"),
            "every payload gets a collect impl: {lib}"
        );
    }

    #[test]
    fn emit_int_literal_enums_with_manual_serde() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[
              {"name":"sendThing","return_type":{"kind":"bool"},"args":[
                {"name":"level","required":true,"type":{"kind":"integer","one_of":[1,10],"default":10}}
              ]}
            ],"objects":[
              {"name":"Holder","data":{"kind":"fields","fields":[
                {"name":"mode","required":true,"type":{"kind":"integer","one_of":[0]}}
              ]}}
            ]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        let lib = &emit(&contract).files[0].1;
        assert!(lib.contains("pub enum SendThingLevel {"), "{lib}");
        assert!(lib.contains("    V1,"), "{lib}");
        assert!(lib.contains("    V10,"), "{lib}");
        assert!(
            lib.contains("serializer.serialize_i64(self.value())"),
            "{lib}"
        );
        assert!(lib.contains("10 => Ok(SendThingLevel::V10)"), "{lib}");
        assert!(lib.contains("10u64 => Ok(SendThingLevel::V10)"), "{lib}");
        assert!(lib.contains("pub enum HolderMode {"), "{lib}");
        assert!(lib.contains("    V0,"), "{lib}");
        // Default literal resolves to the enum variant, not a bare 10.
        assert!(
            lib.contains("SendThingLevel::V10"),
            "default variant: {lib}"
        );
    }

    #[test]
    fn emit_is_deterministic() {
        let doc: DocumentedIr = serde_json::from_str(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"x","required":true,"type":{"kind":"string"}}
            ]}}]}"#,
        )
        .expect("fixture");
        let contract = resolve(&doc).expect("resolve");
        assert_eq!(emit(&contract).files, emit(&contract).files);
    }
}
