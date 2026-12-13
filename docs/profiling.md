# Profiling baseline

Measurement record: `research/profiling-baseline.json`, produced by
`scripts/profile_baseline.py` (each binary measured in a fresh child
interpreter so peak RSS is per-process). Timings vary by machine; the
recorded values are for this workstation and the pinned inputs, as a
baseline for future optimization comparisons — not a gate.

| Stage | Input | Wall | User | Sys | Peak RSS |
|---|---|---|---|---|---|
| extractor (release, cached dumps, no `--refresh`) | Client.h 82K + Client.cpp 914K (pinned checkout) | 4.7 s | 8.1 s | 0.3 s | 656 MiB |
| codegen (debug build, documented IR) | documented-ir.json 2.1M | 0.15 s | 0.08 s | 0.01 s | 13 MiB |

Outputs are hash-pinned in the report (extractor output is byte-identical
to the committed `observed-ir.json`; codegen `lib.rs` matches the
parity-verified generation).

Observations:

- The extractor's peak RSS at the default worker count is ~0.64 GiB
  (single measurements vary by ±15% and occasional contention outliers
  occur — treat medians, not single runs, as the signal). It loads
  Clang AST dump JSON (up to ~17 MiB of JSON per dump, expanded as
  `serde_json::Value` trees) for several handlers concurrently. Wall
  time is dominated by multi-threaded JSON parsing / fact extraction
  over cached dumps; `--refresh` (re-running clang) is excluded from
  this measurement. Dump cache reads/writes stream through files
  instead of materializing whole-dump strings.
- Concurrency is tunable via `TBA_EXTRACTOR_WORKERS` (default 4, range
  1–64). Interleaved repeated measurements (8/4 alternating, same
  session): 8 workers RSS 854/885/908 MiB at wall ~4.7 s; 4 workers
  RSS 638/656 MiB (one 908 MiB contention outlier) at wall 5.3–5.6 s in
  the interleaved runs and 4.7 s in the recorded baseline run; 2
  workers measured 538 MiB / 6.5 s in one earlier run. The default was
  lowered 8 → 4 on that evidence (median ~26% lower RSS, wall within
  noise in the baseline run).
- Codegen is negligible by comparison (13 MiB, <0.2 s debug): schema
  resolution + emission over a 2.1M JSON input is not a bottleneck.
- The baseline exists so future extraction changes can be checked for
  regressions. Deeper optimization (bounded dump residency / streaming
  AST walks) is only justified when a measurement shows it matters.
