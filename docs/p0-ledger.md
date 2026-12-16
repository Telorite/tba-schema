# P0/P1/P5 evidence ledger (PR #9, adversarial cycle)

State per finding on branch `feat/teloxide-backend-p0` after the
`5435a33` re-review fixes and the round-2 adversarial re-review
(5 lanes). Evidence commands are reproducible
locally (offline, pinned toolchains as in CI). Frozen byte-parity
is never claimed as evidence of reaction to changed IR; semantic
pins below are the mechanism for that.

## P0-1 Multipart effective check — PARTIAL (classification corrected)

- Fact check: pinned teloxide IR (`tests/fixtures/teloxide/bot_api_ir.json`)
  carries `multipart: true` on 31/194 methods; the teloxide-IR adapter
  preserves the flag into `Contract` (unit-tested at `contract.rs:2646`
  for the documented lane; harness asserts the pinned count is 31).
- `build_schema` rejects contract-multipart methods with no effective
  source after lowering: no profile multipart field AND no Input-like
  arg type (`Input*`, `Checklist`, `PaidMedia`, `RichMessage`,
  `InlineQueryResult`, incl. nested `Vec<...>` carriers via Debug
  rendering of the resolved `Ty`).
- 11 composite-carrier methods are listed in
  `MULTIPART_NON_AUTODETECT_METHODS`, reclassified against teloxide
  at `be8d14bd` (round-2 wire review): 7 have handwritten
  `MultipartPayload` impls in the teloxide target (`sendPaidMedia`,
  `sendMediaGroup`, `sendPoll`, `postStory`, `editStory`,
  `editMessageMedia`, `createNewStickerSet`; plus the synthetic
  `editMessageMediaInline`, which has no contract method and is
  not in the IR-scoped list), and 4 are `JsonRequest` in teloxide
  despite the IR flag (`sendChecklist`, `editMessageChecklist`,
  `editEphemeralMessageText`, `sendRichMessageDraft`) —
  autodetect-empty reproduces both subgroups byte-identically.
  Listed methods must have an empty profile multipart list
  (enforced in `build_schema` and asserted against the pinned
  overrides in the harness; disjoint from the 3 profile-explicit
  methods). A flag flip true→false on a listed method present in
  the contract is an Err; absence from a partial contract is not
  checked in `build_schema` (unit contracts are partial), but the
  always-on harness test asserts all 11 exist as multipart in the
  pinned IR and that the pinned multipart count is exactly 31.
  PARTIAL because effective-multipart *proof* ultimately rests on
  handwritten impls living outside the generated surface, which
  the generator cannot verify.
- Boundary (documented, by design): `Contract.multipart=false` with a
  non-empty profile list is legitimate (e.g. `answerGuestQuery.result`:
  nested InlineQueryResult may carry InputMedia files); flag flips
  false→true on non-listed shallow methods are caught by the gate
  only when no Input-like arg exists.
- Mutation tests: `multipart_gate_and_handwritten_allowlist_mutations`
  (unit) covers handwritten Vec carrier passes, flag flip caught,
  nested carrier losing Input-likeness caught, generic no-Input
  multipart caught.

## P0-2 cfg(test) truncation class — PARTIAL (oracle strong; extractor residuals documented)

- Harness oracle `strip_cfg_test_modules` is syn-based and recursive:
  parses with `syn` (fail-closed on unparseable input), removes
  `#[cfg(test)]` items at top level AND nested inside production
  modules/impls/traits, cfg(test) struct/enum fields and enum
  variants (with separator-comma extension over following
  whitespace/comments so stripped output re-parses), for all
  `syn::Item` variants (incl. union/trait-alias/extern-crate/
  foreign-mod). Cfg detection evaluates the cfg expression tree
  three-valued (Pos/Neg/Unknown: `not(not(test))` is Pos, `all`
  Pos/Neg by any arg, `any` Pos only if all args Pos (vacuously
  Pos when empty), whole-ident matching so
  `testament`/`latest` are retained). Sites the AST walk cannot
  reach (fn bodies/statements) are removed by a balanced
  proc-macro2 token-level pass whose brace terminator honors
  item continuations (`.method()`, `else`, `as`, operators);
  `macro_rules ! name <group>` / `macro name (params) {..}`
  definition bodies are deliberately not descended into (cfg
  there is expansion-site gated and production-correct, e.g.
  external_reply's schemars helper; detection is strict so plain
  idents named `macro`/`macro_rules` cannot trigger a skip or
  stall). An uncovered cfg(test) site whose item end cannot be
  found fails closed (panic).
  Byte offsets convert syn's Unicode-scalar columns correctly.
  Adversarial unit tests cover: marker in raw string, cfg(test) fn
  before production, post-test production, multiple test modules,
  nested test mod, cfg(test) impl method/variant/field, tuple
  field comma re-parse, `all(unix,test)` vs `all(testament,unix)`,
  fn-body statement, unicode.
- Segment extractor (`research/p3_extract_segments.py`): header scan
  starts at first `use`/inner-attr (no longer drops everything
  before the first doc comment); cfg(test) skip applies only to
  `mod` items (own-line, `pub mod`, or same-line), never swallows
  following production for fn/impl items; brace scanner is aware of
  strings, raw strings (incl. `br#""#`), char literals, line
  comments, and nested block comments. Regeneration on the pinned
  tree is byte-stable (empty diff for message/update profiles).
- Residuals (documented, not hidden): older per-family extractors
  under `research/p3_extract_*.py` still truncate with `rsplit`
  (their files have a single trailing test module; verified by tree
  scan that only `message.rs` — now segment-model — had post-test
  production). Non-canonical own-line cfg(test) spellings
  (`#[cfg(all(...))]`, `pub(crate) mod`, multiline cfg) are handled
  for `pub(crate)`/same-line cases; same-line trailing content and
  multi-line tuple structs now fail loudly (`SystemExit`) instead
  of silently dropping/mangling. Header scan tolerates leading
  plain comments and trailing-comment `use` lines; cfg-gated uses
  remain a documented residual (fail-closed via validators).

## P0-3 Contract-driven lowering — PARTIAL (substantially advanced)

Mechanism: shared helpers in `teloxide_backend.rs`
(`pin_field_kinds` exact-set kind+requiredness pins incl. `ref:Name`,
`array:*`, `bool:true/false/plain`; `pin_string_one_of`;
`pin_unbounded` rejecting bounds/literals/defaults where the
profile pins an unbounded Rust width; `pin_discriminator_literal`
member const vs contract tagged-union literal, with untagged-union
suffix derivation fallback; `pin_const_literal` for parent-less
members). Unit test `pin_field_kinds_detects_ir_mutations` covers
kind flip, required flip, ref retarget, const loss, field add,
one_of change, bounds appearing.

Pinned with full typed specs (kind + requiredness for every field):
Chat (incl. `bool:true` consts, `type` one_of), Message (123-field
spec), Update (30-field spec), ChatFullInfo (55 fields, `type`
one_of, width unbounded set), ChatMember ×6 (Owner/Administrator/
Member/Restricted/Banned via `check_member` on filtered fields +
status/user pins; Left contract-only pin), BotFullInfo + User,
Sticker (incl. `type` one_of, width/height/file_size unbounded),
Poll + PollOption (incl. `type` one_of, voter-count unbounded),
MessageEntity (offset/length/type + payload field kinds + 22-literal
`type` one_of), ExternalReplyInfo, InlineKeyboardButton (+`style`
one_of), KeyboardButton (+`style` one_of), InlineQueryResultsButton,
PollAnswer, MessageReactionUpdated, StickerSet (+`sticker_type`
one_of), UniqueGiftInfo (+`last_resale_currency` one_of),
InputPollOption, ResponseParameters, InaccessibleMessage, File,
MessageId, EncryptedPassportElement (spec + `type` one_of vs kind
variants), ChatPermissions (16 × `bool:plain` optional).

Discriminator literal *values* pinned against an explicit
expected-literal table (183 entries from the pinned IR as
`EXPECTED_DISCRIMINATOR_LITERALS` const; bidirectional
exact-set equality with the pinned contract asserted by an
always-on harness test, incl. classification of the one
non-discriminator promoted const `RefundedPayment.currency`):
InputMedia members,
object-profile members, Rich members, PassportElementError members
(`source`), ChatMember `status` literals, InputMediaVoiceNote
(explicit `voice_note`). Note (round-2 finding): contract
tagged-union literals are *derived from* member consts during
resolution, so member-vs-union comparison alone is tautological —
the table is the non-circular anchor; synthetic contracts without
a table entry fall back to tagged-parent comparison.
Bool fields are pinned `bool:plain` (const must be absent) or
`bool:true` per IR. String length bounds pinned where bounded in
pinned modules (Poll `question`/`explanation`, PollOption/
InputPollOption `text`, InlineQueryResultsButton
`start_parameter`); caption bounds pinned in InputMedia and
object-profile families (0..1024); Rich-family captions are
references, not bounded strings. `pin_unbounded` extended to all Message
ints, Chat/ChatFullInfo `id`, ExternalReplyInfo `message_id`,
MessageEntity offset/length/unix_time, PollAnswer `option_ids`,
TransactionPartnerUser ints (+ full spec + `transaction_type`
one_of), and object-profile width/height/file_size. Poll
profile-side width types (`u32`, `Option<Vec<u8>>`, ...) pinned in
the validator.

Member field kinds now pinned with generated per-object spec
tables in the remaining modules: Rich (56 member objects via
`check_member_fields` + wrapper/link loops), InputRich (28 wire
structs + InputRichMessage), InputMedia (11 members + caption
bounds 0..1024), PassportElementError (9 members),
TransactionPartner standalone partners + AffiliateInfo
(TransactionPartnerUser already pinned), object-profile (30
objects, full-field specs + caption bounds). Permanent mutation
regression: `member_kind_mutations_detected_per_module` (unit)
flips one field kind per module against the pinned contract and
asserts generation Err (incl. a caption-bound mutation).
Round-3 closure: rich macro types (`RichBlockParagraph`/
`Footer`/`Thinking`), `InputRichMessageContent`, `cells` inner
types (`array:array:ref:RichBlockTableCell`), `InputRichMessageMedia`
Or alternatives + `id` len, InputMediaVoiceNote caption bound are
now pinned, with mutation cases for the macro/content/struct_block/
objects-caption paths. Round-3 closure: object field facets
pinned globally (`OBJECT_FACET_PINS`, 371 entries from the
resolved contract, enforced inside `pin_field_kinds` via
`check_object_facets` and in the manual Chat/MessageEntity
loops — additions/deletions/changes fail); profile-side Rust
type strings pinned per module (`OBJECT_PROFILE_TY_PINS` 241,
`RICH_PROFILE_TY_PINS` 84, `INPUT_MEDIA_TY_PINS` 64 +
`INPUT_MEDIA_WIRE_TY_PINS` 43, `PASSPORT_PROFILE_TY_PINS` 21,
`TRANSACTION_PROFILE_TY_PINS` 21, `INPUT_RICH_WIRE_TY_PINS` 59
public/wire pairs), all bidirectional-tested against the
profile JSONs in the harness and enforced in each module's
validation loop. Round-4 closure of the remaining enforcement
gaps: transaction User submember tys enforced in the submember
loop; passport wrapper `message` ty pinned; input_rich main
struct tys (`INPUT_RICH_MAIN_TY_PINS`) and tagged-variant `raw`
lines (`INPUT_RICH_TAGGED_RAW_PINS`, unpinned raw = Err)
enforced; captured setter/new param types pinned
(`INPUT_MEDIA_SETTER_PINS` param_type/generics/where_clause,
`INPUT_MEDIA_NEW_TY_PINS`, `PASSPORT_SETTER_TY_PINS`,
`PASSPORT_NEW_PARAM_TY_PINS`); objects getter `ret_ty`
(`OBJECT_GETTER_RET_TY_PINS`); input_media enum variant↔type
pairings (`INPUT_MEDIA_ENUM_VARIANT_PINS`); Message profile
rejects any `inline` variant key (pre-unification
deny_unknown_fields strictness restored via Option<bool>).
All new tables bidirectional-tested against profile JSONs.
Round-5 closure: tagged `wire_name` pins
(`INPUT_RICH_TAGGED_WIRE_NAME_PINS`), passport setter/new
generics+where_clause pins (`PASSPORT_SETTER_SIG_PINS` 21 /
`PASSPORT_NEW_SIG_PINS` 10), input_media setter flags
(`INPUT_MEDIA_SETTER_FLAG_PINS` param_name/const_fn/must_use/
no_param, 42), objects getter name/const_fn pins
(`OBJECT_GETTER_NAME_PINS`) — all enforced in validators and
bidirectional harness-tested. Docs/attrs now pinned by
per-module sha256 fingerprints over canonical (owner, field,
doc, attrs) parts (`*_DOCS_SHA256` consts; generation computed
from the profile JSONs by an independent Python mirror and
verified by the harness parity run), enforced in every module
validate (objects at `generate_member_file`). Remaining
PARTIAL: `pin_unbounded` array-inner coverage for
non-Int/Str inners (facet pins cover the pinned surface;
generic width-vs-bound reasoning beyond pins), and the
fingerprint encoding conflates `None` with `Some("")` doc
components (zero instances in pinned profiles; emission
differs only for trailing comments set to `Some("")`).

## P0-4 Schema override exactness — CLOSED

- Rejected as Err: stale method overrides, stale `param_ty` keys,
  stale `destination drop` keys, stale `multipart` fields, synthetic
  name collisions, profile/contract `api_version` drift (ver
  normalized, date cross-checked against `recent_changes` when
  present, malformed date is Err), handwritten-multipart allowlist
  flag flips, `param_ty` overrides on dropped/hidden params (dead
  overrides), destination `add` colliding with a kept param.
- Semantic preconditions on `param_ty`/`return_ty` *values*
  enforced in `build_schema` (`check_override_precondition`):
  Option-wrapping must match requiredness (except the 18
  classified conditional-bare pairs in
  `CONDITIONAL_BARE_OVERRIDES`, which must additionally stay
  optional), and the override base type must be
  relation-compatible with the contract `Ty` it replaces with
  exact-set `Or` semantics (Recipient ≡ exactly {Int,Str},
  ReplyMarkup ≡ exact 4-ref set or single InlineKeyboardMarkup
  ref, InputFile ≡ {Ref(InputFile),Str}, InputMedia wrapper ≡
  exact 5-ref set, Message return ≡ {Ref(Message),Bool(true)},
  int|string pair → int-side only, single-alternative collapse;
  `Unsupported` contract kinds reject overrides). Kind+facet
  signatures (`param_signature`: bounds/literals/defaults/
  one_of/const incl. resolve-derived integer literals,
  recursing into Array/Or items, length-prefixed injective
  string encoding) for EVERY pinned method param (997) and
  return (194) are pinned in `METHOD_PARAM_PINS` /
  `RETURN_PARAM_PINS` and compared unconditionally when a pin
  exists — additions, deletions, and Or/Array-nested facet
  changes all alter the signature. Pinned override values are
  exact: `PARAM_TY_PINS` (486) / `RETURN_TY_PINS` (8) /
  `SYNTHETIC_TY_PINS` (64) / `DEST_ADD_TY_PINS` (1), all
  bidirectional-completeness-tested against the pinned profile
  in the always-on harness. `strict_pins` (set by the CLI and
  harness loaders for pinned profiles) makes
  missing pin entries Err inside `build_schema` for param/
  return/synthetic/dest-add overrides AND all-param signature
  checks (incl. dropped/hidden params), with reverse stale-pin
  consumption checks; partial/unit contracts get the generic
  relation check only (pin values still enforced when a pin
  exists). Synthetic sibling shared-param types must equal the
  main method's (declared sibling must resolve); synthetic
  collision check compares camel-to-camel and snake-to-snake.
  `patch_ty` targets are pre-validated against contract kind +
  requiredness per patch group (Str/Int exact; synthetic
  kickChatMember via exact profile from-type) as Err in
  `get_schema`, not panic. Mutation regressions:
  `param_override_precondition_mutations` +
  `override_precondition_fixture_mutations` (Unsupported,
  Recipient superset, conditional requiredness flip, facet
  max/deletion mutations, Or-nested facets, patch requiredness
  flip, synthetic/dest-add ty mutations) against the pinned
  fixture contract/profile. Destination `add` params are
  synthetic (no contract Ty); precondition = collision + strict
  pin equality. Round-3 addendum: param signatures include
  requiredness (`|req`/`|opt`) so requiredness flips on any
  pinned param are caught; `PARAM_TY_PINS`/`RETURN_TY_PINS`
  consumption tracked in strict mode (deleted override = stale
  pin Err); sibling pointers pinned
  (`SYNTHETIC_SIBLING_PINS`, bidirectional harness check) with
  map-key/names consistency checks; `generate_teloxide_tree`
  requires a strict_pins profile; preservation extraction fails
  closed on cfg(test) items nested at any depth below the crate
  root (zero instances upstream; Macro2 remains a documented syn
  limitation).

## P0-5 Provenance — PARTIAL

- CI checkout pinned to fixtures SHA `be8d14bd…`; harness asserts
  manifest commit == hardcode, CI `ref:` *line* contains the SHA,
  extraction commit, rustfmt pin fields present/naming the pinned
  nightly, and the exact pinned `rustfmt.toml` sha256. The CLI
  also enforces that hash on `--teloxide-existing-tree`.
  Byte-identity of checked paths vs extraction SHA
  `f6418318…` was verified by manual `git diff` (empty for
  types/codegen/payloads/requests/local_macros.rs/rustfmt.toml;
  `serde_multipart/*` did change between the SHAs and is outside
  the generated surface) — this equivalence is a manual assertion,
  not recomputed by CI.
- `tests/fixtures/teloxide/PROVENANCE.json`: sha256 for all 37
  fixture files; always-on harness test verifies every hash AND
  reverse completeness (every fixture file except the manifest
  itself at its exact path must be listed; the walk is
  symlink-cycle-guarded). The 207-type prose breakdown in
  `docs/codegen.md` was corrected to sum to 207. Golden
  regeneration procedure is
  documented in `tests/fixtures/teloxide/README.md` (dump test is
  scratch-only by design; not scripted in-repo).

## P0-6 Entrypoint — PARTIAL (generation/check done; switch gated)

- `tba-codegen --teloxide-out` generates the teloxide backend
  *fragment* (272 generated files at the pin: 205 payloads + setters/
  payloads.rs/requester/local_macros/types-check + 62 generated type
  files; 239 handwritten teloxide-core files are NOT generated) for
  overlay onto a full teloxide checkout, into a unique
  pid-tagged staging dir with ownership marker (never deletes a
  pre-existing directory), atomically renamed into place with a
  sha256 manifest. `--check` reports missing/extra/differing
  (exit 1) and verifies `manifest.sha256` itself; it is
  self-referential (fresh generation vs staged output), not a
  comparison against an upstream tree.
- Hardening: duplicate artifact paths are an Err (generator
  collision); backend panics (splice markers, rustfmt, patch
  asserts) are caught at the CLI boundary and exit 2, never 101
  (standalone `emit` likewise; report serialization is an Err,
  not an expect); `--teloxide-existing-tree` must be a git
  checkout at a pinned commit (`be8d14bd`/`f6418318`) with no
  tracked modifications when `.git` metadata is present (dirty
  tracked content at a pinned HEAD is not pinned content), must
  contain `rustfmt.toml` with the pinned sha256, and artifact
  paths escaping staging (`..`) are rejected; staging dirs are
  cleaned up on write failure (only our marked dir), the marker
  file is removed before rename (never ships in output), and
  output-dir existence is rechecked before rename; `check_tree`
  fails closed on symlink cycles; teloxide mode gates
  `unsupported_objects` against the explicit 10-name allowlist
  (exact-set asserted against the pinned contract in the harness)
  and prints contract diagnostics instead of swallowing them.
  Residual PARTIAL: no-`.git` trees fail open with a diagnostic
  (by design for tarball exports); classic TOCTOU windows remain
  between existence checks and rename (narrowed, not eliminated);
  no automated `files.len() == 272` assert (payload count 205 is
  asserted in the harness generated-files test).
- Missing/extra/stale vs a *previous staged output* is detected by
  `--check`. Stale-detection vs upstream teloxide drift relies on
  the harness byte-parity tests + the pinned-commit check.
- Compile evidence (local, this machine): generated fragment
  overlaid on a clean teloxide checkout at `be8d14bd` →
  `cargo check -p teloxide-core` PASSED and
  `cargo test -p teloxide-core --lib` PASSED (610 tests, incl.
  generated `rust_types_check_tests`), under teloxide's own
  `nightly-2026-04-01` toolchain pin (`rust-toolchain.toml` in the
  checkout; this repo's 1.85.1 pin does not apply inside it).
  No CI job compiles the generated tree. Semver/downstream/
  feature-matrix evidence was added later under P5 below (all-
  features and no-default-features compiles, downstream fixture,
  cargo-semver-checks + rustdoc-JSON API comparison) — still
  PARTIAL there for the disclosed reasons (same-version semver
  skip caveat, comparator blind spots, nightly-only MSRV).
- Handwritten test preservation: the CLI-fed
  `existing_type_files` map makes `generate_teloxide_tree` append
  upstream top-level `#[cfg(test)]` items (extracted by syn spans,
  `extract_cfg_test_items`) to generated `types/*` files and
  reformat. 33 of the 62 generated type files carry such items
  (macro-internal cfg(test), e.g. external_reply's schemars
  helper, is already in generator templates; nested cfg(test)
  items inside prod mods/impls/fields now fail closed during
  extraction instead of being silently dropped — zero instances
  upstream; syn has no Macro2 item, a documented limitation).
  A generated `types/*` path missing from the preservation map
  is an Err when the map is non-empty. Preserved overlay:
  `cargo test -p teloxide-core --lib` PASSED (828 tests — the
  ~218 restored upstream tests included, vs 610 production-only).
  Appended test mods sit at file end rather than upstream
  position (message.rs test mod was mid-file); semantically
  irrelevant and macro-visibility-safe.
- NOT done (integrator-gated): switching teloxide's own build to
  the new generator, deleting the in-tree generator.

## P1 residual

- Segment-model panic paths: permutation checks run for every
  struct/variant segment before emission in message/update
  validators (CLOSED for parsed segments). Raw (verbatim impl/fn)
  segment *contents* are not validated against regenerated structs
  (PARTIAL: counts + harness byte-compare only).
- Serde attrs: exact-set pins now cover all `#[serde(flatten)]`
  fields (20 primary sites plus the round-2 remainder:
  ExternalReplyInfo kind/api_kwargs incl. their `cfg_attr(test,
  schemars(...))` companions, Passport wrapper kind, reaction/
  poll_answer wire+voter/actor combined attrs, inaccessible wire,
  InputPollOption formatting; objects flatten allows the
  documented `#[deref]` prefix for PassportFile), Sticker variant
  fields, and PublicChatSupergroup bool fields. Remaining
  presence-only checks (rename/default/skip variants in other
  modules) are PARTIAL — extra attrs alongside a required one
  still pass there. Raw segment contents in Message/Update are
  now rejected if they contain `#[cfg(test)]`.
- Numeric widths: `pin_unbounded` guards the width-pinned fields
  listed in P0-3 (contract gaining bounds on them is an Err).
  Contract bounds on non-width-pinned fields remain unchecked.
- `MessageEntityKind::Unknown` with `#[serde(other)]` collapses
  unknown type strings and drops variant payload fields on
  reserialize. This is teloxide's frozen upstream behaviour,
  reproduced for byte-parity; changing it breaks parity (PARTIAL,
  compatibility decision). Message `Unknown`, Update
  `Error`/`Malformed`, RichText/RichBlock `Unknown(Value)` preserve
  payloads as in teloxide.
- Count pins (segment/variant counts) remain as drift alarms layered
  under name/content pins, not sole invariants.
- Message/Update segment model unified: shared types +
  emit_prefix/emit_struct/emit_enum (per-file variant header
  order preserved via `comments_first`) + shared validators
  (permutations, raw cfg(test) guard) in
  `teloxide_backend/segment_model.rs`; module-specific
  wrapper/contract validation stays in `message.rs`/`update.rs`.
  Byte-parity harness green after unification.

## P5 generated-tree checks

- Done locally (generated fragment overlaid on clean
  `be8d14bd` checkout, teloxide's nightly-2026-04-01 toolchain):
  `cargo check -p teloxide-core` (default), `--all-features`,
  and `--no-default-features` all PASS; `cargo test -p
  teloxide-core --lib` PASS (610 tests, incl. types-check and
  serde_multipart integration tests).
- Downstream fixture (source preserved at
  `research/downstream_fixture_main.rs`; executed locally against
  the overlay, output `downstream-fixture OK`): Bot construction,
  MessageId/Message JSON roundtrips, MessageEntity unknown-type
  collapse pinned to teloxide behaviour, Poll counts, Passport
  data_field variant, TransactionPartner::Chat, InlineKeyboardButton
  constructor+JSON, RichText bold roundtrip, SendPhoto payload
  with `InputFile::memory` multipart construction.
- Semver (non-vacuous): `cargo semver-checks` 0.52.0 (installed
  via nightly; 0.52 needs rustc ≥1.93). Same-version and
  prerelease→prerelease comparisons are classified "major
  change" and skip all lints (0 pass / 279 skip — vacuous,
  verified). With the scratch copy bumped to release 0.17.1
  (baseline pristine `be8d14bd` at 0.17.0-rc.3, classified
  "minor change"): clean generated tree → **208 checks pass,
  71 skip, no semver update required**. Negative control on
  the same bump (deliberately making `InputFile::file_name`
  `pub(crate)` in the scratch copy): 208 checks run, **1 fail**
  (`inherent_method_missing: teloxide_core::types::InputFile::file_name`)
  — sensitivity proven; control reverted before the clean run.
  Independent rustdoc-JSON public API comparison (format v57,
  `paths` surface): 1878 public items in both trees, zero
  only-in-one-side items, zero struct-field
  (name+shallow-rendered-type) or enum-variant diffs.
- Still PARTIAL:
  - Comparator/semver blind spots (round-3 audit): the rustdoc
    comparator (`research/compare_rustdoc_json.py`, preserved)
    checks item presence/path/kind/name plus struct-field
    name+shallow-rendered-type sets and enum variant *names*
    only; `render_type` drops generic arguments of resolved
    paths (`Vec<u8>` ≡ `Vec<String>`) and collapses most compound
    types. Function signatures, generics/bounds, trait items,
    impls, type-alias RHS, const values, and enum payload types
    are unchecked by it. (The non-vacuous semver-checks run
    above covers that class instrumentally; the comparator's
    own blind spots remain as listed.) Rustdoc JSONs (32 MB
    each) are not committed;
    regenerate with
    `RUSTDOCFLAGS="-Z unstable-options --output-format json" cargo rustdoc --offline -p teloxide-core`
    in each tree and re-run the comparator.
  - MSRV: upstream declares `rust-version = "1.94"`. Stable
    evidence now exists: with `RUSTUP_TOOLCHAIN=1.94.0`
    (rustc 1.94.0 4a4ef493e) on the generated overlay,
    `cargo check -p teloxide-core` (default) and
    `--no-default-features` PASS, `--lib` tests PASS (828;
    `RUSTFMT` pointed at the nightly rustfmt binary because the
    1.94.0 toolchain lacks the rustfmt component the codegen
    tests shell out to), and the downstream fixture runs OK.
    `--all-features` remains nightly-only by construction
    (teloxide-core's `nightly` feature enables
    `#![feature(type_alias_impl_trait)]`, upstream design).
  - Downstream fixture is a local scratch crate (path dep to
    the overlay checkout, not a CI job); semver/rustdoc numbers
    are reproducible from the preserved comparator + commands
    above, not from committed logs.
  - Preserved-overlay test count (828) vs production-only (610)
    depends on the CLI preservation map being supplied; the
    harness parity mode (empty map) stays production-only by
    design, see P0-6.

## CI billing

GitHub Actions jobs currently fail to start ("recent account
payments have failed"). Local equivalents of the CI commands were
executed at this branch HEAD with pinned toolchains
(nightly-2026-04-01 rustfmt, rustc 1.85.1 for this repo):
`cargo fmt --all -- --check`, `cargo clippy --workspace
--all-targets --locked --offline -- -D warnings`,
`cargo test --offline --locked --workspace`, and the full
teloxide parity harness with
`TBA_REQUIRE_PINNED_RUSTFMT=1` (40 tests) — all green at the time
of writing. The differential CI job (C++/Draft-7/Lean steps) has
no local equivalent in `scripts/check.sh` beyond the offline-checks
job. Re-run CI at the same HEAD once billing is restored; do not
treat billing failures as PASS.
