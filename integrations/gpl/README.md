# GPL-facing integration boundary (reserved)

No GPL-facing code currently exists. This README is MIT project documentation. For every approved future GPL integration, create a separate subdirectory/workspace with its own manifest, compatible GPL license text and SPDX markings, dependency provenance, interface and distribution instructions. No default Cargo dependency from MIT core to GPL code. Do not assume IPC or subprocess separation is legally sufficient. Do not select a GPL version before reviewing the actual upstream license. See `docs/licensing.md`.
