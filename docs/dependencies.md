# Reuse-first dependency inventory

Exact direct experiment pins are in Cargo.toml and differential/requirements.txt. Everything else in inventory/dependencies.toml is a candidate, not an installed or validated dependency. Do not add all candidates to Cargo.toml. No duplicate runtime engines unless justified; independent oracles generally test-time subprocesses. For each P0 choice record source/version/SHA, transitive graph and licenses, supported domain, real examples, known bugs, measured savings, MSRV, TCB, maintenance and replacement plan. Prefer minimal glue. Need for exact numeric semantics is not solved merely by enabling serde_json arbitrary_precision; downstream algorithms may still round. Avoid RFC 8785 for unbounded mathematical integers without an explicit alternate representation.

| Layer | Reuse candidates | Independent comparison / restriction |
|---|---|---|
| Docs | ark0f/tg-bot-api; teloxide/tba-parser; GramIO schema-parser | Verify source lineage and compare against pinned original docs; GramIO past lineage may share bugs |
| HTML/Markdown | scraper/html5ever; comrak; markdown-rs | Compare comparable AST/semantic subset; raw source locations and prose remain evidence |
| C++ | Clang JSON + clang-ast; cpp_ls; tree-sitter-cpp; ast-grep | Clang/libclang is one engine, not two; tree-sitter syntax is not type resolution; compare only overlapping domain |
| OpenAPI | openapiv3; oas3; oas | Only same dialect; use independent Python openapi-spec-validator or Go kin-openapi as appropriate; validation != import |
| JSON Schema | Rust jsonschema; Python jsonschema; fastjsonschema; AJV candidate | Draft 7 first synthetic corpus, dialect/config agreement; different Python engines share Python JSON and types |
| Schema comparison | json-schema-diff; oasdiff; IBM jsonsubschema | Different operations: change classification vs set inclusion; compare only proven overlapping claims; search counterexamples with validators |
| SDK conversion | ron; serde_with; syn; quote; prettyplease; typify; progenitor; schemars | Existing SDK parser/generator + independent fixtures; roundtrip alone hides symmetric bugs |
| Tests/network | proptest; insta; httpmock; reqwest; testcontainers; governor; Schemathesis; cargo-fuzz; cargo-mutants | Only authorized local sandbox for generated requests; no live secrets |
| Utilities | clap; serde; serde_json; thiserror; miette; sha2; gix; toml; petgraph | SHA-256 compare sha2 vs OpenSSL/coreutils after pin audit; avoid custom hash/CLI/serialization |
| Formal | Lean; Aeneas/Charon; hax; rust-core-models; mathlib; Batteries | Verify independence of extraction, supported constructs and pinned source; no assumed equivalence of hax/Aeneas |
| Supply chain | cargo-deny; cargo-about; cargo-nextest; cargo-semver-checks | Review output, do not claim installed or checked until executed |

References: https://docs.rs/crate/jsonschema/0.33.0 ; https://docs.rs/crate/jsonschema/0.33.0/features ; https://python-jsonschema.readthedocs.io/en/stable/validate/ ; https://pypi.org/project/fastjsonschema/2.21.2/ ; https://docs.rs/serde_json/latest/serde_json/value/struct.Number.html . Remaining links in machine-readable inventory are candidates from prior research and require P0 revalidation.

## Lock and license state

Rust direct pins only; no Cargo.lock because no Cargo executable here. `scripts/provision.sh` resolves once if missing, fetches locked, and creates a test-only Python venv. Commit the real Cargo.lock after audit; initial CI resolution is research, not a release gate establishing reproducibility. Python package versions include observed transitives but not wheel hashes/platform lock; obtain hashed lock/wheelhouse during P0. All candidate licenses, features and transitives need audit; GPL-facing code remains outside default MIT workspace. No third-party code or wheels vendored. No dependency was chosen as a normative oracle.
