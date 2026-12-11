# Stage 3 inventory — old Teloxide generator (research, no codegen yet)

Recorded 2026-12-12 from `teloxide-fork @ bdffaf8` (`next` branch,
clean tree, read-only inspection). This is the baseline record for
the future independent Rust backend (LEDGER Stage 3). Nothing here
was generated or modified.

## Generator shape

- No `build.rs`/xtask. Generation is **test-driven**:
  `#[cfg(test)] mod codegen` in `crates/teloxide-core/src/lib.rs:137`;
  `#[test] fn codegen_*` compute contents in memory, compare by
  default, write only when `TELOXIDE_CODEGEN_WRITE` is present.
  Utilities in `src/codegen.rs`: `reformat()` (external pinned
  rustfmt), `ensure_file_contents`, `replace_block`.
- Canonical input is JSON IR, **not** the RON files named in two
  stale runbooks (`docs/development/bot-api.md`,
  `repository-map.md` — code wins at HEAD):
  `crates/teloxide-core/src/codegen/bot_api_ir.json`
  (format `tba-dom-ir/1`, API 10.5.0, byte-identical to
  `tools/bot-api-dom/expected-ir.json`), loaded via
  `include_str!` in `schema_from_ir.rs` with a SHA assert.
- `schema_overrides.json` (in `src/codegen/`) carries the manual
  override layer: 486 `param_ty`, 8 `return_ty`, 11
  `synthetic_methods`, 10 `destination_overrides`, 7 explicit
  `multipart` lists, 23 `validation` hooks, categories/docs.
  `patch.rs` additionally applies `DOC_PATCHES` and an 11-entry
  `patch_ty` table (also duplicated in the JSON provenance;
  `schema_from_ir` deliberately does not apply the JSON copy).

## Generated artifacts (210 marker files)

| Generator | Output | Count |
|---|---|---|
| `codegen_payloads` | `src/payloads/<snake>.rs` (`impl_payload!{...}` invocations + `OutboundPayload` impl; 207 `.rs` in dir incl. `codegen.rs` generator itself + `setters.rs`) | 205 generated |
| `codegen_payload_mods_and_reexports` | block in `src/payloads.rs` | 205 types |
| `codegen_setters_reexports` | `src/payloads/setters.rs` | 205 |
| `codegen_requester_methods` | block in `src/requests/requester.rs` (`Requester` trait) | 205 |
| `codegen_requester_forward` | block in `src/local_macros.rs` (macro arms) | 205 |
| `codegen_types_checking` | `src/codegen/schema_check/rust_types_check_tests.rs` (test only) | ~383 checks |

Payload files are macro invocations expanded by hand-written
`impl_payload!` (`src/local_macros.rs:91-409`) into struct +
`Payload::new` + `<M>Setters` trait + optional
`MultipartPayload`. **Object types are NOT generated**: 237
hand-written files in `src/types/**` (~464 structs, ~82 enums),
only checked against IR by the generated test. Generating types
is new scope, not a port.

## Override/compatibility contract a new backend must reproduce

- `Schema`/`Method`/`Param`/`Type` internal contract
  (`src/codegen/schema.rs`); naming: Pascal = uppercase-first
  only, snake = `_` before each uppercase; payload file = snake
  `.rs`; `Payload::NAME` = Pascal; generic prefixes via
  `min_prefix` over sorted convert-param names
  (`business_connection_id` hard-coded `BCI` exception).
- Conversion kinds (`convert.rs`): scalar→Id, String/Recipient/
  ChatId/TargetMessage/ReplyMarkup/DateTime→Into,
  ArrayOf→Collect, Option recurses; drives `[into]/[collect]`
  tags and `Requester` bounds.
- Multipart: leaf auto-detect (`InputFile/InputSticker/
  InputProfilePhoto`) + 7 explicit override lists + 8 manual
  `MultipartPayload` impls in `src/requests/multipart_payload.rs`
  (keep those methods' generated list empty or duplicate impl).
- Validation hooks `@[validate = path]` (24 payloads, impls in
  `src/requests/validation.rs`); `get_updates` `@[timeout_secs]`.
- Hard-coded generator exceptions: `EditMessageText{,Inline}::
  rich()` + `skip_serializing_if` on `text`; 205-arm outbound
  `method_policy` table (unknown method panics generation);
  Eq/Hash suitability tables; doc-link policy (`patch.rs`
  rewrites, missing targets panic).
- Manual fan-out (not generated, compiler-enforced):
  `src/bot/api.rs` (~2,508 lines), `forward_all!` list, each
  adaptor's `requester_forward!` list; Json-vs-Multipart choice
  per method is manual there.
- Silent fallbacks today: `or` → first alternative (must be
  overridden), unknown kind → String. New backend must surface
  these as typed diagnostics with pinned-diff fallback.

## Baseline capture (recorded, not run)

```sh
export RUSTFMT="$(rustup which --toolchain nightly-2025-06-12 rustfmt)"
# check-only (default, writes nothing):
cargo test -p teloxide-core --features "full nightly" codegen -- --nocapture
# regenerate in a scratch worktree only, then git diff must be empty on rerun:
TELOXIDE_CODEGEN_WRITE=1 cargo test -p teloxide-core --features "full nightly" codegen -- --nocapture
cargo fmt --all
```

Pinned hashes at inventory time: `api.html.gz` SHA-256
`ebba184d...` (unpacked `2d8be93c...bcb1` per `source.json`),
`bot_api_ir.json` `cc29672f...`, `schema_overrides.json`
`4ac66012...`. A write-mode run in a scratch worktree producing
an empty `git diff` is the regeneration-idempotence proof; it
has not been run as part of this research.

## Undetermined

- Whether `bot/api.rs` fan-out is intended-manual or
  ungenerated-by-omission (no doc statement found).
- Exact Json-vs-Multipart per-method split (requires parsing
  `bot/api.rs`; textual counts overlap).
- Byte-identical regeneration under non-CI rustfmt (CI pins
  `nightly-2025-06-12`); must be proven by the worktree run.
