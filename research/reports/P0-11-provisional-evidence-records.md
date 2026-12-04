# P0-11 — provisional evidence records for five documentation specimens

Date: 2026-12-03 UTC. Status: **research-only; representation policies B012/B013
decided; author self-review completed; second-person review pending; no Telegram
contract accepted; no production parser selected; P1 remains blocked.**

This spike tests whether the five specimens named in `docs/p0.md` can be
represented as deterministic provisional evidence records with source-line
provenance and explicit `present`, `unknown`, `unsupported` and `error`
states. It reuses the already hash-pinned `tba-parser` and GramIO projections;
no parser was re-run, no network request was made and no code was added to
`src/`.

The result is a technical precursor to the proposed `P1-DOCS-EVIDENCE-01`, not
that slice and not an approval of it. The maintainer direction recorded in the
P0-07 draft authorizes continued P0 evidence work only.

## Representation decisions

On maintainer direction, the two open representation questions are recorded as
engineering policy in [`docs/decisions.md`](../../docs/decisions.md):

- **B012 — literal `True`:** optional `boolean` with `const: true`; never a
  `default: true`. A default fills absence, while a literal/const applies only
  when the field is present. `tba-parser`'s `default: true` projection remains
  a diagnostic; GramIO's `const: true` projection matches the policy. A future
  Teloxide-facing mapping must preserve absence separately from present-true.
- **B013 — conditional requiredness:** requiredness comes only from the Required
  column. Prose-only conditions remain `unsupported` and are neither promoted
  to unconditional requiredness nor flattened to unconditional optionality.
  A field with an unstructured condition is not fully specified.

These decisions fix the shape of evidence records, not the underlying Telegram
contract. They do not review every fixture value, close any incident, select a
parser, or authorize P1.

## Inputs and pins

| Input | Pin | SHA-256 |
|---|---|---|
| Bot API HTML capture | `https://core.telegram.org/bots/api`; 2026-12-02 18:18:16 UTC; 912,807 B; version claim Bot API 10.5 / 2026-11-22 | `71dc0ac3f493a0b136eea1e836784ed755f73bff7ac2ddee04e5ffffa6c399e1` |
| `tba-parser` projection | `teloxide/tba-parser@b28b23b983ddd9ae616e699f2b3792c833bc9868`; 194 methods, 426 objects | `edb6fa2edd63125b74c8f66125a5af0073507723ad78af0dac5cb69055732127` |
| GramIO projection | `gramiojs/schema-parser@1eceae5b6adb8e7f7618a80e533404591f79dad6`; 194 methods, 429 objects including three synthetic wrappers | `ae794b60cd839172bf35b4625cfd1332ef774b9a55b3b5180d5797fb15ee6331` |
| Golden specimen fixture | `research/p0/semantics/specimens.json`; manually authored for this exact capture | recorded in the manifest after finalization |

The HTML is a hash-pinned capture of a mutable URL, not an atomic or
publisher-signed release snapshot. Raw bytes, full parser outputs and the
external checkouts remain ignored under `target/research/`; redistribution
rights for the documentation are unresolved.

## What was built

`research/p0/semantics/extract_evidence.py` reads the two projections and the
captured HTML, verifies the pinned hashes and the fixture's line anchors, and
emits a canonical JSON document. It does not parse HTML into a schema and does
not retain descriptions. The tracked fixture records only specimen/field names,
short type tokens, requiredness, selected constraints and source line numbers.

The fixture is deliberately independent of both parsers: its values were read
from the captured table cells, then compared with the two projections. This is
an independent golden for this capture, but it has only an author self-review
and is not a Telegram normative contract. A parser disagreement is preserved as a
diagnostic; it is not resolved by a vote or by preferring `tba-parser`.

The record has one entry per specimen. Each field records `required`, `type`
and any available `default`, `range`, `length`, `literal_true`, `condition` or
`semantic_markers` facet. A facet carries its state, expected value, the two
observations, a comparison result and its provenance basis. `unknown` is not
absence. `unsupported` keeps prose conditions opaque rather than turning them
into a lower bound, a default or a requiredness claim.

## Results

Scope: **5 specimens, 36 fields, 3 method returns, 3 methods, 2 objects.**

- Field names and order: 36/36 match the golden fixture in both projections.
- Requiredness: 36/36 fields agree with the golden fixture and with each other.
- Normalized type shape: 36/36 fields and 3/3 returns agree in both
  projections.
- Multipart classification: 3/3 methods agree (`false` for all three).
- `getMe` parameters: both projections contain zero parameters, matching the
  explicit “Requires no parameters” sentence. This is an explicit absence, not
  an unknown.
- Facet observations: **85 present, 5 unsupported, 0 unknown, 0 error**.
- Comparisons: **83 agree, 2 role conflicts, 5 not comparable, 0
  value disagreements.**
- Diagnostics: **7**, broken down below.

| Diagnostic | Count | Paths |
|---|---:|---|
| `literal_true_projected_as_default` | 2 | `User.is_premium`, `User.added_to_attachment_menu` |
| `conditional_required_prose_unsupported` | 2 | `sendMessage.chat_id`, `sendMessage.direct_messages_topic_id` |
| `prose_constraint_not_machine_readable` | 1 | `getUpdates.timeout` |
| `one_sided_semantic_marker` | 2 | `getUpdates.allowed_updates` (`updateType`), `sendMessage.text` (`formattable`) |

The two literal-true paths are a role conflict, not a type disagreement:
`tba-parser` emits `boolean` with `default: true`; GramIO emits `boolean` with
`const: true`; the captured Type cell is `True`. Under **B012**, the accepted
representation is optional `boolean` + `const: true`; the value is the same, but
a default that fills absence is not equivalent to a literal/constant that holds
when the optional field is present. For a future Teloxide-facing schema this
distinction must survive: absence must not be silently replaced by `true`.

`sendMessage.chat_id` and `direct_messages_topic_id` are marked optional in the
Required column, while the description adds conditions under which they are
required. Both projections retain `required: false`; neither structures the
condition. Under **B013**, the record keeps requiredness `present` (the table
cell) and the condition `unsupported` (the prose). A future adapter must not
flatten this to an unconditional optional field without a diagnostic.

`getUpdates.timeout` has an explicit default `0` and a prose statement that it
“should be positive”; the table exposes no formal minimum. The record keeps the
default and marks the prose range `unsupported`. `getUpdates.limit` is stronger:
both projections and the golden fixture agree on default `100` and range
`1..100`. `sendMessage.text` agrees on length `1..4096`; GramIO additionally
emits a `formattable` marker that `tba-parser` does not, so the marker is
recorded as one-sided and not accepted.

The three return types are `getUpdates -> Array<Update>`, `getMe ->
BotFullInfo` and `sendMessage -> Message`; both projections agree on all three.
`User` and `LivePhoto` each contribute eight field records with matching
requiredness and type shapes.

## Author self-review — 2026-12-03

`research/p0/semantics/review_specimens.mjs` re-parses the same captured HTML
with cheerio 1.0.0 from the pinned GramIO checkout. It first checks that the
supplied HTML matches the fixture's declared capture SHA-256 and byte length. It
does not read either schema projection and does not use the fixture's values as
parser input. cheerio's parse5/htmlparser2 stack is also used by the GramIO
harness, so this is an independent re-parse but not an independent parser
implementation; shared-parser risk remains. The compact result is
`research/results/specimen-self-review-2026-12-03.json`.

Verified against the raw table cells:

- 5/5 headings and description lines; 36/36 field names and order.
- 36/36 field source lines, declared type strings and requiredness.
- 36/36 `required_basis` labels. For method parameters these are checked against
  the Required column; for objects the label records derivation from the
  description's `Optional` prefix, since the docs have no Required column there.
  It is a derivation label, not an additional independent docs fact.
- 36/36 recorded facet sets for `type`, `default`, `range`, `length` and
  `literal_true` equality. `condition` and `prose_constraint` facets are checked
  only for presence and `unsupported` state; their prose-derived value/basis
  labels remain manual interpretations and are not re-derived.
- 3/3 returns and return source lines; the explicit `getMe` no-parameters
  sentence and its source line.
- **0 mismatches** in the recorded scope.

This is a **self-review by the fixture author**, not a second-person review.
The fixture status now records that distinction.

The re-parse also exposed coverage gaps that are not value mismatches:

- Prose constraints not represented as facets: `getUpdates.offset` ordering and
  negative-offset semantics; the 52-significant-bit representation caveat on
  `User.id` and `LivePhoto.file_size`; applicability of
  `sendMessage.message_thread_id`, `message_effect_id` and
  `suggested_post_parameters`; the paid-broadcast rate/fee statement; and
  `allowed_updates` empty-list/previous-setting behavior.
- Units and transport are not modeled: timeout/duration seconds, width/height
  pixels, file size bytes, “after entities parsing” for `text`, the `@username`
  form of `chat_id`, and JSON-serialized list/object transport for several
  parameters.
- `multipart` is a derived classification from the absence of file-upload
  parameters, not a documentation table cell. The evidence record now labels
  its basis accordingly.

These gaps mean the fixture is a verified **selected-facet** fixture, not an
exhaustive semantic model. They must be either added or explicitly excluded
before any Teloxide-facing mapping treats it as a baseline.

## Consequences and limits

- This is useful evidence that the two already-measured projections agree on
  the structural surface of the five specimens. It does not establish
  completeness, Telegram correctness, or a production parser choice.
- B012/B013 fix the first two concrete semantic representations that a future
  Teloxide mapping must preserve or explicitly reject. No mapping was attempted
  here because Teloxide has not been pinned or approved for modification.
- The fixture is manually authored. Its recorded values passed an author
  self-review, but no second-person review has been completed; only the two
  representation policies have maintainer direction. Its line numbers are valid
  only for this exact capture. The parser lineages remain partly shared, so
  agreement is not independent confirmation.
- No raw descriptions are retained in the tracked fixture or result. The
  source line numbers and short type tokens are provenance aids, not a
  redistribution of the documentation.
- The run requires the ignored capture and pinned parser outputs. A clean
  checkout cannot reproduce it without those external inputs.

## Reproduce

```sh
python3 research/p0/semantics/extract_evidence.py \
  --html target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body \
  --tba target/research/p0-docs-extraction/tba-parser-final-check2-output.json \
  --gramio target/research/p0-docs-extraction/gramio-tracked-harness-output.json \
  --output research/results/provisional-evidence-specimens-2026-12-03.json

python3 -m unittest discover -s research/p0/semantics -p 'test_*.py' -v
```

The first command verifies the pinned input hashes and every fixture source
line before writing. The second command runs the fixture-level tests and, when
the external inputs are present, the full pinned-input summary test.

## Next smallest task

Second-person review of the self-reviewed fixture, and a scoped decision on the
unrecorded prose/unit/transport facets listed above. The representation form is
fixed by B012/B013, but the fixture is not yet an exhaustive semantic model.
That work remains part of P0-07; it is not an authorization to start P1.
