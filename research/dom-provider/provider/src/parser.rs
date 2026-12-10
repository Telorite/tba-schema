mod sentence;

use crate::dom::{node::Element, ElementRef, Node};
use crate::{
    extractor::{
        Extracted, RawArgument, RawDescription, RawField, RawMethod, RawObject, RawObjectData,
    },
    parser::sentence::Sentence,
    util::{ElementRefExt, StrExt},
    BOT_API_DOCS_URL,
};
use chrono::NaiveDate;
use ego_tree::iter::Edge;
use itertools::Itertools;
use logos::Span;
use semver::Version;
use sentence::{Pattern, SentenceRef, Sentences};
use std::{num::ParseIntError, ops::Deref, str::ParseBoolError};

type Result<T, E = ParseError> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("Invalid Required: {0}")]
    InvalidRequired(String),
    #[error("Failed to extract type from description: {0:?}")]
    TypeExtractionFailed(String),
    #[error("chrono: {0}")]
    ChronoParse(
        #[from]
        #[source]
        chrono::ParseError,
    ),
    #[error("Missing `href` attribute")]
    MissingHref,
    #[error("Missing `alt` attribute")]
    MissingAlt,
    #[error("SemVer: {0}")]
    SemVer(
        #[from]
        #[source]
        semver::Error,
    ),
    #[error("Integer parsing: {0}")]
    ParseInt(
        #[from]
        #[source]
        ParseIntError,
    ),
    #[error("Boolean parsing: {0}")]
    ParseBool(
        #[from]
        #[source]
        ParseBoolError,
    ),
    #[error("Lexer error: {lexeme:?} ({span:?}) in {input:?}")]
    Lexer {
        input: String,
        lexeme: String,
        span: Span,
    },
}

pub fn parse(raw: Extracted) -> Result<Parsed> {
    let recent_changes = NaiveDate::parse_from_str(&raw.recent_changes, "%B %e, %Y")?;
    let version = parse_version(raw.version)?;
    let mut diagnostics = Vec::new();
    let mut objects = Vec::new();
    for raw_object in raw.objects {
        let (object, mut diags) = parse_object(raw_object)?;
        diagnostics.append(&mut diags);
        objects.push(object);
    }
    let mut methods = Vec::new();
    for raw_method in raw.methods {
        let (method, mut diags) = parse_method(raw_method)?;
        diagnostics.append(&mut diags);
        methods.push(method);
    }

    Ok(Parsed {
        recent_changes,
        version,
        methods,
        objects,
        diagnostics,
    })
}

fn parse_version(version: ElementRef) -> Result<Version> {
    let version = version
        .plain_text()
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .collect::<String>()
        .trim_end_matches('.')
        .to_string()
        + ".0";
    Ok(Version::parse(&version)?)
}

fn parse_object(raw_object: RawObject) -> Result<(Object, Vec<SemanticDiagnostic>)> {
    let name = raw_object.name.heading_text();
    let description = raw_object.description.plain_text();
    let mut diags_for_object: Vec<SemanticDiagnostic> = Vec::new();
    let data = match raw_object.data {
        RawObjectData::Fields(fields) if !fields.is_empty() => {
            let mut field_diags = Vec::new();
            let mut out_fields = Vec::new();
            for f in fields {
                let (field, mut diags) = parse_field(f)?;
                field_diags.append(&mut diags);
                out_fields.push(field);
            }
            diags_for_object = field_diags;
            ObjectData::Fields(out_fields)
        }
        RawObjectData::Fields(_) => ObjectData::Unknown,
        RawObjectData::Elements(elements) => {
            let mut items: Vec<Type> = Vec::new();
            // Prose alternatives before the object listing, e.g.
            // RichText: "either a String for plain text, an Array of
            // RichText, or any of the following types:" — preserve
            // them in prose order instead of dropping them.
            if description.contains("either a String") {
                items.push(Type::new("String"));
            }
            if description.contains(&format!("an Array of {name}")) {
                items.push(Type::Array(Box::new(Type::Object(name.clone()))));
            }
            items.extend(
                elements
                    .into_iter()
                    .map(|elem| elem.plain_text())
                    .map(|s| Type::new(&s)),
            );
            ObjectData::Elements(items)
        }
    };
    let docs_link = raw_object.name.a_href().map(make_url_from_fragment)?;
    for d in &mut diags_for_object {
        d.owner = name.clone();
    }
    Ok((Object {
        name,
        description_md: markdown_of_description(&raw_object.description),
        description_links: links_of_description(&raw_object.description),
        description,
        data,
        docs_link,
    }, diags_for_object))
}

fn parse_field(raw_field: RawField) -> Result<(Field, Vec<SemanticDiagnostic>)> {
    let plain_description = raw_field.description.plain_text();
    let required = !plain_description.starts_with("Optional.");
    let (kind, mut diags) = Type::new_with_description(
        &raw_field.kind,
        TypeParsingUnit::Element(&raw_field.description),
        &raw_field.name,
    )?;
    for d in &mut diags {
        d.field = raw_field.name.clone();
    }

    Ok((Field {
        description_md: markdown_of_element(&raw_field.description),
        links: links_of_element(&raw_field.description),
        name: raw_field.name,
        kind,
        required,
        description: raw_field.description.plain_text(),
    }, diags))
}

fn parse_method(raw_method: RawMethod) -> Result<(Method, Vec<SemanticDiagnostic>)> {
    let name = raw_method.name.heading_text();
    let docs_link = raw_method.name.a_href().map(make_url_from_fragment)?;
    let return_type =
        Type::extract_from_text(TypeParsingUnit::Description(&raw_method.description))?;
    let mut arg_diags = Vec::new();
    let mut args = Vec::new();
    for a in raw_method.args {
        let (arg, mut diags) = parse_argument(a)?;
        arg_diags.append(&mut diags);
        args.push(arg);
    }
    for d in &mut arg_diags {
        d.owner = name.clone();
    }
    Ok((Method {
        description_md: markdown_of_description(&raw_method.description),
        description_links: links_of_description(&raw_method.description),
        name,
        description: raw_method.description.plain_text(),
        args: MethodArgs::new(args),
        return_type,
        docs_link,
    }, arg_diags))
}

fn parse_argument(raw_arg: RawArgument) -> Result<(Argument, Vec<SemanticDiagnostic>)> {
    let (kind, mut diags) = Type::new_with_description(
        &raw_arg.kind,
        TypeParsingUnit::Element(&raw_arg.description),
        &raw_arg.name,
    )?;
    for d in &mut diags {
        d.field = raw_arg.name.clone();
    }
    let required = parse_required(raw_arg.required)?;
    Ok((Argument {
        description_md: markdown_of_element(&raw_arg.description),
        links: links_of_element(&raw_arg.description),
        name: raw_arg.name,
        kind,
        required,
        description: raw_arg.description.plain_text(),
    }, diags))
}

fn parse_required(s: String) -> Result<bool> {
    match s.as_str() {
        "Yes" => Ok(true),
        "Optional" => Ok(false),
        _ => Err(ParseError::InvalidRequired(s)),
    }
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub recent_changes: NaiveDate,
    pub version: Version,
    pub methods: Vec<Method>,
    pub objects: Vec<Object>,
    pub diagnostics: Vec<SemanticDiagnostic>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum Type {
    Integer {
        default: Option<i64>,
        min: Option<i64>,
        max: Option<i64>,
        one_of: Vec<i64>,
    },
    String {
        default: Option<String>,
        min_len: Option<u64>,
        max_len: Option<u64>,
        one_of: Vec<String>,
        /// Literal discriminator value (`always “x”` in the docs):
        /// the field, when present, is exactly this string. Distinct
        /// from `default`, which only fills absence.
        const_value: Option<String>,
    },
    Bool {
        default: Option<bool>,
    },
    Float,
    Or(Vec<Type>),
    Array(Box<Type>),
    Object(String),
}

/// Constant-integer enum from prose like
/// "must be one of 6 * 3600, 12 * 3600, 86400, or 2 * 86400".
/// Bounded arithmetic only: each item is an integer literal or a
/// product of literals, evaluated with checked multiplication.
/// Parenthetical annotations ("7322096 (0x6FB9F0)") are stripped.
/// A "Pass 0 to ..." clause adds 0 as a sentinel value (never a
/// default). When the segment contains '*', any unparsable or
/// overflowing item is Invalid: falling back to generic extraction
/// would reinterpret operands as enum values.
enum ConstEnum {
    NotApplicable,
    Parsed(Vec<i64>),
    Invalid(String),
}

fn const_enum(text: &str) -> ConstEnum {
    let lower = text.to_ascii_lowercase();
    let Some(mark) = lower.find("must be one of") else {
        return ConstEnum::NotApplicable;
    };
    let segment = &text[mark + "must be one of".len()..];
    let segment = segment.split('.').next().unwrap_or(segment);
    let strict = segment.contains('*') || segment.contains('+');
    let mut values: Vec<i64> = Vec::new();
    for raw_item in segment.split(',').flat_map(|part| part.split(" or ")) {
        let item = raw_item.trim();
        let item = item.strip_prefix("or ").unwrap_or(item).trim();
        let item = if item.starts_with('(') && item.ends_with(')') {
            item[1..item.len() - 1].trim()
        } else {
            item.split('(').next().unwrap_or(item).trim()
        };
        if item.is_empty() {
            continue;
        }
        let mut acc: Option<i64> = None;
        let mut ok = true;
        for factor in item.split('*') {
            match factor.trim().parse::<i64>() {
                Ok(v) => {
                    acc = Some(match acc {
                        None => v,
                        Some(a) => match a.checked_mul(v) {
                            Some(p) => p,
                            None => {
                                ok = false;
                                break;
                            }
                        },
                    });
                }
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        match (ok, acc) {
            (true, Some(v)) => values.push(v),
            _ if strict => return ConstEnum::Invalid(item.to_string()),
            _ => return ConstEnum::NotApplicable,
        }
    }
    if values.is_empty() {
        return if strict {
            ConstEnum::Invalid(segment.trim().to_string())
        } else {
            ConstEnum::NotApplicable
        };
    }
    {
        let mut seen = std::collections::BTreeSet::new();
        values.retain(|v| seen.insert(*v));
    }
    if let Some(pos) = text.find("Pass ") {
        let rest = &text[pos + 5..];
        let token: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
        if let Ok(sentinel) = token.parse::<i64>() {
            if !values.contains(&sentinel) {
                values.push(sentinel);
            }
        }
    }
    ConstEnum::Parsed(values)
}

/// Structured diagnostic for a semantic fact that could not be
/// represented faithfully (conflict or unsupported conditional).
/// `field` is filled in by the caller that knows the field name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticDiagnostic {
    pub kind: &'static str,
    pub field: String,
    pub owner: String,
    pub message: String,
}

struct ClauseFacts {
    const_values: Vec<String>,
    enumeration: bool,
    enum_strings: Vec<String>,
    defaults: Vec<String>,
    diagnostics: Vec<SemanticDiagnostic>,
    // resolved in validation below
    const_value: Option<String>,
    default: Option<String>,
}

fn push_distinct(values: &mut Vec<String>, v: String) {
    if !values.contains(&v) {
        values.push(v);
    }
}

type Tok<'a> = (String, bool, bool, bool); // (text, quoted, italic, code/link value)

fn segment_clauses(description: TypeParsingUnit) -> Result<Vec<Vec<Tok<'static>>>> {
    let mut clauses = Vec::new();
    for sentence in description.sentences()? {
        let sentence_ref: &SentenceRef = sentence.as_ref();
        let mut current: Vec<Tok<'static>> = Vec::new();
        for part in sentence_ref.parts() {
            let raw = part.as_inner();
            let text = raw.strip_suffix(';').unwrap_or(raw).to_string();
            let boundary = raw.ends_with(';');
            current.push((text, part.has_quotes(), part.is_italic(), part.is_value_token() && !part.has_quotes() && !part.is_italic()));
            if boundary {
                clauses.push(std::mem::take(&mut current));
            }
        }
        clauses.push(current);
    }
    Ok(clauses)
}

fn extract_clause_facts(
    description: TypeParsingUnit,
    field_name: &str,
) -> Result<ClauseFacts> {
    let clauses = segment_clauses(description)?;
    let mut facts = ClauseFacts {
        const_values: Vec::new(),
        enumeration: false,
        enum_strings: Vec::new(),
        defaults: Vec::new(),
        diagnostics: Vec::new(),
        const_value: None,
        default: None,
    };

    for clause in &clauses {
        // Scope: enumeration/default/const extraction stops where an
        // example or suffix clause begins; a real enum before the
        // marker survives, example contents never leak in.
        let cut = clause
            .windows(2)
            .position(|w| {
                (w[0].0.eq_ignore_ascii_case("for") && w[1].0.eq_ignore_ascii_case("example"))
                    || (w[0].0.eq_ignore_ascii_case("end") && w[1].0.eq_ignore_ascii_case("with"))
            })
            .unwrap_or(clause.len());
        let clause = &clause[..cut];
        if clause.is_empty() {
            continue;
        }
        let lowered: Vec<String> = clause.iter().map(|t| t.0.to_ascii_lowercase()).collect();
        // Negation scope: "not always", "need not", "never" before a
        // fact window suppresses that clause's facts entirely.
        let negated = clause.windows(2).any(|w| {
            (w[0].0.eq_ignore_ascii_case("need") && w[1].0.eq_ignore_ascii_case("not"))
                || (w[0].0.eq_ignore_ascii_case("not") && w[1].0.eq_ignore_ascii_case("always"))
        }) || clause.iter().any(|t| t.0.eq_ignore_ascii_case("never"));
        if negated {
            continue;
        }
        let has_window = |a: &str, b: &str| lowered.windows(2).any(|w| w[0] == a && w[1] == b);

        // --- Const / enumeration marker (discriminator forms) ---
        let mut clause_enumeration = false;
        'const_scan: for (i, w) in clause.windows(2).enumerate() {
            if w[0].0.eq_ignore_ascii_case("always") && (w[1].1 || w[1].2 || w[1].3) {
                if clause.get(i + 2).is_some_and(|n: &Tok<'_>| n.0 == "or") {
                    clause_enumeration = true;
                    break 'const_scan;
                }
                push_distinct(&mut facts.const_values, w[1].0.clone());
                break 'const_scan;
            }
        }
        if facts.const_values.is_empty() && !clause_enumeration {
            for (i, w) in clause.windows(3).enumerate() {
                if w[0].0.eq_ignore_ascii_case("must") && w[1].0.eq_ignore_ascii_case("be") {
                    let x = &w[2];
                    if clause.get(i + 3).is_some_and(|n: &Tok<'_>| n.0 == "or") {
                        clause_enumeration = true;
                        break;
                    }
                    let is_last = i + 3 == clause.len();
                    let plain_word = matches!(field_name, "type" | "source" | "status" | "currency")
                        && !matches!(
                            x.0.as_str(),
                            "one" | "a" | "an" | "specified" | "present" | "used" | "sent"
                                | "shown" | "available" | "included" | "supported" | "created"
                                | "deleted" | "required" | "allowed" | "enabled" | "disabled"
                                | "hidden" | "visible" | "related" | "known"
                        )
                        && clause[..i].iter().any(|t| {
                            t.0.eq_ignore_ascii_case(field_name)
                                || t.0.eq_ignore_ascii_case("type")
                                || t.0.eq_ignore_ascii_case("source")
                        });
                    if x.1 || x.2 || (is_last && plain_word) {
                        push_distinct(&mut facts.const_values, x.0.clone());
                        break;
                    }
                }
            }
        }

        // --- Enumeration items ---
        let quoted_or_adjacent = clause
            .windows(3)
            .any(|w| (w[0].1 || w[0].2) && w[1].0 == "or" && (w[2].1 || w[2].2));
        // "can be <items>" counts only when the listing starts
        // immediately after can-be; "can be ignored/available only
        // for “x”" prose must not become an enumeration.
        let can_be_items = lowered.windows(2).enumerate().any(|(i, w)| {
            w[0] == "can" && w[1] == "be" && clause.get(i + 2).is_some_and(|t| t.1 || t.2)
        });
        let trigger = clause_enumeration
            || quoted_or_adjacent
            || can_be_items
            || has_window("one", "of")
            || has_window("choose", "one")
            || lowered.iter().any(|t| t == "either");
        if trigger {
            facts.enumeration = true;
            // Harvest scope starts at the trigger: quoted tokens
            // before it are prose mentions, not enum items.
            let win_pos = |a: &str, b: &str| {
                lowered.windows(2).position(|w| w[0] == a && w[1] == b)
            };
            let harvest_start = IntoIterator::into_iter([
                win_pos("one", "of").map(|i| i + 2),
                win_pos("choose", "one"),
                lowered.iter().position(|t| t == "either"),
                win_pos("can", "be").map(|i| i + 2),
                clause
                    .windows(3)
                    .position(|w| (w[0].1 || w[0].2) && w[1].0 == "or" && (w[2].1 || w[2].2)),
            ])
            .flatten()
            .min()
            .copied()
            .unwrap_or(0);
            // Backtrack over immediately preceding value tokens so
            // the first list item (before a quoted-or window) is kept.
            let harvest_start = {
                let mut start = harvest_start;
                while start > 0 {
                    let prev = &clause[start - 1];
                    if prev.1 || prev.2 || prev.3 {
                        start -= 1;
                    } else {
                        break;
                    }
                }
                start
            };
            for tok in clause.iter().skip(harvest_start).filter(|t| t.1 || t.2) {
                push_distinct(&mut facts.enum_strings, tok.0.clone());
            }
            // Code/link tokens count only when no quoted/italic items
            // were harvested (all-code lists); annotations after a
            // quoted value (.WEBP etc.) stay excluded.
            if facts.enum_strings.is_empty() {
                for (idx, tok) in clause.iter().enumerate().skip(harvest_start) {
                    let prev_is_or =
                        idx == harvest_start || clause.get(idx - 1).is_some_and(|p| p.0 == "or");
                    if tok.3 && prev_is_or {
                        push_distinct(&mut facts.enum_strings, tok.0.clone());
                    }
                }
            }
        }

        // --- Default (conditional defaults stay unresolved) ---
        {
            let mut conditional = false;
            let mut value: Option<String> = None;
            for (i, w) in clause.windows(2).enumerate() {
                let is_defaults_to = w[0].0.eq_ignore_ascii_case("defaults")
                    && w[1].0.eq_ignore_ascii_case("to");
                let is_by_default =
                    w[0].0.eq_ignore_ascii_case("by") && w[1].0.eq_ignore_ascii_case("default");
                if !(is_defaults_to || is_by_default) {
                    continue;
                }
                let mut j = i + 2;
                while j < clause.len()
                    && matches!(clause[j].0.as_str(), "a" | "an" | "the")
                    && !clause[j].1
                    && !clause[j].2
                    && !clause[j].3
                {
                    j += 1;
                }
                // "By default, the mode is “auto”": quoted value after copula.
                let value_idx = if clause.get(j + 1).is_some_and(|t| t.0.eq_ignore_ascii_case("is"))
                    && clause.get(j + 2).is_some_and(|t| t.1 || t.2 || t.3)
                {
                    j + 2
                } else {
                    j
                };
                // Conditionality binds to this clause: a leading
                // If/Unless/When, or a trailing when/if/unless phrase,
                // or an immediately following "for" phrase after the
                // value ("defaults to True for promotions of channel
                // administrators"). An "if" explaining the value
                // mid-clause ("True, if the poll needs…, defaults to
                // True") is not a condition.
                let starts_conditional = clause.first().is_some_and(|t| {
                    t.0.eq_ignore_ascii_case("if")
                        || t.0.eq_ignore_ascii_case("unless")
                        || t.0.eq_ignore_ascii_case("when")
                });
                let rest = clause.get(value_idx + 1..).unwrap_or(&[]);
                let trailing_conditional = rest
                    .first()
                    .is_some_and(|t| t.0.eq_ignore_ascii_case("for"))
                    || rest.iter().any(|t| {
                        t.0.eq_ignore_ascii_case("when")
                            || t.0.eq_ignore_ascii_case("if")
                            || t.0.eq_ignore_ascii_case("unless")
                    });
                if starts_conditional || trailing_conditional {
                    conditional = true;
                    break;
                }
                value = clause.get(value_idx).map(|t| t.0.clone());
                break;
            }
            if conditional {
                let direction = clause
                    .first()
                    .map(|t| t.0.to_ascii_lowercase())
                    .filter(|t| matches!(t.as_str(), "if" | "unless" | "when"))
                    .unwrap_or_else(|| {
                        clause
                            .iter()
                            .find(|t| {
                                matches!(
                                    t.0.to_ascii_lowercase().as_str(),
                                    "when" | "if" | "unless" | "for"
                                )
                            })
                            .map(|t| t.0.to_ascii_lowercase())
                            .unwrap_or_else(|| "conditional".to_string())
                    });
                facts.diagnostics.push(SemanticDiagnostic {
                    kind: "unresolved-conditional",
                    field: String::new(),
                    owner: String::new(),
                    message: format!(
                        "conditional default ({direction}) kept as prose, not a structured default"
                    ),
                });
            } else if let Some(v) = value {
                push_distinct(&mut facts.defaults, v);
            }
        }
    }

    // --- Cross-clause validation (I3) ---
    facts.const_value = match facts.const_values.len() {
        0 => None,
        1 => Some(facts.const_values[0].clone()),
        _ => {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "conflicting-const",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "conflicting const candidates {:?}; keeping none",
                    facts.const_values
                ),
            });
            None
        }
    };
    facts.default = match facts.defaults.len() {
        0 => None,
        1 => Some(facts.defaults[0].clone()),
        _ => {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "conflicting-default",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "conflicting default candidates {:?}; keeping none",
                    facts.defaults
                ),
            });
            None
        }
    };
    if let Some(c) = &facts.const_value {
        if facts.enum_strings.len() > 1 {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "const-enum-conflict",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "const {c:?} conflicts with multi-value enumeration {:?}; keeping enumeration",
                    facts.enum_strings
                ),
            });
            facts.const_value = None;
        } else if facts.enum_strings.len() == 1 && facts.enum_strings[0] != *c {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "const-enum-conflict",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "const {c:?} conflicts with single enumeration value {:?}",
                    facts.enum_strings
                ),
            });
            facts.const_value = None;
        }
    }
    if let Some(d) = &facts.default {
        if facts.const_value.is_some() && facts.const_value.as_deref() != Some(d.as_str()) {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "const-enum-conflict",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "const {:?} conflicts with default {d:?}; keeping const",
                    facts.const_value
                ),
            });
            facts.default = None;
        } else if facts.const_value.is_some() {
            facts.default = None;
        } else if !facts.enum_strings.is_empty() && !facts.enum_strings.contains(d) {
            facts.diagnostics.push(SemanticDiagnostic {
                kind: "default-outside-enum",
                field: String::new(),
                owner: String::new(),
                message: format!(
                    "default {d:?} is outside enumeration {:?}",
                    facts.enum_strings
                ),
            });
            facts.default = None;
        }
    }

    Ok(facts)
}


impl Type {
    fn new(s: &str) -> Self {
        const ARRAY_OF: &[&str] = &["Array", "of"];

        fn types_from_sentence_ref(sentence: &SentenceRef) -> Vec<Type> {
            sentence
                .parts()
                .iter()
                .filter(|part| !part.as_inner().is_first_letter_lowercase())
                .map(|part| part.as_inner().as_str())
                .map(Type::new)
                .collect()
        }

        match s {
            "Integer" | "Int" => Self::Integer {
                default: None,
                min: None,
                max: None,
                one_of: vec![],
            },
            "String" => Self::String {
                default: None,
                min_len: None,
                max_len: None,
                one_of: vec![],
                const_value: None,
            },
            "Boolean" => Self::Bool { default: None },
            "True" => Self::Bool {
                default: Some(true),
            },
            "Float" | "Float number" => Self::Float,
            _ => {
                let parser = Sentences::parse(s);
                if let Some(sentence) = parser.find(&["or"]) {
                    let types = types_from_sentence_ref(sentence);
                    Self::Or(types)
                } else if let Some(sentence) = parser.find_and_crop(ARRAY_OF) {
                    let sentence = &sentence[2..];
                    let ty = if sentence.len() == 1 {
                        Self::new(sentence.parts()[0].as_inner())
                    } else if sentence.starts_with(ARRAY_OF) {
                        Self::new(
                            &sentence
                                .parts()
                                .iter()
                                .map(|part| part.as_inner())
                                .join(" "),
                        )
                    } else {
                        Self::Or(types_from_sentence_ref(sentence))
                    };
                    Self::Array(Box::new(ty))
                } else {
                    Self::Object(s.to_string())
                }
            }
        }
    }

    fn new_with_description(
        s: &str,
        description: TypeParsingUnit,
        field_name: &str,
    ) -> Result<(Self, Vec<SemanticDiagnostic>)> {
        let min_max = sentence::parse_type_custom(Pattern::MinMax, description, |sentence| {
            let values = sentence.parts().first()?.as_inner();
            let mut split = values.split('-');
            let min = split.next()?.to_string();
            let max = split.next()?.to_string();
            Some((min, max))
        })?;

        let (min, max) = if let Some((min, max)) = min_max {
            (Some(min), Some(max))
        } else {
            (None, None)
        };

        let plain_description = description.plain_text();
        let facts = extract_clause_facts(description, field_name)?;
        let diagnostics = facts.diagnostics;

        let resolve_default = |default: &Option<String>| -> Option<String> {
            default.clone()
        };
        let _ = resolve_default;

        let ty = match Type::new(s) {
            Type::Integer {
                default: type_default,
                min: type_min,
                max: type_max,
                one_of: type_one_of,
            } => {
                let const_enum = match const_enum(&plain_description) {
                    ConstEnum::Parsed(values) => Some(values),
                    ConstEnum::NotApplicable => None,
                    ConstEnum::Invalid(item) => {
                        return Err(ParseError::TypeExtractionFailed(item));
                    }
                };
                let mut one_of = if let Some(values) = const_enum {
                    values
                } else if !facts.enum_strings.is_empty() {
                    // Integer enums keep only digit-parseable items;
                    // quoted words in the same clause are prose.
                    facts
                        .enum_strings
                        .iter()
                        .filter_map(|x| x.parse::<i64>().ok())
                        .collect()
                } else {
                    type_one_of
                };
                if !one_of.is_empty() {
                    if let Some(pos) = plain_description.find("Pass ") {
                        let rest = &plain_description[pos + 5..];
                        let token: String =
                            rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
                        if let Ok(sentinel) = token.parse::<i64>() {
                            if !one_of.contains(&sentinel) {
                                one_of.push(sentinel);
                            }
                        }
                    }
                }

                Type::Integer {
                    // A prose "By default, ..." clause on an integer
                    // field (e.g. "By default, all photos...") is not a
                    // numeric default; ignore unparsable values.
                    default: facts
                        .default
                        .as_deref()
                        .and_then(|d| d.parse().ok())
                        .or(type_default),
                    min: min.as_deref().map(str::parse).transpose()?.or(type_min),
                    max: max.as_deref().map(str::parse).transpose()?.or(type_max),
                    one_of,
                }
            }
            Type::Bool {
                default: type_default,
            } => Type::Bool {
                default: facts
                    .default
                    .as_deref()
                    .and_then(|d| d.to_lowercase().parse().ok())
                    .or(type_default),
            },
            Type::String {
                default: type_default,
                min_len: type_min_len,
                max_len: type_max_len,
                one_of: type_one_if,
                const_value: type_const,
            } => {
                let has_enrichment = facts.const_value.is_some()
                    || facts.default.is_some()
                    || min.is_some()
                    || max.is_some()
                    || !facts.enum_strings.is_empty()
                    || facts.enumeration;
                if !has_enrichment {
                    Type::String {
                        default: type_default,
                        min_len: type_min_len,
                        max_len: type_max_len,
                        one_of: type_one_if,
                        const_value: type_const,
                    }
                } else {
                    let min_len =
                        min.as_deref().map(str::parse).transpose()?.or(type_min_len);
                    let max_len =
                        max.as_deref().map(str::parse).transpose()?.or(type_max_len);
                    if let Some(c) = &facts.const_value {
                        Type::String {
                            default: None,
                            min_len,
                            max_len,
                            one_of: vec![c.clone()],
                            const_value: Some(c.clone()),
                        }
                    } else if facts.enumeration {
                        Type::String {
                            default: facts.default.or(type_default),
                            min_len,
                            max_len,
                            one_of: if facts.enum_strings.is_empty() {
                                type_one_if
                            } else {
                                facts.enum_strings.clone()
                            },
                            const_value: type_const,
                        }
                    } else {
                        Type::String {
                            default: facts.default.or(type_default),
                            min_len,
                            max_len,
                            one_of: if facts.enum_strings.is_empty() {
                                type_one_if
                            } else {
                                facts.enum_strings.clone()
                            },
                            const_value: type_const,
                        }
                    }
                }
            }
            x => x,
        };

        Ok((ty, diagnostics))
    }

    pub fn extract_from_text(text: TypeParsingUnit) -> Result<Self> {
        fn strip_plural_ending(mut s: &str) -> &str {
            if s.ends_with("es") {
                s = s.strip_suffix('s').unwrap_or(s);
            }

            s
        }

        fn extract_type(sentence: &SentenceRef) -> Option<Type> {
            const ARRAY: &str = "Array";
            const AN_ARRAY_OF: &[&str] = &["an", "array", "of"];
            const OTHERWISE: &[&str] = &["otherwise"];

            if sentence.contains(OTHERWISE) {
                let types = sentence
                    .parts()
                    .iter()
                    .filter(|part| !part.as_inner().is_first_letter_lowercase())
                    .map(SentenceRef::from_part)
                    .map(extract_type)
                    .collect::<Option<_>>()?;
                Some(Type::Or(types))
            } else {
                let (pos, part) = sentence
                    .parts()
                    .iter()
                    .find_position(|part| !part.as_inner().is_first_letter_lowercase())?;
                let ty = part.as_inner();
                let ty = strip_plural_ending(ty);

                if ty == ARRAY {
                    let sentence = &sentence[pos + 1..];
                    let ty = extract_type(sentence)?;
                    Some(Type::Array(Box::new(ty)))
                } else if sentence[pos.saturating_sub(AN_ARRAY_OF.len())..].starts_with(AN_ARRAY_OF)
                {
                    let sentence = &sentence[pos..];
                    let ty = extract_type(sentence)?;
                    Some(Type::Array(Box::new(ty)))
                } else {
                    Some(Type::new(ty))
                }
            }
        }

        sentence::parse_type_custom(Pattern::ReturnType, text, extract_type)
            .transpose()
            .ok_or_else(|| ParseError::TypeExtractionFailed(text.plain_text()))?
    }

    pub fn maybe_file_to_send(&self) -> bool {
        match self {
            Type::Integer { .. } | Type::String { .. } | Type::Bool { .. } | Type::Float => false,
            Type::Or(types) => types.iter().any(Self::maybe_file_to_send),
            Type::Array(ty) => ty.maybe_file_to_send(),
            // Kinda bad, but the alternative is hardcoding every value
            // Another alternative is to store every type's description and use it
            // Because Bot API docs are inconsitent with it's types
            Type::Object(object) => object.starts_with("Input") && object != "InputPollOption",
        }
    }
}

#[derive(Debug, Copy, Clone)]
pub enum TypeParsingUnit<'a> {
    Element(&'a ElementRef<'a>),
    Description(&'a RawDescription<'a>),
}

impl TypeParsingUnit<'_> {
    fn sentences(self) -> Result<Vec<Sentence>> {
        match self {
            TypeParsingUnit::Element(elem) => elem.sentences(),
            TypeParsingUnit::Description(description) => description.sentences(),
        }
    }

    fn plain_text(self) -> String {
        match self {
            TypeParsingUnit::Element(elem) => elem.plain_text(),
            TypeParsingUnit::Description(description) => description.plain_text(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Object {
    pub name: String,
    pub description: String,
    pub description_md: String,
    pub description_links: Vec<DocLink>,
    pub data: ObjectData,
    pub docs_link: String,
}

#[derive(Debug, Clone)]
pub enum ObjectData {
    Fields(Vec<Field>),
    Elements(Vec<Type>),
    /// Object without fields or elements
    /// So we don't know what it will be in the future
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub kind: Type,
    pub required: bool,
    pub description: String,
    pub description_md: String,
    pub links: Vec<DocLink>,
}

#[derive(Debug, Clone)]
pub struct Method {
    pub name: String,
    pub description: String,
    pub description_md: String,
    pub description_links: Vec<DocLink>,
    pub args: MethodArgs,
    pub return_type: Type,
    pub docs_link: String,
}

#[derive(Debug, Clone)]
pub enum MethodArgs {
    No,
    Yes(Vec<Argument>),
    WithMultipart(Vec<Argument>),
}

impl MethodArgs {
    fn new(args: Vec<Argument>) -> Self {
        if args
            .iter()
            .any(|arg| arg.is_file_to_upload_according_to_desc() || arg.kind.maybe_file_to_send())
        {
            Self::WithMultipart(args)
        } else if args.is_empty() {
            Self::No
        } else {
            Self::Yes(args)
        }
    }
}

#[derive(Debug, Clone)]
pub struct Argument {
    pub name: String,
    pub kind: Type,
    pub required: bool,
    pub description: String,
    pub description_md: String,
    pub links: Vec<DocLink>,
}

impl Argument {
    /// This is more reliable than checking the type
    fn is_file_to_upload_according_to_desc(&self) -> bool {
        self.description.contains("multipart/form-data")
    }
}

fn make_url_from_fragment(fragment: String) -> String {
    assert!(fragment.starts_with('#'));
    format!("{}{}", BOT_API_DOCS_URL, fragment)
}

/// A hyperlink inside a documented description: (link text, href as
/// written in the document). Descriptions are otherwise plain text, so
/// link targets must travel separately or doc generation loses them.
pub type DocLink = (String, String);

fn links_of_element(elem: &ElementRef) -> Vec<DocLink> {
    elem.descendants()
        .filter_map(ElementRef::wrap)
        .filter_map(|e| {
            let Node::Element(el) = e.value() else {
                return None;
            };
            if el.name() != "a" {
                return None;
            }
            let href = el.attr("href")?;
            Some((e.plain_text(), href.to_string()))
        })
        .collect()
}


/// Markdown rendering of a description element: inline formatting is
/// preserved (`<em>` -> `_x_`, `<strong>` -> `**x**`, `<code>` ->
/// `` `x` ``, `<a>` -> `[x]`), text otherwise verbatim. This is the
/// form doc generation consumes; `plain_text` remains for semantics.
fn markdown_of(node: ego_tree::NodeRef<'_, Node>) -> String {
    match node.value() {
        Node::Text(text) => text.text.clone(),
        Node::Element(elem) => {
            let inner: String = node.children().map(markdown_of).collect();
            match elem.name() {
                "a" => format!("[{inner}]"),
                "em" | "i" => format!("_{inner}_"),
                "strong" | "b" => format!("**{inner}**"),
                "code" => format!("`{inner}`"),
                "br" => "\n".to_string(),
                "img" => elem.attr("alt").unwrap_or("").to_string(),
                _ => inner,
            }
        }
        _ => String::new(),
    }
}

fn markdown_of_element(elem: &ElementRef) -> String {
    elem.children().map(markdown_of).collect()
}

fn markdown_of_description(description: &RawDescription) -> String {
    description
        .0
        .iter()
        .map(markdown_of_element)
        .collect::<Vec<_>>()
        .join("\n")
}

fn links_of_description(description: &RawDescription) -> Vec<DocLink> {
    description
        .0
        .iter()
        .flat_map(links_of_element)
        .collect()
}

trait RawDescriptionExt {
    fn sentences(&self) -> Result<Vec<Sentence>>;

    fn plain_text(&self) -> String;
}

impl RawDescriptionExt for RawDescription<'_> {
    fn sentences(&self) -> Result<Vec<Sentence>> {
        self.0
            .iter()
            .map(ElementRef::sentences)
            .try_fold(Vec::new(), |mut acc, x| {
                acc.extend(x?);
                Ok(acc)
            })
    }

    fn plain_text(&self) -> String {
        self.0.iter().map(ElementRef::plain_text).join("\n")
    }
}

trait ElementRefParserExt {
    fn sentences(&self) -> Result<Vec<Sentence>>;

    fn a_href(&self) -> Result<String>;
}

impl ElementRefParserExt for ElementRef<'_> {
    fn sentences(&self) -> Result<Vec<Sentence>> {
        sentence::parse_node(*self.deref())
    }

    fn a_href(&self) -> Result<String> {
        for edge in self.traverse() {
            if let Edge::Open(node) = edge {
                if let Node::Element(elem) = node.value() {
                    if elem.name() == "a" {
                        return elem.a_href();
                    }
                }
            }
        }

        Err(ParseError::MissingHref)
    }
}

trait ElementExt {
    fn a_href(&self) -> Result<String>;
}

impl ElementExt for Element {
    fn a_href(&self) -> Result<String> {
        self.attr("href")
            .map(str::to_string)
            .ok_or(ParseError::MissingHref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or_type() {
        let ty = Type::new("Integer or String");
        assert_eq!(
            ty,
            Type::Or(vec![
                Type::Integer {
                    default: None,
                    min: None,
                    max: None,
                    one_of: vec![],
                },
                Type::String {
                    default: None,
                    min_len: None,
                    max_len: None,
                    one_of: vec![],
                    const_value: None,
                }
            ])
        )
    }

    #[test]
    fn array_of_type() {
        let ty = Type::new("Array of PhotoSize");
        assert_eq!(
            ty,
            Type::Array(Box::new(Type::Object("PhotoSize".to_string())))
        );
    }

    #[test]
    fn array_of_array_type() {
        let ty = Type::new("Array of Array of PhotoSize");
        assert_eq!(
            ty,
            Type::Array(Box::new(Type::Array(Box::new(Type::Object(
                "PhotoSize".to_string()
            )))))
        );
    }
}
