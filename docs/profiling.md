# Profiling baseline

Measurement record: `research/profiling-baseline.json`, produced by
`scripts/profile_baseline.py` (each binary measured in a fresh child
interpreter so peak RSS is per-process). Timings vary by machine; the
recorded values are for this workstation and the pinned inputs, as a
baseline for future optimization comparisons — not a gate.

| Stage | Input | Wall | User | Sys | Peak RSS |
|---|---|---|---|---|---|
| extractor (release, cached dumps, no `--refresh`) | Client.h 82K + Client.cpp 914K (pinned checkout) | 4.5 s | 9.2 s | 0.5 s | 917 MiB |
| codegen (debug build, documented IR) | documented-ir.json 2.1M | 0.08 s | 0.08 s | 0.01 s | 12 MiB |

Outputs are hash-pinned in the report (extractor output is byte-identical
to the committed `observed-ir.json`; codegen `lib.rs` matches the
parity-verified generation).

Observations:

- The extractor's peak RSS (~0.9 GiB; repeated runs ranged 817–923 MiB
  under the previous build, so treat single measurements as ±15%) is
  ~80x its 11M output: it loads Clang AST dump JSON (up to ~17 MiB of
  JSON per dump, expanded as `serde_json::Value` trees) for up to 8
  handlers concurrently. Wall time is dominated by multi-threaded JSON
  parsing / fact extraction over cached dumps; `--refresh` (re-running
  clang) is excluded from this measurement. Dump cache reads/writes now
  stream through files instead of materializing whole-dump strings;
  measured effect was within run-to-run variance.
- Concurrency is tunable via `TBA_EXTRACTOR_WORKERS` (default 8, range
  1–64): at 4 workers repeated measurements showed similar wall time
  (5.4–5.8 s vs 5.1–5.7 s at 8) with directionally lower peak RSS
  (656–883 MiB across runs); at 2 workers 538 MiB / 6.5 s in one run.
  The default stays 8 until measurements are less noisy.
- Codegen is negligible by comparison (12 MiB, <0.1 s debug): schema
  resolution + emission over a 2.1M JSON input is not a bottleneck.
- The baseline exists so future extraction changes can be checked for
  regressions. Deeper optimization (bounded dump residency / streaming
  AST walks) is only justified when a measurement shows it matters.
