# C++ semantic provider: extraction + differential vs documented IR

Status: in progress on `feat/cpp-provider` (after PR #5 acceptance).
Pinned inputs: `telegram-bot-api@5df614c91dab8662cfbb24a501ec89949fdcfebb`
(Bot API server 10.5), `td@f10611ee1f03f91ddae8185483a1ccfd3d664668`,
Clang 23.1.5. See `../../manifests/p0-cpp-2026-12-02.toml` and
`../../reports/P0-03-05-cpp-report.md`.

## Architecture (Rust, not Python)

The P0 specimen harnesses are Python; the production extractor and
comparator are a Rust crate (`extractor/`) in the same toolchain as
the rest of the repo:

- `tba-cpp-extractor`: Clang AST JSON dumps (per-declaration
  `-ast-dump-filter`, cached under the ignored research root) ->
  Observed IR with per-fact provenance. A whole-TU dump is ~3 GB
  and is never materialized; filtered dumps are ~0.2 MB each.
- `compare`: Documented IR (DOM provider summary JSON) vs Observed
  IR -> full machine-readable diff (`semantic-diff.json`, no
  truncation) + Markdown summary. Unit tests inject synthetic
  errors into both JSON sides and assert detection.

Python remains only in the legacy specimen harnesses
(`check_*.py`, `reproduce_*.py`, `generate_clang_ast.py` dump
driver), whose compile-arguments logic the Rust extractor mirrors
(and cross-checks: inventory 197 registrations / 192 handlers
identical between the Python prototype and the Rust extractor).

## Extraction stages

1. **Inventory**: `Client::init_methods` AST -> `methods_.emplace`
   pairs (registered lowercase name -> `process_*_query` handler).
   `close`/`logout` are special-cased by string compare in
   `Client::on_cmd` (Client.cpp:14341) and are added by the
   comparator's manual layer, not the table walk.
2. **Const table**: `static constexpr` int constants in Client.h
   with a small evaluator (arithmetic, shifts, earlier consts).
   The evaluator preserves C++ integer-literal semantics: leading-zero
   octal (`0777` = 511, never decimal 777; `08` invalid), `0b`/`0x`
   forms, valid `l`/`ll` suffixes (unsigned-suffixed literals and
   invalid suffix grammar fail closed in this signed evaluator), digit
   separators between digits, unary-sign const refs, and only
   value-preserving casts (guaranteed-64-bit signed family by identity,
   `int`/`int32_t` range-checked; narrowing/unsigned/bool/floating/
   pointer casts fail closed rather than discarding the cast type);
   overflow, invalid shifts and division by zero fail closed to `None`
   instead of wrapping or panicking.
   Scanning is comment-aware (line/block comments stripped outside
   string/char literals), and enum entries are minted only inside
   actual enum bodies (explicit ALL-CAPS entries; implicit enumerators
   stay symbolic) — commented-out code and ordinary assignments never
   enter the table. Unresolvable expressions stay symbolic in facts.
3. **Helper classification**: every `Client::get_*`/`check_*`
   static (declaration lines in Client.h) is dumped and classified
   from body patterns: `clamp` -> Clamp, empty+Error400 ->
   Reject-if-empty, Error -> Reject, empty-default -> Default,
   else Delegate-or-unknown (recorded in IR diagnostics).
4. **Handler facts**: per handler AST: calls to classified helpers
   with literal field names (positional args resolved through the
   const table; pure nullary integral `min`/`max`/`lowest()` calls
   (the `numeric_limits<T>` shape; the Clang JSON dump carries no
   owning-class identity, so provenance is by callee shape and no
   other such call exists in the pinned sources) become width-bound
   `unbounded-min:<ret-type>` / `unbounded-max:<ret-type>` reprs —
   variables merely named `min`/`max`, floating-point limits, and
   composite expressions stay symbolic; downstream bins accept only
   direction-matched integral-suffixed unbounded reprs), direct
   `query->arg("...")` reads,
   `Status::Error` constructions (rejects), `do_*` delegates.
5. **Serializers**: `Client::Json*` classes (205): `store()` walks
   collecting `object("key", ...)` writes with enclosing
   `if`-condition lines.
6. **TL constructors**: `td_api.tl` lines parse as
   `name[#id] field:type ... = Result;` with the constructor id
   preserved when present (`id` omitted from IR when absent),
   `flags:#` synthetic field skipped, `flags.N?` optionality markers
   preserved verbatim in raw type strings, trailing `//` comments
   excluded from results, and malformed lines (bad field tokens,
   duplicate field names, non-hex ids) skipped whole instead of
   partially minted. Generic header declarations
   (`vector {t:Type} # [ t ]`) carry no fields.

Every fact carries Client.cpp line provenance (computed from AST
byte offsets, since Clang JSON omits unchanged line fields).

## Comparator semantics

- Method identity: names normalized to lowercase alphanumerics
  (`getUpdates` == `getupdates`); alias registrations sharing one
  handler are grouped.
- Per-arg comparison: required vs reject-helper, integer defaults,
  clamp ranges vs documented min/max, type-family sanity.
- Statuses include `doc-only-no-cpp-registration`,
  `cpp-only-undocumented`, `doc-arg-not-observed-in-handler`,
  `cpp-only-arg`, `*-mismatch`. Missing evidence is always
  `insufficient-evidence`, never proof of absence: handler-body
  extraction does not yet walk `do_*`/`get_input_*` downstream
  bodies, so `doc-arg-not-observed-in-handler` commonly means
  "read downstream", which the manual layer resolves per case.
- Objects: documented fields vs `Json*` serializer keys; no
  serializer found is `insufficient-evidence` (generic/TDLib
  serialization paths exist).

## Manual verification protocol

For every diff entry the manual layer (`manual-classification.json`,
merged by the comparator) records a hand-checked classification
with evidence pointers:

- `doc-parser-error` — documented IR contradicts frozen HTML text
  (quote the HTML description).
- `cpp-extractor-error` — observed IR contradicts pinned C++ source
  (quote file:line).
- `doc-vs-impl-divergence` — docs and server genuinely differ
  (both citations).
- `undocumented-behavior` — server behavior with no doc counterpart.
- `legacy-compat` — alias/legacy parameter (e.g. `thumb`,
  `disable_web_page_preview`, alias method names).
- `tdlib-delegation` — constraint enforced downstream in TDLib.
- `insufficient-static-evidence` — dynamic/generic paths.

The manual pass samples every status class and every
`value-mismatch`/`required-mismatch` entry line-by-line against
the frozen HTML and Client.cpp; counts are reported in the final
diff report. Comparator verdicts are never edited to match:
manual classifications are additive annotations only.

## Reproduction

```sh
# provision pinned sources (see README.md), then:
cargo +stable build --offline --locked --manifest-path research/p0/cpp/extractor/Cargo.toml
TMPDIR=$PWD/target/tmp target/debug/tba-cpp-extractor \
  --root $PWD/target/research/p0-cpp --out $PWD/target/research/p0-cpp/observed-ir.json
target/debug/compare \
  --documented <provider-summary.json> \
  --observed $PWD/target/research/p0-cpp/observed-ir.json \
  --manual research/p0/cpp/manual-classification.json \
  --out research/p0/cpp/semantic-diff.json --out-md research/p0/cpp/SEMANTIC-DIFF-CPP.md
```

## Results (head `ff54f47`)

- Methods: 194/194 documented methods matched in C++ (192 via
  the registration table + `close`/`logout` on_cmd special cases);
  5 C++-only registrations: 3 legacy aliases
  (`getchatmemberscount`, `kickchatmember`, `setstickersetthumb`)
  and 2 undocumented local methods (`sendcustomrequest`,
  `answercustomquery` delegating to `td_api::sendCustomRequest`).
- Args: 352 agree + 310 agree-downstream; 201 required-mismatch
  (164 raw reads with unevidenced downstream validation, 37
  lenient server defaults/coercions vs documented-required);
  44 conditional-call either-or; 89 downstream reads beyond
  depth 2; 18 direct cpp-only args; 172 shared-delegate reads.
- Genuine documented divergences found (manual layer):
  - `repostStory`: server reads `"story_id"`; docs say
    `from_story_id` (literal absent from Client.cpp).
  - `repostStory.from_chat_id`: docs say Integer; server reads a
    required string and parses numeric-or-@username downstream.
  - Legacy parameters still accepted server-side but absent from
    Bot API 10.5 HTML: `switch_pm_text/parameter`,
    `contains_masks`, `exclude_limited`, singular
    `correct_option_id`, `edit_message`, `can_manage_voice_chats`
    (alias of `can_manage_video_chats`).
  - Undocumented accepted args: `message_effect_id` on
    copy/forwardMessages, `until_date` on banChatSenderChat.
  - Manual-layer adjudications (pinned-verified): 12 former
    `doc-vs-impl-divergence` entries reclassified - sendPoll
    `is_anonymous` (impl defaults true via has_arg guard,
    matching docs), copy/forward `from_chat_id` (string read
    feeds numeric-or-@username resolution), invoice `prices`
    and `custom_emoji_ids` (JSON-string form encoding parsed
    downstream), `message_ids` arrays (downstream-validated).
    Remaining genuine divergence classes are the systemic
    lenient-default/clamp patterns and repostStory.
- Objects: all 426 documented objects have an evidence-based
  mapping status: 170 matched a Json* serializer (directly or
  via alias map), 116 input-only decoders, 101 union subtypes
  via base serializer with discriminator, 39 union bases without
  field lists. Residual no-serializer: 0. Serializer coverage
  includes zero-field classes, WebhookActor JsonUpdate, and
  json_store_* delegate expansion (1338 fields over 220 classes).
- All 2,356 non-agree entries (legacy status and v2 overall definitions) carry a manual classification with
  source evidence; comparator reproducibility and manual samples
  were re-verified by independent subagent review (6/6 PASS).
- Stage-2 fact coverage (extractor v3): td_api request types for
  191 methods, response Json* serializers for 5 methods directly
  (rest serialize td_api objects downstream), 34 inter-field
  has_arg/empty-check dependencies over 11 methods (guard polarity
  recorded: `!` flips the recorded kind with a `-negated` suffix —
  `!has_arg(f)` and `arg(f).empty()` then-branches condition on
  absence, `!arg(f).empty()` then-branch conditions on presence;
  `arg().empty()` detection keys on the outer empty() call's
  receiver), 263 serializer
  discriminator/constant fields (root-literal only - nested
  literals are not constants; ternary joins with `|`), and
  delegate-parser classification for JSON-parsing get_input_*
  helpers (197 helpers classified by signature
  name/arity/first-param-family (classify, call-site resolver and
  recorded `call_sigs` families all share the token-aware
  `first_param_family`, so `MutableSlice`/`CSlice`/`JsonValueType`
  claim no slice/jsonvalue family by substring on any path) — plus
  full normalized type
  signatures for the two same-arity+same-family overload sets
  get_input_checklist/get_input_paid_media - whose JsonValue
  and Slice overloads genuinely differ, e.g. paid-media
  JsonValue overload clamps width/height/duration (typesig
  normalization strips const/ref markers for matching — helper
  keys and manual-classification evidence strings embed that
  normalized form, so ref-only overload distinctions collapse;
  no pinned occurrence in the kept typesig sets, recorded residual.
  A const/ref-preserving variant was measured on the pinned corpus
  and rejected: call-site argument types are often less cv/ref
  qualified than declarations, so preservation lost one tl_schema
  Equal (115 -> 114) with no status gains — stripping retained,
  characterized by `normalize_type_sig_characterization`),
  70 delegate-or-unknown with diagnostics; template
  instantiation clouds merge by arity:family). Request types are extracted from make_object
  call return types (`object_ptr<td::td_api::X>`) including
  downstream constructions; junk type names
  (Function/Object/object_ptr) are filtered. The list is a
  downstream construction closure (all td_api objects
  constructed by the handler and its delegates), not a single
  primary request type. Response serializers are also expanded
  through TdOn*Callback continuation classes (graph BFS,
  65 classes, seeded also from delegate-reachable callbacks
  such as copyMessage -> do_send_message, and expanded one hop
  into `return_*` answer helpers called from callback bodies -
  return_gifts, return_received_gifts, return_unique_gift,
  return_chat_full_info, ...), and scalar answers
  are evidenced by `answer_query` first-argument constructions
  (JsonTrue/VirtuallyJsonableString/VirtuallyJsonableInt,
  124 methods). Method-name-dispatched answers in TDLib update
  flows are attributed per `method() == "name"` comparison
  branch (text-discovered functions containing both patterns:
  on_message_send_succeeded answers JsonMessageId for
  copymessage and encodes JsonMessageId elements for
  forwardmessages/copymessages - Client.cpp:14261-14282):
  return_type Equal 119 / Different 0 / Unknown 75
  (copyMessages/forwardMessages array[MessageId]: TL
  vector<message> is wrong-element evidence, downgraded
  by the stem-removal fix; ser-side JsonMessageId exact
  match does not apply because their own serializer is
  singular in response_serializers union - see S1.5) (array
  credit is structural only: TL vector field or own
  serializer with store_kind=array; getUpdates credits
  via its own JsonUpdates array serializer - heuristic Unknown since the assessments pass). Wrapper
  renames at field level (exact field-name set, superset
  serializer) block Different but stay Unknown since
  Stage 1.2: a field-name set alone does not prove the
  emitted shape. The any-true superset path (doc fields
  subset of the sole known-field serializer recorded with
  a literal true somewhere in the method's closure -
  JsonChat is_full and JsonUser bot-mode for getMe are
  genuine mode bools, other trues may be non-mode bools
  such as JsonMessage need_reply) is Unknown/heuristic
  since the assessments evidence pass: heuristic
  provenance never mints Equal (Stage 1.5 dispatch-bound
  provenance pending). createForumTopic
  and getChatMenuButton were formerly Different on
  name-level signals; both fields intersect (not
  disjoint), so Unknown since the disjoint-evidence gate. (An earlier whole-dump json_store_*
  collection over-merged nested serializer fields - rarity
  into JsonUniqueGift, permissions into JsonChat, button
  fields into JsonInlineKeyboard - into parent field sets;
  delegates are now collected scoped to the target record,
  removing 78 spurious object diffs: 637 -> 559. Scoping
  initially dropped out-of-line store definitions
  (JsonRichMessageButton, JsonRichBlock) and missed others
  wholesale (JsonMessage had 4 of 134 fields); out-of-line
  stores are now attributed by previousDecl/mangledName
  linkage to the in-record declaration, restoring those
  field sets (Message doc-missing diffs 119 -> 3, the rest
  being variable-key delegate writes). Variable-key writes
  (object(user_field_name, ...) in json_store_message_sender,
  object(field_name, ...) in json_store_bytes) are now
  attributed by substituting call-site string literals at the
  Slice-typed parameter positions, restricted to genuine
  JsonObjectScope writes, with enclosing branch conditions
  (IfStmt/switch-case lines) recorded per write site and
  unioned across multi-site keys (json_store_message_sender's
  *_user fields carry both the user-case and backward-compat
  chat-case writes); IfStmt conditions are polarity-blind
  enclosing lines. Message
  doc-missing diffs reach 0
  (receiver_user/guest_bot_caller_* emitted at Client.cpp:5083/
  5721), 15 serializers gain their parameter-keyed fields,
  object diffs now 429, manual layer 2,462 entries, object
  partition unchanged at 170+116+101+39=426.)
  TL schema
  property: Equal 115 / Unknown 75 / NotApplicable 4 (webhook
  handlers with no TL ctor anywhere plus getUpdates under
  the same zero-overlap downstream rule; of the 75 Unknowns,
  73 have every missing arg read by the Bot layer
  (transformation evidenced in detail; ctor presence
  unproven) and 2 have never-read missing args
  (repostStory from_story_id - draft 001;
  getChatAdministrators return_bots, read only inside
  its callback handler)); per-field
  TL type compatibility Equal 55 / Different 0 / Unknown 127 /
  (Unknowns are partial comparisons: compared fields exist
  but some present-on-both-sides fields were skipped
  unevidenced - enum-like/reference/or-kind without gate;
  Equal requires skipped_unknown=0) /
  NotApplicable 12 (zero documented args; no TL candidate
  can be the delegation target - primary/direct pools empty
  and downstream ctors have zero field-name overlap:
  server-local webhook handlers and getUpdates, whose args
  are consumed by the long-poll handler while
  setBotUpdatesStatus carries only server-internal counts;
  or matched ctor with zero compared fields because every
  documented arg is consumed locally as a branch selector
  in a handler-direct construction whose traced fields are
  all ProvenIndependent literals - member reads are NOT
  proven independent (members can be assigned from query
  args), so getMyDefaultAdministratorRights' for_channels
  is Unknown until member-store tracing lands (Stage 1.4).
  Reference positional credit also accepts the Bot
  input-object naming convention (RichMessage ->
  inputRichMessage) when the field is traced positionally
  (no current verdict rests solely on the prefix disjunct:
  sendRichMessage rides exact-match after the second
  copy-propagation pass traces its rich_message var).
  A by-name ctor with zero documented-arg overlap does not
  preempt tiered selection (getStickerSet const-branch ctor
  must not block the dispatched searchStickerSet).
  Gate-resolved member/param tracing (business_connection->
  id_, supergroup_id, delegate ParmVarDecl named after its
  documented field) resolves remaining renamed foldings
  (getBusinessConnection, getChatMenuButton) with origin-
  exact sig matching at depth 1 as well as depth 2/3.
  Primary overlap ties resolve by branch guards when exactly
  one tied ctor's constructions are guarded by traced
  documented fields (live_period -> inputMessageLiveLocation
  for sendLocation; the unguarded else branch is not selected).
  Nested credit also traverses TL subtypes of abstract field
  types (messageSenderUser/Chat for MessageSender fields,
  botSetting* for settings), and the depth-1 positional map
  carries the same sig/direct filter as depth-2.
  Fields with extractor-recorded conversion evidence
  (converted_fields: inline to_integer parsing, gate
  resolution, TRY_RESULT get_* converter bindings) count as
  compared-compatible at enum/id-conversion skip points
  instead of being skipped (getFile, answerGuestQuery,
  deleteStickerFromSet, setMyProfilePhoto, ...).
  Renamed TL fields are matched positionally from primary
  construction tracing (root-expression arg -> documented
  field via var bindings incl. TRY_RESULT temp propagation
  and get_user_id/get_chat_id conventions; nested payload
  constructions trace to None), resolving user_id ->
  bot_user_id style renames with type evidence. Depth-2
  nested positional stitching (all make_object constructions
  recorded per function dump and merged downstream; nested
  ctor fields matched when every construction of that ctor
  agrees) adds presence/type evidence through one nesting
  level (forumTopicIcon inside createForumTopic); venue/
  location delegates pass prebuilt objects whose inner args
  remain untraced - measured boundary, no verdicts forced.
  The matched ctor is chosen by documented-arg overlap with
  tiered preference for primary constructions actually
  dispatched via send_request/do_send_request/do_send_message
  (primary_request_types: outermost make_object in the
  handler body only - nested payload constructions and
  downstream gate-lookup/envelope dispatches are excluded,
  after an audit found both polluting the tier), then td_api
  types referenced by call/construct
  nodes in the handler's own body (direct_request_types -
  includes delegate call return types such as get_caption's
  formattedText, which simply lose the overlap vote),
  selecting only on a UNIQUE
  maximum (ties are ambiguous and stay Unknown - an earlier
  alphabetical-tie selection was reverted as unsupported);
  the downstream-closure tier is consulted only when the
  handler body constructed nothing at all, so a tied
  primary/direct pool can never be overridden by the generic
  sendBusinessMessage envelope (sendLocation);
  array fields compare by element compatibility, reference
  fields only on exact TL base-name match, or-fields only
  with resolving-gate evidence: extractor-recorded gate
  dataflow (gate_fields: the arg's raw string variable -
  bound from query->arg("field") via VarDecl initializer,
  later assignment (incl. td::string operator= through
  conversions) or inlined - passed to
  check_chat/check_chat_no_fail/check_message/check_messages
  at their Slice position 0, unioned through downstream
  query-forwarding delegates), or field-scoped reads of that
  arg (check_chat/check_user via-segments or get_chat_id/
  get_user_id helpers). An earlier method-wide delegate path
  was removed once gate_fields covered all its flips with
  zero verdict changes (it misattributed deleteMessage-
  Reaction's actor_chat_id gate to chat_id),
  and scalar mismatches with get_*
  converter reads (get_caption, get_integer_arg, ...) are
  transformations, not diffs - builtin TL scalars are never
  enum-like (Bool has two constructors). Remaining Unknowns
  are zero-arg methods, ambiguous/zero-overlap foldings into
  input* constructors, and enum-dispatch-only fields.
- Specimen tests: synthetic Clang-JSON fixtures exercise the
  inventory/handler/classifier/serializer walkers directly,
  plus seeded mutation fuzzing (256 mutated fixtures: cores
  never panic, no invented helpers/consts) and metamorphic
  invariance tests (statement reorder, unrelated-code scoping,
  query-parameter renaming sensitivity)
  (4 unit tests incl. mutation controls: removing the clamp call
  removes the fact; declaration-only helpers do not classify).
- Doc-parser-error category: 0 found. Documented IR arg names
  were cross-checked against frozen-HTML method tables
  programmatically (185 methods with tables, 0 mismatches);
  remaining diffs are classified doc-vs-impl divergence, legacy,
  undocumented behavior, TDLib delegation, or
  insufficient-evidence / cpp-extractor-error (depth-2 and
  shared-delegate attribution limits, 260 entries).

## Deepening cycle results (comparator v2 + extractor fixpoint + objects)

- Comparator v2: per-property Equal/Different/Unknown/NotApplicable
  over ALL reads (no list[0]); overall Equal 117 / Different 1144 /
  Unknown 778 arg entries (Different is dominated by
  shared-delegate downstream attribution, classified
  cpp-extractor-error in the manual layer). No Equal without
  evidence: downstream-only presence, weak-reject required,
  doc-null bounds and string/bool defaults are Unknown by
  construction. Method assessments: multipart (Equal 177 /
  Different 0 / Unknown 17; evidence = Query::file() upload
  reads for documented args or get_input_file helper reads -
  get_sticker_input_file, which reads a file_id string only,
  no longer counts), return_type
  (Equal 119 / Different 0 / Unknown 75 of 194; name/field-set-only
  matches are heuristic and stay Unknown, Stage 1.2).
- Extractor: call-graph fixpoint downstream expansion (106 delegate
  functions cached, closure reached, budget not exhausted); td_api request
  types from make_object return types (191 methods, junk-free);
  inter-field has_arg/arg-empty dependencies (34, 6 cross-field);
  discriminator const writes (216 fields, root-literal only,
  ternary joined with `|`).
- Objects: 170/426 matched a serializer (after alias map);
  116 input-only decoders; 101 union subtypes via base serializer;
  39 union bases without field lists; residual no-serializer 0.
  Zero-field
  serializers are emitted and classified by store kind; WebhookActor
  JsonUpdate scanned; json_store_* delegates expanded.
- Specimen round-trip: synthetic fake-Client TU through real
  Clang -> extractor -> hand-written oracle (9 cases incl. macro
  line resolution, lambda reads, delegate chains).
- Mutation campaign: 63/63 compiled mutants detected (incl.
  scalar-answer evidence mutants M15/M16, dispatch
  attribution mutant M17,
  json_store delegate scoping mutant M19, variable-key
  substitution mutant M20,   gate-delegate extraction mutant M24, positional-trace
  mutant M25, to_integer-conversion mutant M26,
  depth-2 posmap mutant M27, depth-3 level mutant M28,
  sig-family match mutant M29,
  primary-request extraction mutant M23, depth-1 sig-family
  mutant M30, guard-tie-selection mutant M31,
  supergroup-member-trace mutant M32,
  business-connection-member-trace mutant M33,
  byname-zero-overlap mutant M34, input-prefix-reference
  mutant M35, fullmode-superset mutant M36,
  zero-arg-notapplicable mutant M37, var-key-conditions
  mutant M38, overload-family-merge mutant M39,
  tlschema-notapplicable mutant M40, query-file-evidence
  mutant M41, helper-delegate-registration mutant M42,
  overload-exact-tier mutant M43, td-validation-needle
  mutant M44, pool-candidate-overlap mutant M45,
  first-arg-query-test mutant M46, sig-family-substring
  mutant M47, td-dialog-operational mutant M48,
  tlschema-unread-classification mutant M49,
  td-amount-operational mutant M50, tdapi-unqualified
  fallback mutant M51, tlfield-skipped-gate mutant M52,
  completeness-gate
  mutant M54, local-forwarding-check mutant M55,
  ser-array-global-leak mutant M56,
  local-NA direct-gate mutant M57, ser-array stem mutant
  M58, local-NA arity-block mutant M60,
  enumlike-credit mutant M61, scalar-converter mutant
  M62, type-family mutant M63, multipart-substring
  mutant M64, or-gate credit mutant M65,
  array-or credit mutant M66,
  ref-name mutant M67, field-exact mutant M68,
  member-census mutant M69)
  (extractor + comparator), baseline PASS.
- DOM provider fixes from independent HTML audit: fallback range
  extraction (bare/between/from-to/at-least/up-to-characters/
  arithmetic forms; byte units, ISO suffixes, conditional hex
  ranges excluded), integer always-consts, `is N by default`.
  Snapshot vs predecessor: 242 classified facts, 0 unclassified.

## Limitations

Current counts (HEAD): extractor suite 54 tests (10 compare
unit + 37 main + 5 compare_binary + 2 specimens), mutation
campaign 63/63, rustc warnings main 4 + compare 3 +
check_evidence 0; differential gate 28 cases. Checker-verified
properties: 21,056 argument+assessment properties.

Pinned documented IR: `research/p0/cpp/documented-ir.json`
(SHA-256 `0c4fb41e7cf8c01a8829870ad76f60fde86b4b13a180db16d156cfec5d67685b`,
provider output over frozen Bot API 10.5 HTML
`2d8be93c...bcb1` from teloxide-fork `docs/bot-api-10.5`).

- Typed evidence (Stage 1.2, partial): every argument-property
  verdict in the diff carries an evidence object
  `{rule, class: proven|heuristic|unknown, refs}`; the
  comparator asserts Equal/Different/NotApplicable only with
  class=proven, and the independent `check_evidence` binary
  re-validates class invariants, rule allowlist and ref
  resolution against the diff's own reads and the observed
  attestation (20,280 corpus properties pass; checker semantic
  predicates + documented-IR inventory). The checker
  also cross-resolves read refs against the observed IR,
  tdlib refs against observed rejects and dep refs against
  details, requires properties on field-bearing entries, a
  verdict allowlist, parseable @line refs and a
  rule-by-property matrix. Rules resting on global
  attestation (complete-absence x2 props), pattern-scan
  absence (deps.none), downstream-only attribution
  (presence.undocumented), lenient-only reads without
  downstream sentinel evidence (required.lenient-only)
  or potentially-conditional rejecting reads
  (operational.contradiction) are Unknown/heuristic
  until per-method evidence exists (Stage 1.3/1.4). Method-assessment
  properties (tl_field_types/tl_schema/return_type/multipart)
  carry evidence objects since the assessments pass:
  multipart predicates and scalar/array-tl return predicates
  are checker-verified; tl_schema/tl_field_types carry
  matrix+refs only (selection/compat semantics deferred to
  S1.5 dispatch-bound facts - recorded limitation, never
  described as fully checked proven). The any-true superset
  return path is Unknown/heuristic (26 verdicts) until
  dispatch-bound provenance exists. Bounds min/max
  sub-verdicts are checker-derived independently.

- `method_assessments` (multipart/return_type per method) are
  coverage metrics, not diff entries; they carry no
  manual_classification by design. Manual coverage applies to
  all diff entries under both legacy-status and v2-overall
  definitions (2,462 manual keys).
- Typesig-tier overload selection caveats (re-verified at
  14b82cb): the no-family-match fallback merges all named
  overloads where the previous rule excluded them (strictly
  wider, safe direction); the self-delegation closure is
  depth-bounded (4 hops) and could miss a hypothetical
  delegation whose only call-site shape fails both exact and
  family-prefix matching (none occurs on this corpus - 0
  verdict flips measured); template-instantiation clouds
  (get_array<T> sites carry empty typesigs) merge by
  arity:family as before.

- Static extraction only: downstream validation inside TDLib is
  marked insufficient-evidence, never assumed. Bounded
  exceptions record provenance: the chat-member ban class
  (`banChatMember`, `setChatMemberStatus`) traces
  DialogParticipantManager rejects, the send class
  (`sendMessage`, `sendMessageAlbum`) traces
  MessagesManager::send_message/send_message_group
  Status::Error rejects, and the edit class
  (`editMessageText/Caption/Media/LiveLocation/
  ReplyMarkup`) traces MessagesManager::edit_message_*
  message-state rejects (provenance only - those methods'
  chat_id/message_id operational verdicts already rest on
  server-gate evidence; checklist/widget-data edit paths
  go through other actors and are outside the class),
  into per-method `tdlib_validation` IR facts
  (text-scanned, brace-counted) surfaced in method
  assessments. Verdict integration is confined to the
  `operational` property: for required dialog arguments
  (chat_id/sender_chat_id), recorded rejects credit
  operational Equal (downstream dialog validation proven;
  sender_chat_id participant-existence is branch-dependent
  - basic-group unban path skips it, type validation holds
  in all branches; send-class chat_id credit has analogous
  branch exceptions - paid-broadcast force-creates the
  dialog and business_connection_id routes to
  sendBusinessMessage instead of sendMessage - while the
  default path is pinned-validated); the `required`
  property is deliberately not credited - tdlib rejects
  do not prove argument presence-requiredness. The
  delete/forward class (`deleteMessages` ->
  delete_messages, `forwardMessages` -> forward_messages)
  is provenance-only: its literal rejects validate
  message_ids (already operational-Equal via server
  evidence), while chat_id validation goes through
  non-literal helpers (check_dialog_access /
  get_message_send_options), so no credit fires. The
  chat-management class (`setChatTitle`/`setChatPhoto`/
  `setChatDescription`/`setChatPermissions` ->
  DialogManager setters, `leaveChat` ->
  set_dialog_participant_status) traces literal dialog
  rejects (Chat not found / type / rights), crediting
  chat_id operational for those six methods. The
  pin/forum class (`pinChatMessage`/`unpinChatMessage` ->
  pin_dialog_message, `unpinAll*` ->
  unpin_all_dialog_messages, forum-topic constructors ->
  ForumTopicManager) is traced likewise; pin facts are
  provenance-only by construction (their sole literal
  reject validates only_for_self mode, excluded from
  credit by ctor), while forum rights rejects credit
  chat_id operational for the forum methods. Invite-link
  constructors (`createChatInviteLink`/
  `createChatSubscriptionInviteLink`/
  `replacePrimaryChatInviteLink` -> export_dialog_invite_link
  (+impl hop with no literal rejects),
  `editChatInviteLink`/`editChatSubscriptionInviteLink` ->
  edit_dialog_invite_link, `revokeChatInviteLink` ->
  revoke_dialog_invite_link) are provenance-only like pin:
  their literal rejects validate pricing/member-limit/
  link text, dialog validation is the non-literal
  can_manage_dialog_invite_links check, so no credit
  fires. The story class (`postStory` ->
  StoryManager::send_story (Chat-not-found/rights literal
  rejects; no documented chat_id arg on postStory -
  repostStory's from_chat_id operational rests on server
  gate evidence), `editBusinessStory` ->
  StoryManager::edit_business_story, `deleteBusinessStory`
  -> BusinessConnectionManager::delete_business_story
  (zero literal rejects, non-literal checks)) is
  provenance-only. The stars/gifts class (`sendGift` ->
  StarGiftManager::send_gift (rejects validate gift
  existence for non-bot senders only - the price-map check
  is skipped for bots, so no gift_id credit),
  `refundStarPayment`/`editUserStarSubscription` ->
  StarManager (zero literal rejects, non-literal user
  checks), `giftPremiumWithStars` -> gift_premium_with_stars
  (zero literal rejects at level 1; its deeper hop
  check_payment_amount has literal amount rejects, which
  credit star_count operational - amount validation
  proven, presence-requiredness still not credited)) is
  provenance-only except that single amount credit; the
  star_count name guard is global (positional binding to
  giftPremiumWithStars is pinned-proven on this corpus,
  not enforced by the comparator code itself).
  The business class (`setBusinessAccountName`/`Bio`/
  `Username`/`GiftSettings`/`getBusinessAccountStarAmount`/
  `transferBusinessAccountStars`/`readBusinessMessage`/
  `deleteBusinessMessages` -> BusinessConnectionManager;
  profile-photo ctor goes through UserManager and stays
  outside) is provenance-only: connection validation is
  the non-literal check_business_connection TRY_STATUS in
  every body, literal rejects validate username/stars/
  message-count only. The answer-query class (`answerCallbackQuery` ->
  CallbackQueriesManager::answer_callback_query (dispatch
  only, zero literal rejects), `answerShippingQuery` ->
  answer_shipping_query (rejects validate shipping
  options; that arg's operational stays Different via the
  non-required reject branch, query-id credit blocked by
  name/dialog gates independent of the ctor exclusion),
  `answerPreCheckoutQuery` -> answer_pre_checkout_query
  (dispatch only)) is likewise provenance-only: query-id
  validation is backend-side, no credit fires. The
  trace extends deeper along the Channel paths:
  set_channel_participant_status, then its impl and
  restrict_channel_participant (recorded under `deeper`,
  literal-code rejects only - error forwarding excluded,
  multiline calls parsed), terminating at the nested
  EditChannelAdminQuery/EditChannelBannedQuery RPC
  dispatchers whose send() bodies contain no literal
  rejects (errors arrive via on_error forwarding from the
  Telegram backend - the proven trace boundary).
- Downstream expansion is a memoized call-graph fixpoint over
  Client methods (budget 800 functions / 32 waves; exhaustion is
  a diagnostic, never silent). Delegate facts are split per
  overload (arity + first-param family + typesig): at merge,
  only overloads of the callee whose family matches a recorded
  call-site first-arg family in the method (collected over the
  whole delegate tree first) are merged; fuzzy-filter sibling
  declarations in the same dump keep their historical merged
  attribution. Wrong-overload reads (e.g. get_location's
  JsonObject parser attributed to answerInlineQuery) no
  longer surface as method arg diffs. Overload selection is
  tiered by call-site evidence: exact full-typesig match,
  then per-arg family-prefix, then first-arg family; a tier
  narrows only when it accounts for every recorded call site
  of the callee, and sibling-overload self-delegation pulls
  the delegated overload in (get_input_media JsonValue ->
  JsonObject). Same-family pairs whose call-site typesigs are
  argued through remove_reference wrappers or omitted
  defaults fall through tiers conservatively. Helper-read
  call sites (get_input_*(query.get(), "field")) also register
  the helper as a delegate, so nested reads inside helper
  bodies merge downstream (including same-arity overload
  variants whose read cannot be attributed to one signature -
  get_input_paid_media's Query*+Slice/JsonValue pair - via
  variant delegate registration; merge selection is tiered
  (exact typesig -> family-prefix -> first-arg family, each
  tier requiring full call-site coverage, plus sibling
  self-delegation closure));
  parser lambdas passed to get_array_generic are walked when
  present in dumps (census at 14b82cb: 216 LambdaExpr across
  194 unique handler dumps - 227 counted per-method with
  shared handlers double-counted - every lambda-body Client
  callee already in
  IR call_sigs/delegates - only operator callees absent; all
  6 PromiseCreator::lambda callback classes have their
  lambdas in dumps). Remaining opaque flows are continuations
  invoked from outside Client.cpp (TD-core PromiseCreator
  invocation, WebhookActor) with no syntactic call site in
  traced dumps.
- JSON-object field reads inside get_input_* parsers are counted
  as downstream reads of the handler, not attributed per-field
  to the top-level method.
- Pending-query answer flows reached only through TDLib update
  registration are traced only where the answering function
  dispatches on `method() == "name"` comparisons (branch
  attribution); other indirect flows (continuations invoked
  from outside Client.cpp, std::function chains with no
  syntactic call site in traced dumps) remain a diagnosed
  boundary - lambda bodies present in dumps are walked.
- Any-true superset evidence is generic: any literal `true`
  bool arg in a Json* construction subtree marks that
  serializer any-true for the method. Since the assessments
  evidence pass these verdicts are Unknown/heuristic (26
  former Equals: 24 via JsonMessage need_reply=true, plus
  getChat/getMe genuine mode bools) - the provenance is
  any-true-in-closure, not dispatch-bound, pending Stage 1.5
  positional provenance from the extractor.
  The return_* text scan likewise credits any `return_*`
  token in a callback class body (brace counting ignores
  strings/comments); on this corpus all credited tokens are
  genuine send_closure/direct calls, with two spurious
  trailing-underscore members dumping empty.
- Var bindings for gate/positional tracing are keyed by
  variable NAME (scope-blind): a lambda parameter sharing the
  outer variable's name inherits its field binding. On the
  pinned corpus every observed case is the gate resolution of
  that same documented field, but the mechanism does not
  distinguish shadowed scopes.
- tl_field_types Unknowns: 35/194 - partial comparisons
  (compared fields exist, but at least one present-on-both-
  sides field was skipped unevidenced: enum-like without
  conversion evidence, reference mismatch, or-kind without
  resolving gate). Equal requires skipped_unknown=0.
  NotApplicable former Unknowns are by pinned evidence:
  8 zero documented args (vacuous), 3 server-local webhook
  methods with no TL ctor anywhere in td_api.tl,
  getUpdates (handler consumes offset/limit/timeout/
  allowed_updates locally in the long-poll path @17704;
  downstream setBotUpdatesStatus carries server-internal
  pending_update_count only - zero overlap, primary/direct
  pools empty), and getMyDefaultAdministratorRights
  (sole doc arg for_channels read locally @14455 as the
  callback branch selector; matched getUserFullInfo
  construction traces only my_id_ - zero compared fields,
  vacuous). Caveat: the local-consumption test counts
  downstream reads and does not by itself prove
  non-forwarding; it now additionally requires that no
  primary construction of the matched ctor traces a
  documented arg (forwarded traces block the NA). Negative
  claims (required/operational/multipart absence) require
  reads-present AND a positive completeness attestation in
  the observed IR (`analysis_attestation`: downstream
  fixpoint and callback BFS closed, pins verified;
  missing attestation is incomplete, never complete).
  Numeric oracle scope: exact i128/Fraction guards cover
  conjunctive positions only (root, properties values, items
  as a single schema or tuple entries, additionalItems only
  for tuple tails, additionalProperties without patterns,
  and allOf). Equality is gated by raw-token simulation of
  exact decimal, Python numeric, Rust cmp::equal, scalar-const
  epsilon, and type:integer behavior; uniqueItems arrays over
  15 elements also model the HashedValue signed-zero hash
  partition. Numeric bounds/multipleOf under non-conjunctive
  applicators or patternProperties, numeric
  additionalProperties beside non-empty patterns, exclusive
  bounds with integers outside u64/i64, $ref keys, float-form
  bound/multipleOf divisors, out-of-i128 integers, exponent
  overflow/non-finite/underflow floats, and floats at or above
  the exact 2^127-2^75 band are Unsupported in every lane
  (Stage 1.6 sentinel, never a rounded bool; scans are
  string-aware and mirrored across lanes). Zero mantissas are
  exact zero for any exponent. Query-first Client-method callees now
  register as delegates (client-method set from
  Client.cpp), closing the update_allowed_update_types
  expansion gap. The Query-first test is type-precise:
  after unwrapping cast/cleanup and Slice/string
  conversion constructions, the first argument must itself
  be Query-typed or a member call on a Query-typed receiver
  (substring fallback only when no type is recorded).
  send_request no longer registers via callback_query_id
  substring accidents. The Query-type test is token-aware
  (identifier token equals Query/PromisedQueryPtr), so
  InputInlineQueryResult-typed arguments do not classify
  as Query in helper families or delegate registration.
  Depth-2/3 nested positional stitching is implemented
  (unanimous-mapping rule, subtype frontier, branch-guard
  tie selection, gate-resolved member tracing for
  supergroup_id -> chat_id and business_connection->id_,
  delegate param-name tracing).
- Branch guards are polarity-blind branch markers (the
  comparator uses only non-emptiness): negated conditions
  (`button==nullptr`, `!business_connection_id.empty()`)
  record the field the same as positive ones. Downstream-
  merged constructions may also carry delegate-local guards
  (`object`, `supergroup_info`) that are not host documented
  fields; guard selection accepts any non-empty guard -
  inert on this corpus (matched ctor changed only for
  sendLocation/setMyDefaultAdministratorRights), recorded
  as a latent residual.
- The supergroup_id member trace does not verify the receiver
  expression's provenance (any `->supergroup_id` in a handler
  that bound chat_id traces to chat_id): exhaustive sweep of
  the pinned corpus shows all credited sites are genuine
  gate-resolved chat flows, but the rule is name-based.
- Depth-2 traced constructions include inert `object`-named
  traces from delegate JsonObject receivers (no documented
  arg is named `object` on this corpus; verifier-swept, no
  verdict impact, unanimity rule drops conflicts).
- Delegate origin labels come from dump-filter names: the
  `Client::get_chat` filter also matches `get_chat_member`
  bodies, so @9888 constructions carry origin `get_chat`
  although the containing function is `get_chat_member`.
  Their one verdict-relevant credit (getChatMember
  tl_schema) is independently pinned-substantiated, and the
  same trace keys (`effect_id`, `story_id`, `topic_id` param
  names for differently-named documented fields) are inert
  no-ops elsewhere.
- Delegate dumps/constructions are merged by callee NAME:
  overloads of one delegate (e.g. get_location Query vs
  JsonObject) both appear in a caller's construction list.
  Verdict-neutral on this corpus because both overloads now
  trace identical fields at identical positions (verified),
  but per-method construction lists are not call-site-exact
  provenance.
- The nested BFS frontier expands structurally before the
  per-group provenance check (strict-variant replication:
  identical verdicts). Depth-1 positional map now carries
  the same sig/direct filter as depth-2 (measured: zero
  verdict changes on this corpus - all depth-1 credits were
  already direct or sig-matched).
- Downstream-unioned converted_fields carry no per-entry
  provenance and include delegate-internal names that never
  collide with documented args on this corpus (verified by
  adversarial sweep: every credited instance has a pinned
  conversion producing the claimed TL type). A coinciding
  junk name on a future corpus could false-credit a skip
  point; handler-local conversions are provenance-exact.
- Object correspondence uses serializer class-name matching;
  nested/generic serialization paths appear as
  insufficient-evidence.
