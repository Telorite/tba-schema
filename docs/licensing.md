# License boundary

Original project code and documentation default to MIT (`LICENSE`). The preserved project specification is supplied by the maintainer; third-party quotations and material retain their rights. No upstream code or snapshots are vendored here. Copyright notice uses the collective project contributor designation, to be confirmed before release.

Project policy: code directly interacting with GPL-covered implementation belongs in `integrations/gpl/<backend>/`, with its own license text, SPDX identifiers, manifest/build and dependency review. Select GPL-2.0-only, GPL-2.0-or-later, GPL-3.0-only, etc. only after checking the actual dependency; do not guess or relicense upstream code. LGPL/AGPL and exceptions need separate review. No GPL-facing executable currently exists. MIT package may define a neutral data exchange boundary; the GPL adapter may depend on MIT types if licensing and architectural review permits, never the reverse in the default distribution. If the combined work must be distributed under GPL, comply with that obligation or do not combine/distribute it. Process/IPC separation alone does not settle legal status.

Verified public project license declarations (2026-12-02, not pinned upstream snapshots):

- Telegram Bot API server: BSL-1.0 — https://github.com/tdlib/telegram-bot-api
- TDLib: BSL-1.0 — https://github.com/tdlib/td
- Lean 4: Apache-2.0 — https://github.com/leanprover/lean4 ; bundled components have additional notices.
- GNU GPL FAQ, separate program/combined work discussion: https://www.gnu.org/licenses/gpl-faq.html

All candidate dependencies require exact revision and transitive license review at P0. This is a conservative repository policy, not a legal determination for future integrations.

B008: exact direct experimental dependencies are listed in Cargo.toml and differential/requirements.txt; not all transitive licenses, notices or distribution terms have been audited. Resolve and review the graphs before redistribution of built binaries or dependencies. Keep candidate GPL integrations separate; none implemented or bundled.
