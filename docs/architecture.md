# Architecture and ownership

One Cargo package for now; modules introduced only when needed. The design has six layers: source snapshots (D/O/C and runtime/SDK evidence), evidence IR, semantic diff, incident ledger, accepted Lean contract, and exporters/SDK-specific lowering. The Rust transport model is not a second normative spec. Dependencies are directed from importers to evidence model; no adapter may write accepted decisions. The default CLI is offline; explicit fetch and live execution are future interfaces only.

Canonical output must be deterministic and versioned; raw inputs immutable, original bytes retained only where licensing permits. Manifest includes SHA-256, retrieval UTC, source lineage, upstream version claim, parser and toolchain revisions, completeness and license. No declared `ExplicitlyAbsent` without evidence. Current draft types do not implement manifest validation, serialization or completeness reasoning.

GPL-facing modules have a separate build/distribution boundary. See `licensing.md`. A process boundary is an engineering choice, not a guarantee of legal independence. Source AST frontend candidates and other adapter decisions belong to P0.

## Independent implementations (B008)

Each high-risk operation has a production path and, when available, a test-only independently implemented oracle. Both receive immutable raw input plus explicit dialect/flags, produce separate evidence, and are compared on the common supported domain with independent goldens. Comparison is not a voting or contract-approval step. Shared parser/normalization and library lineage are explicit common-mode risks; record raw outputs and independently test normalization. Separate test-only dependencies from core semantic logic to keep Aeneas extraction tractable. See `differential.md` and `dependencies.md`.
