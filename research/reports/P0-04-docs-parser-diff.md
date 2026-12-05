# P0-04 — documentation parser differential

Date: 2026-12-03 UTC. Status: **same-input field-level comparison reproduced;
no parser selected; no Telegram contract facts accepted**.

This report compares existing third-party documentation parsers. It does not
implement or select the production documentation adapter. P0-07 review remains
pending and P1 remains blocked.

## Input and execution status

The three runnable parsers received the same local HTML bytes:

- URL: `https://core.telegram.org/bots/api`
- Captured: 2026-12-02 18:18:16 UTC; 912,807 bytes
- SHA-256: `71dc0ac3f493a0b136eea1e836784ed755f73bff7ac2ddee04e5ffffa6c399e1`
- Claimed docs version: Bot API 10.5 / 2026-11-22

This is a hash-pinned capture of a mutable URL, not a signed/atomic Telegram
release snapshot. Captured bytes, parser checkouts, full schemas and logs remain
ignored under `target/research/`; no Telegram request was made during these
replays.

| Parser | Exact source revision | Result on the common input |
|---|---|---|
| `teloxide/tba-parser` | `b28b23b983ddd9ae616e699f2b3792c833bc9868` | **Executed, exit 0** twice; 194 methods and 426 objects; both tracked-runner output hashes `edb6fa2edd63125b74c8f66125a5af0073507723ad78af0dac5cb69055732127`. Version claim `10.5.0`. A tracked first-party harness patch exposes its existing `WithMultipart` classification, docs links and local-file input; pinned upstream parser modules were not edited. |
| `gramiojs/schema-parser` | `1eceae5b6adb8e7f7618a80e533404591f79dad6` | **Executed, exit 0** twice in a network-isolated namespace; output hashes `ae794b60cd839172bf35b4625cfd1332ef774b9a55b3b5180d5797fb15ee6331`. 194 methods; 429 output objects, including three synthetic `APIResponse*` wrappers; 426 documented types after excluding those wrappers. Version claim 10.5, dated 2026-11-22. |
| `ark0f/tg-bot-api` | `8537bb4d61c50594fa67b412f77f3246a0ebda51` | **Execution error, exit 1**, repeated: `ParseIntError { kind: InvalidDigit }`; no output schema. Error log SHA-256 `dfb15498e9761aa31a4ab521cf5a2fdf91017e1712c541bc42487b19a9eddf52`. A separate isolated diagnostic on the same input located the invalid integer token `invoice_payment` while parsing `TransactionPartnerUser.subscription_period`. This is a parser failure on this corpus, not evidence that the object/field is absent. |
| aiogram Butcher | No verified source pin, license, or lock | **Not executed / not comparable.** The audited source was unavailable; generated SDK entities are not a parser run on this input. |

The two successful parsers have partly shared lineage: `tba-parser` and Ark
contain byte-identical `extractor.rs` (SHA-256
`17a928872315fa0a96ce19baa0d56d30c0e6444f5f68c9a76687ae633418de96`), and
GramIO's sentence parser is ported from the same parser family. Their agreement
is finite extraction evidence, not independent confirmation or a vote.

## Same-input findings

The permitted compact result is
[`../results/docs-parser-differential.json`](../results/docs-parser-differential.json);
its SHA-256 is recorded in
[`../manifests/p0-docs-extraction-2026-12-03.toml`](../manifests/p0-docs-extraction-2026-12-03.toml).
It lists discrepancy paths and structural shapes, but not raw HTML,
descriptions, full parser outputs, or enum/default values.

### Names, fields, and transport

- Method names: **194/194 same**. The common projection compares **997
  arguments**, with no argument-name, requiredness, or method-name differences.
- Documented object names: **426/426 same** after excluding GramIO's three
  generated wrappers. The common projection compares **1,992 fields**, with no
  field-name or requiredness differences.
- The tba-parser local projection exposes `MethodArgs::WithMultipart`;
  GramIO already provides the corresponding marker. **31 methods are marked in
  both outputs, with no multipart-name disagreement.**
- Descriptions are compared separately, not normalized into accepted
  semantics. Of method descriptions, 191/194 are byte-equal; the other three
  differ beyond whitespace. Of documented-object descriptions, 394/426 are
  byte-equal, 29 more match after whitespace collapse, and three differ beyond
  whitespace. Method-parameter descriptions are byte-equal for 987/997 pairs;
  two more match after whitespace collapse, and eight differ beyond whitespace.
  Object-field descriptions are byte-equal for 1,957/1,992 pairs; six more
  match after whitespace collapse, and 29 differ beyond whitespace. The compact
  result records paths but no description text. These counts do not classify
  prose differences as contract defects.
- Link fragments match for all **194/194 methods** and **426/426 common
  documented objects**; no missing common link or fragment mismatch was found.
  A separate GramIO-internal check found 1,151 resolved references, with no
  reference/target anchor mismatch or missing target anchor. The seven
  unresolved references are the `Currencies` entries already attributed to
  omitted input.

### Structural type and object-shape differences

- **2 method parameters** are `string` in tba-parser and `Currencies` references
  in GramIO: `createInvoiceLink.currency` and `sendInvoice.currency`.
- **30 object fields** differ structurally:
  - 25 are `string` in tba-parser and `InputFile | string` in GramIO
    (upload-capable fields; every path is in the JSON result).
  - 5 currency fields are `string` in tba-parser and `Currencies` references in
    GramIO.
- GramIO's local run intentionally omitted the separate `currencies.json`
  input. Its seven total `Currencies` references (the two method parameters
  above and five object fields) therefore have no corresponding object in that
  output. They are reported as **unresolved due to omitted input**, not as
  resolved references or a Telegram fact.
- Version metadata also differs in representation: tba-parser reports SemVer
  string `10.5.0`; GramIO reports structured major/minor `10.5` and release date
  `2026-11-22`. The major/minor claims match. The tba-parser projection also
  contains `recent_changes`; GramIO has no corresponding top-level property.
- `InputFile` is `unknown` in tba-parser and `file` in GramIO; this is the one
  object-level shape mismatch. GramIO's three `APIResponse*` objects are
  synthetic wrappers absent from tba-parser.
- The **29 common union objects** have matching variant type shapes; zero
  union-variant mismatches were measured.
- The `sendMessage.chat_id` prose condition remains unstructured in both
  outputs. Agreement here is not evidence that conditional parameter semantics
  have been fully extracted.

### Annotation differences (not normalized away)

- For **279 object fields** and **114 method return types**, tba-parser emits a
  `default` annotation while GramIO emits `const`; the compared values are equal
  in every one of these pairs. The comparator deliberately keeps “default” and
  “literal constant” as different roles. This does **not** establish whether
  either projection models Telegram correctly.
- Enum annotations differ at three method paths:
  `createNewStickerSet.sticker_type`, `postStory.active_period`, and
  `repostStory.active_period`; and four object-field paths:
  `InputRichBlockListItem.type`, `KeyboardButtonRequestManagedBot.suggested_username`,
  `RichBlockListItem.type`, and `VideoQuality.codec`. Exact values are omitted
  from the tracked report because raw-doc redistribution rights are unresolved.
- Additional one-sided default metadata:
  - tba-parser only: `answerCallbackQuery.show_alert`;
    `ReplyKeyboardMarkup.is_persistent`,
    `ReplyKeyboardMarkup.one_time_keyboard`, and
    `ReplyKeyboardMarkup.resize_keyboard`.
  - GramIO only: `InputProfilePhotoAnimated.main_frame_timestamp` and
    `InputStoryContentVideo.cover_frame_timestamp`.
- The comparable minimum/maximum and string-length annotations matched:
  method parameters include four min/max pairs and 54 min/max-length pairs;
  object fields include 42 min/max-length pairs. No mismatch was observed for
  these overlapping annotations in this capture.
- GramIO emits additional semantic markers: 54 `formattable`, 4 `markup`, and
  3 `updateType`. The paired projection records 28 method-field and 29
  object-field semantic markers only on the GramIO side; object-level `markup`
  markers are also absent from tba-parser's model. These are output-model
  differences, not accepted API semantics.

### Comparator verification

Independent static review found four defects in the first tracked comparator:
Python equality conflated booleans and numbers; `dict.get`-based extraction
dropped explicit `null` and empty arrays; dictionary construction silently
overwrote duplicate names; compact discrepancies lost nested annotation
locations. The comparator now:

- uses recursive JSON-aware equality (`true` differs from `1`, while `1` and
  `1.0` remain numerically equal);
- preserves key-present `null` and empty enum values where the source projection
  distinguishes presence. The GramIO JSON projection can express that
  distinction. In the tba-parser projection, Rust `Option::None` serializes as
  `null` and `one_of` is a `Vec` that serializes as `[]` even when no enum was
  parsed, so those TBA sentinels remain unknown/absent rather than being
  promoted to explicit source facts;
- rejects duplicate method/object/argument/field names as structured
  `invalid_input_projection` defects, with occurrence indices, before comparing;
- retains `annotation_path` (and both sides of default/const pairs) in full and
  compact discrepancy records.

Nineteen synthetic tests pass on Python 3.14.10, including regression cases for
all four findings. Re-comparing the same hash-pinned projections retained the
aggregate findings: two method and 30 object-field shape differences, three
method and four object-field enum differences, and 279 same-value
default/const pairs. The historical compact result remains unchanged; the
reviewed output with exact nested paths is
[`../results/docs-parser-differential-comparator-review-2026-12-03.json`](../results/docs-parser-differential-comparator-review-2026-12-03.json).

Projection hashes are pinned by default in `compare_outputs.py`; its compact
JSON is generated from the two locally retained outputs. The tracked first-party
runners were checked against clean pinned source copies: the updated tba-parser
runner produced the same output hash twice; GramIO output matched its prior
reruns byte-for-byte; the Ark wrapper compiled and
reproduced the same parse error. The tba-parser patch only projects existing
parser facts (including existing docs links) and changes its runner to
local-file input; it is not a parser correction. An initial fresh-copy runner
attempt exited 101 because Cargo
treated the nested copy as part of this repository's workspace; the tracked
patch now adds an empty workspace boundary. Applying the complete patch to a
clean pinned copy then produced the same output hash as the earlier runs.

The local-file runner no longer needs `reqwest`; the tracked research-harness
patch now removes that direct dependency without changing upstream parser
modules. On the exact pinned source, an offline `cargo check` regenerated the
harness lock, followed by a locked offline run against the original capture.
The reduced lock has SHA-256
`5da2ab704722f8ff63a916d0825a3e61333d7fb968e49f7b654ef3cd50f65b26`, with 131
package entries versus 275 in the upstream lock; no `reqwest` package remains.
The projection SHA-256 remained exactly
`edb6fa2edd63125b74c8f66125a5af0073507723ad78af0dac5cb69055732127`. This is a
research-harness dependency reduction, not a parser adoption or a transitive
license approval; the reduced graph still needs its own license review.

## Reproducibility and limitations

- On a machine with the pinned external checkouts, harness patches and dependency
  caches already provisioned, the parser lanes and comparator can
  be replayed offline as follows. The capture and third-party checkouts are
  intentionally not present in a clean checkout:

  ```sh
  mkdir -p target/tmp
  export TMPDIR="$PWD/target/tmp"
  export CARGO_NET_OFFLINE=true
  export RUSTUP_AUTO_INSTALL=0
  ROOT="$PWD/target/research/p0-docs-extraction"
  CAPTURE="$PWD/target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body"

  patch -p1 -d "$ROOT/tba-parser" < research/p0/docs/tba-parser-projection.patch
  # Resolve/prune the research-harness lock offline after the patch removes reqwest.
  CARGO_TARGET_DIR="$ROOT/target-tba" \
    cargo +stable check --manifest-path "$ROOT/tba-parser/Cargo.toml" --offline
  cp research/p0/docs/gramio_local_html.mjs \
    "$ROOT/gramio-schema-parser/gramio_local_html.mjs"
  cp research/p0/docs/ark_local_html.rs \
    "$ROOT/tg-bot-api-exact/examples/p0_local_html_tracked.rs"
  patch -p1 -d "$ROOT/tg-bot-api-exact" \
    < research/p0/docs/ark-harness-dependency.patch

  CARGO_TARGET_DIR="$ROOT/target-tba" \
    cargo +stable run --manifest-path "$ROOT/tba-parser/Cargo.toml" \
      --locked --offline -- "$CAPTURE" "$ROOT/tba-parser-replay.json"

  bwrap --unshare-net --ro-bind / / --dev /dev --proc /proc \
    --bind "$ROOT" "$ROOT" --chdir "$ROOT/gramio-schema-parser" \
    node --experimental-strip-types gramio_local_html.mjs \
      "$CAPTURE" "$ROOT/gramio-schema-replay.json"

  set +e
  CARGO_TARGET_DIR="$ROOT/target-ark-exact" \
    cargo +stable run --manifest-path "$ROOT/tg-bot-api-exact/Cargo.toml" \
      --locked --offline --example p0_local_html_tracked -- \
      "$CAPTURE" "$ROOT/ark-replay.json" > "$ROOT/ark-replay.log" 2>&1
  ark_status=$?
  set -e
  test "$ark_status" -eq 1

  python3 research/p0/docs/compare_outputs.py \
    --tba "$ROOT/tba-parser-replay.json" \
    --gramio "$ROOT/gramio-schema-replay.json" \
    --output "$ROOT/docs-parser-replay.json" --compact
  sha256sum "$ROOT/tba-parser-replay.json" \
    "$ROOT/gramio-schema-replay.json" "$ROOT/docs-parser-replay.json"
  python3 -m unittest discover -s research/p0/docs -p 'test_*.py' -v
  ```

  Run the patch/copy setup only on isolated research copies; upstream parser
  modules remain unchanged. The Ark command is expected to exit 1 and produce
  no schema; the failure log hash is in the manifest. Do not turn that execution
  error into a missing/absent result.
- Replays used Rust/Cargo stable 1.100.1, Node 26.13.1 with native TypeScript
  stripping, and Python 3.14.10. Bun was unavailable. The GramIO invocation ran
  under `bwrap --unshare-net`; no network fallback or currency fetch was used.
- Parser source revisions and source-module hashes were checked against clean
  local checkouts. Package-level declarations are tba-parser/Ark `MIT OR
  Apache-2.0` and GramIO `MIT`; this is not a transitive license audit.
- Cargo locks and the npm harness lock were retained only under ignored
  `target/research/`. The tba-parser research-harness lock after removing
  `reqwest` has SHA-256
  `5da2ab704722f8ff63a916d0825a3e61333d7fb968e49f7b654ef3cd50f65b26`; the
  earlier 275-entry upstream lock remains unchanged. The npm lock hash is
  recorded, but dependency artifacts are not vendored or fully hash-pinned.
  The reduced Cargo graph has not yet received a transitive license audit. A
  clean checkout cannot reproduce the parser runs without the external capture,
  checkouts, and provisioned dependency caches.
- The compact result and harness do not establish completeness for arbitrary
  Telegram documentation, a normative Bot API schema, parser correctness,
  cloud behavior, or a production backend choice.

## Project parser status and next gate

The repository still has no production Telegram documentation parser:
`src/evidence.rs` is explicitly draft evidence vocabulary. No parser code or
Telegram semantics were added to `src/`. The production adapter/backend and
scope remain undecided; `docs/p0.md` and the repository contract prohibit P1
before P0-07 review. The next valid step is independent review and maintainer
disposition of the P0 evidence, including the unresolved parser defects,
lineage, redistribution, dependencies, and desired adapter scope.
