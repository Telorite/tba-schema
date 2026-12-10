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
   Unresolvable expressions stay symbolic in facts.
3. **Helper classification**: every `Client::get_*`/`check_*`
   static (declaration lines in Client.h) is dumped and classified
   from body patterns: `clamp` -> Clamp, empty+Error400 ->
   Reject-if-empty, Error -> Reject, empty-default -> Default,
   else Delegate-or-unknown (recorded in IR diagnostics).
4. **Handler facts**: per handler AST: calls to classified helpers
   with literal field names (positional args resolved through the
   const table; Clang-materialized `numeric_limits` bounds become
   `unbounded-min/max`), direct `query->arg("...")` reads,
   `Status::Error` constructions (rejects), `do_*` delegates.
5. **Serializers**: `Client::Json*` classes (205): `store()` walks
   collecting `object("key", ...)` writes with enclosing
   `if`-condition lines.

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
