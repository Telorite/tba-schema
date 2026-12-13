# Rebuilding the local tba-parser provider for an offline Teloxide check

This research-only recipe reconstructs the typed Rust provider from an explicit
upstream archive and the first-party patches already in this repository. It
never reads `Downloads`, a retained parser checkout, or Cargo build artifacts as
source input. The archive and HTML stay outside the repository and are not
copied into the patch.

`src/main.rs` in the prepared provider exposes the typed `get(&str) -> Parsed`
API. `semantics` supplies reviewed literal information. The JSON projection is
not used as an input to Teloxide.

## Inputs and pins

- Upstream `teloxide/tba-parser` archive for revision
  `b28b23b983ddd9ae616e699f2b3792c833bc9868`, SHA-256
  `e01c49a4e685945dca91eca546c941c7915cdc36ee38ed0a5703012633b5cdaa`.
- This repository at the reviewed research base. The three patch files and
  their digests are checked by `scripts/prepare_tba_parser_provider.sh`.
- The separately supplied Bot API 10.5 HTML bytes, SHA-256
  `2d8be93c21e827d3c9fba747a31f50ed83587a452ede07172f6a25321552bcb1`.

The script verifies the archive and HTML before extraction or parsing. It
applies `tba-parser-projection.patch`, runs one offline `cargo check` to
regenerate the reqwest-free lock, and requires SHA-256
`5da2ab704722f8ff63a916d0825a3e61333d7fb968e49f7b654ef3cd50f65b26`. It then
applies `tba-no-markdown.patch` and `tba-typed-permissive.patch` and requires
final lock SHA-256
`4e4164bca030d74b1abfd25866050732069d72e0bbeeb43e4e2421593f49c6eb`.
Finally it runs locked/offline provider tests and the focused pinned-docs test.

## Run

```sh
bash scripts/prepare_tba_parser_provider.sh \
  /path/to/upstream.tgz \
  /path/to/new-empty-provider-dir \
  /path/to/api.html
```

The output directory is a disposable provider checkout. The Rust source comes
from the hash-verified archive plus the tracked patches, not from the provider
checkout created in a previous run. All Cargo commands set offline mode; the
only unlocked Cargo command is the first lock regeneration, and its exact hash
is checked before continuing.
