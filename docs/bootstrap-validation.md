# Bootstrap validation record — 0.1.1

Original 0.1.0 checks are historical in `bootstrap-validation-v0.1.0.md`.

- Executed: Python 3.13.5, jsonschema 4.26.0 and fastjsonschema 2.21.2, 22 reviewed synthetic Draft 7 cases (44 engine evaluations). 18 cases match both engines and the independent golden; 4 differ; 0 engine execution errors. Exit 1. Repeat run byte-identical report. See `../differential/observed-python.json` and DIFF-001..004. No full gate success.
- Passed: TOML/YAML parse, Bash syntax, Python compile, README local links, exact original specification SHA-256, absence of stale fabricated lock. These are structural checks only.
- Blocked: `bash scripts/check.sh` exit 127; Cargo executable unavailable. Rust compilation, Clippy, rustfmt, test and Rust validator lane were not executed. Lean/Lake unavailable; no kernel audit or Aeneas extraction performed. Existing toolchain pins remain provisional.
- Pending: real Cargo.lock, Python wheel hash lock, transitive license and MSRV audit, immutable source pins, P0 comparisons, CI execution. First CI resolution is research and must not be interpreted as a reproducible release. Strict differential gate intentionally fails on known candidate divergences; candidate adoption in affected domain is blocked.

No Telegram live calls, credentials, external writes, downloaded upstream snapshots or third-party sources bundled. No accepted Telegram facts or proof status changed.
