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
    (added by this branch; same note);
  - `tba-heading-whitespace.patch` SHA-256
    `a999ed802a074c93f4abdfb4d781c176f0a7b05b71ac6e22fbec1fa001dd495b`: trim outer heading whitespace consistently in recognition,
    classification and emitted names, including the release-date heading.
    Internal whitespace is not erased;
  - `tba-split-text-nodes.patch` SHA-256
    `2c4ca57871b6f0855db005465b1fb67ade1208eb104eb14c5651b1c48092986b`:
    merge text runs separated only by comments/PIs in the DOM adapter
    (pilot `split-text-nodes` variant; regression in
    `provider/tests/split_text_nodes.rs`, snapshot-only like the heading
    test);
  - `tba-doc-links.patch` SHA-256
    `f6689272c48f079f70d4650700fddb0f851b9686088634f9a714b697fb49e10c`:
    carry description link targets (`DocLink` lists on fields,
    arguments, methods, objects) so doc generation does not lose
    them; regression in `provider/tests/doc_links.rs` (snapshot-only).
    Summary output is unchanged;
  - `tba-description-md.patch` SHA-256
    `d594076620a479913fae2208f46e86be1eaaf6fdbfde0da3058b6881268f7a96`:
    markdown rendering of descriptions (`description_md`: `<em>` ->
    `_x_`, `<strong>` -> `**x**`, `<code>` -> `` `x` ``, `<a>` ->
    `[x]`). Plain descriptions and summary unchanged;
  - `tba-semantic-fixes.patch` SHA-256
    `b5f03292417c341922bb9274b096991717929430f34d41a3226e6cf8e9df7653`
- Reconstruction command (`scripts/prepare_tba_parser_provider.sh`, added by
  this branch): verifies all hashes above plus the plain Bot API 10.5 HTML
  SHA-256 `2d8be93c21e827d3c9fba747a31f50ed83587a452ede07172f6a25321552bcb1`,
  applies the patches in order, and runs the provider tests including the
  ignored pinned-docs test against that HTML.
- Final `Cargo.lock` SHA-256
  `0ec5ff97a1fc0887f290e7f29840d88148b66da949258001037464cdcd233a29`.
- Fixed snapshot `provider/` Git tree: `e015755805641ff915762315fb7082e2631717c1`.
  The predecessor at `09f643c` had Git tree `c5f6fe667b46aa4c1598a609ccbbf1e225d17274`;
  the predecessor at `463bffc` had Git tree `018f6eb9756e36be8098644a640dead02d6dfb0e`;
  the predecessor at `f31b8eab` had Git tree `4ff3c58490e49d8cf7fbf4bdfaab5c8685f6a612`;
  the predecessor at `312ab8f8` had Git tree `c00fdc897a71f17b769b719e337acc9bbab6902e`;
  the predecessor at `be70b7b` had Git tree `ef051e06e1c7dd7af696c61de8702cbfa4c69b71`.
  Its historical archive digest was `71d08e98dbf81f25301e1c9434d6a255cbb1342c6cd0a2141b0aef2564a32d29`.
- The fourth patch was replayed from the pinned upstream tarball and
  the archived intermediate lock (`5da2ab70…`, recovered from the pinned lock delta).
  Its final sources and lock match this snapshot byte for byte. The heading
  regression and pinned-doc test pass on nightly-2025-06-12; the frozen
  summary SHA-256 below stays unchanged.
- Toolchain used for the original verified reconstruction: `cargo +stable`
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
