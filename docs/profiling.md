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

Phase breakdown (env-gated `TBA_EXTRACTOR_PROFILE_PHASES=1` snapshots of
`/proc/self/status` VmRSS/VmHWM at phase boundaries, one run at the
default 4 workers; HWM is monotonic so treat post-phase RSS as
allocator retention, peaks as the signal):

| Phase boundary | RSS | HWM |
|---|---|---|
| consts | 8 MiB | 16 MiB |
| inventory | 39 MiB | 39 MiB |
| helpers classified | 74 MiB | 74 MiB |
| downstream expansion done | 297 MiB | 297 MiB |
| callbacks / methods emitted | 297 MiB | 297 MiB |
| serializers done | 499 MiB | 499 MiB |

The peak used to occur in the serializer-extraction phase (large
per-class dumps loaded concurrently), not handlers/downstream.
Removing the serializer phase's subtree/dump clones (borrowed scoped
subtrees, moved delegate dumps) was measured HWM-neutral
(662248 vs 663008 KiB in the same session). Scheduling variants were
also measured and rejected: size-aware sequential-first ordering rose
to 702336–702660 KiB, worker caps (2/1) were within noise
(653328–653452 / 661824 KiB), and unpruned `SeqAccess` streaming rose
to 694296 KiB with diverged output. What works is pruned streaming
extraction: scoped subtrees are today extracted element-by-element
from the cached dump through a pruning deserializer (drops `loc`,
prunes `loc`/`range` data to the keys line attribution reads
(line/offset/begin/end/expansionLoc/spellingLoc/includedLoc); measured
~33% retained bytes on the largest dumps) without materializing the
full dump tree. Serializers HWM measured 537908–585584 KiB over two runs for the
scoped-only streaming path (vs 662248 KiB baseline, byte-identical
output; an aggressive loc-only pruning variant measured lower but
changed line attribution on macro-expansion shapes and was narrowed
to the equivalence-safe rule above). Pruning is now applied on every
cache read in `Ctx::dump` (the on-disk cache stays complete), which
also lowered the downstream peak: measured downstream HWM
304488–330452 KiB and serializers 511020–536928 KiB over two runs
(end-to-end peak ~511–537k KiB vs 662248 KiB baseline, byte-identical
output throughout).
