// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Resolved API contract model: the target-neutral boundary between
//! evidence IR (documented/observed) and any code generator backend.
//!
//! `resolve` turns the documented Bot API IR into a validated contract:
//! dangling references, duplicate names and malformed shapes are errors;
//! known unsupported object kinds are preserved as explicit
//! `Unsupported` definitions with diagnostics, never silently dropped.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// ---------- input (documented IR subset, permissive) ----------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentedIr {
    pub version: String,
    /// Date stamp of the `recent_changes` section the extractor read
    /// (producer-emitted on real IR, e.g. `"2026-11-22"`). Absent on
    /// trimmed fixtures; carried through resolve, never invented.
    #[serde(default)]
    pub recent_changes: Option<String>,
    /// Extractor diagnostics emitted alongside the IR (producer-side
    /// boundaries such as facts-on-unsupported-type). Absent on
    /// trimmed fixtures. Carried through resolve into the report so
    /// they are not silently dropped at the strict-schema boundary.
    #[serde(default)]
    pub diagnostics: Vec<DocDiagnostic>,
    /// Input format identifier (`tba-dom-ir/1` when the document was
    /// adapted from the teloxide IR envelope; absent for native
    /// documented IR). Internal fields populated by adapters.
    #[serde(default)]
    pub ir_format: Option<String>,
    #[serde(default)]
    pub source_html_sha256: Option<String>,
    #[serde(default)]
    pub source_provider_ref: Option<String>,
    #[serde(default)]
    pub methods: Vec<DocMethod>,
    #[serde(default)]
    pub objects: Vec<DocObject>,
}

/// One extractor diagnostic in the documented-IR envelope. The
/// producer always emits all four keys (`kind`, `owner`, `field`,
/// `message`) and all four are required: an entry missing any of
/// them (including an empty `{}`) is rejected by the strict schema.
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct DocDiagnostic {
    pub kind: String,
    pub owner: String,
    pub field: String,
    pub message: String,
}

/// One documentation link carried on methods/objects/fields.
/// Both keys are producer-emitted and required; unknown keys are
/// rejected. Links are descriptive metadata: accepted by the strict
/// schema, not carried into the resolved contract.
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct DocLink {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocMethod {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub description_md: String,
    #[serde(default)]
    pub docs_link: String,
    #[serde(default)]
    pub links: Vec<DocLink>,
    #[serde(default, rename = "hasMultipart")]
    pub multipart: bool,
    #[serde(default)]
    pub args: Vec<DocField>,
    #[serde(default, rename = "return_type")]
    pub return_type: Option<DocType>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocField {
    pub name: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub description_md: String,
    #[serde(default)]
    pub links: Vec<DocLink>,
    #[serde(rename = "type", default)]
    pub ty: Option<DocType>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocObject {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub description_md: String,
    #[serde(default)]
    pub docs_link: String,
    #[serde(default)]
    pub links: Vec<DocLink>,
    #[serde(default, rename = "string_alternative")]
    pub string_alternative: bool,
    pub data: DocData,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocData {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub fields: Vec<DocField>,
    #[serde(default)]
    pub items: Option<DocItems>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
pub enum DocItems {
    Single(Box<DocType>),
    List(Vec<DocType>),
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct DocType {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    #[serde(default)]
    pub min: Option<serde_json::Value>,
    #[serde(default)]
    pub max: Option<serde_json::Value>,
    #[serde(default)]
    pub min_len: Option<serde_json::Value>,
    #[serde(default)]
    pub max_len: Option<serde_json::Value>,
    #[serde(default)]
    pub one_of: Vec<serde_json::Value>,
    /// Literal constraint: a string for `kind: "string"`, a bool for
    /// `kind: "bool"` (the `True` cell). Typed per-kind at lowering;
    /// a wrong JSON type is diagnosed and dropped there.
    #[serde(default, rename = "const")]
    pub const_value: Option<serde_json::Value>,
    #[serde(default)]
    pub items: Option<DocItems>,
    /// Provider semantic rules carried on teloxide-IR type nodes
    /// (e.g. `MultipartReference`). Absent in documented IR.
    #[serde(default)]
    pub rules: Vec<String>,
}

// ---------- teloxide IR (`tba-dom-ir/1`) adapter ----------
//
// The teloxide production backend consumes a second IR envelope
// produced by the same DOM provider (`tools/bot-api-dom` in
// teloxide-fork): flattened objects (`fields`/`elements` at top
// level, no `data` wrapper), `multipart` instead of `hasMultipart`,
// typed nodes carrying `rules`, and a `source` provenance block
// instead of the documented envelope. This adapter converts that
// envelope into `DocumentedIr` losslessly for every fact both
// backends consume (provenance, docs/links, rules on field types,
// multipart, const/default/bounds), so one resolved `Contract`
// can feed both the standalone and teloxide backends.

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideIr {
    format: String,
    source: TeloxideSource,
    counts: TeloxideCounts,
    #[serde(default)]
    methods: Vec<TeloxideMethod>,
    #[serde(default)]
    objects: Vec<TeloxideObject>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TeloxideCounts {
    methods: usize,
    objects: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideSource {
    api_version: String,
    html_sha256: String,
    provider_ref: String,
    recent_changes: TeloxideDate,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideDate {
    year: i64,
    month: i64,
    day: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideMethod {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    description_md: String,
    #[serde(default)]
    docs_link: String,
    #[serde(default)]
    links: Vec<DocLink>,
    #[serde(default, rename = "return_type")]
    return_type: Option<TeloxideType>,
    #[serde(default)]
    multipart: bool,
    #[serde(default)]
    args: Vec<TeloxideField>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideObject {
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    description_md: String,
    #[serde(default)]
    docs_link: String,
    #[serde(default)]
    links: Vec<DocLink>,
    #[serde(default, rename = "string_alternative")]
    string_alternative: Option<bool>,
    #[serde(default)]
    fields: Vec<TeloxideField>,
    #[serde(default)]
    elements: Vec<TeloxideType>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeloxideField {
    name: String,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    description: String,
    #[serde(default)]
    description_md: String,
    #[serde(default)]
    links: Vec<DocLink>,
    #[serde(rename = "type", default)]
    ty: Option<TeloxideType>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
enum TeloxideItems {
    Single(Box<TeloxideType>),
    List(Vec<TeloxideType>),
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TeloxideType {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    #[serde(default)]
    pub min: Option<serde_json::Value>,
    #[serde(default)]
    pub max: Option<serde_json::Value>,
    #[serde(default)]
    pub min_len: Option<serde_json::Value>,
    #[serde(default)]
    pub max_len: Option<serde_json::Value>,
    #[serde(default)]
    pub one_of: Vec<serde_json::Value>,
    #[serde(default, rename = "const")]
    pub const_value: Option<serde_json::Value>,
    #[serde(default)]
    pub items: Option<TeloxideItems>,
    #[serde(default)]
    pub rules: Vec<String>,
}

fn teloxide_type_to_doc(t: &TeloxideType) -> DocType {
    DocType {
        kind: t.kind.clone(),
        name: t.name.clone(),
        default: t.default.clone(),
        min: t.min.clone(),
        max: t.max.clone(),
        min_len: t.min_len.clone(),
        max_len: t.max_len.clone(),
        one_of: t.one_of.clone(),
        const_value: t.const_value.clone(),
        items: t.items.as_ref().map(|items| match items {
            TeloxideItems::Single(inner) => DocItems::Single(Box::new(teloxide_type_to_doc(inner))),
            TeloxideItems::List(list) => {
                DocItems::List(list.iter().map(teloxide_type_to_doc).collect())
            }
        }),
        rules: t.rules.clone(),
    }
}

fn teloxide_field_to_doc(f: &TeloxideField) -> DocField {
    let ty = f.ty.as_ref().map(|t| {
        let mut doc_ty = teloxide_type_to_doc(t);
        // Legacy teloxide IR (pre-sync provider) encodes string
        // discriminators as `default` with empty `one_of` and no
        // `const` key. On required fields that shape is exactly the
        // collapsed-const encoding (verified: 184 such fields, all
        // discriminators; zero legitimate required string defaults
        // with empty one_of in either pinned IR). Promote it back
        // to const so tagged-union detection works on both eras.
        // The documented path never needs this (its consts are
        // already separate) and promotion applies only here.
        if f.required
            && doc_ty.kind == "string"
            && doc_ty.const_value.is_none()
            && doc_ty.one_of.is_empty()
            && doc_ty.default.as_ref().and_then(|d| d.as_str()).is_some()
        {
            doc_ty.const_value = doc_ty.default.take();
        }
        doc_ty
    });
    DocField {
        name: f.name.clone(),
        required: f.required,
        description: f.description.clone(),
        description_md: f.description_md.clone(),
        links: f.links.clone(),
        ty,
    }
}

/// Parse a teloxide `tba-dom-ir/1` document and adapt it to the
/// shared `DocumentedIr` envelope. Fails on format mismatch or a
/// `counts` block disagreeing with the actual array lengths.
pub fn parse_teloxide_ir(text: &str) -> Result<DocumentedIr, String> {
    let ir: TeloxideIr = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if ir.format != "tba-dom-ir/1" {
        return Err(format!("unsupported teloxide IR format {:?}", ir.format));
    }
    if ir.counts.methods != ir.methods.len() || ir.counts.objects != ir.objects.len() {
        return Err(format!(
            "teloxide IR counts ({} methods, {} objects) disagree with arrays ({} methods, {} objects)",
            ir.counts.methods,
            ir.counts.objects,
            ir.methods.len(),
            ir.objects.len()
        ));
    }
    let methods = ir
        .methods
        .iter()
        .map(|m| DocMethod {
            name: m.name.clone(),
            description: m.description.clone(),
            description_md: m.description_md.clone(),
            docs_link: m.docs_link.clone(),
            links: m.links.clone(),
            multipart: m.multipart,
            args: m.args.iter().map(teloxide_field_to_doc).collect(),
            return_type: m.return_type.as_ref().map(teloxide_type_to_doc),
        })
        .collect();
    let mut diagnostics = Vec::new();
    let objects = ir
        .objects
        .iter()
        .map(|o| {
            // Parallel data on the non-canonical side of an object
            // is dropped by conversion; diagnose it (input-level
            // diagnostic, strict-gated) instead of losing it silently.
            let parallel = match o.kind.as_str() {
                "elements" if !o.fields.is_empty() => Some("fields"),
                "fields" if !o.elements.is_empty() => Some("elements"),
                other
                    if other != "fields"
                        && other != "elements"
                        && (!o.fields.is_empty() || !o.elements.is_empty()) =>
                {
                    Some("fields/elements")
                }
                _ => None,
            };
            if let Some(side) = parallel {
                diagnostics.push(DocDiagnostic {
                    kind: "parallel-data-dropped".to_string(),
                    owner: o.name.clone(),
                    field: String::new(),
                    message: format!(
                        "{} present on {} object are dropped by teloxide IR adaptation",
                        side, o.kind
                    ),
                });
            }
            let data = match o.kind.as_str() {
                "elements" => DocData {
                    kind: "elements".to_string(),
                    fields: Vec::new(),
                    items: Some(DocItems::List(
                        o.elements.iter().map(teloxide_type_to_doc).collect(),
                    )),
                },
                "fields" => DocData {
                    kind: "fields".to_string(),
                    fields: o.fields.iter().map(teloxide_field_to_doc).collect(),
                    items: None,
                },
                other => DocData {
                    kind: other.to_string(),
                    fields: Vec::new(),
                    items: None,
                },
            };
            DocObject {
                name: o.name.clone(),
                description: o.description.clone(),
                description_md: o.description_md.clone(),
                docs_link: o.docs_link.clone(),
                links: o.links.clone(),
                // Teloxide IR has no string_alternative key; the
                // provider derives it from this exact description
                // phrase (semantics::string_alternative).
                string_alternative: o.string_alternative.unwrap_or_else(|| {
                    o.description
                        .contains("String can be used instead of this object")
                }),
                data,
            }
        })
        .collect();
    let recent = ir.source.recent_changes;
    Ok(DocumentedIr {
        version: ir.source.api_version.clone(),
        recent_changes: Some(format!(
            "{:04}-{:02}-{:02}",
            recent.year, recent.month, recent.day
        )),
        diagnostics,
        ir_format: Some(ir.format.clone()),
        source_html_sha256: Some(ir.source.html_sha256.clone()),
        source_provider_ref: Some(ir.source.provider_ref.clone()),
        methods,
        objects,
    })
}

// ---------- resolved contract (target-neutral) ----------

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Bool {
        /// Literal constraint from a `True`/`False` type cell:
        /// when present, the value is exactly this. Distinct from
        /// `default`, which only fills absence. Invariant after
        /// lowering: `const_value.is_some()` implies
        /// `default.is_none()` (a conflicting default is diagnosed
        /// and dropped; an agreeing one is redundant and dropped).
        const_value: Option<bool>,
        default: Option<bool>,
    },
    Int {
        default: Option<i64>,
        literals: Vec<i64>,
        min: Option<i64>,
        max: Option<i64>,
    },
    Float,
    Str {
        one_of: Vec<String>,
        const_value: Option<String>,
        default: Option<String>,
        min_len: Option<i64>,
        max_len: Option<i64>,
    },
    Ref(String),
    Array(Box<Ty>),
    Or(Vec<Ty>),
    Unsupported(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    pub required: bool,
    pub description: String,
    pub description_md: String,
    pub links: Vec<DocLink>,
    /// Semantic rules from the field's top type node (teloxide IR
    /// `rules`, e.g. `MultipartReference`). Nested type-node rules
    /// are not carried (no backend consumes them today).
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ObjectKind {
    Struct(Vec<Field>),
    Union(Vec<Ty>),
    /// Discriminated union: every variant is a reference to a struct
    /// carrying the same required string field with a distinct const
    /// literal (the tag). Deserialization selects the variant by the
    /// tag value; member-struct emission may omit the tag field only
    /// when the member is consumed exclusively through tagged unions.
    TaggedUnion {
        tag_field: String,
        variants: Vec<(String, String)>, // (tag literal, referenced type name)
    },
    Unsupported {
        kind: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectDef {
    pub name: String,
    pub description: String,
    pub description_md: String,
    pub docs_link: String,
    pub links: Vec<DocLink>,
    pub string_alternative: bool,
    pub kind: ObjectKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MethodDef {
    pub name: String,
    pub description: String,
    pub description_md: String,
    pub docs_link: String,
    pub links: Vec<DocLink>,
    pub multipart: bool,
    pub args: Vec<Field>,
    pub return_ty: Ty,
}

#[derive(Debug, Default)]
pub struct Contract {
    pub api_version: String,
    /// Envelope `recent_changes` stamp from the input IR, if present.
    pub recent_changes: Option<String>,
    /// Extractor diagnostics carried by the input IR envelope,
    /// preserved verbatim (order included) for the report.
    pub input_diagnostics: Vec<DocDiagnostic>,
    /// Input format identifier (`tba-dom-ir/1` for teloxide-IR
    /// inputs adapted via `parse_teloxide_ir`; None for native
    /// documented IR).
    pub ir_format: Option<String>,
    pub source_html_sha256: Option<String>,
    pub source_provider_ref: Option<String>,
    pub objects: Vec<ObjectDef>,
    pub methods: Vec<MethodDef>,
    /// Non-fatal boundaries, in deterministic encounter order.
    pub diagnostics: Vec<String>,
    /// Objects with an unsupported data kind (name, raw kind).
    pub unsupported_objects: Vec<(String, String)>,
    pub const_fields: usize,
    pub int_literal_sets: usize,
    pub string_alternative_objects: Vec<String>,
    pub defaults: usize,
    /// Bound slots (min/max/min_len/max_len values) carried by types.
    pub bounded_fields: usize,
    /// Methods flagged multipart in the documented IR.
    pub multipart_methods: Vec<String>,
    /// Objects lowered as discriminator-tagged unions.
    pub tagged_unions: Vec<String>,
}

fn bound_i64(
    v: &Option<serde_json::Value>,
    owner: &str,
    what: &str,
    diagnostics: &mut Vec<String>,
) -> Option<i64> {
    match v {
        None => None,
        Some(x) => match x.as_i64() {
            Some(n) => Some(n),
            None => {
                diagnostics.push(format!(
                    "{owner}: {what} bound has wrong JSON type {x}, dropped"
                ));
                None
            }
        },
    }
}

/// True only when `s` is outside the length bounds under *every*
/// candidate unit. The IR does not pin the unit of `min_len`/`max_len`
/// (bytes vs Unicode scalars vs UTF-16 code units — see
/// `spec/project-v0.1.ru.md` on string length unit), and the three
/// measures disagree on non-ASCII text (e.g. U+1F600 is 4 bytes,
/// 2 UTF-16 units, 1 scalar). Byte length alone would falsely drop
/// conforming non-ASCII defaults/literals; scalar count alone would
/// falsely keep ones Telegram might reject. So: definitely outside
/// only when *every* candidate measure (scalars, UTF-16 units, bytes)
/// falls outside the interval — this also covers a narrow interval
/// sitting between measures (e.g. U+1F600 at 1/2/4 with
/// `min_len == max_len == 3` fits no unit). Ambiguous cases keep both
/// bounds and value.
fn string_len_definitely_outside(s: &str, min_len: Option<i64>, max_len: Option<i64>) -> bool {
    let measures = [
        s.chars().count() as i64,
        s.encode_utf16().count() as i64,
        s.len() as i64,
    ];
    measures
        .iter()
        .all(|n| min_len.is_some_and(|lo| *n < lo) || max_len.is_some_and(|hi| *n > hi))
}

/// Returns the present-but-irrelevant slots (by JSON key) for this
/// kind among `candidates`; the caller supplies the per-kind
/// candidate list.
fn wrong_slots<'a>(t: &DocType, candidates: &[&'a str]) -> Vec<&'a str> {
    candidates
        .iter()
        .copied()
        .filter(|s| match *s {
            "name" => t.name.is_some(),
            "min" => t.min.is_some(),
            "max" => t.max.is_some(),
            "min_len" => t.min_len.is_some(),
            "max_len" => t.max_len.is_some(),
            "one_of" => !t.one_of.is_empty(),
            "const" => t.const_value.is_some(),
            "items" => t.items.is_some(),
            _ => false,
        })
        .collect()
}

fn collect_doc_rules(t: &DocType, out: &mut Vec<String>) {
    out.extend(t.rules.iter().cloned());
    match &t.items {
        Some(DocItems::Single(inner)) => collect_doc_rules(inner, out),
        Some(DocItems::List(list)) => {
            for i in list {
                collect_doc_rules(i, out);
            }
        }
        None => {}
    }
}

fn lower_type(
    t: &DocType,
    refs: &mut BTreeSet<String>,
    diagnostics: &mut Vec<String>,
    owner: &str,
    depth: usize,
) -> Ty {
    if depth > 100 {
        diagnostics.push(format!("{owner}: type nesting exceeds depth limit 100"));
        return Ty::Unsupported("too-deep".to_string());
    }
    if t.default.is_some() && matches!(t.kind.as_str(), "reference" | "array" | "or") {
        diagnostics.push(format!(
            "{owner}: default on {} type is not carried by the contract, dropped",
            t.kind
        ));
    }
    if depth > 0 && !t.rules.is_empty() {
        diagnostics.push(format!(
            "{owner}: nested rules {:?} on {} type are not carried, dropped",
            t.rules, t.kind
        ));
    }
    if depth > 0 && t.default.is_some() && matches!(t.kind.as_str(), "bool" | "integer" | "string")
    {
        // A scalar default nested inside an array/or item type is
        // counted in `defaults` but emission cannot lower it (no
        // Default impl carries item defaults; object fields never
        // carry defaults). Diagnose the loss instead of dropping
        // it silently; the value stays in the resolved type.
        diagnostics.push(format!(
            "{owner}: nested default on {} type is not lowered by emission",
            t.kind
        ));
    }
    // Wrong-slot data (e.g. `min` on a string, `items` on an integer)
    // is diagnosed and dropped; its subtrees are still walked for
    // references so a dangling ref hidden there still fails resolve.
    let wrong: Vec<&str> = match t.kind.as_str() {
        "bool" => wrong_slots(
            t,
            &[
                "name", "min", "max", "min_len", "max_len", "one_of", "items",
            ],
        ),
        "integer" => wrong_slots(t, &["name", "min_len", "max_len", "const", "items"]),
        "float" => wrong_slots(
            t,
            &["name", "min_len", "max_len", "one_of", "const", "items"],
        ),
        "string" => wrong_slots(t, &["name", "min", "max", "items"]),
        "reference" => wrong_slots(
            t,
            &[
                "min", "max", "min_len", "max_len", "one_of", "const", "items",
            ],
        ),
        "array" | "or" => wrong_slots(
            t,
            &[
                "name", "min", "max", "min_len", "max_len", "one_of", "const",
            ],
        ),
        _ => Vec::new(),
    };
    if !wrong.is_empty() {
        diagnostics.push(format!(
            "{owner}: {} not carried on {} type, dropped",
            wrong.join(", "),
            t.kind
        ));
    }
    if !matches!(t.kind.as_str(), "array" | "or") {
        if let Some(items) = &t.items {
            match items {
                DocItems::Single(inner) => {
                    let _ = lower_type(inner, refs, diagnostics, owner, depth + 1);
                }
                DocItems::List(list) => {
                    for i in list {
                        let _ = lower_type(i, refs, diagnostics, owner, depth + 1);
                    }
                }
            }
        }
    }
    match t.kind.as_str() {
        "bool" => {
            let const_value = match &t.const_value {
                None => None,
                Some(serde_json::Value::Bool(b)) => Some(*b),
                Some(other) => {
                    diagnostics.push(format!(
                        "{owner}: bool const has wrong JSON type {other}, dropped"
                    ));
                    None
                }
            };
            let mut default = match &t.default {
                None => None,
                Some(serde_json::Value::Bool(b)) => Some(*b),
                Some(other) => {
                    diagnostics.push(format!(
                        "{owner}: bool default has wrong JSON type {}, dropped",
                        other
                    ));
                    None
                }
            };
            if let (Some(c), Some(d)) = (const_value, default) {
                if c != d {
                    diagnostics.push(format!(
                        "{owner}: bool default {d} contradicts const {c}, dropped"
                    ));
                } else {
                    diagnostics.push(format!(
                        "{owner}: bool default {d} redundant with const {c}, dropped"
                    ));
                }
                // Either way the const wins and default is dropped:
                // a present value is already constrained by the const.
                default = None;
            }
            Ty::Bool {
                const_value,
                default,
            }
        }
        "integer" => {
            let mut literals = Vec::new();
            let mut bad_literals = 0;
            for v in &t.one_of {
                match v.as_i64() {
                    Some(n) => literals.push(n),
                    None => bad_literals += 1,
                }
            }
            if bad_literals > 0 {
                diagnostics.push(format!(
                    "{owner}: {bad_literals} integer one_of entr{} dropped (not i64)",
                    if bad_literals == 1 { "y" } else { "ies" }
                ));
            }
            let mut default = match &t.default {
                None => None,
                Some(v) => match v.as_i64() {
                    Some(n) => Some(n),
                    None => {
                        diagnostics.push(format!(
                            "{owner}: integer default has wrong JSON type {v}, dropped"
                        ));
                        None
                    }
                },
            };
            let mut min = bound_i64(&t.min, owner, "min", diagnostics);
            let mut max = bound_i64(&t.max, owner, "max", diagnostics);
            if let (Some(lo), Some(hi)) = (min, max) {
                if lo > hi {
                    diagnostics.push(format!(
                        "{owner}: integer bounds min {lo} > max {hi}, dropped"
                    ));
                    min = None;
                    max = None;
                }
            }
            if !literals.is_empty() {
                if let Some(d) = &default {
                    if !literals.contains(d) {
                        diagnostics.push(format!(
                            "{owner}: integer default {d} is not in one_of set, dropped"
                        ));
                        default = None;
                    }
                }
                let outside = literals
                    .iter()
                    .any(|n| min.is_some_and(|lo| *n < lo) || max.is_some_and(|hi| *n > hi));
                if outside {
                    diagnostics.push(format!(
                        "{owner}: integer one_of literals outside bounds, bounds dropped"
                    ));
                    min = None;
                    max = None;
                }
            }
            if let Some(d) = default {
                if min.is_some_and(|lo| d < lo) || max.is_some_and(|hi| d > hi) {
                    diagnostics.push(format!(
                        "{owner}: integer default {d} outside bounds, dropped"
                    ));
                    default = None;
                }
            }
            Ty::Int {
                default,
                literals,
                min,
                max,
            }
        }
        "float" => {
            if t.default.is_some() || t.min.is_some() || t.max.is_some() {
                diagnostics.push(format!(
                    "{owner}: float default/bounds are not carried by the contract, dropped"
                ));
            }
            Ty::Float
        }
        "string" => {
            let mut one_of: Vec<String> = Vec::new();
            let mut bad_entries = 0;
            for v in &t.one_of {
                match v.as_str() {
                    Some(s) => {
                        if !one_of.iter().any(|x| x == s) {
                            one_of.push(s.to_string());
                        }
                    }
                    None => bad_entries += 1,
                }
            }
            if bad_entries > 0 {
                diagnostics.push(format!(
                    "{owner}: {bad_entries} string one_of entr{} dropped (not a string)",
                    if bad_entries == 1 { "y" } else { "ies" }
                ));
            }
            let mut default: Option<String> = match &t.default {
                None => None,
                Some(v) => match v.as_str() {
                    Some(s) => Some(s.to_string()),
                    None => {
                        diagnostics.push(format!(
                            "{owner}: string default has wrong JSON type {v}, dropped"
                        ));
                        None
                    }
                },
            };
            if !one_of.is_empty() {
                if let Some(d) = &default {
                    if !one_of.iter().any(|x| x == d) {
                        diagnostics.push(format!(
                            "{owner}: string default {d:?} is not in one_of set, dropped"
                        ));
                        default = None;
                    }
                }
            }
            let raw_const: Option<String> = match &t.const_value {
                None => None,
                Some(v) => match v.as_str() {
                    Some(s) => Some(s.to_string()),
                    None => {
                        diagnostics.push(format!(
                            "{owner}: string const has wrong JSON type {v}, dropped"
                        ));
                        None
                    }
                },
            };
            if let (Some(c), Some(d)) = (&raw_const, &default) {
                if c != d {
                    diagnostics.push(format!(
                        "{owner}: string default {d:?} contradicts const {c:?}, dropped"
                    ));
                    default = None;
                }
            }
            let mut min_len = bound_i64(&t.min_len, owner, "min_len", diagnostics);
            let mut max_len = bound_i64(&t.max_len, owner, "max_len", diagnostics);
            if let Some(n) = min_len {
                if n < 0 {
                    diagnostics.push(format!("{owner}: negative min_len {n}, dropped"));
                    min_len = None;
                }
            }
            if let Some(n) = max_len {
                if n < 0 {
                    diagnostics.push(format!("{owner}: negative max_len {n}, dropped"));
                    max_len = None;
                }
            }
            if let (Some(lo), Some(hi)) = (min_len, max_len) {
                if lo > hi {
                    diagnostics.push(format!(
                        "{owner}: string length bounds min_len {lo} > max_len {hi}, dropped"
                    ));
                    min_len = None;
                    max_len = None;
                }
            }
            if one_of
                .iter()
                .any(|s| string_len_definitely_outside(s, min_len, max_len))
            {
                diagnostics.push(format!(
                    "{owner}: string one_of entries outside length bounds, bounds dropped"
                ));
                min_len = None;
                max_len = None;
            }
            if let Some(d) = &default {
                if string_len_definitely_outside(d, min_len, max_len) {
                    diagnostics.push(format!(
                        "{owner}: string default {d:?} outside length bounds, dropped"
                    ));
                    default = None;
                }
            }
            // `const` is coherence-checked like a literal definition,
            // not cloned unconditionally: a const outside the one_of
            // set is dropped; a const definitely outside the surviving
            // length bounds drops the bounds (mirroring one_of entries).
            let mut const_value = raw_const;
            if let Some(c) = &const_value {
                if !one_of.is_empty() && !one_of.iter().any(|x| x == c) {
                    diagnostics.push(format!(
                        "{owner}: string const {c:?} is not in one_of set, dropped"
                    ));
                    const_value = None;
                } else if string_len_definitely_outside(c, min_len, max_len) {
                    diagnostics.push(format!(
                        "{owner}: string const {c:?} outside length bounds, bounds dropped"
                    ));
                    min_len = None;
                    max_len = None;
                }
            }
            Ty::Str {
                one_of,
                const_value,
                default,
                min_len,
                max_len,
            }
        }
        "reference" => match &t.name {
            Some(name) => {
                refs.insert(name.clone());
                Ty::Ref(name.clone())
            }
            None => {
                diagnostics.push(format!("{owner}: reference type without a name"));
                Ty::Unsupported("reference-without-name".to_string())
            }
        },
        "array" => match &t.items {
            Some(DocItems::Single(inner)) => Ty::Array(Box::new(lower_type(
                inner,
                refs,
                diagnostics,
                owner,
                depth + 1,
            ))),
            Some(DocItems::List(items)) => {
                for i in items {
                    let _ = lower_type(i, refs, diagnostics, owner, depth + 1);
                }
                diagnostics.push(format!(
                    "{owner}: array type with list items (expected single item type)"
                ));
                Ty::Unsupported("array-items-list".to_string())
            }
            None => {
                diagnostics.push(format!("{owner}: array type without single item type"));
                Ty::Unsupported("array-without-items".to_string())
            }
        },
        "or" => match &t.items {
            Some(DocItems::List(items)) if !items.is_empty() => Ty::Or(
                items
                    .iter()
                    .map(|i| lower_type(i, refs, diagnostics, owner, depth + 1))
                    .collect(),
            ),
            Some(DocItems::Single(inner)) => {
                let _ = lower_type(inner, refs, diagnostics, owner, depth + 1);
                diagnostics.push(format!(
                    "{owner}: or type with single item (expected alternatives list)"
                ));
                Ty::Unsupported("or-items-single".to_string())
            }
            _ => {
                diagnostics.push(format!("{owner}: or type without alternatives"));
                Ty::Unsupported("or-without-items".to_string())
            }
        },
        other => {
            diagnostics.push(format!("{owner}: unsupported type kind {other:?}"));
            Ty::Unsupported(other.to_string())
        }
    }
}

const RESERVED_IDENTS: &[&str] = &["self", "Self", "crate", "super"];

/// Identifiers must be ASCII: the Bot API naming domain is ASCII,
/// and Unicode `is_alphanumeric` accepts characters (superscripts,
/// marks) that are not valid Rust XID continuation characters.
fn valid_type_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !RESERVED_IDENTS.contains(&name)
        // `_` (or all-underscore) is not a usable type name.
        && !name.chars().all(|c| c == '_')
}

fn valid_field_name(name: &str) -> bool {
    // `_` alone is not a usable struct field name; leading underscore
    // followed by more identifier chars is fine.
    if RESERVED_IDENTS.contains(&name) {
        return false;
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        Some('_') => {
            let rest = chars.as_str();
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

const TRAIT_NAMES: &[&str] = &[
    "Payload",
    "MultipartPayload",
    "Requester",
    "InputFileCollect",
    "MultipartField",
    "Transport",
    "Client",
    "CallError",
    "True",
    "False",
];

/// Type names that would shadow Rust prelude items or names the
/// generated code uses unqualified (serde paths, primitives). Such
/// objects/payloads are rejected at resolve time.
const SHADOW_TYPE_NAMES: &[&str] = &[
    "Vec",
    "String",
    "Option",
    "Result",
    "Box",
    "bool",
    "str",
    "char",
    "u8",
    "i8",
    "u16",
    "i16",
    "u32",
    "i32",
    "u64",
    "i64",
    "usize",
    "isize",
    "f32",
    "f64",
    "Serialize",
    "Deserialize",
    "Default",
    "serde",
    "serde_json",
    "std",
    "core",
    "alloc",
    "Some",
    "None",
    "Ok",
    "Err",
];

fn snake_contract_name(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if c.is_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower) {
                out.push('_');
            }
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn pascal_contract_name(s: &str) -> String {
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

fn lower_fields(
    fields: &[DocField],
    refs: &mut BTreeSet<String>,
    diagnostics: &mut Vec<String>,
    owner: &str,
    errors: &mut Vec<String>,
) -> Vec<Field> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut seen_escaped: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for f in fields {
        if !valid_field_name(&f.name) {
            errors.push(format!("{owner}: invalid field name {:?}", f.name));
            continue;
        }
        if !seen.insert(f.name.as_str()) {
            errors.push(format!("{owner}: duplicate field {:?}", f.name));
            continue;
        }
        let escaped = if matches!(
            f.name.as_str(),
            "type"
                | "ref"
                | "box"
                | "move"
                | "loop"
                | "match"
                | "enum"
                | "struct"
                | "trait"
                | "impl"
                | "fn"
                | "let"
                | "mut"
                | "pub"
                | "mod"
                | "where"
                | "async"
                | "await"
                | "dyn"
                | "const"
                | "continue"
                | "else"
                | "extern"
                | "for"
                | "if"
                | "in"
                | "return"
                | "static"
                | "unsafe"
                | "use"
                | "while"
                | "yield"
                | "try"
        ) {
            format!("r#{}", f.name)
        } else {
            f.name.clone()
        };
        if !seen_escaped.insert(escaped) {
            errors.push(format!(
                "{owner}: field names collide after Rust escaping: {:?}",
                f.name
            ));
            continue;
        }
        let ty = match &f.ty {
            Some(t) => lower_type(t, refs, diagnostics, &format!("{owner}.{}", f.name), 0),
            None => {
                diagnostics.push(format!("{owner}.{}: missing type", f.name));
                Ty::Unsupported("missing-type".to_string())
            }
        };
        out.push(Field {
            name: f.name.clone(),
            ty,
            required: f.required,
            description: f.description.clone(),
            description_md: f.description_md.clone(),
            links: f.links.clone(),
            rules: f.ty.as_ref().map(|t| t.rules.clone()).unwrap_or_default(),
        });
    }
    out
}

fn count_bounds(ty: &Ty) -> usize {
    let here = match ty {
        Ty::Int { min, max, .. } => (min.is_some() as usize) + (max.is_some() as usize),
        Ty::Str {
            min_len, max_len, ..
        } => (min_len.is_some() as usize) + (max_len.is_some() as usize),
        _ => 0,
    };
    let nested = match ty {
        Ty::Array(inner) => count_bounds(inner),
        Ty::Or(items) => items.iter().map(count_bounds).sum(),
        _ => 0,
    };
    here + nested
}

fn collect_counts(
    ty: &Ty,
    const_fields: &mut usize,
    int_literal_sets: &mut usize,
    defaults: &mut usize,
) {
    match ty {
        Ty::Str {
            const_value: Some(_),
            ..
        } => *const_fields += 1,
        Ty::Bool {
            const_value: Some(_),
            ..
        } => *const_fields += 1,
        Ty::Int { literals, .. } if !literals.is_empty() => *int_literal_sets += 1,
        _ => {}
    }
    match ty {
        Ty::Bool {
            default: Some(_), ..
        }
        | Ty::Int {
            default: Some(_), ..
        }
        | Ty::Str {
            default: Some(_), ..
        } => *defaults += 1,
        Ty::Array(inner) => collect_counts(inner, const_fields, int_literal_sets, defaults),
        Ty::Or(items) => {
            for i in items {
                collect_counts(i, const_fields, int_literal_sets, defaults);
            }
        }
        _ => {}
    }
}

/// Resolve documented IR into a validated contract. Errors (returned)
/// are contract-invalidating: duplicate declaration names, dangling
/// references, malformed union elements. Known unsupported object
/// kinds are preserved as `Unsupported` definitions plus diagnostics.
pub fn resolve(doc: &DocumentedIr) -> Result<Contract, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let mut diagnostics: Vec<String> = Vec::new();
    let mut refs: BTreeSet<String> = BTreeSet::new();
    let mut contract = Contract {
        api_version: doc.version.clone(),
        recent_changes: doc.recent_changes.clone(),
        input_diagnostics: doc.diagnostics.clone(),
        ir_format: doc.ir_format.clone(),
        source_html_sha256: doc.source_html_sha256.clone(),
        source_provider_ref: doc.source_provider_ref.clone(),
        ..Contract::default()
    };

    let mut object_names: BTreeSet<&str> = BTreeSet::new();
    for o in &doc.objects {
        if !valid_type_name(&o.name) {
            errors.push(format!("invalid object name {:?}", o.name));
        }
        if TRAIT_NAMES.contains(&o.name.as_str()) {
            errors.push(format!(
                "object name {:?} collides with a generated trait name",
                o.name
            ));
        }
        if SHADOW_TYPE_NAMES.contains(&o.name.as_str()) {
            errors.push(format!(
                "object name {:?} shadows a Rust prelude or generated-code name",
                o.name
            ));
        }
        if !object_names.insert(o.name.as_str()) {
            errors.push(format!("duplicate object name {:?}", o.name));
        }
    }
    let mut method_names: BTreeSet<&str> = BTreeSet::new();
    let mut payload_names: BTreeSet<String> = BTreeSet::new();
    let mut alias_names: BTreeSet<String> = BTreeSet::new();
    let mut snake_names: BTreeSet<String> = BTreeSet::new();
    for m in &doc.methods {
        if !valid_type_name(&m.name) {
            errors.push(format!("invalid method name {:?}", m.name));
        }
        if !method_names.insert(m.name.as_str()) {
            errors.push(format!("duplicate method name {:?}", m.name));
        }
        let payload = pascal_contract_name(&m.name);
        if TRAIT_NAMES.contains(&payload.as_str()) {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) collides with a generated trait name",
                m.name
            ));
        }
        if payload == "Self" {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) is a reserved Rust type name",
                m.name
            ));
        }
        if SHADOW_TYPE_NAMES.contains(&payload.as_str()) {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) shadows a Rust prelude or generated-code name",
                m.name
            ));
        }
        if payload.is_empty() || payload.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) is not a usable Rust type name",
                m.name
            ));
        }
        if payload == "InputFile" {
            // The backend emits its own InputFile enum (or a synthetic
            // one when the IR has none); a payload struct of the same
            // name would collide with it.
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) collides with the generated InputFile enum",
                m.name
            ));
        }
        let snake = snake_contract_name(&m.name);
        if [
            "call",
            "call_multipart",
            "call_multipart_auto",
            "new",
            "transport",
        ]
        .contains(&snake.as_str())
        {
            // Client's inherent methods would shadow these Requester
            // methods under dot syntax on the backend Client type.
            errors.push(format!(
                "Requester method name {snake:?} (from method {:?}) collides with a generated Client inherent method",
                m.name
            ));
        }
        if !snake_names.insert(snake.clone()) {
            errors.push(format!(
                "duplicate Requester method name {snake:?} (from method {:?})",
                m.name
            ));
        }
        if !payload_names.insert(payload.clone()) {
            errors.push(format!(
                "duplicate payload type name {payload:?} (from method {:?})",
                m.name
            ));
        }
        if object_names.contains(payload.as_str()) {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) collides with an object name",
                m.name
            ));
        }
        // Return aliases are top-level definitions too: `{Payload}Return`
        // must not collide with objects, payloads, or other aliases.
        let alias = format!("{payload}Return");
        if object_names.contains(alias.as_str()) || payload_names.contains(&alias) {
            errors.push(format!(
                "return alias {alias:?} (from method {:?}) collides with an existing type name",
                m.name
            ));
        }
        if alias_names.contains(&payload) {
            errors.push(format!(
                "payload type name {payload:?} (from method {:?}) collides with a return alias",
                m.name
            ));
        }
        alias_names.insert(alias);
    }

    for o in &doc.objects {
        if o.string_alternative {
            contract.string_alternative_objects.push(o.name.clone());
            diagnostics.push(format!(
                "{}: string_alternative representation is not lowered by this backend",
                o.name
            ));
        }
        if o.data.kind == "fields" && o.data.items.is_some() {
            diagnostics.push(format!(
                "{}: items present on a fields object are ignored (parallel data)",
                o.name
            ));
        }
        if o.data.kind == "elements" && !o.data.fields.is_empty() {
            diagnostics.push(format!(
                "{}: fields present on an elements object are ignored (parallel data)",
                o.name
            ));
        }
        let kind = match o.data.kind.as_str() {
            "fields" => ObjectKind::Struct(lower_fields(
                &o.data.fields,
                &mut refs,
                &mut diagnostics,
                &o.name,
                &mut errors,
            )),
            "elements" => {
                let mut variants = Vec::new();
                let mut tagged_kind: Option<ObjectKind> = None;
                match &o.data.items {
                    Some(DocItems::List(items)) => {
                        for item in items {
                            // Depth 1: a union variant's own type is already
                            // one level inside the union, so nested-default
                            // diagnosis applies to variant scalar defaults.
                            let v = lower_type(item, &mut refs, &mut diagnostics, &o.name, 1);
                            if !variants.contains(&v) {
                                variants.push(v);
                            }
                        }
                        // Discriminator detection (needs the raw objects,
                        // resolved below by name): if every variant is a
                        // reference whose target struct carries one shared
                        // string field with distinct const literals, this
                        // is a tagged union on that field.
                        // Candidate discriminators: required string fields
                        // with const literals, per variant. A field name
                        // present with distinct literals in every variant
                        // is a uniform discriminator.
                        let const_fields_of = |target: &str| -> Vec<(String, String)> {
                            let Some(obj) = doc.objects.iter().find(|x| x.name == target) else {
                                return Vec::new();
                            };
                            if obj.data.kind != "fields" {
                                return Vec::new();
                            }
                            obj.data
                                .fields
                                .iter()
                                .filter(|f| f.required)
                                .filter_map(|f| {
                                    let t = f.ty.as_ref()?;
                                    if t.kind == "string" {
                                        t.const_value
                                            .as_ref()
                                            .and_then(|c| c.as_str())
                                            .map(|c| (f.name.clone(), c.to_string()))
                                    } else {
                                        None
                                    }
                                })
                                .collect()
                        };
                        let uniform = !variants.is_empty()
                            && variants.iter().all(|v| matches!(v, Ty::Ref(_)));
                        if uniform {
                            if let Ty::Ref(first) = &variants[0] {
                                let mut saw_present_everywhere = false;
                                for (field, _) in const_fields_of(first) {
                                    let mut tagged: Vec<(String, String)> = Vec::new();
                                    let mut present_everywhere = true;
                                    for v in &variants {
                                        let Ty::Ref(target) = v else {
                                            present_everywhere = false;
                                            break;
                                        };
                                        match const_fields_of(target)
                                            .into_iter()
                                            .find(|(n, _)| *n == field)
                                        {
                                            Some((_, lit)) => tagged.push((lit, target.clone())),
                                            None => {
                                                present_everywhere = false;
                                                break;
                                            }
                                        }
                                    }
                                    if !present_everywhere {
                                        continue;
                                    }
                                    saw_present_everywhere = true;
                                    let mut lits: Vec<&str> =
                                        tagged.iter().map(|(l, _)| l.as_str()).collect();
                                    lits.sort();
                                    lits.dedup();
                                    if lits.len() == tagged.len() {
                                        tagged_kind = Some(ObjectKind::TaggedUnion {
                                            tag_field: field,
                                            variants: tagged,
                                        });
                                        break;
                                    }
                                    // Non-distinct candidate: try the next
                                    // candidate field instead of giving up.
                                }
                                if tagged_kind.is_none() && saw_present_everywhere {
                                    diagnostics.push(format!(
                                        "{}: duplicate discriminator literals in union, keeping untagged",
                                        o.name
                                    ));
                                }
                            }
                        }
                    }
                    Some(DocItems::Single(t)) if t.kind.is_empty() => {
                        errors.push(format!("{}: union with empty elements list", o.name));
                    }
                    _ => errors.push(format!("{}: elements object without item list", o.name)),
                }
                tagged_kind.unwrap_or(ObjectKind::Union(variants))
            }
            other => {
                if !o.data.fields.is_empty() || o.data.items.is_some() {
                    diagnostics.push(format!(
                        "{}: fields/items on unsupported-kind object are dropped (parallel data)",
                        o.name
                    ));
                }
                contract
                    .unsupported_objects
                    .push((o.name.clone(), other.to_string()));
                diagnostics.push(format!(
                    "{}: unsupported object kind {other:?} (placeholder type emitted)",
                    o.name
                ));
                ObjectKind::Unsupported {
                    kind: other.to_string(),
                }
            }
        };
        contract.objects.push(ObjectDef {
            name: o.name.clone(),
            description: o.description.clone(),
            description_md: o.description_md.clone(),
            docs_link: o.docs_link.clone(),
            links: o.links.clone(),
            string_alternative: o.string_alternative,
            kind,
        });
    }

    for m in &doc.methods {
        let args = lower_fields(&m.args, &mut refs, &mut diagnostics, &m.name, &mut errors);
        if let Some(t) = &m.return_type {
            let mut return_rules = Vec::new();
            collect_doc_rules(t, &mut return_rules);
            if !return_rules.is_empty() {
                diagnostics.push(format!(
                    "{}.<return>: rules {return_rules:?} on return type are not carried, dropped",
                    m.name
                ));
            }
        }
        let return_ty = match &m.return_type {
            Some(t) => lower_type(
                t,
                &mut refs,
                &mut diagnostics,
                &format!("{}.<return>", m.name),
                0,
            ),
            None => {
                diagnostics.push(format!("{}: missing return type", m.name));
                Ty::Unsupported("missing-return-type".to_string())
            }
        };
        contract.methods.push(MethodDef {
            name: m.name.clone(),
            description: m.description.clone(),
            description_md: m.description_md.clone(),
            docs_link: m.docs_link.clone(),
            links: m.links.clone(),
            multipart: m.multipart,
            args,
            return_ty,
        });
    }

    for r in &refs {
        if !object_names.contains(r.as_str()) {
            errors.push(format!("dangling reference to unknown object {r:?}"));
        }
    }

    for o in &contract.objects {
        match &o.kind {
            ObjectKind::Struct(fields) => {
                for f in fields {
                    collect_counts(
                        &f.ty,
                        &mut contract.const_fields,
                        &mut contract.int_literal_sets,
                        &mut contract.defaults,
                    );
                    contract.bounded_fields += count_bounds(&f.ty);
                }
            }
            ObjectKind::Union(variants) => {
                for v in variants {
                    collect_counts(
                        v,
                        &mut contract.const_fields,
                        &mut contract.int_literal_sets,
                        &mut contract.defaults,
                    );
                    contract.bounded_fields += count_bounds(v);
                }
            }
            ObjectKind::TaggedUnion { .. } => {
                contract.tagged_unions.push(o.name.clone());
            }
            ObjectKind::Unsupported { .. } => {}
        }
    }
    for m in &contract.methods {
        if m.multipart {
            contract.multipart_methods.push(m.name.clone());
        }
        for f in &m.args {
            collect_counts(
                &f.ty,
                &mut contract.const_fields,
                &mut contract.int_literal_sets,
                &mut contract.defaults,
            );
            contract.bounded_fields += count_bounds(&f.ty);
        }
        collect_counts(
            &m.return_ty,
            &mut contract.const_fields,
            &mut contract.int_literal_sets,
            &mut contract.defaults,
        );
        contract.bounded_fields += count_bounds(&m.return_ty);
    }

    contract.diagnostics = diagnostics;
    if errors.is_empty() {
        Ok(contract)
    } else {
        Err(errors)
    }
}

/// Extractor diagnostic kinds accepted in strict mode: recorded
/// extraction boundaries (facts kept as prose, conditional
/// defaults) whose upstream incidents already carry dispositions.
/// Everything else (conflicts, unresolved semantics) fails.
pub const STRICT_INPUT_DIAGNOSTIC_ALLOWLIST: &[&str] =
    &["facts-on-unsupported-type", "unresolved-conditional"];

/// Strict-mode resolve: the research lowering (`resolve`) diagnoses
/// and drops incoherent/dropped-slot data so a backend can still be
/// generated for exploration. Strict mode is the release gate: any
/// contract diagnostic (dropped bounds/defaults, wrong-slot data,
/// nested defaults, unsupported kinds) fails validation instead of
/// silently widening the accepted value set, and any input
/// (extractor) diagnostic outside `STRICT_INPUT_DIAGNOSTIC_ALLOWLIST`
/// fails as an unclassified semantic loss at extraction level.
/// Emit-level losses are gated by the CLI (report diagnostics and
/// unsupported objects), the third level.
pub fn resolve_strict(doc: &DocumentedIr) -> Result<Contract, Vec<String>> {
    match resolve(doc) {
        Ok(contract) => {
            let mut errors: Vec<String> = contract
                .diagnostics
                .iter()
                .map(|d| format!("strict: {d}"))
                .collect();
            for d in &contract.input_diagnostics {
                if !STRICT_INPUT_DIAGNOSTIC_ALLOWLIST.contains(&d.kind.as_str()) {
                    errors.push(format!(
                        "strict input diagnostic {} (owner={} field={}): {}",
                        d.kind, d.owner, d.field, d.message
                    ));
                }
            }
            if errors.is_empty() {
                Ok(contract)
            } else {
                Err(errors)
            }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(json: &str) -> DocumentedIr {
        serde_json::from_str(json).expect("fixture IR")
    }

    #[test]
    fn resolve_preserves_required_and_types() {
        let c = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"getMe","return_type":{"kind":"reference","name":"User"},"args":[]}],
            "objects":[{"name":"User","data":{"kind":"fields","fields":[
              {"name":"id","required":true,"type":{"kind":"integer"}},
              {"name":"name","required":false,"type":{"kind":"string"}}
            ]}}]}"#,
        ))
        .expect("valid contract");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(fields[0].required);
        assert!(!fields[1].required);
        assert_eq!(c.methods[0].return_ty, Ty::Ref("User".to_string()));
    }

    #[test]
    fn resolve_rejects_dangling_reference() {
        let err = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":true,"type":{"kind":"reference","name":"Missing"}}
            ]}}]}"#,
        ))
        .expect_err("dangling ref must fail");
        assert!(err.iter().any(|e| e.contains("Missing")), "{err:?}");
    }

    #[test]
    fn resolve_rejects_duplicates() {
        let err = resolve(&doc(r#"{"version":"0","methods":[],"objects":[
              {"name":"A","data":{"kind":"fields","fields":[]}},
              {"name":"A","data":{"kind":"fields","fields":[]}}]}"#))
        .expect_err("duplicate must fail");
        assert!(err.iter().any(|e| e.contains("duplicate")), "{err:?}");
    }

    #[test]
    fn resolve_rejects_return_alias_collisions() {
        // Method `foo` payload Foo would emit alias FooReturn colliding
        // with object FooReturn.
        let err = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"foo","return_type":{"kind":"bool"},"args":[]}],
            "objects":[{"name":"FooReturn","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("alias collision must fail");
        assert!(err.iter().any(|e| e.contains("return alias")), "{err:?}");
        // Methods foo + fooReturn: alias FooReturn collides with payload.
        let err2 = resolve(&doc(r#"{"version":"0","methods":[
              {"name":"foo","return_type":{"kind":"bool"},"args":[]},
              {"name":"fooReturn","return_type":{"kind":"bool"},"args":[]}
            ],"objects":[]}"#))
        .expect_err("alias/payload collision must fail");
        assert!(err2.iter().any(|e| e.contains("collides")), "{err2:?}");
    }

    #[test]
    fn resolve_detects_tagged_union_from_const_discriminator() {
        let c = resolve(&doc(r#"{"version":"0","methods":[],"objects":[
              {"name":"Origin","data":{"kind":"elements","items":[
                {"kind":"reference","name":"OriginUser"},
                {"kind":"reference","name":"OriginChat"}
              ]}},
              {"name":"OriginUser","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"user"}},
                {"name":"id","required":true,"type":{"kind":"integer"}}
              ]}},
              {"name":"OriginChat","data":{"kind":"fields","fields":[
                {"name":"type","required":true,"type":{"kind":"string","const":"chat"}}
              ]}}
            ]}"#))
        .expect("tagged union resolves");
        assert_eq!(c.tagged_unions, vec!["Origin".to_string()]);
        assert!(matches!(
            c.objects[0].kind,
            ObjectKind::TaggedUnion { ref tag_field, .. } if tag_field == "type"
        ));
    }

    #[test]
    fn resolve_skips_non_distinct_candidate_to_next_discriminator() {
        // ns="n" on both variants (present everywhere, not distinct)
        // must not block the later distinct `type` discriminator.
        let c = resolve(&doc(r#"{"version":"0","methods":[],"objects":[
              {"name":"U","data":{"kind":"elements","items":[
                {"kind":"reference","name":"A"},{"kind":"reference","name":"B"}
              ]}},
              {"name":"A","data":{"kind":"fields","fields":[
                {"name":"ns","required":true,"type":{"kind":"string","const":"n"}},
                {"name":"type","required":true,"type":{"kind":"string","const":"a"}}
              ]}},
              {"name":"B","data":{"kind":"fields","fields":[
                {"name":"ns","required":true,"type":{"kind":"string","const":"n"}},
                {"name":"type","required":true,"type":{"kind":"string","const":"b"}}
              ]}}
            ]}"#))
        .expect("resolves");
        assert_eq!(c.tagged_unions, vec!["U".to_string()]);
        assert!(matches!(
            c.objects[0].kind,
            ObjectKind::TaggedUnion { ref tag_field, .. } if tag_field == "type"
        ));
    }

    #[test]
    fn resolve_rejects_snake_and_trait_name_collisions() {
        // getMe/getME: distinct Pascal payloads, same snake Requester name.
        let err = resolve(&doc(r#"{"version":"0","methods":[
              {"name":"getMe","return_type":{"kind":"bool"},"args":[]},
              {"name":"getME","return_type":{"kind":"bool"},"args":[]}
            ],"objects":[]}"#))
        .expect_err("snake collision must fail");
        assert!(
            err.iter().any(|e| e.contains("Requester method name")),
            "{err:?}"
        );
        // Object named like a generated trait.
        let err2 = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"Payload","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("trait-name collision must fail");
        assert!(err2.iter().any(|e| e.contains("trait name")), "{err2:?}");
        // Object/payload named like the InputFileCollect trait.
        let err3 = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"InputFileCollect","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("InputFileCollect object must fail");
        assert!(err3.iter().any(|e| e.contains("trait name")), "{err3:?}");
        let err4 = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"inputFileCollect","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("InputFileCollect payload must fail");
        assert!(err4.iter().any(|e| e.contains("trait name")), "{err4:?}");
        // Payload named InputFile collides with the backend enum.
        let err5 = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"inputFile","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("InputFile payload must fail");
        assert!(
            err5.iter().any(|e| e.contains("InputFile enum")),
            "{err5:?}"
        );
        // Object/payload named like the generated MultipartField enum.
        let err6 = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"MultipartField","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("MultipartField object must fail");
        assert!(err6.iter().any(|e| e.contains("trait name")), "{err6:?}");
        let err7 = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"multipartField","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("MultipartField payload must fail");
        assert!(err7.iter().any(|e| e.contains("trait name")), "{err7:?}");
        // Object/payload named like generated Client/Transport types.
        let err8 = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"Transport","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("Transport object must fail");
        assert!(err8.iter().any(|e| e.contains("trait name")), "{err8:?}");
        let err9 = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"client","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("Client payload must fail");
        assert!(err9.iter().any(|e| e.contains("trait name")), "{err9:?}");
        for (method, label) in [
            ("call", "call"),
            ("new", "new"),
            ("callMultipart", "call_multipart"),
        ] {
            let err = resolve(&doc(&format!(
                r#"{{"version":"0","methods":[{{"name":"{method}","return_type":{{"kind":"bool"}},"args":[]}}],"objects":[]}}"#
            )))
            .expect_err("inherent-method collision must fail");
            assert!(
                err.iter().any(|e| e.contains(&format!("\"{label}\""))),
                "{err:?}"
            );
        }
    }

    #[test]
    fn resolve_rejects_self_payload_name() {
        let err = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"_self","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("Self payload must fail");
        assert!(
            err.iter().any(|e| e.contains("reserved Rust type name")),
            "{err:?}"
        );
    }

    #[test]
    fn resolve_rejects_underscore_object_name() {
        let err = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"_","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("underscore object name must fail");
        assert!(
            err.iter().any(|e| e.contains("invalid object name")),
            "{err:?}"
        );
    }

    #[test]
    fn resolve_rejects_shadow_object_and_payload_names() {
        let err = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"string","return_type":{"kind":"bool"},"args":[]}],
            "objects":[{"name":"Vec","data":{"kind":"fields","fields":[]}}]}"#,
        ))
        .expect_err("prelude-shadowing names must fail");
        assert!(
            err.iter().any(|e| e.contains("shadows a Rust prelude")),
            "{err:?}"
        );
    }

    #[test]
    fn resolve_rejects_unusable_payload_names() {
        // `_9lives` pascal-cases to the digit-led `9lives`.
        let err = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"_9lives","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("digit-led payload name must fail");
        assert!(
            err.iter()
                .any(|e| e.contains("not a usable Rust type name")),
            "{err:?}"
        );
        // `_` is an invalid method name outright.
        let err = resolve(&doc(
            r#"{"version":"0","methods":[{"name":"_","return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        ))
        .expect_err("underscore method name must fail");
        assert!(
            err.iter().any(|e| e.contains("invalid method name")),
            "{err:?}"
        );
    }

    #[test]
    fn resolve_rejects_non_ascii_names() {
        // `²` is Unicode-alphanumeric but not a Rust identifier char;
        // generated names must be ASCII identifiers.
        let err = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[{\"name\":\"get\u{b2}x\",\"return_type\":{\"kind\":\"bool\"},\"args\":[]}],\"objects\":[]}",
        ))
        .expect_err("non-ASCII method name must fail");
        assert!(
            err.iter().any(|e| e.contains("invalid method name")),
            "{err:?}"
        );
        let err = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"\u{c9}clair\",\"data\":{\"kind\":\"fields\",\"fields\":[]}}]}",
        ))
        .expect_err("non-ASCII object name must fail");
        assert!(
            err.iter().any(|e| e.contains("invalid object name")),
            "{err:?}"
        );
        let err = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"A\",\"data\":{\"kind\":\"fields\",\"fields\":[{\"name\":\"caf\u{e9}\",\"required\":true,\"type\":{\"kind\":\"string\"}}]}}]}",
        ))
        .expect_err("non-ASCII field name must fail");
        assert!(
            err.iter().any(|e| e.contains("invalid field name")),
            "{err:?}"
        );
    }

    #[test]
    fn unknown_ir_keys_are_rejected() {
        let err = serde_json::from_str::<DocumentedIr>(
            r#"{"version":"0","methods":[],"objects":[],"bogus":1}"#,
        )
        .expect_err("unknown keys must fail");
        assert!(err.to_string().contains("unknown field"), "{err}");
    }

    #[test]
    fn int_default_outside_one_of_is_dropped_with_diagnostic() {
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"x","required":false,"type":{"kind":"integer","one_of":[1,2],"default":999}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("integer default 999 is not in one_of set")),
            "{:?}",
            c.diagnostics
        );
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Int {
                default: None,
                literals: vec![1, 2],
                min: None,
                max: None
            }
        );
    }

    #[test]
    fn incoherent_bounds_and_const_default_are_dropped() {
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"x","required":true,"type":{"kind":"integer","min":5,"max":1}},
              {"name":"s","required":true,"type":{"kind":"string","const":"a","default":"b"}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("integer bounds min 5 > max 1")),
            "{:?}",
            c.diagnostics
        );
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("contradicts const")),
            "{:?}",
            c.diagnostics
        );
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Int {
                default: None,
                literals: vec![],
                min: None,
                max: None
            }
        );
        assert_eq!(
            fields[1].ty,
            Ty::Str {
                one_of: vec![],
                const_value: Some("a".to_string()),
                default: None,
                min_len: None,
                max_len: None
            }
        );
    }

    #[test]
    fn string_const_coherence_is_checked() {
        // const definitely outside length bounds (and equal to the
        // default): default dropped against kept bounds, then bounds
        // dropped against the const — resolved type stays coherent.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"s","required":true,"type":{"kind":"string","const":"abcd","default":"abcd","max_len":2}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("string const \"abcd\" outside length bounds")),
            "{:?}",
            c.diagnostics
        );
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Str {
                one_of: vec![],
                const_value: Some("abcd".to_string()),
                default: None,
                min_len: None,
                max_len: None
            }
        );
        // const not a member of the one_of set: const dropped.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"s","required":true,"type":{"kind":"string","const":"a","one_of":["b"]}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("string const \"a\" is not in one_of set")),
            "{:?}",
            c.diagnostics
        );
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str {
                    const_value: None,
                    ..
                }
            ),
            "{:?}",
            fields[0].ty
        );
    }

    #[test]
    fn wrong_slot_items_refs_still_resolve() {
        // A dangling reference hidden in a wrong-slot `items` must
        // still fail resolve (diagnostics are discarded on Err).
        let err = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"x","required":true,"type":{"kind":"integer","items":{"kind":"reference","name":"Missing"}}}
            ]}}]}"#,
        ))
        .expect_err("dangling ref in wrong slot must fail");
        assert!(err.iter().any(|e| e.contains("Missing")), "{err:?}");
    }

    #[test]
    fn wrong_slot_data_is_diagnosed() {
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"s","required":true,"type":{"kind":"string","min":5}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("not carried on string type")),
            "{:?}",
            c.diagnostics
        );
    }

    #[test]
    fn envelope_fields_are_described_and_carried() {
        // Real documented IR carries top-level `recent_changes` and
        // `diagnostics`; the strict schema must describe them and
        // resolve must preserve them, not reject the whole input.
        let c = resolve(&doc(
            r#"{"version":"10.5.0","recent_changes":"2026-11-22",
              "diagnostics":[{"kind":"conflicting-const","field":"allow_sending_without_reply","owner":"ReplyParameters","message":"conflicting const candidates"}],
              "methods":[],"objects":[]}"#,
        ))
        .expect("envelope resolves");
        assert_eq!(c.recent_changes.as_deref(), Some("2026-11-22"));
        assert_eq!(c.input_diagnostics.len(), 1);
        assert_eq!(c.input_diagnostics[0].kind, "conflicting-const");
        assert_eq!(c.input_diagnostics[0].owner, "ReplyParameters");
        assert_eq!(c.input_diagnostics[0].field, "allow_sending_without_reply");
        // Absent envelope fields stay absent (trimmed fixtures).
        let c2 = resolve(&doc(r#"{"version":"0","methods":[],"objects":[]}"#)).expect("resolves");
        assert_eq!(c2.recent_changes, None);
        assert!(c2.input_diagnostics.is_empty());
        // Unknown keys inside a diagnostic entry are still rejected.
        let err = serde_json::from_str::<DocumentedIr>(
            r#"{"version":"0","diagnostics":[{"kind":"k","bogus":1}],"methods":[],"objects":[]}"#,
        )
        .expect_err("unknown diagnostic keys must fail");
        assert!(err.to_string().contains("unknown field"), "{err}");
    }

    #[test]
    fn string_length_coherence_uses_definite_unicode_outside_only() {
        // ASCII definitely outside max_len: default dropped.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"s","required":false,"type":{"kind":"string","max_len":2,"default":"abcd"}}
            ]}}]}"#,
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Str {
                one_of: vec![],
                const_value: None,
                default: None,
                min_len: None,
                max_len: Some(2),
            }
        );
        // Non-ASCII definitely outside under every unit (3 scalars >
        // max_len 2): default dropped.
        let c = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"A\",\"data\":{\"kind\":\"fields\",\"fields\":[{\"name\":\"s\",\"required\":false,\"type\":{\"kind\":\"string\",\"max_len\":2,\"default\":\"\\u00e9\\u00e9\\u00e9\"}}]}}]}",
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str {
                    default: None,
                    max_len: Some(2),
                    ..
                }
            ),
            "{:?}",
            fields[0].ty
        );
        // Ambiguous across units: U+1F600 is 1 scalar / 2 UTF-16 units /
        // 4 bytes, so max_len=1 cannot be judged outside without a
        // pinned unit; default and bounds are kept (byte-length check
        // would have falsely dropped them).
        let c = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"A\",\"data\":{\"kind\":\"fields\",\"fields\":[{\"name\":\"s\",\"required\":false,\"type\":{\"kind\":\"string\",\"max_len\":1,\"default\":\"\\ud83d\\ude00\"}}]}}]}",
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str { default: Some(d), max_len: Some(1), .. } if d == "\u{1f600}"
            ),
            "{:?}",
            fields[0].ty
        );
        assert!(
            !c.diagnostics
                .iter()
                .any(|d| d.contains("outside length bounds")),
            "{:?}",
            c.diagnostics
        );
        // min_len definite: "ab" is below 5 under every unit, dropped.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"s","required":false,"type":{"kind":"string","min_len":5,"default":"ab"}}
            ]}}]}"#,
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str {
                    default: None,
                    min_len: Some(5),
                    ..
                }
            ),
            "{:?}",
            fields[0].ty
        );
        // min_len ambiguous: "éé" is 2 scalars / 2 UTF-16 / 4 bytes
        // against min_len 3 — kept, bounds kept.
        let c = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"A\",\"data\":{\"kind\":\"fields\",\"fields\":[{\"name\":\"s\",\"required\":false,\"type\":{\"kind\":\"string\",\"min_len\":3,\"default\":\"\\u00e9\\u00e9\"}}]}}]}",
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str { default: Some(d), min_len: Some(3), .. } if d == "\u{e9}\u{e9}"
            ),
            "{:?}",
            fields[0].ty
        );
        // Joint gap: U+1F600 measures 1 scalar / 2 UTF-16 / 4 bytes,
        // none inside [3, 3], so it is outside under every unit and
        // the default is dropped even though no single bound convicts.
        let c = resolve(&doc(
            "{\"version\":\"0\",\"methods\":[],\"objects\":[{\"name\":\"A\",\"data\":{\"kind\":\"fields\",\"fields\":[{\"name\":\"s\",\"required\":false,\"type\":{\"kind\":\"string\",\"min_len\":3,\"max_len\":3,\"default\":\"\\ud83d\\ude00\"}}]}}]}",
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(
            matches!(
                &fields[0].ty,
                Ty::Str {
                    default: None,
                    min_len: Some(3),
                    max_len: Some(3),
                    ..
                }
            ),
            "{:?}",
            fields[0].ty
        );
    }

    #[test]
    fn unknown_keys_rejected_at_every_level() {
        // Strict schema: a bogus key at any level must fail parsing
        // (message text only asserted where serde guarantees it).
        let cases: &[(&str, &str)] = &[
            (
                "method",
                r#"{"version":"0","methods":[{"name":"getMe","bogus":1}],"objects":[]}"#,
            ),
            (
                "object",
                r#"{"version":"0","methods":[],"objects":[{"name":"A","bogus":1,"data":{"kind":"fields","fields":[]}}]}"#,
            ),
            (
                "data",
                r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","bogus":1,"fields":[]}}]}"#,
            ),
            (
                "field",
                r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[{"name":"x","bogus":1,"type":{"kind":"string"}}]}}]}"#,
            ),
            (
                "type",
                r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[{"name":"x","type":{"kind":"string","bogus":1}}]}}]}"#,
            ),
            (
                "items-type",
                r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[{"name":"x","type":{"kind":"array","items":{"kind":"string","bogus":1}}}]}}]}"#,
            ),
        ];
        for (level, json) in cases {
            assert!(
                serde_json::from_str::<DocumentedIr>(json).is_err(),
                "bogus key at {level} level must be rejected"
            );
        }
    }

    #[test]
    fn bool_const_and_default_stay_separate() {
        // True cell: const only, no default.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":true,"type":{"kind":"bool","const":true}}
            ]}}]}"#,
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Bool {
                const_value: Some(true),
                default: None
            }
        );
        assert_eq!(c.const_fields, 1);
        // True + agreeing default: const kept, redundant default dropped.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":false,"type":{"kind":"bool","const":true,"default":true}}
            ]}}]}"#,
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Bool {
                const_value: Some(true),
                default: None
            }
        );
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("redundant with const true")),
            "{:?}",
            c.diagnostics
        );
        // True + conflicting default false: diagnosed, const kept.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":false,"type":{"kind":"bool","const":true,"default":false}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("bool default false contradicts const true")),
            "{:?}",
            c.diagnostics
        );
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert_eq!(
            fields[0].ty,
            Ty::Bool {
                const_value: Some(true),
                default: None
            }
        );
        // Wrong-typed const (string on bool): diagnosed and dropped.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":true,"type":{"kind":"bool","const":"yes"}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("bool const has wrong JSON type")),
            "{:?}",
            c.diagnostics
        );
        // Nested bool const inside or/array items survives lowering.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"b","required":true,"type":{"kind":"or","items":[{"kind":"bool","const":true},{"kind":"string"}]}},
              {"name":"c","required":true,"type":{"kind":"array","items":{"kind":"bool","const":true}}}
            ]}}]}"#,
        ))
        .expect("resolve");
        let ObjectKind::Struct(fields) = &c.objects[0].kind else {
            panic!("expected struct");
        };
        assert!(matches!(
            &fields[0].ty,
            Ty::Or(items) if matches!(items[0], Ty::Bool { const_value: Some(true), default: None })
        ));
        assert!(matches!(
            &fields[1].ty,
            Ty::Array(inner) if matches!(&**inner, Ty::Bool { const_value: Some(true), default: None })
        ));
    }

    #[test]
    fn strict_mode_rejects_diagnosed_lowering() {
        // Research lowering drops the incoherent default with a
        // diagnostic; strict mode must fail instead.
        let incoherent = doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"x","required":false,"type":{"kind":"integer","one_of":[1,2],"default":999}}
            ]}}]}"#,
        );
        let research = resolve(&incoherent).expect("research lowering proceeds");
        assert!(!research.diagnostics.is_empty());
        let err = resolve_strict(&incoherent).expect_err("strict must fail");
        assert!(
            err.iter()
                .any(|e| e.contains("strict:") && e.contains("not in one_of set")),
            "{err:?}"
        );
        // Nested default inside array items is diagnosed at resolve.
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"xs","required":true,"type":{"kind":"array","items":{"kind":"integer","default":7}}}
            ]}}]}"#,
        ))
        .expect("resolve");
        assert!(
            c.diagnostics
                .iter()
                .any(|d| d.contains("nested default on integer type")),
            "{:?}",
            c.diagnostics
        );
        assert!(resolve_strict(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"A","data":{"kind":"fields","fields":[
              {"name":"xs","required":true,"type":{"kind":"array","items":{"kind":"integer","default":7}}}
            ]}}]}"#
        ))
        .is_err());
        // Input-level diagnostics: allowlisted kinds pass strict,
        // conflicting-const (unclassified semantic loss) fails.
        let allowed = doc(
            r#"{"version":"0","diagnostics":[{"kind":"facts-on-unsupported-type","owner":"A","field":"x","message":"m"}],"methods":[],"objects":[]}"#,
        );
        assert!(resolve_strict(&allowed).is_ok());
        let blocked = doc(
            r#"{"version":"0","diagnostics":[{"kind":"conflicting-const","owner":"A","field":"x","message":"m"}],"methods":[],"objects":[]}"#,
        );
        let err = resolve_strict(&blocked).expect_err("conflicting-const must fail strict");
        assert!(
            err.iter()
                .any(|e| e.contains("strict input diagnostic conflicting-const")),
            "{err:?}"
        );
    }

    #[test]
    fn links_are_typed_and_diagnostic_fields_required() {
        let parsed = doc(
            r#"{"version":"0","methods":[{"name":"getMe","links":[{"text":"getMe","href":"getme"}],"return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#,
        );
        assert_eq!(parsed.methods[0].links.len(), 1);
        assert_eq!(parsed.methods[0].links[0].text, "getMe");
        assert_eq!(parsed.methods[0].links[0].href, "getme");
        // Unknown key inside a link entry: rejected.
        assert!(
            serde_json::from_str::<DocumentedIr>(
                r#"{"version":"0","methods":[{"name":"getMe","links":[{"text":"x","href":"y","bogus":1}],"return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#
            )
            .is_err()
        );
        // Missing href: rejected.
        assert!(
            serde_json::from_str::<DocumentedIr>(
                r#"{"version":"0","methods":[{"name":"getMe","links":[{"text":"x"}],"return_type":{"kind":"bool"},"args":[]}],"objects":[]}"#
            )
            .is_err()
        );
        // Diagnostic entries require all four fields; {} is invalid.
        assert!(
            serde_json::from_str::<DocumentedIr>(
                r#"{"version":"0","diagnostics":[{}],"methods":[],"objects":[]}"#
            )
            .is_err()
        );
        assert!(serde_json::from_str::<DocumentedIr>(
            r#"{"version":"0","diagnostics":[{"kind":"k","owner":"o","field":"f"}],"methods":[],"objects":[]}"#
        )
        .is_err());
    }

    #[test]
    fn teloxide_ir_adapter_preserves_facts() {
        // Real (trimmed) tba-dom-ir/1 sample from teloxide's pinned
        // bot_api_ir.json at origin/next: getMe/sendPhoto/
        // setMySettings, User/ChatMemberOwner/InputMediaDocument/
        // CallbackGame. The adapter must feed the same resolve()
        // with provenance, docs/links, rules and multipart intact.
        let text = include_str!("../tests/fixtures/teloxide-ir-sample.json");
        let doc = parse_teloxide_ir(text).expect("teloxide IR adapts");
        assert_eq!(doc.ir_format.as_deref(), Some("tba-dom-ir/1"));
        assert_eq!(
            doc.source_html_sha256.as_deref(),
            Some("2d8be93c21e827d3c9fba747a31f50ed83587a452ede07172f6a25321552bcb1")
        );
        assert_eq!(doc.recent_changes.as_deref(), Some("2026-11-22"));
        let c = resolve(&doc).expect("adapted IR resolves");
        assert!(c.objects.len() >= 4, "objects: {}", c.objects.len());
        assert_eq!(c.methods.len(), 3);
        assert_eq!(c.ir_format.as_deref(), Some("tba-dom-ir/1"));
        assert!(
            c.source_provider_ref
                .as_deref()
                .is_some_and(|s| s.contains("tba-schema"))
        );
        let send_photo = c.methods.iter().find(|m| m.name == "sendPhoto").unwrap();
        assert!(send_photo.multipart, "hasMultipart must survive adaptation");
        assert!(!send_photo.docs_link.is_empty());
        let set_settings = c
            .methods
            .iter()
            .find(|m| m.name == "setMySettings")
            .unwrap();
        assert_eq!(
            set_settings.return_ty,
            Ty::Bool {
                const_value: Some(true),
                default: None
            }
        );
        let user = c.objects.iter().find(|o| o.name == "User").unwrap();
        let ObjectKind::Struct(fields) = &user.kind else {
            panic!("User must be a struct");
        };
        let is_bot = fields.iter().find(|f| f.name == "is_bot").unwrap();
        // Boolean cell with "Always True" prose: plain bool in IR
        // (the literal is a semantics-level special case, not a
        // type-cell const) — adapter must not invent a const.
        assert_eq!(
            is_bot.ty,
            Ty::Bool {
                const_value: None,
                default: None
            }
        );
        // Legacy teloxide IR encodes the discriminator as a required
        // string `default` with empty one_of: adapter promotes it
        // to const so tagged-union detection sees the literal.
        let owner = c
            .objects
            .iter()
            .find(|o| o.name == "ChatMemberOwner")
            .unwrap();
        let ObjectKind::Struct(ofields) = &owner.kind else {
            panic!("ChatMemberOwner must be a struct");
        };
        let status = ofields.iter().find(|f| f.name == "status").unwrap();
        assert!(
            matches!(&status.ty, Ty::Str { const_value: Some(c), default: None, .. } if c == "creator"),
            "legacy discriminator must promote to const: {:?}",
            status.ty
        );
        let media_doc = c
            .objects
            .iter()
            .find(|o| o.name == "InputMediaDocument")
            .unwrap();
        let ObjectKind::Struct(mfields) = &media_doc.kind else {
            panic!("InputMediaDocument must be a struct");
        };
        let media = mfields.iter().find(|f| f.name == "media").unwrap();
        assert!(
            media.rules.iter().any(|r| r.contains("MultipartReference")),
            "field rules must survive adaptation: {:?}",
            media.rules
        );
        assert!(
            c.unsupported_objects
                .iter()
                .any(|(n, k)| n == "CallbackGame" && k == "unknown"),
            "{:?}",
            c.unsupported_objects
        );
        // Format mismatch and count mismatch fail closed.
        assert!(
            parse_teloxide_ir(r#"{"format":"nope","source":{},"methods":[],"objects":[]}"#)
                .is_err()
        );
    }

    #[test]
    fn unknown_object_kind_is_unsupported_not_dropped() {
        let c = resolve(&doc(
            r#"{"version":"0","methods":[],"objects":[{"name":"InputFile","data":{"kind":"unknown"}}]}"#,
        ))
        .expect("unsupported kind is a diagnostic, not an error");
        assert_eq!(
            c.unsupported_objects,
            vec![("InputFile".to_string(), "unknown".to_string())]
        );
        assert!(matches!(c.objects[0].kind, ObjectKind::Unsupported { .. }));
    }
}
