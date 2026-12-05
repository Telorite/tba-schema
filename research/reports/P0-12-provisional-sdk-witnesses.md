# P0-12 — external SDK witness comparison for the five specimens

Date: 2026-12-04 UTC. Status: **research-only; provisional; four external SDK
witnesses compared; every field absence is explained by the SDK's declared Bot
API version; no Telegram contract accepted; no production parser selected;
second-person review pending; P1 remains blocked.**

This report records a comparison of the same five specimens used by P0-11
(`getUpdates`, `User`, `getMe`, `sendMessage`, `LivePhoto`) against four
external SDK witnesses. It is a witness comparison, not a contract vote. SDK
agreement does not prove Telegram correctness, and SDK disagreement does not
by itself establish a defect.

The comparison used the existing manually authored fixture
`research/p0/semantics/specimens.json` without changing any fixture value. No
SDK was executed, no network request was made for this comparison, and no
Teloxide source was edited. The SDK declarations were read from the pinned
archives and each cited line was checked by
`research/p0/sdk-witnesses/verify_anchors.py`.

## Pins, versions and licenses

| SDK | Version | Declared Bot API | Tag / revision | License |
|---|---:|---:|---|---|
| aiogram | 3.34.0 | 10.5 | `v3.34.0` / `ef9db25b27e5ad9512c3dfc8c896301ad863a5ef` | MIT |
| python-telegram-bot | 22.8 | 10.0 | `v22.8` / `afb9fc4898a4c84d9766a9b5c9b2bf35da81bd1c` | `LGPL-3.0-only` metadata; `LICENSE.dual` permits GPLv3 or LGPLv3 |
| grammY | 1.48.0 | 10.5 | `v1.48.0` / `6388c2ad2a8e28b6cec54d586f74301a68ff4782` | MIT |
| `@grammyjs/types` | 5.2.0 | no independent claim | annotated tag `6d5b7eb…`, commit `e07aa4a99abf41cb24bd7e2cf6b532594bcf12c2` | MIT |
| telegraf | 4.16.3 | 7.1 | `v4.16.3` / `c591338a5b7396c57435d4b29383feea9be71dd5` | MIT |
| `@telegraf/types` | 7.1.0 | no independent claim | npm tarball, published 2024-02-19 | MIT |

Archive SHA-256 values are recorded in
`research/manifests/p0-sdk-witnesses-2026-12-04.toml` and in the canonical
result. The two TypeScript SDKs delegate their wire declarations to separate
packages: grammY pins `@grammyjs/types` exactly at `5.2.0`, while telegraf
declares `^7.1.0` and only its lockfile resolves `7.1.0`. The type packages do
not carry their own Bot API version claim.

The PTB license needs care: `pyproject.toml` declares `LGPL-3.0-only`, the
repository `LICENSE` contains GPLv3 text, and `LICENSE.dual` says either GPLv3
or LGPLv3 may be chosen. This report records the ambiguity; it is not a reuse
or redistribution approval.

## Result summary

| SDK | Fields present | Requiredness matches | Returns | Absent fields |
|---|---:|---:|---|---:|
| aiogram | 36/36 | 36/36 | 3/3 target-compatible | 0 |
| python-telegram-bot | 35/36 | 34/35 present | 1 target-compatible, 1 tuple, 1 version skew | 1 |
| grammY | 36/36 | 36/36 | 2 target-compatible, 1 narrowed | 0 |
| telegraf | 22/36 | 21/22 present | 1 target-compatible, 1 narrowed, 1 version skew | 14 |

Across the 144 SDK-field pairs, **129 are present and 15 are absent**. All 15
absences are explained by the SDK's declared Bot API version; none required an
`unknown` classification.

Of the 129 present pairs, **127 match the fixture's requiredness** and **2 do
not** (`sendMessage.chat_id` in PTB and telegraf). Both are pre-10.4 required
signatures, not evidence against the current optional cell. No present field
pair used an incompatible primitive or container family after explicit
normalization; the differences below are representation, version-skew,
prose-only or validation classes, not primitive-type contradictions.

Of the 12 SDK-return pairs, 7 are target-compatible (`getUpdates` arrays and
exact `getMe`/`sendMessage` targets), 1 is a tuple container, 2 narrow
`sendMessage` to `Message.TextMessage`, and 2 are the pre-10.5 `getMe` targets.
The three documentation return types and source lines are now checked against
the corresponding P0-11 fixture entries. The SDK return-type source anchors are
checked when the ignored trees are available, but `return_class` labels
(`exact`, `array`, `container`, `narrowed`, `version_skew`) are **manual
classifications**, not verifier-proved semantic judgments. The result marks
that basis for each return pair, and the verifier prints the limitation.

## All observed discrepancies

The classes below overlap in places; the counts are occurrences, not a single
discrepancy score.

### 1. Field and object absences are version skew

PTB 22.8 declares Bot API 10.0 and has no `sendMessage.ephemeral_message_parameters`;
ephemeral parameters arrived in 10.2 and the nested `EphemeralMessageParameters`
object in 10.3. This is one field absence.

telegraf 4.16.3 declares Bot API 7.1 and has 14 field absences: six
`sendMessage` fields added later, plus the whole eight-field `LivePhoto` object
added in 10.0. The six are `business_connection_id` (7.2),
`message_effect_id` (7.4), `allow_paid_broadcast` (7.11),
`direct_messages_topic_id` and `suggested_post_parameters` (9.2), and
`ephemeral_message_parameters` (10.2/10.3). The complete absence list with
per-path reasons is in the canonical result.

These absences are **not** negative evidence about the fields. A version-skew
witness must not be counted as a contradictory vote.

### 2. `getMe` return and `chat_id` requiredness are version skew

Bot API 10.5 split `BotFullInfo` out of `User` and changed `getMe` to return
`BotFullInfo`. aiogram and grammY follow that split. PTB 22.8 returns `User`;
telegraf returns `UserFromGetMe`, a local extension of `User` with three bot
fields. Both predate the split and are recorded as `version_skew`, not as
`BotFullInfo` witnesses.

Bot API 10.4 made `chat_id` optional for ephemeral replies. aiogram and grammY
declare it optional; PTB and telegraf still require it. That is the only
requiredness mismatch in the 129 present pairs.

### 3. Literal `True` is widened by both Python SDKs

The documentation Type cell is literal `True` for `User.is_premium` and
`User.added_to_attachment_menu`. aiogram and PTB declare `bool | None`; grammY
and `@telegraf/types` preserve optional `true`. This is a value-compatible
widening, but it loses the literal role. Under **B012**, the representation is
optional `boolean` with `const: true`, never a default that fills absence.

This 2:2 split is not independent confirmation: the two TypeScript type
packages share attribution and are close relatives. The Python SDKs may be
limited by their type idioms, but the result still shows that a boolean
declaration is a lossy representation of a literal-true field.

The same pattern appears outside the 36 fields: docs `BotFullInfo.is_bot` is
`True`; aiogram declares `bool`, grammY declares `true`, and telegraf's
`UserFromGetMe` declares `true`. PTB returns `User` and is version-skewed.

### 4. Conditional requiredness remains prose-only

`sendMessage.chat_id` and `sendMessage.direct_messages_topic_id` are optional
in the Required column, while their descriptions add conditions. All present
SDK declarations keep the field optional (except the pre-10.4 required
`chat_id`), and none structures the condition. Under **B013**, the table cell
stays the requiredness evidence and the prose condition stays `unsupported`.
The field must not be flattened to unconditional optional or unconditional
required.

### 5. `allowed_updates` is open in Python and closed in TypeScript

The documentation Type cell is `Array of String`; the prose points to `Update`
for the complete list. aiogram (`list[str]`) and PTB (`Sequence[str]`) keep the
open string list. grammY and telegraf close it to the keys of `Update` minus
`update_id`. With the earlier Teloxide and Go witnesses this is a 3:3 split,
so closedness is not promoted to a contract fact. The empty-list behavior is
also version-sensitive; see item 9.

### 6. `parse_mode` is narrowed to a three-value enum by TypeScript

The documentation Type cell is `String`; the formatting-options section
enumerates `Markdown`, `MarkdownV2` and `HTML`. grammY and telegraf declare
exactly that closed union; aiogram and PTB keep an open string (with a client
sentinel). The narrowing is plausible but is not a Type-cell fact and is not
promoted to the contract.

### 7. Client sentinels add a third state

aiogram uses `Default(...)` on `parse_mode`, `link_preview_options` and
`protect_content`; PTB uses `ODVInput[...]` on `parse_mode`,
`link_preview_options`, `disable_notification` and `protect_content`. These
sentinels distinguish an omitted value from an explicitly supplied value and
can interact with bot-level defaults. They are client representation
mechanisms, not Bot API types. A schema must not silently turn them into
`default` values.

### 8. Declared constraints are not enforced

`getUpdates.limit` (`1..100`, default `100`), `getUpdates.timeout` (default
`0`, "should be positive") and `sendMessage.text` (`1..4096` characters) are
comments or constants in all four SDKs. PTB has `PollingLimit` and
`MessageLimit` `IntEnum` constants, but its method signatures do not validate
the values at runtime. The presence of a comment or constant is not evidence
that arbitrary values are accepted by Telegram, and it is not a substitute for
a schema constraint.

### 9. A telegraf comment is stale relative to 10.5

telegraf's `allowed_updates` comment still says an empty list means all updates
except `chat_member`. That is stale inside the SDK, not evidence of a different
Bot API 7.1 behavior: Bot API 7.0 (2023-12-29) already stated that
`message_reaction` and `message_reaction_count` updates require explicit
subscription. aiogram, PTB and grammY match the current documentation, which
lists `chat_member`, `message_reaction` and `message_reaction_count`. This is a
stale SDK comment, not evidence of a different Bot API 7.1 contract and not a
type-shape difference.

### 10. PTB lowers time units to `timedelta`

`getUpdates.timeout` and `LivePhoto.duration` are Integer seconds in the
documentation. PTB accepts `int | timedelta` and stores `LivePhoto.duration` as
`datetime.timedelta`. Its `RequestParameter.from_input` emits total seconds:
1 second becomes `1`, while 1.5 seconds becomes `1.5`; the emitted wire value
can therefore be fractional even though the documentation calls the field
Integer. This is an SDK observation about representation, not evidence that
Telegram accepts fractional values, and not a different documented wire unit.
aiogram, grammY and telegraf keep numeric seconds.

### 11. Container and return mappings

PTB returns `tuple[Update, ...]` from `getUpdates` where the documentation says
`Array of Update`; the wire value is still a JSON array. grammY and telegraf
narrow `sendMessage` to `Message.TextMessage` where the documentation says
`Message`; this is a typed convenience, not a wire-level contradiction. aiogram
and PTB return the generic `Message`.

### 12. Transport parameters are out of scope

PTB adds keyword-only `read_timeout`, `write_timeout`, `connect_timeout`,
`pool_timeout` and `api_kwargs` to `getMe`, `getUpdates` and `sendMessage`.
These are client transport controls, not Bot API parameters. The docs sentence
"Requires no parameters" for `getMe` refers to wire parameters; PTB still adds
transport controls.

### 13. Deprecated and extra fields were not exhaustively compared

aiogram retains bot-only fields on `User` (for example `can_join_groups`) with
10.5 deprecation markers, and retains deprecated top-level
`receiver_user_id`/`callback_query_id` on `sendMessage` from 10.3. PTB 22.8
keeps the pre-split bot fields on `User`. grammY retains a deprecated
`reply_to_message_id` on `sendMessage`. These are outside the 36-field
selected-facet fixture and were sampled, not exhaustively audited. They are
recorded as `deprecated_extra_surface`, not as contract contradictions.

## What did not conflict

- All 129 present field pairs are structurally compatible after unwrapping SDK
  aliases, sentinels, unit wrappers and container wrappers. There is no
  observed `string`-as-`integer`, missing-required-object or array/scalar
  contradiction.
- 127/129 present pairs match the documentation Required column. The two
  exceptions are the pre-10.4 `chat_id` signatures in PTB and telegraf.
- The three `getMe`-zero-parameter paths agree on the wire surface: aiogram,
  grammY and telegraf expose no parameters; PTB adds only transport controls.
- `reply_markup`, `entities`, `reply_parameters`, the `User` identity fields and
  the `LivePhoto` identity/size fields agree in primitive or reference family
  across the witnesses that have them.

Agreement is still not acceptance: the four SDKs are downstream of the same
documentation, and the two TypeScript type packages are related.

## Consequences for B012/B013

- **B012** is supported by the literal-true observations, but not proven. Both
  Python witnesses widen to `bool | None`; both TypeScript witnesses preserve
  `true`. The correct policy remains optional `boolean` + `const: true`, with
  absence preserved.
- **B013** is reinforced by `chat_id` and `direct_messages_topic_id`: the
  Required column and the prose condition must remain separate. The pre-10.4
  required `chat_id` signatures show why version skew must not be mistaken for
  a current requiredness fact.
- No SDK is a complete Bot API 10.5 witness. PTB and telegraf are useful
  historical witnesses; aiogram and grammY are the closest to 10.5, but their
  type-package lineage and representation choices still require independent
  review.

## Limitations

- The comparison is a manual reading of pinned declarations, not execution of
  the SDKs. No runtime serialization, validation or request was exercised. The
  PTB `timedelta` serialization observation comes from reading
  `RequestParameter.from_input`, not from a live request.
- Requiredness remains a manual reading. The verifier binds the docs cells to
  the tracked P0-11 fixture and checks simple optional markers in the recorded
  declaration lines, but it is not an independent semantic parser.
- SDK return-class labels are manual. The verifier checks the three docs return
  types/lines against the fixture, source type anchors when available, and
  class-count consistency; it does not prove that an SDK return belongs to its
  recorded semantic class.
- A clean checkout checks the tracked matrix and aggregate consistency only.
  Archive/file hashes and line anchors require the ignored documentation
  capture and extracted SDK trees.
- The fixture is the P0-11 selected-facet fixture. It does not model every
  prose condition, unit, transport form, alias, deprecated field or nested
  object.
- PTB and telegraf are version-skewed by design. Their absences and required
  `chat_id` are not negative evidence.
- telegraf allows `@telegraf/types ^7.1.0`; only its lockfile pins `7.1.0`. An
  unlocked install may resolve different 7.x declarations.
- grammY and `@grammyjs/types` are pinned exactly; `@grammyjs/types` has no
  independent Bot API version claim.
- No second-person review of this comparison has been completed.
- Raw archives, extracted trees and documentation captures remain ignored
  under `target/research/`; the tracked result retains only pins, hashes, line
  anchors and short type tokens, not raw descriptions or full schemas.
- Licenses are recorded from package metadata and license files. This is not a
  redistribution or transitive-dependency audit.
- The documentation capture is a mutable-URL snapshot, not an atomic or
  publisher-signed release.

## Reproduce

```sh
python3 research/p0/sdk-witnesses/verify_anchors.py --strict
python3 -m unittest discover -s research/p0/sdk-witnesses -p 'test_*.py' -v
```

The strict run requires the ignored captures, archives and extracted SDK trees
under `target/research/`; it recomputes hashes, checks all recorded line
anchors and declaration markers, and validates the tracked matrix and aggregate
consistency. The verified original-capture run performed 781 checks. Without
`--strict`, a clean checkout still checks the tracked matrix and reports
missing ignored inputs as warnings; the tests exercise that path, requiredness
substitution, return-type substitution, and the explicit manual-classification
label.

The verifier has two separate layers: a tracked-matrix layer that binds the
docs cells to the P0-11 fixture and recomputes aggregates, and an external-byte
layer that only runs when the ignored inputs are present. Requiredness remains
a manual reading; the declaration-marker check is a conservative consistency
guard, not a Python or TypeScript parser.

The canonical result is
`research/results/sdk-witness-comparison-2026-12-04.json`. The replay and
retention boundary is in `research/p0/sdk-witnesses/README.md`; the full pins,
archive hashes, file hashes and artifact hashes are in
`research/manifests/p0-sdk-witnesses-2026-12-04.toml`.
