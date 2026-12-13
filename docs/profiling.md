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
| downstream expansion done | 377 MiB | 377 MiB |
| callbacks / methods emitted | 377 MiB | 377 MiB |
| serializers done | 647 MiB | 647 MiB |

The peak occurs in the serializer-extraction phase (large per-class
dumps loaded concurrently), not handlers/downstream. Any future
bounded-residency work should start there. Removing the serializer
phase's subtree/dump clones (borrowed scoped subtrees, moved delegate
dumps) was measured HWM-neutral (662248 vs 663008 KiB in the same
session): the peak is concurrent dump residency itself. A size-aware
variant (classes with >4 MiB cached dumps processed sequentially
first, rest parallel) was also measured and rejected: serializers HWM
rose to 702336–702660 KiB over two runs (allocator retention/interleave
effects dominate the concurrency saving), so it was reverted. Capping
serializer-phase parallelism alone (2 or 1 workers, measured
653328–653452 and 661824 KiB HWM) was likewise within noise of the
4-worker baseline: the peak is dominated by the largest single dump's
`Value` tree on top of retained arenas, so further gains would need
lower-residency dump processing (streaming walks), not scheduling. A
streaming `SeqAccess` extraction of scoped subtrees was also tried and
rejected: serializers HWM rose to 694296 KiB and the output diverged
(one serializer dropped), so it was reverted — `serde_json`'s io-backed
reader does not deliver the expected residency saving on these dumps.
