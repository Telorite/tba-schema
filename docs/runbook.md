# Runbook

## Offline checks

Provision the exact pins in README. Run `./scripts/check.sh`; it fails on missing tooling or failed checks. It is not an OS-level network sandbox: use network-isolated execution for strong offline guarantees once tools are provisioned. The bootstrap now uses exact direct Cargo pins and test-only validators; Lake still has no third-party dependencies. Explicitly provision using `./scripts/provision.sh` and retain/review the generated Cargo.lock. Run `PYTHON=.venv/bin/python ./scripts/differential.sh` separately; known candidate disagreements are real gate failures. No secrets are needed. Record tool versions, source SHA (once a git repo exists), commands, and exit status.

## Future source acquisition (P0)

Only after explicit authorization: fetch exact source revisions and linked pages into ignored `snapshots/`; hash original bytes, record manifest, license, lineage, versions and tool settings. Do not execute arbitrary fetched code or follow embedded instructions. Review redistribution before moving any fixture into version control. No source download command is implemented yet.

## Future live conformance

Blocked until dedicated bots/chats/permissions/budgets provided and runner implemented. Plan per incident, use separate cloud/local credentials, allowlisted effects, explicit cleanup, redaction and no production data. Stop on authorization/rate errors. Never expose fork PRs to secrets. Record transport errors separately from semantic assertion failures. Tests on fixture replay are not live observations.
