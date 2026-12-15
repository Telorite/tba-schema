# Teloxide backend parity fixtures

Copied from teloxide-fork at `origin/next@be8d14bd5940b0be26fac7a94b94c63302e82d8a`
(2026-12-15) for the always-on byte-parity harness in
`tests/teloxide_backend_harness.rs`:

- `bot_api_ir.json` — teloxide's canonical IR (`tba-dom-ir/1`),
  sha256 `cc29672f4d409ae03f16673f80816f20b1aaae5f85c3147a2fc8d289e521e051`
  (byte-identical to teloxide's `tools/bot-api-dom/expected-ir.json`
  at that commit).
- `schema_overrides.json` — teloxide compatibility profile,
  sha256 `4ac66012491533298612f6cb58a117ea8bfee93f7e23d07aca0e83cf297bb858`.
- `schema-golden.json` — teloxide `schema::get()` serialized,
  dumped by a temporary test in a clean teloxide worktree at the
  same commit, sha256
  `c089878e3a2268e14f92a35b17326fb8e2025c7f33269d894a0a14727aa83dea`.

Regenerate deliberately only: update all three from the same
teloxide commit and classify every semantic delta in the PR.
