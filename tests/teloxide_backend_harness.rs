// SPDX-License-Identifier: MIT
//! Byte-parity harness for the teloxide backend: lowering the
//! shared Contract (from teloxide's own pinned IR) plus the typed
//! compatibility profile must reproduce teloxide's `Schema` and
//! generated files exactly. Fixtures are committed under
//! `tests/fixtures/teloxide/` (see its README for provenance);
//! env vars `TBA_TELOXIDE_IR` / `TBA_TELOXIDE_OVERRIDES` /
//! `TBA_TELOXIDE_SCHEMA_GOLDEN` / `TBA_TELOXIDE_TREE` override the
//! fixture locations for local runs against a teloxide checkout.
//!
//! The generated-files test additionally needs teloxide's pinned
//! nightly rustfmt (`TBA_RUSTFMT`); without a nightly rustfmt it
//! skips locally, and CI sets `TBA_REQUIRE_PINNED_RUSTFMT=1` to
//! make a missing/wrong formatter a hard failure.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Remove every top-level `#[cfg(test)] mod ... { ... }` block,
/// wherever it occurs (production items may follow a test module,
/// e.g. message.rs). Token-aware brace matching: skips string,
/// raw-string, char literals and line/block comments.
fn strip_cfg_test_modules(text: &str) -> String {
    use syn::spanned::Spanned;
    let file =
        syn::parse_file(text).expect("harness oracle: teloxide tree file must parse with syn");
    let line_starts: Vec<usize> = {
        let mut v = vec![0usize];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                v.push(i + 1);
            }
        }
        v
    };
    // syn columns count Unicode scalar values, not bytes: convert.
    fn offset(text: &str, line_starts: &[usize], line: usize, col: usize) -> usize {
        let start = line_starts[line - 1];
        let line_text = &text[start..];
        match line_text.char_indices().nth(col) {
            Some((byte_off, _)) => start + byte_off,
            None => start + line_text.len(),
        }
    }
    // Strip only when the cfg expression *implies* `test`:
    // `test` itself, or `all(...)` with any argument (at any
    // depth) that implies test. `any(...)` implies test only if
    // every argument does; `not(...)` never implies. Identifiers
    // are matched whole (`testament` != `test`).
    fn cfg_implies_test(tokens: proc_macro2::TokenStream) -> bool {
        use proc_macro2::{Delimiter, TokenTree};
        // Three-valued evaluation: Pos = expression implies `test`
        // when true, Neg = implies `not(test)` when true,
        // Unknown = neither. `not(not(test))` is Pos; `all` is Pos
        // if any arg is Pos, Neg if any arg is Neg; `any` is Pos
        // only if every arg is Pos (vacuously Pos when empty:
        // never true), Neg only if every arg is Neg.
        #[derive(Clone, Copy, PartialEq)]
        enum CfgVal {
            Pos,
            Neg,
            Unknown,
        }
        fn parse_expr(toks: &[TokenTree], pos: &mut usize) -> CfgVal {
            match toks.get(*pos) {
                Some(TokenTree::Ident(id)) => {
                    let name = id.to_string();
                    *pos += 1;
                    // `key = value` form (feature = "..."): unknown.
                    if matches!(toks.get(*pos), Some(TokenTree::Punct(p)) if p.as_char() == '=') {
                        *pos += 1;
                        if *pos < toks.len() {
                            *pos += 1;
                        }
                        return CfgVal::Unknown;
                    }
                    match name.as_str() {
                        "test" => CfgVal::Pos,
                        "all" | "any" | "not" => {
                            let inner: Vec<TokenTree> = match toks.get(*pos) {
                                Some(TokenTree::Group(g))
                                    if g.delimiter() == Delimiter::Parenthesis =>
                                {
                                    *pos += 1;
                                    g.stream().into_iter().collect()
                                }
                                _ => return CfgVal::Unknown,
                            };
                            let mut args: Vec<CfgVal> = Vec::new();
                            let mut pp = 0usize;
                            while pp < inner.len() {
                                if matches!(&inner[pp], TokenTree::Punct(c) if c.as_char() == ',') {
                                    pp += 1;
                                    continue;
                                }
                                args.push(parse_expr(&inner, &mut pp));
                            }
                            match name.as_str() {
                                "all" => {
                                    if args.iter().any(|b| *b == CfgVal::Pos) {
                                        CfgVal::Pos
                                    } else if args.iter().any(|b| *b == CfgVal::Neg) {
                                        CfgVal::Neg
                                    } else {
                                        CfgVal::Unknown
                                    }
                                }
                                "any" => {
                                    if args.is_empty() || args.iter().all(|b| *b == CfgVal::Pos) {
                                        CfgVal::Pos
                                    } else if args.iter().all(|b| *b == CfgVal::Neg) {
                                        CfgVal::Neg
                                    } else {
                                        CfgVal::Unknown
                                    }
                                }
                                _ => match args.first() {
                                    Some(CfgVal::Pos) => CfgVal::Neg,
                                    Some(CfgVal::Neg) => CfgVal::Pos,
                                    _ => CfgVal::Unknown,
                                },
                            }
                        }
                        _ => {
                            if matches!(toks.get(*pos), Some(TokenTree::Group(_))) {
                                *pos += 1;
                            }
                            CfgVal::Unknown
                        }
                    }
                }
                Some(_) => {
                    *pos += 1;
                    CfgVal::Unknown
                }
                None => CfgVal::Unknown,
            }
        }
        let toks: Vec<TokenTree> = tokens.into_iter().collect();
        let mut pos = 0usize;
        parse_expr(&toks, &mut pos) == CfgVal::Pos
    }
    fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
        attrs.iter().any(|a| {
            a.path().is_ident("cfg")
                && match &a.meta {
                    syn::Meta::List(list) => cfg_implies_test(list.tokens.clone()),
                    _ => false,
                }
        })
    }
    fn push_span(
        ranges: &mut Vec<(usize, usize)>,
        text: &str,
        line_starts: &[usize],
        span: proc_macro2::Span,
    ) {
        let a = offset(text, line_starts, span.start().line, span.start().column);
        let b = offset(text, line_starts, span.end().line, span.end().column);
        ranges.push((a, b));
    }
    // Field/variant spans exclude the separating comma; extend
    // the range over a following comma so stripping cannot leave
    // `, ,` or `(, T)` behind.
    fn push_field_span(
        ranges: &mut Vec<(usize, usize)>,
        text: &str,
        line_starts: &[usize],
        span: proc_macro2::Span,
    ) {
        let a = offset(text, line_starts, span.start().line, span.start().column);
        let mut b = offset(text, line_starts, span.end().line, span.end().column);
        // Skip whitespace (incl. newlines) and comments, then one comma.
        let bytes = text.as_bytes();
        let mut k = b;
        loop {
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if text[k..].starts_with("//") {
                match text[k..].find('\n') {
                    Some(off) => k += off + 1,
                    None => break,
                }
                continue;
            }
            if text[k..].starts_with("/*") {
                match text[k..].find("*/") {
                    Some(off) => k += off + 2,
                    None => break,
                }
                continue;
            }
            break;
        }
        if k < bytes.len() && bytes[k] == b',' {
            b = k + 1;
        }
        ranges.push((a, b));
    }
    fn collect_fields(
        ranges: &mut Vec<(usize, usize)>,
        text: &str,
        line_starts: &[usize],
        fields: &syn::Fields,
    ) {
        match fields {
            syn::Fields::Named(named) => {
                for f in &named.named {
                    if is_cfg_test(&f.attrs) {
                        push_field_span(ranges, text, line_starts, f.span());
                    }
                }
            }
            syn::Fields::Unnamed(unnamed) => {
                for f in &unnamed.unnamed {
                    if is_cfg_test(&f.attrs) {
                        push_field_span(ranges, text, line_starts, f.span());
                    }
                }
            }
            syn::Fields::Unit => {}
        }
    }
    fn collect_items(
        ranges: &mut Vec<(usize, usize)>,
        text: &str,
        line_starts: &[usize],
        items: &[syn::Item],
    ) {
        for item in items {
            let (attrs, span): (&[syn::Attribute], proc_macro2::Span) = match item {
                syn::Item::Mod(m) => (&m.attrs, m.span()),
                syn::Item::Fn(f) => (&f.attrs, f.span()),
                syn::Item::Struct(st) => (&st.attrs, st.span()),
                syn::Item::Enum(e) => (&e.attrs, e.span()),
                syn::Item::Impl(im) => (&im.attrs, im.span()),
                syn::Item::Const(c) => (&c.attrs, c.span()),
                syn::Item::Static(st) => (&st.attrs, st.span()),
                syn::Item::Type(t) => (&t.attrs, t.span()),
                syn::Item::Use(u) => (&u.attrs, u.span()),
                syn::Item::Macro(m) => (&m.attrs, m.span()),
                syn::Item::Trait(t) => (&t.attrs, t.span()),
                syn::Item::Union(u) => (&u.attrs, u.span()),
                syn::Item::TraitAlias(t) => (&t.attrs, t.span()),
                syn::Item::ExternCrate(e) => (&e.attrs, e.span()),
                syn::Item::ForeignMod(f) => (&f.attrs, f.span()),
                syn::Item::Verbatim(_) => continue,
                _ => continue,
            };
            if is_cfg_test(attrs) {
                push_span(ranges, text, line_starts, span);
                continue;
            }
            match item {
                syn::Item::Mod(m) => {
                    if let Some((_, inner)) = &m.content {
                        collect_items(ranges, text, line_starts, inner);
                    }
                }
                syn::Item::Impl(im) => {
                    for it in &im.items {
                        let (a, sp): (&[syn::Attribute], proc_macro2::Span) = match it {
                            syn::ImplItem::Fn(f) => (&f.attrs, f.span()),
                            syn::ImplItem::Const(c) => (&c.attrs, c.span()),
                            syn::ImplItem::Type(t) => (&t.attrs, t.span()),
                            syn::ImplItem::Macro(m) => (&m.attrs, m.span()),
                            syn::ImplItem::Verbatim(_) => continue,
                            _ => continue,
                        };
                        if is_cfg_test(a) {
                            push_span(ranges, text, line_starts, sp);
                        }
                    }
                }
                syn::Item::Trait(t) => {
                    for it in &t.items {
                        let (a, sp): (&[syn::Attribute], proc_macro2::Span) = match it {
                            syn::TraitItem::Fn(f) => (&f.attrs, f.span()),
                            syn::TraitItem::Const(c) => (&c.attrs, c.span()),
                            syn::TraitItem::Type(ty) => (&ty.attrs, ty.span()),
                            syn::TraitItem::Macro(m) => (&m.attrs, m.span()),
                            syn::TraitItem::Verbatim(_) => continue,
                            _ => continue,
                        };
                        if is_cfg_test(a) {
                            push_span(ranges, text, line_starts, sp);
                        }
                    }
                }
                syn::Item::Struct(st) => collect_fields(ranges, text, line_starts, &st.fields),
                syn::Item::Union(u) => collect_fields(
                    ranges,
                    text,
                    line_starts,
                    &syn::Fields::Named(u.fields.clone()),
                ),
                syn::Item::Enum(e) => {
                    for v in &e.variants {
                        if is_cfg_test(&v.attrs) {
                            push_field_span(ranges, text, line_starts, v.span());
                        } else {
                            collect_fields(ranges, text, line_starts, &v.fields);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    collect_items(&mut ranges, text, &line_starts, &file.items);
    // No early return on empty ranges: the token guard below must
    // still run (a file whose only cfg(test) sites are inside fn
    // bodies has no item-level ranges but must fail closed).
    ranges.sort();
    // Merge overlapping ranges defensively.
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in ranges {
        match merged.last_mut() {
            Some((_, last_b)) if a <= *last_b => {
                *last_b = (*last_b).max(b);
            }
            _ => merged.push((a, b)),
        }
    }
    // Balanced token-level removal for cfg(test) sites the AST
    // walk cannot reach (fn bodies, macro_rules bodies): using
    // the real proc-macro2 lexer, find `#[cfg(...implies test...)]`
    // followed by an item/statement token sequence ending at the
    // first brace group or `;` at the same nesting level, and
    // remove that whole span. Sites already covered by item-level
    // ranges are skipped. If an item end cannot be found, fail
    // closed (panic) rather than silently retaining test code.
    {
        use proc_macro2::{Delimiter, TokenTree};
        fn scan(
            stream: proc_macro2::TokenStream,
            out: &mut Vec<(proc_macro2::Span, Option<proc_macro2::Span>)>,
        ) {
            let toks: Vec<TokenTree> = stream.into_iter().collect();
            let mut i = 0usize;
            while i < toks.len() {
                let is_cfg_attr = i + 1 < toks.len()
                    && matches!(&toks[i], TokenTree::Punct(p) if p.as_char() == '#')
                    && match &toks[i + 1] {
                        TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket => {
                            let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                            inner.len() == 2
                                && matches!(&inner[0], TokenTree::Ident(id) if id == "cfg")
                                && match &inner[1] {
                                    TokenTree::Group(paren)
                                        if paren.delimiter() == Delimiter::Parenthesis =>
                                    {
                                        cfg_implies_test(paren.stream())
                                    }
                                    _ => false,
                                }
                        }
                        _ => false,
                    };
                // macro_rules/macro definition bodies: cfg attrs
                // inside are expansion-site gated (production-
                // correct when the macro expands in prod code) —
                // do not descend into those bodies. Detection is
                // strict (`macro_rules ! name <group>`, or
                // `macro name (params) { body }` within a few
                // tokens, not preceded by `.`) so ordinary idents
                // named macro/macro_rules never trigger a skip,
                // and a missing body group simply falls through.
                let macro_body_idx: Option<usize> = {
                    let prev_dot =
                        i > 0 && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == '.');
                    if prev_dot {
                        None
                    } else if let TokenTree::Ident(id) = &toks[i] {
                        if id == "macro_rules"
                            && matches!(&toks.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!')
                            && matches!(&toks.get(i + 2), Some(TokenTree::Ident(_)))
                        {
                            match &toks.get(i + 3) {
                                Some(TokenTree::Group(_)) => Some(i + 3),
                                _ => None,
                            }
                        } else if id == "macro"
                            && matches!(&toks.get(i + 1), Some(TokenTree::Ident(_)))
                            && matches!(&toks.get(i + 2), Some(TokenTree::Group(_)))
                        {
                            let mut found = None;
                            let hi = usize::min(i + 6, toks.len());
                            let mut k = i + 3;
                            while k < hi {
                                if matches!(&toks[k], TokenTree::Group(g) if g.delimiter() == Delimiter::Brace)
                                {
                                    found = Some(k);
                                    break;
                                }
                                k += 1;
                            }
                            found
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some(body_idx) = macro_body_idx {
                    i = body_idx + 1;
                    continue;
                }
                if is_cfg_attr {
                    let start_span = toks[i].span();
                    let mut j = i + 2;
                    let mut end_span: Option<proc_macro2::Span> = None;
                    while j < toks.len() {
                        match &toks[j] {
                            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                                // A brace group only terminates the
                                // item if the next token cannot
                                // continue it (struct-literal method
                                // calls, if/else chains, const-generic
                                // braces followed by `>()`, etc.).
                                let continues = match toks.get(j + 1) {
                                    Some(TokenTree::Punct(p)) => matches!(
                                        p.as_char(),
                                        '.' | '?'
                                            | '>'
                                            | '='
                                            | '+'
                                            | '-'
                                            | '*'
                                            | '/'
                                            | '%'
                                            | '&'
                                            | '|'
                                            | '^'
                                            | '!'
                                            | '<'
                                            | ':'
                                    ),
                                    Some(TokenTree::Ident(id)) => {
                                        matches!(id.to_string().as_str(), "else" | "as" | "where")
                                    }
                                    _ => false,
                                };
                                if !continues {
                                    end_span = Some(g.span());
                                    break;
                                }
                            }
                            TokenTree::Punct(p) if p.as_char() == ';' => {
                                end_span = Some(p.span());
                                break;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    // Record the end if found; the caller filters
                    // out sites already covered by item-level
                    // ranges (fields/variants have no brace/`;`
                    // terminator at token level) before requiring
                    // an end for uncovered sites.
                    out.push((start_span, end_span));
                    i = j + 1;
                    continue;
                }
                if let TokenTree::Group(g) = &toks[i] {
                    scan(g.stream(), out);
                }
                i += 1;
            }
        }
        let token_stream: proc_macro2::TokenStream = text
            .parse()
            .expect("harness oracle: file must lex (syn already parsed it)");
        let mut found: Vec<(proc_macro2::Span, Option<proc_macro2::Span>)> = Vec::new();
        scan(token_stream, &mut found);
        for (ss, es) in found {
            let a = offset(text, &line_starts, ss.start().line, ss.start().column);
            let already = merged.iter().any(|(x, y)| a >= *x && a < *y);
            if already {
                continue;
            }
            let es = es.unwrap_or_else(|| {
                panic!(
                    "harness oracle: cannot find end of #[cfg(test)] item starting at line {} col {} (fail-closed)",
                    ss.start().line,
                    ss.start().column
                )
            });
            let b = offset(text, &line_starts, es.end().line, es.end().column);
            merged.push((a, b));
        }
        merged.sort();
        // Re-merge after extending with token-level ranges.
        let mut remerged: Vec<(usize, usize)> = Vec::new();
        for (a, b) in merged.into_iter() {
            match remerged.last_mut() {
                Some((_, last_b)) if a <= *last_b => {
                    *last_b = (*last_b).max(b);
                }
                _ => remerged.push((a, b)),
            }
        }
        merged = remerged;
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;
    for (a, b) in merged {
        if a > pos {
            out.push_str(&text[pos..a]);
        }
        pos = pos.max(b);
    }
    if pos < text.len() {
        out.push_str(&text[pos..]);
    }
    out
}

#[test]
fn strip_cfg_test_modules_removes_cfg_test_in_fn_body() {
    // cfg(test) inside a function body is outside the item walk;
    // balanced token-level removal strips the statement.
    let src = "pub fn f() {\n    #[cfg(test)]\n    let _x = 1;\n    let _y = 2;\n}\n";
    let out = strip_cfg_test_modules(src);
    assert!(out.contains("let _y = 2") && !out.contains("_x"), "{out}");
    assert!(syn::parse_file(&out).is_ok(), "{out}");
}

#[test]
fn strip_cfg_test_modules_handles_adversarial_shapes() {
    // marker inside raw string must not trigger
    let src = "const S: &str = r#\"#[cfg(test)] mod fake {\"#;\npub struct A;\n";
    assert_eq!(strip_cfg_test_modules(src), src);
    // cfg(test) fn before prod items, then test mod, then prod after
    let src2 = "#[cfg(test)]\nfn helper() {}\npub struct A;\n#[cfg(test)]\nmod tests { fn t() { let _ = \"}\"; } }\npub struct B;\n";
    let out = strip_cfg_test_modules(src2);
    assert!(
        out.contains("pub struct A;") && out.contains("pub struct B;"),
        "{out}"
    );
    assert!(
        !out.contains("fn helper") && !out.contains("mod tests"),
        "{out}"
    );
    // no marker at all: identity
    let src3 = "pub struct A;\n";
    assert_eq!(strip_cfg_test_modules(src3), src3);
    // cfg(not(test)) is production: retained
    let src4 = "#[cfg(not(test))]\npub struct Prod;\n";
    assert_eq!(strip_cfg_test_modules(src4), src4);
    // feature = "latest" contains substring "test" but is not cfg(test)
    let src5 = "#[cfg(feature = \"latest\")]\npub struct Prod;\n";
    assert_eq!(strip_cfg_test_modules(src5), src5);
    // nested test module inside a production module is stripped too
    let src7 =
        "pub mod inner {\n    #[cfg(test)]\n    mod tests { fn t() {} }\n    pub struct P;\n}\n";
    let out7 = strip_cfg_test_modules(src7);
    assert!(
        out7.contains("pub struct P;") && !out7.contains("fn t"),
        "{out7}"
    );
    // cfg(test) method inside a production impl is stripped
    let src8 = "struct S;\nimpl S {\n    #[cfg(test)]\n    fn helper(&self) {}\n    pub fn prod(&self) {}\n}\n";
    let out8 = strip_cfg_test_modules(src8);
    assert!(
        out8.contains("pub fn prod") && !out8.contains("fn helper"),
        "{out8}"
    );
    // cfg(test) enum variant and struct field are stripped
    let src9 = "pub enum E {\n    A,\n    #[cfg(test)]\n    B,\n}\npub struct F {\n    pub x: i32,\n    #[cfg(test)]\n    pub y: i32,\n}\n";
    let out9 = strip_cfg_test_modules(src9);
    assert!(
        out9.contains("pub x: i32") && !out9.contains("pub y: i32") && !out9.contains("\n    B,"),
        "{out9}"
    );
    // cfg(all(unix, test)) implies test at any depth: stripped.
    // cfg(all(testament, unix)) does not (whole-ident match): retained.
    let src10 = "#[cfg(all(unix, test))]\nfn gone() {}\npub struct Kept;\n#[cfg(all(testament, unix))]\npub struct AlsoKept;\n";
    let out10 = strip_cfg_test_modules(src10);
    assert!(
        !out10.contains("fn gone")
            && out10.contains("pub struct Kept;")
            && out10.contains("pub struct AlsoKept;"),
        "{out10}"
    );
    // Stripped output must re-parse (no orphan separator commas).
    assert!(
        syn::parse_file(&out9).is_ok(),
        "stripped output must parse: {out9}"
    );
    let src11 = "pub struct T(#[cfg(test)] i32, i32);\n";
    let out11 = strip_cfg_test_modules(src11);
    assert!(
        syn::parse_file(&out11).is_ok(),
        "tuple strip must parse: {out11}"
    );
    // not(not(test)) implies test (three-valued cfg evaluation).
    let src12 = "#[cfg(not(not(test)))]\nfn gone2() {}\npub struct Kept2;\n";
    let out12 = strip_cfg_test_modules(src12);
    assert!(
        !out12.contains("fn gone2") && out12.contains("pub struct Kept2;"),
        "{out12}"
    );
    // Separator comma on the next line / after a comment is consumed.
    let src13 = "pub struct S {\n    pub x: i32,\n    #[cfg(test)]\n    pub y: i32\n    ,\n    pub z: i32,\n}\n";
    let out13 = strip_cfg_test_modules(src13);
    assert!(
        syn::parse_file(&out13).is_ok(),
        "next-line comma strip must parse: {out13}"
    );
    assert!(
        out13.contains("pub z: i32") && !out13.contains("pub y: i32"),
        "{out13}"
    );
    // An ident named macro_rules (method call) must not hang or skip.
    let src14 = "fn f() { let _ = x.macro_rules(); }\npub struct A;\n";
    let out14 = strip_cfg_test_modules(src14);
    assert!(
        out14.contains("x.macro_rules()") && out14.contains("pub struct A;"),
        "{out14}"
    );
    // Struct-literal continuation: brace group does not end the item.
    let src15 = "fn f() {\n    #[cfg(test)]\n    let _x = S14 { }.m();\n    let _y = 1;\n}\n";
    let out15 = strip_cfg_test_modules(src15);
    assert!(
        !out15.contains("_x") && out15.contains("let _y = 1;"),
        "{out15}"
    );
    assert!(syn::parse_file(&out15).is_ok(), "{out15}");
    // unicode before the cfg item on earlier lines: byte offsets must align
    let src6 = "pub const S: &str = \"héllo\";\n#[cfg(test)]\nfn h() {}\npub struct B;\n";
    let out6 = strip_cfg_test_modules(src6);
    assert!(
        out6.contains("pub struct B;") && !out6.contains("fn h"),
        "{out6}"
    );
}

#[test]
fn multipart_non_autodetect_allowlist_matches_pinned_ir() {
    // Every MULTIPART_NON_AUTODETECT_METHODS entry must exist in the
    // pinned IR as a multipart method (stale-allowlist detection
    // that build_schema cannot do for partial contracts), and the
    // pinned IR must carry exactly 31 multipart methods.
    let ir_text = fixture_or_env("TBA_TELOXIDE_IR", "tests/fixtures/teloxide/bot_api_ir.json");
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let multipart: Vec<&str> = contract
        .methods
        .iter()
        .filter(|m| m.multipart)
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(
        multipart.len(),
        31,
        "pinned IR multipart count drifted: {multipart:?}"
    );
    for name in tba_schema::teloxide_backend::MULTIPART_NON_AUTODETECT_METHODS {
        assert!(
            multipart.contains(name),
            "non-autodetect allowlist entry {name} is not multipart in pinned IR"
        );
    }
    // 31 total = 11 non-autodetect (7 handwritten impl + 4 Json) + 3 profile-explicit + 17 shallow Input* leaf.
    let profile_explicit = [
        "editMessageText",
        "editEphemeralMessageMedia",
        "sendRichMessage",
    ];
    for name in profile_explicit {
        assert!(
            multipart.contains(&name),
            "{name} missing from pinned multipart set"
        );
        assert!(
            !tba_schema::teloxide_backend::MULTIPART_NON_AUTODETECT_METHODS.contains(&name),
            "{name} is both profile-explicit and non-autodetect (classification overlap)"
        );
    }
    // Disjointness against the actual profile: no listed method may
    // carry a profile multipart list in the pinned overrides.
    let overrides_text = fixture_or_env(
        "TBA_TELOXIDE_OVERRIDES",
        "tests/fixtures/teloxide/schema_overrides.json",
    );
    let profile =
        tba_schema::teloxide_backend::parse_profile(&overrides_text).expect("overrides parse");
    for name in tba_schema::teloxide_backend::MULTIPART_NON_AUTODETECT_METHODS {
        let empty = profile
            .methods
            .get(*name)
            .map(|ov| ov.multipart.is_empty())
            .unwrap_or(true);
        assert!(empty, "{name} must have empty profile multipart list");
    }
}

#[test]
fn discriminator_literal_table_covers_pinned_ir() {
    // Every struct field named type/status/source carrying a const
    // string in the pinned contract must have a pinned expected
    // literal equal to that const (completeness of the
    // non-circular discriminator anchor table).
    let ir_text = fixture_or_env("TBA_TELOXIDE_IR", "tests/fixtures/teloxide/bot_api_ir.json");
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    // Non-discriminator promoted consts (classified explicitly):
    // RefundedPayment.currency is a plain const field, not a tag.
    const NON_DISC_CONSTS: &[(&str, &str, &str)] = &[("RefundedPayment", "currency", "XTR")];
    let mut contract_discs: std::collections::BTreeSet<(&str, &str, &str)> =
        std::collections::BTreeSet::new();
    for obj in &contract.objects {
        let tba_schema::contract::ObjectKind::Struct(fields) = &obj.kind else {
            continue;
        };
        for f in fields {
            if let tba_schema::contract::Ty::Str {
                const_value: Some(lit),
                ..
            } = &f.ty
            {
                if matches!(f.name.as_str(), "type" | "status" | "source") {
                    contract_discs.insert((obj.name.as_str(), f.name.as_str(), lit.as_str()));
                } else {
                    assert!(
                        NON_DISC_CONSTS.contains(&(
                            obj.name.as_str(),
                            f.name.as_str(),
                            lit.as_str()
                        )),
                        "{}.{} const {lit:?} is a non-discriminator promoted const not classified in NON_DISC_CONSTS",
                        obj.name,
                        f.name
                    );
                }
            }
        }
    }
    assert_eq!(
        contract_discs.len(),
        183,
        "pinned discriminator const count drifted: {}",
        contract_discs.len()
    );
    // Bidirectional: table == contract discriminator set exactly
    // (no missing, no stale/extra entries).
    let table: std::collections::BTreeSet<(&str, &str, &str)> =
        tba_schema::teloxide_backend::EXPECTED_DISCRIMINATOR_LITERALS
            .iter()
            .map(|(m, f, l)| (*m, *f, *l))
            .collect();
    assert_eq!(
        table.len(),
        tba_schema::teloxide_backend::EXPECTED_DISCRIMINATOR_LITERALS.len(),
        "duplicate keys in EXPECTED_DISCRIMINATOR_LITERALS"
    );
    assert_eq!(
        table, contract_discs,
        "discriminator table != pinned contract set"
    );
}

#[test]
fn invoice_tip_profiles_keep_one_width_across_both_methods_and_fields() {
    use tba_schema::teloxide_backend::{build_schema, parse_profile};

    let (contract, _, _) = load_schema();
    let mut profile_json: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/teloxide/schema_overrides.json")).unwrap();
    let tip_fields = [
        ("createInvoiceLink", "max_tip_amount", false),
        ("createInvoiceLink", "suggested_tip_amounts", true),
        ("sendInvoice", "max_tip_amount", false),
        ("sendInvoice", "suggested_tip_amounts", true),
    ];
    let wide_mask = (1 << tip_fields.len()) - 1;
    for mask in 0..=wide_mask {
        for (i, (method, param, array)) in tip_fields.iter().enumerate() {
            let width = if mask & (1 << i) == 0 { "u32" } else { "u64" };
            profile_json["methods"][method]["param_ty"][param] = if *array {
                serde_json::json!({"Option": {"ArrayOf": width}})
            } else {
                serde_json::json!({"Option": width})
            };
        }
        let mut profile = parse_profile(&profile_json.to_string()).unwrap();
        profile.strict_pins = true;
        let result = build_schema(&contract, &profile);
        if mask == 0 || mask == wide_mask {
            assert!(result.is_ok(), "complete profile {mask:04b}: {result:?}");
        } else {
            assert!(
                result.unwrap_err().contains("invoice tip width must agree"),
                "mixed width test {mask:04b}"
            );
        }
    }
}

#[test]
fn param_ty_pins_bidirectional_vs_pinned_profile() {
    // Every param_ty/return_ty override in the pinned profile must
    // have a pin entry with the identical rendered Type, every pin
    // must correspond to a profile override, and the conditional-
    // bare set must equal the computed optional-but-bare set.
    let overrides_text = fixture_or_env(
        "TBA_TELOXIDE_OVERRIDES",
        "tests/fixtures/teloxide/schema_overrides.json",
    );
    let profile =
        tba_schema::teloxide_backend::parse_profile(&overrides_text).expect("overrides parse");
    let contract = {
        let ir_text = reviewed_contract_ir();
        let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
        tba_schema::contract::resolve(&doc).expect("adapted IR resolves")
    };
    let mut profile_params: std::collections::BTreeSet<(String, String, String)> =
        std::collections::BTreeSet::new();
    let mut profile_returns: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    let mut computed_bare: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    for (mname, ov) in &profile.methods {
        for (pname, ty) in &ov.param_ty {
            profile_params.insert((mname.clone(), pname.clone(), ty.to_string()));
            if let Some(m) = contract.methods.iter().find(|m| &m.name == mname) {
                if let Some(a) = m.args.iter().find(|a| &a.name == pname) {
                    if !a.required && !matches!(ty, tba_schema::teloxide_backend::Type::Option(_)) {
                        computed_bare.insert((mname.clone(), pname.clone()));
                    }
                }
            }
        }
        if let Some(t) = &ov.return_ty {
            profile_returns.insert((mname.clone(), t.to_string()));
        }
    }
    let pin_params: std::collections::BTreeSet<(String, String, String)> =
        tba_schema::teloxide_backend::PARAM_TY_PINS
            .iter()
            .map(|(m, p, t)| (m.to_string(), p.to_string(), t.to_string()))
            .collect();
    assert_eq!(
        pin_params.len(),
        tba_schema::teloxide_backend::PARAM_TY_PINS.len(),
        "duplicate keys in PARAM_TY_PINS"
    );
    assert_eq!(
        pin_params, profile_params,
        "PARAM_TY_PINS != pinned profile param_ty set"
    );
    let pin_returns: std::collections::BTreeSet<(String, String)> =
        tba_schema::teloxide_backend::RETURN_TY_PINS
            .iter()
            .map(|(m, t)| (m.to_string(), t.to_string()))
            .collect();
    assert_eq!(
        pin_returns, profile_returns,
        "RETURN_TY_PINS != pinned profile return_ty set"
    );
    let bare_set: std::collections::BTreeSet<(String, String)> =
        tba_schema::teloxide_backend::CONDITIONAL_BARE_OVERRIDES
            .iter()
            .map(|(m, p)| (m.to_string(), p.to_string()))
            .collect();
    assert_eq!(
        bare_set, computed_bare,
        "CONDITIONAL_BARE_OVERRIDES != computed optional-but-bare set"
    );
    assert_eq!(
        bare_set.len(),
        tba_schema::teloxide_backend::CONDITIONAL_BARE_OVERRIDES.len(),
        "duplicate keys in CONDITIONAL_BARE_OVERRIDES"
    );
    assert_eq!(
        pin_returns.len(),
        tba_schema::teloxide_backend::RETURN_TY_PINS.len(),
        "duplicate keys in RETURN_TY_PINS"
    );
    // Synthetic pins bidirectional vs profile.synthetic_methods.
    let syn_set: std::collections::BTreeSet<(String, String, String)> = profile
        .synthetic_methods
        .iter()
        .flat_map(|(name, spec)| {
            let mut v: Vec<(String, String, String)> = spec
                .params
                .iter()
                .map(|p| (name.clone(), p.name.clone(), p.ty.to_string()))
                .collect();
            v.push((
                name.clone(),
                "<return>".to_string(),
                spec.return_ty.to_string(),
            ));
            v
        })
        .collect();
    let syn_pins: std::collections::BTreeSet<(String, String, String)> =
        tba_schema::teloxide_backend::SYNTHETIC_TY_PINS
            .iter()
            .map(|(m, p, t)| (m.to_string(), p.to_string(), t.to_string()))
            .collect();
    assert_eq!(
        syn_pins.len(),
        tba_schema::teloxide_backend::SYNTHETIC_TY_PINS.len(),
        "duplicate keys in SYNTHETIC_TY_PINS"
    );
    assert_eq!(
        syn_pins, syn_set,
        "SYNTHETIC_TY_PINS != pinned profile synthetic set"
    );
    // Sibling pins bidirectional vs profile.synthetic_methods.
    let sib_set: std::collections::BTreeSet<(String, String)> = profile
        .synthetic_methods
        .iter()
        .map(|(name, spec)| (name.clone(), spec.sibling.clone().unwrap_or_default()))
        .collect();
    let sib_pins: std::collections::BTreeSet<(String, String)> =
        tba_schema::teloxide_backend::SYNTHETIC_SIBLING_PINS
            .iter()
            .map(|(m, s)| (m.to_string(), s.to_string()))
            .collect();
    assert_eq!(
        sib_pins.len(),
        tba_schema::teloxide_backend::SYNTHETIC_SIBLING_PINS.len(),
        "duplicate keys in SYNTHETIC_SIBLING_PINS"
    );
    assert_eq!(
        sib_pins, sib_set,
        "SYNTHETIC_SIBLING_PINS != pinned profile sibling set"
    );
    // Destination-add pins bidirectional.
    let dest_set: std::collections::BTreeSet<(String, String, String)> = profile
        .destination_overrides
        .iter()
        .flat_map(|(m, d)| {
            d.add
                .iter()
                .map(|a| (m.clone(), a.name.clone(), a.ty.to_string()))
        })
        .collect();
    let dest_pins: std::collections::BTreeSet<(String, String, String)> =
        tba_schema::teloxide_backend::DEST_ADD_TY_PINS
            .iter()
            .map(|(m, p, t)| (m.to_string(), p.to_string(), t.to_string()))
            .collect();
    assert_eq!(
        dest_pins, dest_set,
        "DEST_ADD_TY_PINS != pinned profile dest-add set"
    );
    // Method param/return signature pins: computed from ALL
    // contract params/returns (param_signature = kind+facet).
    let mut sig_set: std::collections::BTreeSet<(String, String, String)> =
        std::collections::BTreeSet::new();
    let mut return_sig_set: std::collections::BTreeSet<(String, String)> =
        std::collections::BTreeSet::new();
    for m in &contract.methods {
        return_sig_set.insert((
            m.name.clone(),
            tba_schema::teloxide_backend::param_signature(&m.return_ty),
        ));
        for a in &m.args {
            sig_set.insert((
                m.name.clone(),
                a.name.clone(),
                format!(
                    "{}|{}",
                    tba_schema::teloxide_backend::param_signature(&a.ty),
                    if a.required { "req" } else { "opt" }
                ),
            ));
        }
    }
    let method_pins: std::collections::BTreeSet<(String, String, String)> =
        tba_schema::teloxide_backend::METHOD_PARAM_PINS
            .iter()
            .map(|(m, p, s)| (m.to_string(), p.to_string(), s.to_string()))
            .collect();
    assert_eq!(
        method_pins.len(),
        tba_schema::teloxide_backend::METHOD_PARAM_PINS.len(),
        "duplicate keys in METHOD_PARAM_PINS"
    );
    assert_eq!(
        method_pins, sig_set,
        "METHOD_PARAM_PINS != computed param signature set"
    );
    let return_pins: std::collections::BTreeSet<(String, String)> =
        tba_schema::teloxide_backend::RETURN_PARAM_PINS
            .iter()
            .map(|(m, s)| (m.to_string(), s.to_string()))
            .collect();
    assert_eq!(
        return_pins.len(),
        tba_schema::teloxide_backend::RETURN_PARAM_PINS.len(),
        "duplicate keys in RETURN_PARAM_PINS"
    );
    assert_eq!(
        return_pins, return_sig_set,
        "RETURN_PARAM_PINS != computed return signature set"
    );
    assert_eq!(
        dest_pins.len(),
        tba_schema::teloxide_backend::DEST_ADD_TY_PINS.len(),
        "duplicate keys in DEST_ADD_TY_PINS"
    );
}

#[test]
fn profile_ty_pins_bidirectional_vs_pinned_profiles() {
    // Profile-side Rust type strings pinned per module; computed
    // here directly from the profile JSON files (independent of
    // the lib's typed profile structs).
    type Set3 = std::collections::BTreeSet<(String, String, String)>;
    let fix = |rel: &str| -> serde_json::Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(rel);
        serde_json::from_str(&fs::read_to_string(&path).expect("read profile"))
            .expect("profile json parses")
    };
    // objects
    {
        let v = fix("teloxide-object-profile.json");
        let mut set: Set3 = Default::default();
        for (name, obj) in v["objects"].as_object().unwrap() {
            for (f, ty) in obj["fields"].as_object().unwrap() {
                set.insert((name.clone(), f.clone(), ty.as_str().unwrap().to_string()));
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::objects::OBJECT_PROFILE_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::objects::OBJECT_PROFILE_TY_PINS.len()
        );
        assert_eq!(pins, set, "OBJECT_PROFILE_TY_PINS mismatch");
    }
    // rich
    {
        let v = fix("teloxide-rich-profile.json");
        let mut set: Set3 = Default::default();
        for (name, st) in v["standalone_structs"].as_object().unwrap() {
            for (f, e) in st["fields"].as_object().unwrap() {
                set.insert((
                    name.clone(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
            }
        }
        for (key, sname) in [
            ("rich_message", "RichMessage"),
            ("rich_message_button", "RichMessageButton"),
        ] {
            for (f, e) in v[key]["fields"].as_object().unwrap() {
                set.insert((
                    sname.to_string(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::rich::RICH_PROFILE_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::rich::RICH_PROFILE_TY_PINS.len()
        );
        assert_eq!(pins, set, "RICH_PROFILE_TY_PINS mismatch");
    }
    // input_media (+ wire)
    {
        let v = fix("teloxide-input-media-profile.json");
        let mut set: Set3 = Default::default();
        let mut wset: Set3 = Default::default();
        for (name, t) in v["types"].as_object().unwrap() {
            for (f, e) in t["fields"].as_object().unwrap() {
                set.insert((
                    name.clone(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
                if let Some(w) = e.get("wire_type").and_then(|x| x.as_str()) {
                    wset.insert((name.clone(), f.clone(), w.to_string()));
                }
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::input_media::INPUT_MEDIA_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_TY_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_MEDIA_TY_PINS mismatch");
        let wpins: Set3 = tba_schema::teloxide_backend::input_media::INPUT_MEDIA_WIRE_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            wpins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_WIRE_TY_PINS.len()
        );
        assert_eq!(wpins, wset, "INPUT_MEDIA_WIRE_TY_PINS mismatch");
    }
    // passport
    {
        let v = fix("teloxide-passport-profile.json");
        let mut set: Set3 = Default::default();
        for (name, m) in v["members"].as_object().unwrap() {
            for (f, e) in m["fields"].as_object().unwrap() {
                set.insert((
                    name.clone(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::passport::PASSPORT_PROFILE_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_PROFILE_TY_PINS.len()
        );
        assert_eq!(pins, set, "PASSPORT_PROFILE_TY_PINS mismatch");
    }
    // transaction
    {
        let v = fix("teloxide-transaction-profile.json");
        let mut set: Set3 = Default::default();
        for item in v["items"].as_array().unwrap() {
            let name = item["name"].as_str().unwrap();
            let Some(fields) = item.get("fields").and_then(|x| x.as_object()) else {
                continue;
            };
            for (f, e) in fields {
                set.insert((
                    name.to_string(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::transaction::TRANSACTION_PROFILE_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::transaction::TRANSACTION_PROFILE_TY_PINS.len()
        );
        assert_eq!(pins, set, "TRANSACTION_PROFILE_TY_PINS mismatch");
    }
    // input_rich wire (public_type, wire_type) pairs
    {
        let v = fix("teloxide-input-rich-profile.json");
        let mut set: std::collections::BTreeSet<(String, String, String, String)> =
            Default::default();
        for w in v["wire_structs"].as_array().unwrap() {
            let name = w["name"].as_str().unwrap();
            for (f, e) in w["fields"].as_object().unwrap() {
                set.insert((
                    name.to_string(),
                    f.clone(),
                    e["public_type"].as_str().unwrap().to_string(),
                    e["wire_type"].as_str().unwrap().to_string(),
                ));
            }
        }
        let pins: std::collections::BTreeSet<(String, String, String, String)> =
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_WIRE_TY_PINS
                .iter()
                .map(|(a, b, c, d)| (a.to_string(), b.to_string(), c.to_string(), d.to_string()))
                .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_WIRE_TY_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_RICH_WIRE_TY_PINS mismatch");
    }
    // object facet pins vs resolved contract (all objects).
    {
        let ir_text = reviewed_contract_ir();
        let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
        let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
        let mut set: Set3 = Default::default();
        for o in &contract.objects {
            let tba_schema::contract::ObjectKind::Struct(fields) = &o.kind else {
                continue;
            };
            for f in fields {
                let sig = tba_schema::teloxide_backend::facet_signature(&f.ty);
                if !sig.is_empty() {
                    set.insert((o.name.clone(), f.name.clone(), sig));
                }
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::OBJECT_FACET_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::OBJECT_FACET_PINS.len(),
            "duplicate keys in OBJECT_FACET_PINS"
        );
        assert_eq!(pins, set, "OBJECT_FACET_PINS mismatch");
    }
    // input_rich main struct tys + tagged raw lines
    {
        let v = fix("teloxide-input-rich-profile.json");
        let mut set: Set3 = Default::default();
        for sname in ["InputRichMessage", "InputRichMessageContent"] {
            for (f, e) in v[sname]["fields"].as_object().unwrap() {
                set.insert((
                    sname.to_string(),
                    f.clone(),
                    e["type"].as_str().unwrap().to_string(),
                ));
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::input_rich::INPUT_RICH_MAIN_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_MAIN_TY_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_RICH_MAIN_TY_PINS mismatch");
        let mut raw_set: Set3 = Default::default();
        for tg in v["tagged_inputs"].as_array().unwrap() {
            let tname = tg["name"].as_str().unwrap();
            for var in tg["variants"].as_array().unwrap() {
                if let Some(raw) = var.get("raw").and_then(|x| x.as_str()) {
                    raw_set.insert((
                        tname.to_string(),
                        var["variant"].as_str().unwrap().to_string(),
                        raw.to_string(),
                    ));
                }
            }
        }
        let raw_pins: Set3 = tba_schema::teloxide_backend::input_rich::INPUT_RICH_TAGGED_RAW_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            raw_pins.len(),
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_TAGGED_RAW_PINS.len()
        );
        assert_eq!(raw_pins, raw_set, "INPUT_RICH_TAGGED_RAW_PINS mismatch");
    }
    // input_media setters / new_param_types / enum variants
    {
        let v = fix("teloxide-input-media-profile.json");
        let mut sset: std::collections::BTreeSet<(String, String, String, String, String)> =
            Default::default();
        let mut nset: Set3 = Default::default();
        for (tname, t) in v["types"].as_object().unwrap() {
            for (skey, sv) in t
                .get("setters")
                .and_then(|x| x.as_object())
                .into_iter()
                .flatten()
            {
                sset.insert((
                    tname.clone(),
                    skey.clone(),
                    sv.get("param_type")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    sv.get("generics")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    sv.get("where_clause")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                ));
            }
            if let Some(np) = t.get("new_param_types").and_then(|x| x.as_object()) {
                for (f, ty) in np {
                    nset.insert((tname.clone(), f.clone(), ty.as_str().unwrap().to_string()));
                }
            }
        }
        let spins: std::collections::BTreeSet<(String, String, String, String, String)> =
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_PINS
                .iter()
                .map(|(a, b, c, d, e)| {
                    (
                        a.to_string(),
                        b.to_string(),
                        c.to_string(),
                        d.to_string(),
                        e.to_string(),
                    )
                })
                .collect();
        assert_eq!(
            spins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_PINS.len()
        );
        assert_eq!(spins, sset, "INPUT_MEDIA_SETTER_PINS mismatch");
        let npins: Set3 = tba_schema::teloxide_backend::input_media::INPUT_MEDIA_NEW_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            npins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_NEW_TY_PINS.len()
        );
        assert_eq!(npins, nset, "INPUT_MEDIA_NEW_TY_PINS mismatch");
        let eset: Set3 = v["enum_variants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["variant"].as_str().unwrap().to_string(),
                    e["type"].as_str().unwrap().to_string(),
                    e["type"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        let epins: Set3 = tba_schema::teloxide_backend::input_media::INPUT_MEDIA_ENUM_VARIANT_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            epins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_ENUM_VARIANT_PINS.len()
        );
        assert_eq!(epins, eset, "INPUT_MEDIA_ENUM_VARIANT_PINS mismatch");
    }
    // passport setter/new param tys + objects getter ret_ty
    {
        let v = fix("teloxide-passport-profile.json");
        let mut sset: Set3 = Default::default();
        let mut nset: Set3 = Default::default();
        for (mname, m) in v["members"].as_object().unwrap() {
            let impl_ = &m["impl"];
            if let Some(setters) = impl_.get("setters").and_then(|x| x.as_object()) {
                for (skey, sv) in setters {
                    sset.insert((
                        mname.clone(),
                        skey.clone(),
                        sv["param"]["type"].as_str().unwrap().to_string(),
                    ));
                }
            }
            if let Some(params) = impl_
                .get("new")
                .and_then(|x| x.get("params"))
                .and_then(|x| x.as_array())
            {
                for p in params {
                    nset.insert((
                        mname.clone(),
                        p["name"].as_str().unwrap().to_string(),
                        p["type"].as_str().unwrap().to_string(),
                    ));
                }
            }
        }
        let spins: Set3 = tba_schema::teloxide_backend::passport::PASSPORT_SETTER_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            spins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_SETTER_TY_PINS.len()
        );
        assert_eq!(spins, sset, "PASSPORT_SETTER_TY_PINS mismatch");
        let npins: Set3 = tba_schema::teloxide_backend::passport::PASSPORT_NEW_PARAM_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            npins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_NEW_PARAM_TY_PINS.len()
        );
        assert_eq!(npins, nset, "PASSPORT_NEW_PARAM_TY_PINS mismatch");
        let ob = fix("teloxide-object-profile.json");
        let mut gset: Set3 = Default::default();
        for (name, o) in ob["objects"].as_object().unwrap() {
            if let Some(getters) = o.get("getters").and_then(|x| x.as_object()) {
                for (f, g) in getters {
                    if let Some(r) = g.get("ret_ty").and_then(|x| x.as_str()) {
                        gset.insert((name.clone(), f.clone(), r.to_string()));
                    }
                }
            }
        }
        let gpins: Set3 = tba_schema::teloxide_backend::objects::OBJECT_GETTER_RET_TY_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            gpins.len(),
            tba_schema::teloxide_backend::objects::OBJECT_GETTER_RET_TY_PINS.len()
        );
        assert_eq!(gpins, gset, "OBJECT_GETTER_RET_TY_PINS mismatch");
    }
    // input_rich tagged wire names
    {
        let v = fix("teloxide-input-rich-profile.json");
        let set: std::collections::BTreeSet<(String, String)> = v["tagged_inputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tg| {
                (
                    tg["name"].as_str().unwrap().to_string(),
                    tg["wire_name"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        let pins: std::collections::BTreeSet<(String, String)> =
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_TAGGED_WIRE_NAME_PINS
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_rich::INPUT_RICH_TAGGED_WIRE_NAME_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_RICH_TAGGED_WIRE_NAME_PINS mismatch");
    }
    // passport setter/new sigs (generics, where_clause)
    {
        let v = fix("teloxide-passport-profile.json");
        let mut sset: std::collections::BTreeSet<(String, String, String, String)> =
            Default::default();
        let mut nset: std::collections::BTreeSet<(String, String, String)> = Default::default();
        for (mname, m) in v["members"].as_object().unwrap() {
            let impl_ = &m["impl"];
            if let Some(setters) = impl_.get("setters").and_then(|x| x.as_object()) {
                for (skey, sv) in setters {
                    sset.insert((
                        mname.clone(),
                        skey.clone(),
                        sv.get("generics")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        sv.get("where_clause")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                    ));
                }
            }
            let nw = impl_.get("new");
            nset.insert((
                mname.clone(),
                nw.and_then(|x| x.get("generics"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                nw.and_then(|x| x.get("where_clause"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
            ));
        }
        let spins: std::collections::BTreeSet<(String, String, String, String)> =
            tba_schema::teloxide_backend::passport::PASSPORT_SETTER_SIG_PINS
                .iter()
                .map(|(a, b, c, d)| (a.to_string(), b.to_string(), c.to_string(), d.to_string()))
                .collect();
        assert_eq!(
            spins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_SETTER_SIG_PINS.len()
        );
        assert_eq!(spins, sset, "PASSPORT_SETTER_SIG_PINS mismatch");
        let npins: std::collections::BTreeSet<(String, String, String)> =
            tba_schema::teloxide_backend::passport::PASSPORT_NEW_SIG_PINS
                .iter()
                .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
                .collect();
        assert_eq!(
            npins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_NEW_SIG_PINS.len()
        );
        assert_eq!(npins, nset, "PASSPORT_NEW_SIG_PINS mismatch");
    }
    // input_media setter flags + objects getter name/const pins
    {
        let v = fix("teloxide-input-media-profile.json");
        let bs = |x: &serde_json::Value| {
            if x.as_bool().unwrap_or(false) {
                "true"
            } else {
                "false"
            }
            .to_string()
        };
        let mut set: std::collections::BTreeSet<(String, String, String, String, String, String)> =
            Default::default();
        for (tname, t) in v["types"].as_object().unwrap() {
            if let Some(setters) = t.get("setters").and_then(|x| x.as_object()) {
                for (skey, sv) in setters {
                    set.insert((
                        tname.clone(),
                        skey.clone(),
                        sv.get("param_name")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        sv.get("const_fn")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                        sv.get("must_use")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                        sv.get("no_param")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                    ));
                }
            }
        }
        let pins: std::collections::BTreeSet<(String, String, String, String, String, String)> =
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_FLAG_PINS
                .iter()
                .map(|(a, b, c, d, e, f)| {
                    (
                        a.to_string(),
                        b.to_string(),
                        c.to_string(),
                        d.to_string(),
                        e.to_string(),
                        f.to_string(),
                    )
                })
                .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_FLAG_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_MEDIA_SETTER_FLAG_PINS mismatch");
        let ob = fix("teloxide-object-profile.json");
        let mut gset: std::collections::BTreeSet<(String, String, String, String)> =
            Default::default();
        for (name, o) in ob["objects"].as_object().unwrap() {
            if let Some(getters) = o.get("getters").and_then(|x| x.as_object()) {
                for (f, g) in getters {
                    gset.insert((
                        name.clone(),
                        f.clone(),
                        g.get("name")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        g.get("const_fn")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                    ));
                }
            }
        }
        let gpins: std::collections::BTreeSet<(String, String, String, String)> =
            tba_schema::teloxide_backend::objects::OBJECT_GETTER_NAME_PINS
                .iter()
                .map(|(a, b, c, d)| (a.to_string(), b.to_string(), c.to_string(), d.to_string()))
                .collect();
        assert_eq!(
            gpins.len(),
            tba_schema::teloxide_backend::objects::OBJECT_GETTER_NAME_PINS.len()
        );
        assert_eq!(gpins, gset, "OBJECT_GETTER_NAME_PINS mismatch");
    }
    // passport setter misc + new misc pins
    {
        let v = fix("teloxide-passport-profile.json");
        let bs = |x: &serde_json::Value| {
            if x.as_bool().unwrap_or(false) {
                "true"
            } else {
                "false"
            }
            .to_string()
        };
        let mut sset: std::collections::BTreeSet<(String, String, String, String, String, String)> =
            Default::default();
        let mut nset: std::collections::BTreeSet<(String, String, String)> = Default::default();
        for (mname, m) in v["members"].as_object().unwrap() {
            let impl_ = &m["impl"];
            if let Some(setters) = impl_.get("setters").and_then(|x| x.as_object()) {
                for (skey, sv) in setters {
                    let praw = match sv.get("param") {
                        Some(p) => bs(p.get("raw").unwrap_or(&serde_json::Value::Null)),
                        None => "-".to_string(),
                    };
                    let assigns = sv["assigns"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|a| {
                            format!(
                                "{}={}",
                                a["field"].as_str().unwrap(),
                                a["expr"].as_str().unwrap()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(";");
                    sset.insert((
                        mname.clone(),
                        skey.clone(),
                        sv.get("must_use")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                        sv.get("raw_name")
                            .map(bs)
                            .unwrap_or_else(|| "false".to_string()),
                        praw,
                        assigns,
                    ));
                }
            }
            if let Some(nw) = impl_.get("new") {
                let praws = nw["params"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        format!(
                            "{}={}",
                            p["name"].as_str().unwrap(),
                            bs(p.get("raw").unwrap_or(&serde_json::Value::Null))
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let inits = nw["init"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| {
                        format!(
                            "{}={}",
                            e["field"].as_str().unwrap(),
                            e.get("expr").and_then(|x| x.as_str()).unwrap_or("<none>")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(";");
                nset.insert((mname.clone(), praws, inits));
            }
        }
        let spins: std::collections::BTreeSet<(String, String, String, String, String, String)> =
            tba_schema::teloxide_backend::passport::PASSPORT_SETTER_MISC_PINS
                .iter()
                .map(|(a, b, c, d, e, f)| {
                    (
                        a.to_string(),
                        b.to_string(),
                        c.to_string(),
                        d.to_string(),
                        e.to_string(),
                        f.to_string(),
                    )
                })
                .collect();
        assert_eq!(
            spins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_SETTER_MISC_PINS.len()
        );
        assert_eq!(spins, sset, "PASSPORT_SETTER_MISC_PINS mismatch");
        let npins: std::collections::BTreeSet<(String, String, String)> =
            tba_schema::teloxide_backend::passport::PASSPORT_NEW_MISC_PINS
                .iter()
                .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
                .collect();
        assert_eq!(
            npins.len(),
            tba_schema::teloxide_backend::passport::PASSPORT_NEW_MISC_PINS.len()
        );
        assert_eq!(npins, nset, "PASSPORT_NEW_MISC_PINS mismatch");
    }
    // input_media setter assign pins
    {
        let v = fix("teloxide-input-media-profile.json");
        let mut set: Set3 = Default::default();
        for (tname, t) in v["types"].as_object().unwrap() {
            if let Some(setters) = t.get("setters").and_then(|x| x.as_object()) {
                for (skey, sv) in setters {
                    let assigns = sv["assigns"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|a| {
                            format!(
                                "{}={}",
                                a["field"].as_str().unwrap(),
                                a["expr"].as_str().unwrap()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(";");
                    let ser = format!(
                        "{assigns};legacy={}|{}",
                        sv.get("assign_field")
                            .and_then(|x| x.as_str())
                            .unwrap_or(""),
                        sv.get("assign_expr").and_then(|x| x.as_str()).unwrap_or("")
                    );
                    set.insert((tname.clone(), skey.clone(), ser));
                }
            }
        }
        let pins: Set3 = tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_ASSIGN_PINS
            .iter()
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect();
        assert_eq!(
            pins.len(),
            tba_schema::teloxide_backend::input_media::INPUT_MEDIA_SETTER_ASSIGN_PINS.len()
        );
        assert_eq!(pins, set, "INPUT_MEDIA_SETTER_ASSIGN_PINS mismatch");
    }
}

#[test]
fn unsupported_objects_allowlist_is_exact_on_pinned_ir() {
    // The CLI teloxide lane allowlists exactly these 10
    // unsupported placeholder objects; assert the pinned contract's
    // unsupported set equals it (a stale/missing entry fails here,
    // not only present-but-unlisted names in the CLI).
    let ir_text = fixture_or_env("TBA_TELOXIDE_IR", "tests/fixtures/teloxide/bot_api_ir.json");
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let got: std::collections::BTreeSet<&str> = contract
        .unsupported_objects
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    let want: std::collections::BTreeSet<&str> = [
        "CommunityChatRemoved",
        "ForumTopicClosed",
        "ForumTopicReopened",
        "GeneralForumTopicHidden",
        "GeneralForumTopicUnhidden",
        "VideoChatStarted",
        "PaidMessagesWaived",
        "DisabledButton",
        "InputFile",
        "CallbackGame",
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want, "pinned unsupported-object set drifted");
}

fn fixture_or_env(var: &str, rel: &str) -> String {
    match std::env::var(var) {
        Ok(v) => fs::read_to_string(v).unwrap(),
        Err(_) => {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        }
    }
}

const ARCHIVED_CONTRACT_IR: &str = include_str!("fixtures/teloxide/bot_api_ir.json");

fn overlay_archived_contract_ir(text: String) -> String {
    mod reviewed {
        include!("support/reviewed_semantic_contract.rs");
    }
    // Only the archived source gets the expected evolution overlay. Do not
    // repair an arbitrary candidate supplied by CI or a mutation test.
    if text == ARCHIVED_CONTRACT_IR {
        reviewed::reviewed_semantic_contract(&text)
    } else {
        text
    }
}

fn reviewed_contract_ir() -> String {
    overlay_archived_contract_ir(fixture_or_env(
        "TBA_TELOXIDE_IR",
        "tests/fixtures/teloxide/bot_api_ir.json",
    ))
}

#[test]
fn semantic_overlay_is_limited_to_byte_exact_archived_input() {
    let source = ARCHIVED_CONTRACT_IR;
    assert_ne!(overlay_archived_contract_ir(source.to_owned()), source);
    // Different bytes are not silently replaced by the archived fixture,
    // even if the change is innocuous JSON whitespace.
    let other_source = format!("{source}\n");
    assert_eq!(
        overlay_archived_contract_ir(other_source.clone()),
        other_source
    );
}

#[test]
fn scoped_bool_defaults_have_distinct_strict_profiles() {
    use tba_schema::contract::{Contract, Ty, parse_teloxide_ir, resolve};
    use tba_schema::teloxide_backend::{build_schema, parse_profile};

    fn omit_default(contract: &mut Contract, method: &str, name: &str) {
        let field = contract
            .methods
            .iter_mut()
            .find(|m| m.name == method)
            .unwrap()
            .args
            .iter_mut()
            .find(|arg| arg.name == name)
            .unwrap();
        let Ty::Bool {
            const_value: None,
            default,
        } = &mut field.ty
        else {
            panic!("expected plain Boolean: {method}.{name}");
        };
        assert!(
            default.take().is_some(),
            "archived default absent: {method}.{name}"
        );
    }

    let text = overlay_archived_contract_ir(ARCHIVED_CONTRACT_IR.to_owned());
    let archived = || resolve(&parse_teloxide_ir(&text).unwrap()).unwrap();
    let mut profile =
        parse_profile(include_str!("fixtures/teloxide/schema_overrides.json")).unwrap();
    profile.strict_pins = true;
    assert!(build_schema(&archived(), &profile).is_ok());

    let cases = [
        ("sendPoll", "allows_revoting"),
        ("promoteChatMember", "can_restrict_members"),
    ];
    let mut current = archived();
    for (method, field) in cases {
        omit_default(&mut current, method, field);
    }
    assert!(
        build_schema(&current, &profile).is_err(),
        "historical mode stays exact"
    );
    profile.scoped_bool_defaults = true;
    assert!(build_schema(&current, &profile).is_ok());
    for (method, field) in cases {
        let mut one_retained = archived();
        let other = cases
            .into_iter()
            .find(|case| *case != (method, field))
            .unwrap();
        omit_default(&mut one_retained, other.0, other.1);
        let Err(error) = build_schema(&one_retained, &profile) else {
            panic!("retained default accepted: {method}.{field}");
        };
        assert!(error.contains(&format!("{method}.{field}")), "{error}");
    }
    omit_default(&mut current, "sendPoll", "is_anonymous");
    let Err(error) = build_schema(&current, &profile) else {
        panic!("lost universal default accepted");
    };
    assert!(error.contains("sendPoll.is_anonymous"), "{error}");
}

fn load_schema() -> (
    tba_schema::contract::Contract,
    tba_schema::teloxide_backend::Schema,
    Vec<String>,
) {
    let ir_text = reviewed_contract_ir();
    let overrides_text = fixture_or_env(
        "TBA_TELOXIDE_OVERRIDES",
        "tests/fixtures/teloxide/schema_overrides.json",
    );
    let doc = tba_schema::contract::parse_teloxide_ir(&ir_text).expect("teloxide IR adapts");
    let contract = tba_schema::contract::resolve(&doc).expect("adapted IR resolves");
    let mut profile = tba_schema::teloxide_backend::parse_profile(&overrides_text)
        .expect("overrides parse into typed profile");
    profile.strict_pins = true;
    let (schema, fallbacks) =
        tba_schema::teloxide_backend::get_schema(&contract, &profile).expect("schema builds");
    (contract, schema, fallbacks)
}

#[test]
fn provenance_manifest_hashes_match_fixtures() {
    use sha2::Digest;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let manifest_text = fs::read_to_string(root.join("teloxide/PROVENANCE.json"))
        .expect("provenance manifest exists");
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest_text).expect("manifest parses");
    assert_eq!(
        manifest["teloxide_commit"], "be8d14bd5940b0be26fac7a94b94c63302e82d8a",
        "manifest teloxide commit drifted from CI checkout pin"
    );
    assert_eq!(
        manifest["teloxide_commit_profiles_extracted_at"],
        "f64183183897a34fc5a7af8c29db7eac52f27b53",
        "extraction commit drifted"
    );
    // CI checkout ref must agree with the manifest commit.
    let ci = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/ci.yml"),
    )
    .expect("ci workflow readable");
    // Line-bound to the checkout `ref:` line (a SHA surviving only
    // in a comment does not count).
    assert!(
        ci.lines().any(|l| {
            l.trim().starts_with("ref:") && l.contains("be8d14bd5940b0be26fac7a94b94c63302e82d8a")
        }),
        "CI teloxide checkout ref: line drifted from PROVENANCE.json teloxide_commit"
    );
    // rustfmt pin fields must be present and name the pinned toolchain.
    let rustfmt_field = manifest["rustfmt"].as_str().expect("rustfmt field");
    assert!(
        rustfmt_field.contains("nightly-2026-04-01") || rustfmt_field.contains("2026-03-31"),
        "manifest rustfmt pin {rustfmt_field:?} is not the pinned nightly"
    );
    let toml_hash = manifest["rustfmt_toml_sha256"]
        .as_str()
        .expect("rustfmt_toml_sha256");
    assert_eq!(
        toml_hash, "ee2d1562dedc55a1840c1fa7c0aecc2eecc9fb94d7808a2e70f4584403aa5300",
        "rustfmt_toml_sha256 drifted from the pinned teloxide rustfmt.toml"
    );
    let files = manifest["files"].as_object().expect("files map");
    assert!(!files.is_empty());
    for (rel, expect_hex) in files {
        let bytes = fs::read(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let mut h = sha2::Sha256::new();
        h.update(&bytes);
        use std::fmt::Write as _;
        let mut got = String::with_capacity(64);
        for b in h.finalize() {
            let _ = write!(got, "{b:02x}");
        }
        assert_eq!(
            got,
            expect_hex.as_str().unwrap(),
            "provenance hash mismatch for {rel}"
        );
    }
    // Reverse completeness: every fixture file except the manifest
    // itself must be listed (an added unlisted fixture fails here).
    fn walk(
        dir: &Path,
        root: &Path,
        out: &mut Vec<String>,
        visited: &mut std::collections::HashSet<PathBuf>,
    ) {
        // Symlink-cycle guard (fail closed, never recurse forever).
        if let Ok(canon) = dir.canonicalize() {
            assert!(
                visited.insert(canon),
                "fixture walk: repeated directory {} (symlink cycle?)",
                dir.display()
            );
        }
        for entry in fs::read_dir(dir).expect("read fixtures dir") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out, visited);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .expect("under fixtures root")
                    .to_string_lossy()
                    .replace('\\', "/");
                // Only the manifest itself at its exact path is exempt.
                if rel != "teloxide/PROVENANCE.json" {
                    out.push(rel);
                }
            }
        }
    }
    let mut on_disk = Vec::new();
    let mut visited = std::collections::HashSet::new();
    walk(&root, &root, &mut on_disk, &mut visited);
    for rel in &on_disk {
        assert!(
            files.contains_key(rel),
            "fixture {rel} is not listed in PROVENANCE.json (unlisted fixture)"
        );
    }
    assert_eq!(
        on_disk.len(),
        files.len(),
        "fixture file count != manifest entries ({} vs {})",
        on_disk.len(),
        files.len()
    );
}

#[test]
fn teloxide_backend_schema_matches_teloxide_golden() {
    let (_contract, schema, fallbacks) = load_schema();
    let golden_text = fixture_or_env(
        "TBA_TELOXIDE_SCHEMA_GOLDEN",
        "tests/fixtures/teloxide/schema-golden.json",
    );
    let ours: serde_json::Value = serde_json::to_value(&schema).expect("schema serializes");
    let golden: serde_json::Value = serde_json::from_str(&golden_text).expect("golden parses");
    assert_eq!(ours, golden, "teloxide Schema mismatch vs teloxide golden");
    assert!(
        fallbacks.is_empty(),
        "no silent fallbacks expected on pinned inputs: {fallbacks:?}"
    );
}

fn nightly_rustfmt() -> Option<String> {
    let rustfmt = std::env::var("TBA_RUSTFMT").unwrap_or_else(|_| "rustfmt".to_string());
    let version = Command::new(&rustfmt)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let pinned = version.contains("nightly")
        && (rustfmt.contains("nightly-2026-04-01") || version.contains("2026-03-31"));
    if pinned {
        Some(rustfmt)
    } else if version.contains("nightly")
        && std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_none()
    {
        eprintln!("skipping (rustfmt is nightly but not the pinned 2026-04-01 build: {version})");
        None
    } else if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
        panic!("TBA_REQUIRE_PINNED_RUSTFMT set but rustfmt is not nightly: {version}");
    } else {
        eprintln!(
            "skipping (rustfmt is not nightly; set TBA_RUSTFMT to teloxide's pinned nightly rustfmt)"
        );
        None
    }
}

#[test]
fn teloxide_member_structs_match_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_OBJECT_PROFILE",
        "tests/fixtures/teloxide-object-profile.json",
    );
    let profile = tba_schema::teloxide_backend::objects::parse_object_profile(&profile_text)
        .expect("object profile parses");
    assert_eq!(
        profile.objects.len(),
        30,
        "object profile must cover exactly the 20 discriminator-omitted + 8 flatten-FileMeta + 2 plain types"
    );
    let (contract, _schema, _) = load_schema_for_objects();
    let contract = &contract;
    let mut diffs = Vec::new();
    for (name, entry) in &profile.objects {
        let generated = tba_schema::teloxide_backend::objects::generate_member_file(
            contract, &profile, name, &rustfmt, &toml,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        let expected_raw = fs::read_to_string(
            tree.join("crates/teloxide-core/src/types")
                .join(&entry.file),
        )
        .unwrap_or_else(|e| panic!("read {}: {e}", entry.file));
        // Some member files end with a handwritten #[cfg(test)]
        // module (e.g. Audio/Animation/PhotoSize); generated
        // production code is everything before the LAST marker.
        let mut expected_fmt = format!("{}\n", strip_cfg_test_modules(&expected_raw).trim_end());
        // Handwritten getter impls (private fields) are formatted
        // without the codegen fn_single_line policy upstream;
        // normalize those expected sides like the InputMedia test.
        if !entry.getters.is_empty() || !entry.private_fields.is_empty() {
            expected_fmt = tba_schema::teloxide_backend::reformat(expected_fmt, &rustfmt, &toml);
        }
        let ours_fmt = generated;
        if ours_fmt != expected_fmt {
            if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
                let _ = fs::write(format!("{path}-{name}.rs"), &ours_fmt);
                let _ = fs::write(format!("{path}-{name}.expected.rs"), &expected_fmt);
            }
            diffs.push(name.to_string());
        }
    }
    assert!(
        diffs.is_empty(),
        "member struct diffs vs teloxide tree: {diffs:?}"
    );
}

fn load_schema_for_objects() -> (
    tba_schema::contract::Contract,
    tba_schema::teloxide_backend::Schema,
    Vec<String>,
) {
    load_schema()
}

#[test]
fn teloxide_input_media_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_INPUT_MEDIA_PROFILE",
        "tests/fixtures/teloxide-input-media-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::input_media::parse_input_media_profile(&profile_text)
            .expect("input media profile parses");
    assert_eq!(
        profile.types.len(),
        10,
        "input media profile must cover exactly the 10 InputMedia* types"
    );
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::input_media::generate_input_media_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("input media generation");
    // teloxide's file ends with a handwritten #[cfg(test)] module;
    // generated production code is everything before the LAST such
    // marker (any earlier production #[cfg(test)] helper stays in
    // scope). The module itself is handwritten, not generated.
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/input_media.rs"))
            .expect("read teloxide input_media.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub enum InputMedia"),
        "input_media.rs truncation sanity: enum missing from expected side"
    );
    // Content parity, not raw byte parity: teloxide's file is
    // handwritten and formatted WITHOUT the codegen's
    // `fn_single_line=true` policy (see reformat()). Formatting the
    // expected side with the same policy checks tokens, item/field
    // order and inter-item blank lines; layout INSIDE function
    // bodies is normalised away by design.
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-input_media.rs"), &generated);
            let _ = fs::write(format!("{path}-input_media.expected.rs"), &expected);
        }
        panic!("input_media.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_passport_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_PASSPORT_PROFILE",
        "tests/fixtures/teloxide-passport-profile.json",
    );
    let profile = tba_schema::teloxide_backend::passport::parse_passport_profile(&profile_text)
        .expect("passport profile parses");
    assert_eq!(
        profile.members.len(),
        10,
        "passport profile must cover wrapper + 9 members"
    );
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::passport::generate_passport_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("passport generation");
    // Content parity (see the InputMedia test): the tree file is
    // handwritten; format the expected side with the codegen
    // policy after excluding the trailing #[cfg(test)] module.
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/passport_element_error.rs"))
            .expect("read teloxide passport_element_error.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct PassportElementError {"),
        "passport truncation sanity: wrapper missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-passport.rs"), &generated);
            let _ = fs::write(format!("{path}-passport.expected.rs"), &expected);
        }
        panic!("passport_element_error.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_poll_type_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_POLL_TYPE_PROFILE",
        "tests/fixtures/teloxide-poll-type-profile.json",
    );
    let profile = tba_schema::teloxide_backend::poll_type::parse_poll_type_profile(&profile_text)
        .expect("poll type profile parses");
    assert_eq!(profile.variants.len(), 3, "poll type must have 3 variants");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::poll_type::generate_poll_type_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("poll type generation");
    let expected_full = fs::read_to_string(
        tree.join("crates/teloxide-core/src/types/keyboard_button_poll_type.rs"),
    )
    .expect("read teloxide keyboard_button_poll_type.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub enum KeyboardButtonPollType"),
        "poll type truncation sanity: enum missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-poll_type.rs"), &generated);
            let _ = fs::write(format!("{path}-poll_type.expected.rs"), &expected);
        }
        panic!("keyboard_button_poll_type.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_file_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_FILE_PROFILE",
        "tests/fixtures/teloxide-file-profile.json",
    );
    let profile = tba_schema::teloxide_backend::file::parse_file_profile(&profile_text)
        .expect("file profile parses");
    assert_eq!(
        profile.deserialize_slots.len(),
        4,
        "visitor must have 4 slots"
    );
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::file::generate_file_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("file generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/file.rs"))
        .expect("read teloxide file.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct File {"),
        "file truncation sanity: File struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-file.rs"), &generated);
            let _ = fs::write(format!("{path}-file.expected.rs"), &expected);
        }
        panic!("file.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_message_id_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_MESSAGE_ID_PROFILE",
        "tests/fixtures/teloxide-message-id-profile.json",
    );
    let profile = tba_schema::teloxide_backend::message_id::parse_message_id_profile(&profile_text)
        .expect("message id profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::message_id::generate_message_id_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("message id generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/message_id.rs"))
            .expect("read teloxide message_id.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct MessageId(pub i32);"),
        "message_id truncation sanity: newtype missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-message_id.rs"), &generated);
            let _ = fs::write(format!("{path}-message_id.expected.rs"), &expected);
        }
        panic!("message_id.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_current_poll_split_matches_exact_checkout() {
    let Some(tree) = std::env::var_os("TBA_TELOXIDE_CURRENT_POLL_TREE") else {
        return;
    };
    let rustfmt = nightly_rustfmt().expect("pinned rustfmt required for current Poll parity");
    let tree = PathBuf::from(tree);
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(&tree)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .expect("check Teloxide checkout cleanliness");
    assert!(status.status.success() && status.stdout.is_empty());
    let head = std::process::Command::new("git")
        .arg("-C")
        .arg(&tree)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("check Teloxide checkout commit");
    assert!(head.status.success());
    assert_eq!(
        String::from_utf8_lossy(&head.stdout).trim(),
        "6ad132f3bdd05d926be0290bab08bd83ae2f900c"
    );

    use tba_schema::teloxide_backend::{poll, poll_type_enum};

    let src = tree.join("crates/teloxide-core/src");
    let toml = tree.join("rustfmt.toml");
    let expected_poll = fs::read_to_string(src.join("types/poll.rs")).unwrap();
    let expected_type = fs::read_to_string(src.join("types/poll_type.rs")).unwrap();
    let doc = tba_schema::contract::parse_teloxide_ir(
        &fs::read_to_string(src.join("codegen/bot_api_ir.json")).unwrap(),
    )
    .unwrap();
    let contract = tba_schema::contract::resolve(&doc).unwrap();
    let existing = std::collections::BTreeMap::from([
        ("types/poll.rs".into(), expected_poll.clone()),
        ("types/poll_type.rs".into(), expected_type.clone()),
    ]);
    let mode = poll::poll_wire_mode(&existing).unwrap();
    assert_eq!(mode, poll::PollWireMode::SeparateReported);
    let profile =
        poll::parse_poll_profile(include_str!("fixtures/teloxide-poll-profile.json")).unwrap();
    let enum_profile = poll_type_enum::parse_poll_type_enum_profile(include_str!(
        "fixtures/teloxide-poll-type-enum-profile.json"
    ))
    .unwrap();

    let generated_poll =
        poll::generate_poll_file_for_mode(&contract, &profile, mode, &rustfmt, &toml).unwrap();
    // The full-tree writer appends test items from the checkout after
    // generation. Check production bytes without normalizing away diffs.
    let expected_poll = format!("{}\n", strip_cfg_test_modules(&expected_poll).trim_end());
    assert_eq!(generated_poll, expected_poll);
    let generated_type = poll_type_enum::generate_poll_type_enum_file_for_mode(
        &contract,
        &enum_profile,
        mode,
        &rustfmt,
        &toml,
    )
    .unwrap();
    assert_eq!(generated_type, expected_type);

    // Check the outgoing artifact independently of the two inbound files.
    let mut methods_profile = tba_schema::teloxide_backend::parse_profile(
        &fs::read_to_string(src.join("codegen/schema_overrides.json")).unwrap(),
    )
    .unwrap();
    methods_profile.strict_pins = true;
    let (schema, fallbacks) =
        tba_schema::teloxide_backend::get_schema(&contract, &methods_profile).unwrap();
    assert!(fallbacks.is_empty());
    let send_poll =
        tba_schema::teloxide_backend::payloads::generate_payload_files(&schema, &rustfmt, &toml)
            .into_iter()
            .find_map(|(name, contents)| (name == "send_poll.rs").then_some(contents))
            .expect("generated SendPoll");
    assert!(send_poll.contains("pub type_: PollType"));
    assert!(!send_poll.contains("ReportedPollType"));
    assert_eq!(
        send_poll,
        fs::read_to_string(src.join("payloads/send_poll.rs")).unwrap()
    );
}

#[test]
fn teloxide_poll_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_POLL_PROFILE",
        "tests/fixtures/teloxide-poll-profile.json",
    );
    let profile = tba_schema::teloxide_backend::poll::parse_poll_profile(&profile_text)
        .expect("poll profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::poll::generate_poll_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("poll generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/poll.rs"))
        .expect("read teloxide poll.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct Poll {"),
        "poll truncation sanity: Poll struct missing from expected side"
    );
    // Content parity: the tree file is handwritten (import grouping
    // and fn layout differ from codegen policy).
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-poll.rs"), &generated);
            let _ = fs::write(format!("{path}-poll.expected.rs"), &expected);
        }
        panic!("poll.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_unique_gift_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_UNIQUE_GIFT_PROFILE",
        "tests/fixtures/teloxide-unique-gift-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::unique_gift::parse_unique_gift_profile(&profile_text)
            .expect("unique gift profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::unique_gift::generate_unique_gift_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("unique gift generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/unique_gift_info.rs"))
            .expect("read teloxide unique_gift_info.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct UniqueGiftInfo {"),
        "unique gift truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-unique_gift.rs"), &generated);
            let _ = fs::write(format!("{path}-unique_gift.expected.rs"), &expected);
        }
        panic!("unique_gift_info.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_input_poll_option_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_INPUT_POLL_OPTION_PROFILE",
        "tests/fixtures/teloxide-input-poll-option-profile.json",
    );
    let profile = tba_schema::teloxide_backend::input_poll_option::parse_input_poll_option_profile(
        &profile_text,
    )
    .expect("input poll option profile parses");
    let (contract, _schema, _) = load_schema();
    let generated =
        tba_schema::teloxide_backend::input_poll_option::generate_input_poll_option_file(
            &contract, &profile, &rustfmt, &toml,
        )
        .expect("input poll option generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/input_poll_option.rs"))
            .expect("read teloxide input_poll_option.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct InputPollOption {"),
        "input poll option truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-input_poll_option.rs"), &generated);
            let _ = fs::write(format!("{path}-input_poll_option.expected.rs"), &expected);
        }
        panic!("input_poll_option.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_inaccessible_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_INACCESSIBLE_PROFILE",
        "tests/fixtures/teloxide-inaccessible-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::inaccessible::parse_inaccessible_profile(&profile_text)
            .expect("inaccessible profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::inaccessible::generate_inaccessible_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("inaccessible generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/inaccessible_message.rs"))
            .expect("read teloxide inaccessible_message.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct InaccessibleMessage {"),
        "inaccessible truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-inaccessible.rs"), &generated);
            let _ = fs::write(format!("{path}-inaccessible.expected.rs"), &expected);
        }
        panic!("inaccessible_message.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn current_inaccessible_layout_requires_the_wire_zero_contract() {
    use tba_schema::contract::{ObjectKind, Ty};
    use tba_schema::teloxide_backend::inaccessible::{
        generate_inaccessible_file_for_layout, parse_inaccessible_profile,
    };

    let mut profile =
        parse_inaccessible_profile(include_str!("fixtures/teloxide-inaccessible-profile.json"))
            .expect("inaccessible profile");
    assert!(profile.current_direct_date_decode.is_none());
    profile.current_direct_date_decode = Some(
        tba_schema::teloxide_backend::inaccessible::DirectDateDecode::AllowMissingValidateZero,
    );
    for (required, default, literals) in [
        (false, None, vec![0]),
        (true, Some(0), vec![0]),
        (true, None, vec![0, 1]),
        (true, None, vec![]),
    ] {
        let (mut contract, _, _) = load_schema();
        let kind = &mut contract
            .objects
            .iter_mut()
            .find(|obj| obj.name == "InaccessibleMessage")
            .expect("contract object")
            .kind;
        let ObjectKind::Struct(fields) = kind else {
            panic!("expected fields")
        };
        let date = fields
            .iter_mut()
            .find(|field| field.name == "date")
            .unwrap();
        date.required = required;
        date.ty = Ty::Int {
            default,
            literals,
            min: None,
            max: None,
        };
        let error = generate_inaccessible_file_for_layout(
            &contract,
            &profile,
            "unreachable-rustfmt",
            std::path::Path::new("unreachable-rustfmt.toml"),
            true,
        )
        .expect_err("wrong documented shape must fail before formatting");
        assert!(error.contains("InaccessibleMessage.date"), "{error}");
    }
}

#[test]
fn teloxide_poll_answer_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_POLL_ANSWER_PROFILE",
        "tests/fixtures/teloxide-poll-answer-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::poll_answer::parse_poll_answer_profile(&profile_text)
            .expect("poll answer profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::poll_answer::generate_poll_answer_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("poll answer generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/poll_answer.rs"))
            .expect("read teloxide poll_answer.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct PollAnswer {"),
        "poll answer truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-poll_answer.rs"), &generated);
            let _ = fs::write(format!("{path}-poll_answer.expected.rs"), &expected);
        }
        panic!("poll_answer.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_reaction_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_REACTION_PROFILE",
        "tests/fixtures/teloxide-reaction-profile.json",
    );
    let profile = tba_schema::teloxide_backend::reaction::parse_reaction_profile(&profile_text)
        .expect("reaction profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::reaction::generate_reaction_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("reaction generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/message_reaction_updated.rs"))
            .expect("read teloxide message_reaction_updated.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct MessageReactionUpdated {"),
        "reaction truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-reaction.rs"), &generated);
            let _ = fs::write(format!("{path}-reaction.expected.rs"), &expected);
        }
        panic!("message_reaction_updated.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_poll_type_enum_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_POLL_TYPE_ENUM_PROFILE",
        "tests/fixtures/teloxide-poll-type-enum-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::poll_type_enum::parse_poll_type_enum_profile(&profile_text)
            .expect("poll type enum profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::poll_type_enum::generate_poll_type_enum_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("poll type enum generation");
    let expected = fs::read_to_string(tree.join("crates/teloxide-core/src/types/poll_type.rs"))
        .expect("read teloxide poll_type.rs");
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-poll_type_enum.rs"), &generated);
            let _ = fs::write(format!("{path}-poll_type_enum.expected.rs"), &expected);
        }
        panic!("poll_type.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_rich_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_RICH_PROFILE",
        "tests/fixtures/teloxide-rich-profile.json",
    );
    let profile = tba_schema::teloxide_backend::rich::parse_rich_profile(&profile_text)
        .expect("rich profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::rich::generate_rich_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("rich generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/rich_message.rs"))
            .expect("read teloxide rich_message.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct RichMessage {"),
        "rich truncation sanity: RichMessage missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-rich.rs"), &generated);
            let _ = fs::write(format!("{path}-rich.expected.rs"), &expected);
        }
        panic!("rich_message.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_response_params_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_RESPONSE_PARAMS_PROFILE",
        "tests/fixtures/teloxide-response-params-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::response_params::parse_response_params_profile(&profile_text)
            .expect("response params profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::response_params::generate_response_params_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("response params generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/response_parameters.rs"))
            .expect("read teloxide response_parameters.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub enum ResponseParameters {"),
        "response params truncation sanity: enum missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-response_params.rs"), &generated);
            let _ = fs::write(format!("{path}-response_params.expected.rs"), &expected);
        }
        panic!("response_parameters.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_iq_button_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_IQ_BUTTON_PROFILE",
        "tests/fixtures/teloxide-iq-button-profile.json",
    );
    let profile = tba_schema::teloxide_backend::iq_button::parse_iq_button_profile(&profile_text)
        .expect("iq button profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::iq_button::generate_iq_button_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("iq button generation");
    let expected_full = fs::read_to_string(
        tree.join("crates/teloxide-core/src/types/inline_query_results_button.rs"),
    )
    .expect("read teloxide inline_query_results_button.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct InlineQueryResultsButton {"),
        "iq button truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-iq_button.rs"), &generated);
            let _ = fs::write(format!("{path}-iq_button.expected.rs"), &expected);
        }
        panic!("inline_query_results_button.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_bot_full_info_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_BOT_FULL_INFO_PROFILE",
        "tests/fixtures/teloxide-bot-full-info-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::bot_full_info::parse_bot_full_info_profile(&profile_text)
            .expect("bot full info profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::bot_full_info::generate_bot_full_info_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("bot full info generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/bot_full_info.rs"))
            .expect("read teloxide bot_full_info.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct BotFullInfo {"),
        "bot full info truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-bot_full_info.rs"), &generated);
            let _ = fs::write(format!("{path}-bot_full_info.expected.rs"), &expected);
        }
        panic!("bot_full_info.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_sticker_set_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_STICKER_SET_PROFILE",
        "tests/fixtures/teloxide-sticker-set-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::sticker_set::parse_sticker_set_profile(&profile_text)
            .expect("sticker set profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::sticker_set::generate_sticker_set_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("sticker set generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/sticker_set.rs"))
            .expect("read teloxide sticker_set.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct StickerSet {"),
        "sticker set truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-sticker_set.rs"), &generated);
            let _ = fs::write(format!("{path}-sticker_set.expected.rs"), &expected);
        }
        panic!("sticker_set.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_chat_permissions_match_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_CHAT_PERMISSIONS_PROFILE",
        "tests/fixtures/teloxide-chat-permissions-profile.json",
    );
    let profile = tba_schema::teloxide_backend::chat_permissions::parse_chat_permissions_profile(
        &profile_text,
    )
    .expect("chat permissions profile parses");
    let (contract, _schema, _) = load_schema();
    let generated =
        tba_schema::teloxide_backend::chat_permissions::generate_chat_permissions_files(
            &contract, &profile, &rustfmt, &toml,
        )
        .expect("chat permissions generation");
    let mut diffs = Vec::new();
    for (name, contents) in &generated {
        let expected_full =
            fs::read_to_string(tree.join("crates/teloxide-core/src/types").join(name))
                .unwrap_or_else(|e| panic!("read {name}: {e}"));
        let expected = strip_cfg_test_modules(&expected_full);
        let expected =
            tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
        if contents != &expected {
            if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
                let _ = fs::write(format!("{path}-{name}"), contents);
                let _ = fs::write(format!("{path}-{name}.expected.rs"), &expected);
            }
            diffs.push(name.to_string());
        }
    }
    assert!(
        diffs.is_empty(),
        "chat_permissions diffs vs teloxide tree: {diffs:?}"
    );
}

#[test]
fn teloxide_ik_button_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_IK_BUTTON_PROFILE",
        "tests/fixtures/teloxide-ik-button-profile.json",
    );
    let profile = tba_schema::teloxide_backend::ik_button::parse_ik_button_profile(&profile_text)
        .expect("ik button profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::ik_button::generate_ik_button_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("ik button generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/inline_keyboard_button.rs"))
            .expect("read teloxide inline_keyboard_button.rs");
    let expected = strip_cfg_test_modules(&expected_full);
    assert!(
        expected.contains("pub struct InlineKeyboardButton {"),
        "ik button truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-ik_button.rs"), &generated);
            let _ = fs::write(format!("{path}-ik_button.expected.rs"), &expected);
        }
        panic!("inline_keyboard_button.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_keyboard_button_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_KEYBOARD_BUTTON_PROFILE",
        "tests/fixtures/teloxide-keyboard-button-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::keyboard_button::parse_keyboard_button_profile(&profile_text)
            .expect("keyboard button profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::keyboard_button::generate_keyboard_button_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("keyboard button generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/keyboard_button.rs"))
            .expect("read teloxide keyboard_button.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct KeyboardButton {"),
        "keyboard button truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-keyboard_button.rs"), &generated);
            let _ = fs::write(format!("{path}-keyboard_button.expected.rs"), &expected);
        }
        panic!("keyboard_button.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_encrypted_passport_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_ENCRYPTED_PASSPORT_PROFILE",
        "tests/fixtures/teloxide-encrypted-passport-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::encrypted_passport::parse_encrypted_passport_profile(
            &profile_text,
        )
        .expect("encrypted passport profile parses");
    let (contract, _schema, _) = load_schema();
    let generated =
        tba_schema::teloxide_backend::encrypted_passport::generate_encrypted_passport_file(
            &contract, &profile, &rustfmt, &toml,
        )
        .expect("encrypted passport generation");
    let expected_full = fs::read_to_string(
        tree.join("crates/teloxide-core/src/types/encrypted_passport_element.rs"),
    )
    .expect("read teloxide encrypted_passport_element.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct EncryptedPassportElement {"),
        "encrypted passport truncation sanity: wrapper missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-encrypted_passport.rs"), &generated);
            let _ = fs::write(format!("{path}-encrypted_passport.expected.rs"), &expected);
        }
        panic!("encrypted_passport_element.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_transaction_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_TRANSACTION_PROFILE",
        "tests/fixtures/teloxide-transaction-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::transaction::parse_transaction_profile(&profile_text)
            .expect("transaction profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::transaction::generate_transaction_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("transaction generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/transaction_partner.rs"))
            .expect("read teloxide transaction_partner.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub enum TransactionPartner {"),
        "transaction truncation sanity: enum missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-transaction.rs"), &generated);
            let _ = fs::write(format!("{path}-transaction.expected.rs"), &expected);
        }
        panic!("transaction_partner.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_sticker_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_STICKER_PROFILE",
        "tests/fixtures/teloxide-sticker-profile.json",
    );
    let profile = tba_schema::teloxide_backend::sticker::parse_sticker_profile(&profile_text)
        .expect("sticker profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::sticker::generate_sticker_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("sticker generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/sticker.rs"))
        .expect("read teloxide sticker.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct Sticker {"),
        "sticker truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-sticker.rs"), &generated);
            let _ = fs::write(format!("{path}-sticker.expected.rs"), &expected);
        }
        panic!("sticker.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_external_reply_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_EXTERNAL_REPLY_PROFILE",
        "tests/fixtures/teloxide-external-reply-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::external_reply::parse_external_reply_profile(&profile_text)
            .expect("external reply profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::external_reply::generate_external_reply_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("external reply generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/external_reply_info.rs"))
            .expect("read teloxide external_reply_info.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct ExternalReplyInfo {"),
        "external reply truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-external_reply.rs"), &generated);
            let _ = fs::write(format!("{path}-external_reply.expected.rs"), &expected);
        }
        panic!("external_reply_info.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_input_rich_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_INPUT_RICH_PROFILE",
        "tests/fixtures/teloxide-input-rich-profile.json",
    );
    let profile = tba_schema::teloxide_backend::input_rich::parse_input_rich_profile(&profile_text)
        .expect("input rich profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::input_rich::generate_input_rich_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("input rich generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/input_rich_message.rs"))
            .expect("read teloxide input_rich_message.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct InputRichMessage {"),
        "input rich truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-input_rich.rs"), &generated);
            let _ = fs::write(format!("{path}-input_rich.expected.rs"), &expected);
        }
        panic!("input_rich_message.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_chat_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_CHAT_PROFILE",
        "tests/fixtures/teloxide-chat-profile.json",
    );
    let profile = tba_schema::teloxide_backend::chat::parse_chat_profile(&profile_text)
        .expect("chat profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::chat::generate_chat_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("chat generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/chat.rs"))
        .expect("read teloxide chat.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct Chat {"),
        "chat truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-chat.rs"), &generated);
            let _ = fs::write(format!("{path}-chat.expected.rs"), &expected);
        }
        panic!("chat.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_chat_full_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_CHAT_FULL_PROFILE",
        "tests/fixtures/teloxide-chat-full-profile.json",
    );
    let profile = tba_schema::teloxide_backend::chat_full::parse_chat_full_profile(&profile_text)
        .expect("chat full profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::chat_full::generate_chat_full_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("chat full generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/chat_full_info.rs"))
            .expect("read teloxide chat_full_info.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct ChatFullInfo {"),
        "chat full truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-chat_full.rs"), &generated);
            let _ = fs::write(format!("{path}-chat_full.expected.rs"), &expected);
        }
        panic!("chat_full_info.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_chat_member_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_CHAT_MEMBER_PROFILE",
        "tests/fixtures/teloxide-chat-member-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::chat_member::parse_chat_member_profile(&profile_text)
            .expect("chat member profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::chat_member::generate_chat_member_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("chat member generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/chat_member.rs"))
            .expect("read teloxide chat_member.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct ChatMember {"),
        "chat member truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-chat_member.rs"), &generated);
            let _ = fs::write(format!("{path}-chat_member.expected.rs"), &expected);
        }
        panic!("chat_member.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_message_entity_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_MESSAGE_ENTITY_PROFILE",
        "tests/fixtures/teloxide-message-entity-profile.json",
    );
    let profile =
        tba_schema::teloxide_backend::message_entity::parse_message_entity_profile(&profile_text)
            .expect("message entity profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::message_entity::generate_message_entity_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("message entity generation");
    let expected_full =
        fs::read_to_string(tree.join("crates/teloxide-core/src/types/message_entity.rs"))
            .expect("read teloxide message_entity.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct MessageEntity {"),
        "message entity truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-message_entity.rs"), &generated);
            let _ = fs::write(format!("{path}-message_entity.expected.rs"), &expected);
        }
        panic!("message_entity.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_message_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_MESSAGE_PROFILE",
        "tests/fixtures/teloxide-message-profile.json",
    );
    let profile = tba_schema::teloxide_backend::message::parse_message_profile(&profile_text)
        .expect("message profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::message::generate_message_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("message generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/message.rs"))
        .expect("read teloxide message.rs");
    // message.rs has production items AFTER the #[cfg(test)] module;
    // strip_cfg_test_modules removes only the test module blocks.
    let expected = strip_cfg_test_modules(&expected_full);
    assert!(
        expected.contains("pub struct Message {"),
        "message truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-message.rs"), &generated);
            let _ = fs::write(format!("{path}-message.expected.rs"), &expected);
        }
        panic!("message.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_update_matches_tree() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let Some(tree) = std::env::var("TBA_TELOXIDE_TREE").ok() else {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_TELOXIDE_TREE is required in this environment");
        }
        eprintln!("skipping (TBA_TELOXIDE_TREE unset)");
        return;
    };
    let tree = PathBuf::from(tree);
    let toml = tree.join("rustfmt.toml");
    let profile_text = fixture_or_env(
        "TBA_TELOXIDE_UPDATE_PROFILE",
        "tests/fixtures/teloxide-update-profile.json",
    );
    let profile = tba_schema::teloxide_backend::update::parse_update_profile(&profile_text)
        .expect("update profile parses");
    let (contract, _schema, _) = load_schema();
    let generated = tba_schema::teloxide_backend::update::generate_update_file(
        &contract, &profile, &rustfmt, &toml,
    )
    .expect("update generation");
    let expected_full = fs::read_to_string(tree.join("crates/teloxide-core/src/types/update.rs"))
        .expect("read teloxide update.rs");
    let expected = format!(
        "{}
",
        strip_cfg_test_modules(&expected_full).trim_end()
    );
    assert!(
        expected.contains("pub struct Update {"),
        "update truncation sanity: struct missing from expected side"
    );
    let expected = tba_schema::teloxide_backend::reformat(expected.to_string(), &rustfmt, &toml);
    if generated != expected {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(format!("{path}-update.rs"), &generated);
            let _ = fs::write(format!("{path}-update.expected.rs"), &expected);
        }
        panic!("update.rs diff vs teloxide tree (see TBA_DUMP_OURS)");
    }
}

#[test]
fn teloxide_generated_files_match_tree() {
    let tree_env = std::env::var("TBA_TELOXIDE_TREE").ok();
    let rustfmt = std::env::var("TBA_RUSTFMT").unwrap_or_else(|_| "rustfmt".to_string());
    let version = Command::new(&rustfmt)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if !version.contains("nightly") {
        if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
            panic!("TBA_REQUIRE_PINNED_RUSTFMT set but rustfmt is not nightly: {version}");
        }
        eprintln!(
            "skipping generated-files parity (rustfmt is not nightly; set TBA_RUSTFMT to teloxide's pinned nightly rustfmt)"
        );
        return;
    }
    let tree: PathBuf = match tree_env {
        Some(t) => PathBuf::from(t),
        None => {
            // Fall back to the fixture IR's sibling tree layout is not
            // available in-repo; the tree checkout is required for
            // expected generated files.
            if std::env::var_os("TBA_REQUIRE_PINNED_RUSTFMT").is_some() {
                panic!("TBA_TELOXIDE_TREE is required in this environment");
            }
            eprintln!("skipping generated-files parity (TBA_TELOXIDE_TREE unset)");
            return;
        }
    };
    let toml = tree.join("rustfmt.toml");
    let (_contract, schema, _) = load_schema();

    let mut diffs = Vec::new();
    let expected_setters =
        fs::read_to_string(tree.join("crates/teloxide-core/src/payloads/setters.rs")).unwrap();
    let ours = tba_schema::teloxide_backend::generate_setters_contents(&schema, &rustfmt, &toml);
    if ours != expected_setters {
        diffs.push("src/payloads/setters.rs".to_string());
    }
    let existing_mods =
        fs::read_to_string(tree.join("crates/teloxide-core/src/payloads.rs")).unwrap();
    let ours_mods = tba_schema::teloxide_backend::generate_payload_mods_contents(
        &schema,
        &existing_mods,
        &rustfmt,
        &toml,
    );
    if ours_mods != existing_mods {
        diffs.push("src/payloads.rs".to_string());
    }
    let payload_files =
        tba_schema::teloxide_backend::payloads::generate_payload_files(&schema, &rustfmt, &toml);
    assert_eq!(
        payload_files.len(),
        205,
        "generated payload file count drifted (272-artifact arithmetic: 205 payloads + 5 fixed + 62 types)"
    );
    for (name, contents) in payload_files {
        let expected =
            fs::read_to_string(tree.join("crates/teloxide-core/src/payloads").join(&name))
                .unwrap_or_default();
        if contents != expected {
            diffs.push(format!("src/payloads/{name}"));
        }
    }
    let existing_requester =
        fs::read_to_string(tree.join("crates/teloxide-core/src/requests/requester.rs")).unwrap();
    let ours_requester =
        tba_schema::teloxide_backend::requester::generate_requester_methods_contents(
            &schema,
            &existing_requester,
            &rustfmt,
            Path::new(&toml),
        );
    if ours_requester != existing_requester {
        diffs.push("src/requests/requester.rs".to_string());
    }
    let existing_macros =
        fs::read_to_string(tree.join("crates/teloxide-core/src/local_macros.rs")).unwrap();
    let ours_forward = tba_schema::teloxide_backend::requester::generate_requester_forward_contents(
        &schema,
        &existing_macros,
        &rustfmt,
        Path::new(&toml),
    );
    if ours_forward != existing_macros {
        diffs.push("src/local_macros.rs".to_string());
    }
    let expected_types_check = fs::read_to_string(
        tree.join("crates/teloxide-core/src/codegen/schema_check/rust_types_check_tests.rs"),
    )
    .unwrap_or_default();
    let (contract, _, _) = load_schema();
    let ours_types_check = tba_schema::teloxide_backend::types_check::generate_types_check_contents(
        &contract, &rustfmt, &toml,
    );
    if ours_types_check != expected_types_check {
        if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
            let _ = fs::write(&path, &ours_types_check);
        }
        diffs.push("src/codegen/schema_check/rust_types_check_tests.rs".to_string());
    }
    assert!(
        diffs.is_empty(),
        "generated file diffs vs teloxide tree: {diffs:?}"
    );
}

#[test]
fn current_passport_generation_keeps_tagged_elements_and_error_domain() {
    let Some(rustfmt) = nightly_rustfmt() else {
        return;
    };
    let tree = std::env::var_os("TBA_TELOXIDE_CURRENT_TREE").map(PathBuf::from);
    let Some(format_tree) = tree
        .clone()
        .or_else(|| std::env::var_os("TBA_TELOXIDE_TREE").map(PathBuf::from))
    else {
        eprintln!("skipping (no Teloxide checkout for its formatter config)");
        return;
    };
    let toml = format_tree.join("rustfmt.toml");
    let (contract, _, _) = load_schema();
    use tba_schema::teloxide_backend::{encrypted_passport, passport, reformat};
    let ep_profile = encrypted_passport::parse_encrypted_passport_profile(include_str!(
        "fixtures/teloxide-encrypted-passport-profile.json"
    ))
    .unwrap();
    let err_profile =
        passport::parse_passport_profile(include_str!("fixtures/teloxide-passport-profile.json"))
            .unwrap();
    let ep = encrypted_passport::generate_encrypted_passport_current_file(
        &contract,
        &ep_profile,
        &rustfmt,
        &toml,
    )
    .unwrap();
    let err =
        passport::generate_passport_current_file(&contract, &err_profile, &rustfmt, &toml).unwrap();
    assert!(ep.contains("#[serde(tag = \"type\", rename_all = \"snake_case\")]"));
    assert!(ep.contains("TemporaryRegistration(EncryptedPassportElementTemporaryRegistration)"));
    assert!(ep.contains("pub const fn element_type(&self) -> PassportElementType"));
    assert_eq!(ep.matches("pub selfie: Option<PassportFile>").count(), 4);
    assert!(!ep.contains("pub selfie: PassportFile"));
    assert!(err.contains("pub use super::encrypted_passport_element::PassportElementType as PassportElementErrorUnspecifiedType;"));
    assert!(!err.contains("pub enum PassportElementErrorUnspecifiedType"));
    if let Some(tree) = tree {
        for (filename, actual) in [
            ("encrypted_passport_element.rs", ep),
            ("passport_element_error.rs", err),
        ] {
            let full =
                fs::read_to_string(tree.join("crates/teloxide-core/src/types").join(filename))
                    .unwrap();
            let expected = reformat(
                format!("{}\n", strip_cfg_test_modules(&full).trim_end()),
                &rustfmt,
                &toml,
            );
            if actual != expected {
                if let Ok(path) = std::env::var("TBA_DUMP_OURS") {
                    fs::write(format!("{path}-{filename}"), &actual).unwrap();
                    fs::write(format!("{path}-{filename}.expected"), &expected).unwrap();
                }
                panic!("{filename}: corrected Passport source differs from the current checkout");
            }
        }
    }
}
