// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Shared segment model for the large handwritten-shaped type
//! files (`message.rs`, `update.rs`): profile segment types,
//! the struct/enum emit functions, and the segment validators
//! (permutation completeness, raw-segment cfg(test) leak guard)
//! that both generators share. Module-specific wrapper/contract
//! validation stays in `message.rs`/`update.rs`.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub is_pub: bool,
    #[serde(default)]
    pub lifetime: String,
    #[serde(default)]
    pub prefix: Vec<String>,
    #[serde(default)]
    pub blank_before: bool,
    #[serde(default)]
    pub official_link: String,
    #[serde(default)]
    pub struct_doc: String,
    #[serde(default)]
    pub struct_attrs: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub variants: Vec<VariantEntry>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub trailing_comments: Vec<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub blank_before: bool,
    #[serde(default)]
    pub is_pub: bool,
    #[serde(default)]
    pub leading_comments: Option<String>,
    #[serde(default)]
    pub trailing_comment: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct VariantEntry {
    pub variant: String,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub attrs: Vec<String>,
    #[serde(default)]
    pub leading_comments: Option<String>,
    #[serde(default)]
    pub brace_empty: bool,
    #[serde(default)]
    pub blank_before: bool,
    #[serde(default)]
    pub inline: Option<bool>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldEntry>,
    #[serde(default)]
    pub field_order: Vec<String>,
}

/// Raw segments are emitted verbatim: a cfg(test) item inside one
/// would leak test code into production output.
pub(crate) fn check_raw_no_cfg_test(segments: &[Segment], owner: &str) -> Result<(), String> {
    for seg in segments {
        if seg.kind == "raw"
            && (seg.text.contains("#[cfg(test)]") || seg.text.contains("#[cfg (test)]"))
        {
            return Err(format!(
                "{owner} segment {}: raw segment contains #[cfg(test)] (test code must not leak into production)",
                seg.name
            ));
        }
    }
    Ok(())
}

/// Permutation checks for every struct/variant segment (no panic
/// paths from malformed profiles).
pub(crate) fn check_segment_permutations(segments: &[Segment], owner: &str) -> Result<(), String> {
    for seg in segments {
        if seg.kind == "struct" {
            let keys: BTreeSet<&str> = seg.fields.keys().map(|s| s.as_str()).collect();
            let order_set: BTreeSet<&str> = seg.field_order.iter().map(|s| s.as_str()).collect();
            if keys != order_set || seg.field_order.len() != keys.len() {
                return Err(format!(
                    "{owner} segment {}: fields keys != field_order set",
                    seg.name
                ));
            }
        }
        if seg.kind == "enum" {
            for v in &seg.variants {
                let keys: BTreeSet<&str> = v.fields.keys().map(|s| s.as_str()).collect();
                let order_set: BTreeSet<&str> = v.field_order.iter().map(|s| s.as_str()).collect();
                if keys != order_set || v.field_order.len() != keys.len() {
                    return Err(format!(
                        "{owner} enum {}.{}: fields keys != field_order set",
                        seg.name, v.variant
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Canonical docs/attrs fingerprint over all segments (prefix
/// lines, struct/enum docs+attrs, field/variant docs+attrs incl.
/// leading/trailing comments), in emission order.
pub(crate) fn segment_docs_fingerprint(
    segments: &[Segment],
    owner: &str,
    header_uses: &[String],
    header_blank_after: &[usize],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    super::doc_part(
        &mut parts,
        &format!("{owner}:header_uses"),
        Some(&header_uses.join("\n")),
        &[],
    );
    super::doc_part(
        &mut parts,
        &format!("{owner}:header_blank_after"),
        Some(
            &header_blank_after
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(","),
        ),
        &[],
    );
    let combined3 = |doc: &Option<String>, leading: &Option<String>, trailing: &Option<String>| {
        format!(
            "{}\0{}\0{}",
            doc.as_deref().unwrap_or(""),
            leading.as_deref().unwrap_or(""),
            trailing.as_deref().unwrap_or("")
        )
    };
    for seg in segments {
        super::doc_part(
            &mut parts,
            &format!("{owner}:{}:prefix", seg.name),
            Some(&seg.prefix.join("\n")),
            &[],
        );
        super::doc_part(
            &mut parts,
            &format!("{owner}:{}:struct_doc", seg.name),
            Some(&seg.struct_doc),
            &seg.struct_attrs,
        );
        super::doc_part(
            &mut parts,
            &format!("{owner}:{}:doc", seg.name),
            Some(&seg.doc),
            &seg.attrs,
        );
        for fname in &seg.field_order {
            let f = &seg.fields[fname];
            let combined = combined3(&f.doc, &f.leading_comments, &f.trailing_comment);
            super::doc_part(
                &mut parts,
                &format!("{owner}:{}.{}", seg.name, fname),
                Some(&combined),
                &f.attrs,
            );
        }
        for c in &seg.trailing_comments {
            super::doc_part(
                &mut parts,
                &format!("{owner}:{}:trailing", seg.name),
                Some(c),
                &[],
            );
        }
        if seg.kind == "raw" {
            super::doc_part(
                &mut parts,
                &format!("{owner}:{}:raw", seg.name),
                Some(&seg.text),
                &[],
            );
        }
        for v in &seg.variants {
            let combined = format!(
                "{}\0{}",
                v.doc.as_deref().unwrap_or(""),
                v.leading_comments.as_deref().unwrap_or("")
            );
            super::doc_part(
                &mut parts,
                &format!("{owner}:{}.{}", seg.name, v.variant),
                Some(&combined),
                &v.attrs,
            );
            for fname in &v.field_order {
                let f = &v.fields[fname];
                let combined = combined3(&f.doc, &f.leading_comments, &f.trailing_comment);
                super::doc_part(
                    &mut parts,
                    &format!("{owner}:{}.{}.{}", seg.name, v.variant, fname),
                    Some(&combined),
                    &f.attrs,
                );
            }
        }
    }
    super::docs_fingerprint(&parts)
}

pub(crate) fn emit_prefix(out: &mut String, seg: &Segment) {
    for line in &seg.prefix {
        out.push_str(line);
        out.push('\n');
    }
}

pub(crate) fn emit_struct(out: &mut String, seg: &Segment) {
    emit_prefix(out, seg);
    let vis = if seg.is_pub { "pub " } else { "" };
    out.push_str(&format!("{vis}struct {}{} {{\n", seg.name, seg.lifetime));
    for (i, fname) in seg.field_order.iter().enumerate() {
        let f = &seg.fields[fname];
        if i > 0 && f.blank_before {
            out.push('\n');
        }
        if let Some(doc) = &f.doc {
            for line in doc.lines() {
                if line.is_empty() {
                    out.push_str("    ///\n");
                } else {
                    out.push_str(&format!("    /// {line}\n"));
                }
            }
        }
        if let Some(comments) = &f.leading_comments {
            for c in comments.lines() {
                out.push_str(&format!("    // {c}\n"));
            }
        }
        for a in &f.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        let vis = if f.is_pub { "pub " } else { "" };
        let trailing = f
            .trailing_comment
            .as_ref()
            .map(|c| format!(" // {c}"))
            .unwrap_or_default();
        out.push_str(&format!("    {vis}{fname}: {},{}\n", f.ty, trailing));
    }
    for c in &seg.trailing_comments {
        out.push_str(&format!("    // {c}\n"));
    }
    out.push_str("}\n");
}

/// `comments_first` preserves each file's historical variant
/// header order (message: doc then comments; update: comments
/// then doc) — both are byte-pinned by the harness.
pub(crate) fn emit_enum(out: &mut String, seg: &Segment, comments_first: bool) {
    emit_prefix(out, seg);
    let vis = if seg.is_pub { "pub " } else { "" };
    out.push_str(&format!("{vis}enum {} {{\n", seg.name));
    for (vi, v) in seg.variants.iter().enumerate() {
        if vi > 0 && v.blank_before {
            out.push('\n');
        }
        let emit_doc = |out: &mut String| {
            if let Some(doc) = &v.doc {
                for line in doc.lines() {
                    if line.is_empty() {
                        out.push_str("    ///\n");
                    } else {
                        out.push_str(&format!("    /// {line}\n"));
                    }
                }
            }
        };
        let emit_comments = |out: &mut String| {
            if let Some(comments) = &v.leading_comments {
                for c in comments.lines() {
                    out.push_str(&format!("    // {c}\n"));
                }
            }
        };
        if comments_first {
            emit_comments(out);
            emit_doc(out);
        } else {
            emit_doc(out);
            emit_comments(out);
        }
        for a in &v.attrs {
            out.push_str(&format!("    {a}\n"));
        }
        if v.brace_empty {
            out.push_str(&format!("    {} {{}},\n", v.variant));
        } else if v.inline == Some(true) && !v.field_order.is_empty() {
            let inner: Vec<String> = v
                .field_order
                .iter()
                .map(|fname| format!("{fname}: {}", v.fields[fname].ty))
                .collect();
            out.push_str(&format!("    {} {{ {} }},\n", v.variant, inner.join(", ")));
        } else if !v.field_order.is_empty() {
            out.push_str(&format!("    {} {{\n", v.variant));
            for fname in &v.field_order {
                let f = &v.fields[fname];
                if let Some(doc) = &f.doc {
                    for line in doc.lines() {
                        if line.is_empty() {
                            out.push_str("        ///\n");
                        } else {
                            out.push_str(&format!("        /// {line}\n"));
                        }
                    }
                }
                if let Some(comments) = &f.leading_comments {
                    for c in comments.lines() {
                        out.push_str(&format!("        // {c}\n"));
                    }
                }
                for a in &f.attrs {
                    out.push_str(&format!("        {a}\n"));
                }
                let fvis = if f.is_pub { "pub " } else { "" };
                out.push_str(&format!("        {fvis}{fname}: {},\n", f.ty));
            }
            out.push_str("    },\n");
        } else {
            match &v.payload {
                Some(p) => out.push_str(&format!("    {}({}),\n", v.variant, p)),
                None => out.push_str(&format!("    {},\n", v.variant)),
            }
        }
    }
    out.push_str("}\n");
}
