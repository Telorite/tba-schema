# IR-driven code generation (experimental)

Status: first backend slice. The generator consumes the resolved contract
derived from `research/p0/cpp/documented-ir.json` (Bot API 10.5.0) and emits
an experimental serde types/payloads crate. It is **not** a replacement for
the Teloxide fork's production codegen, and no generated code is committed
as production code yet.

## Pipeline

```text
documented-ir.json (evidence IR, HTML-derived)
  -> contract::resolve      (validation: duplicates, dangling refs)
  -> resolved Contract      (target-neutral: Ty/Field/ObjectDef/MethodDef)
  -> codegen::emit          (structured RsType lowering, cycle-aware boxing,
                             auxiliary enums for string-literal sets and
                             or-types, recursive-reference detection)
  -> backend emission       (lib.rs + report.json, deterministic)
```

The kernel (`contract` + lowering) does not depend on HTML, C++, TDLib or
Teloxide. The first backend is Teloxide-flavoured (serde types and method
payload structs named after the API operations), modeled on the fork's
existing `codegen` module boundaries (schema -> lowering -> emission,
rustfmt-style formatting) without importing fork code.

Run it:

```sh
cargo build --locked --offline --bin tba-codegen
target/debug/tba-codegen --input research/p0/cpp/documented-ir.json --out target/codegen-out
```

Exit 2 means contract validation failed (dangling references, duplicate
names/fields). Unsupported boundaries are printed as diagnostics and listed
in `report.json`; they are never silently dropped.

## IR expressiveness audit (documented IR as generator input)

What the current IR carries well:

- 426 objects (387 field structs, 29 union `elements`), 194 methods with
  typed args, `required` flags, return types, `hasMultipart`, descriptions
  and doc links.
- Scalar kinds (integer/string/bool/float), arrays, references, `or` types
  (5 object-field + 136 method-arg + 7 method-return occurrences), string
  literal sets via `one_of` (226 object-field occurrences; 234 overall),
  integer defaults/bounds metadata and the proven `const` discriminator
  strings (184 fields).
- Version stamp `10.5.0` with provenance in the extractor pipeline.

Expressiveness gaps found while building the first backend:

- **Nullability is conflated with optionality.** `required=false` is the
  only signal; there is no distinct nullable-vs-absent distinction in the
  documented IR. Optional fields lower to `Option<T>` (absent-or-value),
  which matches Telegram's JSON behaviour but cannot express
  present-but-null if the API ever distinguishes them.
- **10 objects have `data.kind == "unknown"`** (InputFile, CallbackGame and
  8 event objects). Nine of them lower to explicit `serde_json::Value`
  placeholder aliases with diagnostics — a recorded unsupported boundary,
  not a guessed structure. `InputFile` is the exception: the backend
  lowers it to its own enum (`FileId`/`Url`/`Path`/`Bytes`, serializing
  path/bytes as `attach://<name>`), and generating code collects files
  from containing types/payloads (`InputFileCollect`, `files()` on
  multipart payloads). It is excluded from the report's
  `unsupported_objects`/placeholder diagnostics accordingly. If an IR
  has no `InputFile` object at all, the enum is emitted synthetically
  (so trait/collect signatures always compile); if `InputFile` is
  defined as a real struct/union instead, collection for it is
  disabled and diagnosed in the report. No transport-level multipart
  body builder is emitted yet.
- **Union discriminators are now resolved when uniform.** If every
  variant of an `elements` union is a reference to a struct carrying the
  same string field with distinct `const` literals, the contract lowers
  it as a tagged union (`#[serde(tag = ...)]`, 25 unions on the pinned
  IR; counted in `report.tagged_unions`). Member structs consumed only
  through tagged unions omit the tag field; members also used directly
  or via untagged unions keep it, and the union then uses inline struct
  variants for them. The remaining 4 unions stay untagged: MaybeInaccessibleMessage
  (no discriminator), RichText (mixed non-reference variants),
  InlineQueryResult (duplicate discriminator literals, diagnosed), and
  InputMessageContent (no uniform const field).
- **Integer literal sets are lowered to enums; bounds remain metadata.**
  `one_of` integer sets (8 occurrences on the pinned IR) lower to
  auxiliary enums with manual `Serialize`/`Deserialize` i64 impls
  (non-literal values rejected) and a `value()` accessor. Min/max/length
  constraints are preserved in the resolved contract and counted in the
  report, but not yet lowered to validated newtypes. Integer defaults
  and bool/string defaults
  *are* lowered (payload `Default` impls where every field is
  defaulted-or-optional; `report.defaults` counts every default literal
  in the IR including method-return bool defaults, while
  `defaults_emitted` counts only literals used in payload `Default`
  impls and `payloads_without_default_impl` lists payloads whose
  default literals could not be fully lowered — no `Default` impl,
  or nested defaults inside array/or arg types that emission does
  not carry).
- **`string_alternative` is a single boolean** (KeyboardButton): the
  alternate string representation is not lowered; diagnostic recorded.
- **`or` types have no variant names** in the IR; the backend synthesizes
  deterministic variant names (reference name or positional tag).
- Float bounds/defaults are absent from the IR (`float` carries only
  `kind`), so float constraints cannot be validated or lowered yet.
- **Type/payload names are validated for Rust legality at resolve.**
  Identifiers must be ASCII; all-underscore names, names shadowing
  Rust prelude items (`Vec`, `String`, `Option`, `Box`, primitives,
  `serde` paths) or generated trait names, and method names whose
  PascalCase payload would be empty or digit-led are rejected
  (exit 2). Keyword type names (`type`, `gen`, …) are accepted and
  escaped (`r#type`) at definitions and references alike.
- **Cross-field coherence is checked at resolve.** Unknown IR keys
  are rejected (`deny_unknown_fields`); wrong-slot type data (`min`
  on a string, `items` on an integer, …) is diagnosed and dropped,
  with references inside dropped type slots still resolved; defaults
  outside `one_of` sets or contradicting `const`, `const` values
  outside `one_of` sets or length bounds, and incoherent bounds
  (inverted ranges, negative lengths, literals/defaults outside
  bounds) are diagnosed and dropped. Dropped bounds are not counted
  in `bounded_fields`. String-length coherence is unit-aware: the
  IR does not pin whether `min_len`/`max_len` count bytes, Unicode
  scalars or UTF-16 code units (they disagree on non-ASCII text),
  so a literal/default/`const` is only dropped when every candidate
  measure falls outside the bounds (including a narrow interval
  between measures, e.g. `min_len == max_len == 3` for a character
  measuring 1/2/4); ambiguous cases keep both the bounds and the
  value.
- **The IR envelope is part of the strict schema.** Real documented
  IR carries top-level `recent_changes` (extractor date stamp) and
  `diagnostics` (extractor boundary diagnostics, `{kind, owner,
  field, message}` entries). Both are described on `DocumentedIr`,
  carried through `resolve` (`Contract::recent_changes` /
  `input_diagnostics`) and emitted in `report.json`, so the strict
  schema accepts the pinned Bot API 10.5.0 IR unchanged while still
  rejecting unknown keys at every level. Descriptive metadata
  (`description_md`, `docs_link`, typed `links` on
  methods/objects/fields) is *accepted* by the strict schema but
  not carried into the resolved contract or report. Diagnostic
  entries require all four fields; an entry missing any key is
  rejected. Trimmed fixtures without
  the envelope fields keep working (`recent_changes: null`, empty
  `input_diagnostics`). The `codegen_accepts_pinned_documented_ir_unchanged`
  integration test pins this against
  `research/p0/cpp/documented-ir.json` itself (426 objects, 194
  methods, two byte-identical runs), not a trimmed fixture.
- **Bool literals and defaults are separate facts.** A `True` type
  cell lowers to `{"kind":"bool","const":true}` (generated type
  `True`, rejecting `false`); a prose default lowers to `"default"`.
  A default contradicting a `const` is diagnosed and dropped
  keeping the const; nested defaults inside array/or items are
  diagnosed at resolve (counted in `defaults`, not lowered).
- **Research vs strict lowering.** `resolve` (default CLI mode) is
  the research lowering: incoherent/dropped-slot data is diagnosed
  and dropped so exploration can proceed. `resolve_strict`
  (`tba-codegen --strict`) is the release gate with three explicit
  diagnostic levels: (1) contract diagnostics — any fails;
  (2) input (extractor) diagnostics — only the allowlisted kinds
  `facts-on-unsupported-type` and `unresolved-conditional` pass
  (recorded boundaries with dispositions), everything else fails;
  (3) emit diagnostics and unsupported objects in the report —
  any emit-added diagnostic fails before anything is written.
  The pinned IR carries known unsupported-object diagnostics, so
  it is not strict-clean; strict mode is for inputs claimed
  complete.

## Parity status

- Generated output for the full 10.5.0 documented IR **compiles as a
  standalone crate** (`cargo check` with serde + serde_json for the
  placeholder aliases) and generation is byte-deterministic across runs
  and independent of output directory. Declaration order follows input
  order (auxiliary enums in encounter order); shuffling input
  declarations changes output order but not the emitted content set.
- Baseline structural parity is measured by `scripts/codegen_parity.py`
  (report committed at `research/codegen-parity-report.json`, fork commit
  recorded inside; re-measured 2026-12-15 against teloxide-fork `next`
  at `f6418318`): 405 shared type names, 194/205 fork payloads shared,
  103 shared types and 11 shared payloads with field-name diffs.
  Categories visible in the baseline: 34 documented objects with no
  top-level fork type (union variants the fork folds into parent enums,
  e.g. BotCommandScope*/ChatMember*/Input*MessageContent; macro-generated
  fork types such as InputMedia*/RichBlock*/RichText* wrappers are
  counted via macro-invocation parsing), wrapper newtypes and
  renamed/flattened fields on the fork side (e.g. fork `Message` is
  common metadata + a flattened `kind` enum whose variants carry the
  content fields our flat struct carries directly), and our
  generated-only defs (482: 194 return aliases, 251 auxiliary enums,
  the `MultipartField`/`CallError` backend enums, `Client`, and those
  34 objects).
  No semantic parity claim is made beyond this measured baseline.
  Wire-level payload parity is measured separately by
  `scripts/wire_parity.py` (report at
  `research/wire-parity-report.json`, re-measured 2026-12-15 against
  teloxide-fork `next` at `f6418318` — the incident set is identical
  to the previous `bdffaf8` baseline): 41 incidents over the 194 shared
  payloads — 11 fork payloads with no IR method (either-or `*Inline`
  splits and renames such as `KickChatMember`), 9 generated-only wire
  fields and 21 required/optional mismatches concentrated in the
  `EditMessage*` either-or families (the IR marks
  `chat_id`/`message_id`/`inline_message_id` independently optional,
  the fork splits them into two payloads each requiring one pair;
  `GetGameHighScores`' flattened `TargetMessage` either-or counts the
  same way). These are recorded
  modeling divergences between the IR's either-or fields and the fork's
  split payloads, not generator drops: every IR arg is emitted.
  Wire equivalence is pinned by differential tests inside the
  generated-SDK harness (`tests/codegen.rs`): for every incident
  family (`EditMessageText/Caption`, `GetGameHighScores`,
  `SendGift`, `SetGameScore`) the standalone payload's serialized
  JSON for the chat variant and for the inline variant each exactly
  match the corresponding teloxide split payload's wire shape, and
  `EditMessageText`'s return type decodes both teloxide variants
  (`Message` for chat, `True` for inline, rejecting `false`). The
  remaining divergence is therefore API shape only (one payload
  with optional either-or fields vs two payloads with required
  pairs), classified per incident in `research/wire-parity-report.json`.
  The
  backend now also emits
  `Payload`/`MultipartPayload` marker traits, a `Requester` dispatch
  trait (required-arg methods returning concrete payloads), and payload
  `new(...)` constructors, and a synchronous `Client<T: Transport>`
  implementing `Requester` (payloads built via `new(...)`, dispatched
  through the caller's `Transport` — authentication and HTTP are the
  transport's, generated code never sees tokens — with `{ok,result}` /
  error-envelope decoding into `CallError`; JSON `call()` rejects
  payloads carrying Path/Bytes uploads, which must use
  `call_multipart`). No `Into` conversions.
  Multipart support is collection/form-level:
  multipart payloads implement `MultipartPayload` (which extends
  `InputFileCollect`) and expose `files()` returning every contained
  `InputFile`, plus `form_fields()` returning
  `(field_path, MultipartField)` parts in deterministic order
  (serialized-field map order, then file parts) — serialized non-file
  fields as `Text` (strings unquoted, complex values JSON-encoded) and
  one `File` part per collected Path/Bytes file under its
  dotted/indexed field path (`photo`, `album.files[2]`); FileId/Url
  files ride as ordinary text fields. Top-level serialized strings
  starting with `attach://` are dropped from the text parts because
  the corresponding file part carries the bytes; `multipart_body`
  then fails closed (`unresolved attach:// reference`) unless every
  whole-string `attach://` value anywhere in the serialized payload matches
  a collected file part by attachment name — String-typed media
  references that no collector originates surface as an error
  instead of vanishing (see below).
  `multipart_body(boundary)` renders those parts as a byte-level
  multipart/form-data body (reading Path variants from disk; file
  names are the sanitized attachment basenames; failing closed on
  invalid boundaries — RFC 2046 charset, 1–70 chars — unsafe names,
  boundary collisions inside part content, and unreadable paths), and
  `Client::call_multipart_auto` derives a deterministic FNV-hash
  boundary from the payload JSON, retrying suffixed boundaries on
  content collisions; no HTTP transport is emitted. Collection covers
  `InputFile`-typed positions only: media fields the IR types as plain
  `String` (e.g. `InputMedia*.media`, which may still carry
  `attach://` references at runtime) are not collected — an IR typing
  limitation. Such references now fail closed in `multipart_body`
  (unresolved attach:// reference) instead of being silently dropped
  or dangling; to attach bytes, use the `InputFile`-typed positions.
  Known remaining
  differences: 4 untagged unions without a uniform discriminator,
  placeholder types for the 9 remaining unknown-kind objects.

## Object-generation inventory (P3)

`research/p3-object-inventory.json` (regenerated by
`research/p3_inventory.py` from the committed structural parity
report plus per-type slices of teloxide's `types/**` at the
recorded fork commit) classifies the 103 shared-type field diffs:
55 `discriminator-field-omitted` (teloxide member structs omit the
`type`/`status` tag field their parent enum owns), 30
`flatten-kind` (`#[serde(flatten)]` kind/file wrappers such as
`Message`, `Update`, `Chat`, `File{meta,path}`), 14
`plain-struct-field-diff` (renames such as `ForumTopic.thread_id`,
`Poll.poll_type` + legacy `correct_option_id`, and the
`PassportElementError*` family whose parent enum carries the
common `message` field), 2 `enum-shape`, 2 `other`. Of the 207
fork-only types, 125 are plain structs, 41 enums, 30 tuple
newtypes, 3 type aliases, and 8 residual classifications recorded
in the JSON (2 with no file, 1 other, 3 flatten+plain-struct,
2 flatten+enum). Nine documented objects remain
`unknown`-kind (`InputFile` is backend-handled and excluded from
that count in the standalone report).

Migration order for object generation in the teloxide backend:
discriminator-omitted member structs first (their files are plain
structs minus the tag field), then plain-struct diffs (rename /
legacy-alias / parent-carried-field patterns via the compatibility
profile), then flatten-kind families (`FileMeta`-style wrappers,
`MessageKind`/`UpdateKind`/`ChatKind`), with unknown objects
restored only from independent evidence or left explicitly
classified — never guessed. Field type mapping for the
discriminator-omitted families is name-driven, not type-driven
(`*_url` → `reqwest::Url`, `*_file_id` → `FileId`, dimension
integers → `u32`, durations → `Seconds`, `media`/`photo` →
`InputFile` with wire-reference serde helpers; see
`research/p3-field-mapping-census.json`, regenerated by
`research/p3_census.py`), so object generation needs its own
compatibility profile (per-object field type overrides, builder
conventions, doc-link overrides) rather than the methods profile
alone. Member structs that live as enum variants inside parent
files (`RichText*`, `ChatMember*`) additionally need the parent
enum generation slice before they can move.

## Boundaries of what is proven

- Contract validation catches dangling references, duplicate names/fields
  and malformed union elements (retained tests).
- Lowering preserves required/optional mapping, array/or structure and
  string-literal sets; recursion is boxed by cycle detection over the
  reference graph (self and mutual cycles).
- Finite generation + compilation does not prove semantic equivalence with
  the Bot API or with Teloxide; each future parity divergence is recorded
  as an incident in the coverage/defect ledger process.

### Verify a cutover against the live Teloxide checkout

Use the full comparison gate before switching the production entrypoint. This
reads the IR and overrides from the clean checkout being checked and generates
in memory; it never overlays the output onto the checkout.

```sh
cargo run --locked --bin tba-codegen -- \
  --verify-teloxide \
  --teloxide-existing-tree /path/to/clean/teloxide \
  --teloxide-expected-commit <full-teloxide-commit-sha> \
  --rustfmt "$(rustup which rustfmt --toolchain nightly-2026-04-01)"
```

Exit 1 is an artifact mismatch, including a generated payload missing from the
output. Exit 2 means invalid provenance, input or generation. Success is exact
artifact parity, not a substitute for compilation and wire-level tests.
The staging command's separate `--check` proves reproducibility of a staging
directory and does not prove equivalence to the checked-in Teloxide sources.
