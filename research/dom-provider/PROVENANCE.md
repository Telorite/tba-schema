# Pinned DOM provider snapshot — provenance

Status: research snapshot for the teloxide-fork Bot API 10.5 DOM lane.
This does **not** select a production parser, approve the P0-07 dependency
boundary, or accept any Telegram contract. See
`docs/p0-07-decision-draft.ru.md` (B012/B013 are representation policy only).

## What this is

`provider/` is a snapshot of the first-party Rust DOM provider: a fork of
`teloxide/tba-parser` whose extractor walks an html5ever DOM
(`src/dom.rs`, tag selectors only) instead of Markdown. HTML tokenization and
tree construction stay in html5ever 0.39.0 / markup5ever_rcdom 0.39.0 —
this project implements only the tag-only DOM adapter and the
extractor/parser/semantics layers above it.

## Exact inputs that reproduce it

- Upstream base: `teloxide/tba-parser@b28b23b983ddd9ae616e699f2b3792c833bc9868`
  (2026-03-23). GitHub archive SHA-256
  `e01c49a4e685945dca91eca546c941c7915cdc36ee38ed0a5703012633b5cdaa`.
- First-party patches (in `research/p0/docs/`):
  - `tba-parser-projection.patch` SHA-256
    `a8e42e98f33ae3b09d4730c9268d02aad0e0105f9a4e4cc18aa2e35a7dc91cc8`
    (already on master);
  - `tba-no-markdown.patch` SHA-256
    `4feeba79ac047ceb84dfa94343986c85e1738a78c80862b247964079bfc418cc`
    (added by this branch; previously only in the 2026-12-06 local handoff);
  - `tba-typed-permissive.patch` SHA-256
    `ed4f504e7ec773fc5148af679eaf99c11a035513a4294c1a4dae550de6b81fcd`
    (added by this branch; same note).
- Reconstruction command (`scripts/prepare_tba_parser_provider.sh`, added by
  this branch): verifies all hashes above plus the plain Bot API 10.5 HTML
  SHA-256 `2d8be93c21e827d3c9fba747a31f50ed83587a452ede07172f6a25321552bcb1`,
  applies the patches in order, and runs the provider tests including the
  ignored pinned-docs test against that HTML.
- Final `Cargo.lock` SHA-256
  `4e4164bca030d74b1abfd25866050732069d72e0bbeeb43e4e2421593f49c6eb`.
- Snapshot tree hash (SHA-256 over sorted `path \0 bytes \0` for
  `Cargo.toml`, `Cargo.lock`, `LICENSE-*`, `README.md`, `src/**`, `tests/**`
  under `provider/`):
  `71d08e98dbf81f25301e1c9434d6a255cbb1342c6cd0a2141b0aef2564a32d29`.
- Toolchain used for the verified reconstruction: `cargo +stable`
  (rustc 1.100.1, 20ddd0171 2026-11-25). The snapshot also builds and runs
  unchanged with nightly rustc 1.102.0 (c82ce1563 2026-11-27). The crate
  still declares edition 2018 and has no `rust-toolchain.toml`; do not read
  a MSRV claim into either build.

## Verified run (2026-12-10)

```sh
gzip -dc teloxide-fork/docs/bot-api-10.5/api.html.gz > api-10.5.html
# SHA-256 must be 2d8be93c…bcb1 (teloxide-fork docs/bot-api-10.5/source.json)
cargo run --offline --locked -q -- api-10.5.html summary.json   # twice
sha256sum summary.json  # cee05859ddd9606ceec28549ccaa227123703b6229e006582111cb2bae116153 both runs
```

What matched byte-for-byte: two runs of this provider's `main.rs` summary
output over the same frozen HTML. Nothing else was claimed by that check —
in particular it is not a comparison against `custom_v2.json`, Butcher,
or any SDK.

## Scope limits

- Local staging copies from 2026-12-06 contain a later `semantics.rs`
  (setMySettings word-sequence actions). That variant is **not** in the
  patch stack above and is **not** part of this snapshot
  (`src/semantics.rs` SHA-256
  `f9e634ca15ebdc7364efb22d22d37d29877eb857850e02037417e39b87211248`).
  `field_rules` / `literal` are identical across the variants.
- `Type::Bool { default: Some(true) }` conflates the `True` type cell with
  a prose default (see teloxide-fork #250). Consumers must disambiguate
  explicitly; the teloxide IR builder documents its rule and fails closed
  on the ambiguous combination.
- 10 objects parse as `ObjectData::Unknown` on the 10.5 snapshot; they are
  reported as unsupported, never as empty field lists.
