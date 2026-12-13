# Profiling baseline

Measurement record: `research/profiling-baseline.json`, produced by
`scripts/profile_baseline.py` (each binary measured in a fresh child
interpreter so peak RSS is per-process). Timings vary by machine; the
recorded values are for this workstation and the pinned inputs, as a
baseline for future optimization comparisons — not a gate.

| Stage | Input | Wall | User | Sys | Peak RSS |
|---|---|---|---|---|---|
| extractor (release, cached dumps, no `--refresh`) | Client.h 82K + Client.cpp 914K (pinned checkout) | 3.7 s | 7.8 s | 0.4 s | 817 MiB |
| codegen (debug build, documented IR) | documented-ir.json 2.1M | 0.08 s | 0.07 s | 0.00 s | 13 MiB |

Outputs are hash-pinned in the report (extractor output is byte-identical
to the committed `observed-ir.json`; codegen `lib.rs` matches the
parity-verified generation).

Observations:

- The extractor's peak RSS (817 MiB) is ~75x its 11M output: it loads and
  retains Clang AST dump JSON for all handlers in memory (parallel dump
  expansion). Wall time is dominated by multi-threaded JSON parsing /
  fact extraction over cached dumps; `--refresh` (re-running clang) is
  excluded from this measurement.
- Codegen is negligible by comparison (13 MiB, <0.1 s debug): schema
  resolution + emission over a 2.1M JSON input is not a bottleneck.
- No optimization is justified yet at these sizes; the baseline exists so
  future extraction changes can be checked for regressions. First
  optimization candidates if needed: streaming/limiting concurrent dump
  residency in the extractor, not codegen.
