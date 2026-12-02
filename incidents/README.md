# Incident ledger

Incident records require a stable entity/aspect/direction/scope key; occurrence fingerprint, source versions, conflicting facts, coverage, lineage, status, owner, hypotheses, test plan/results, reviewer and disposition. Preserve history on reopening. Blocked is not resolved. See spec §7. File format is not yet fixed.

Bootstrap 0.1.1: DIFF-001 through DIFF-005 are synthetic Draft 7 disagreements; DIFF-006 through DIFF-008 record pinned-suite mismatches/execution errors. DIFF-009's initial network-policy block was cleared by indexing the nested suite-provided `$id` locally; that occurrence now matches expected results but remains open for independent review and maintainer disposition. All other incidents remain open. See `../differential/observed-python.json`, ignored `../artifacts/differential.json`, and the P0 report's original and rerun official-suite results. No upstream issues or live Telegram API requests were made.
