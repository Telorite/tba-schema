# Bootstrap decision log

These are provisional scaffold choices, not approved accepted-contract decisions. API decisions belong in `decisions/` only after review.

| ID | Choice | Authority / caveat |
|---|---|---|
| B001 | MIT default, separate GPL-facing modules | User requested; exact GPL version pending dependency selection |
| B002 | Single Rust package/workspace | Zero-dependency part superseded by B008 |
| B003 | Rust 2024, Rust 1.85.1 and Lean 4.19.0 pins | Conservative reproducible starting point; not latest and not validated with Aeneas |
| B004 | English agent policy and bilingual README; preserve Russian original spec | Bootstrap choice; canonical doc language pending |
| B005 | Minimal CLI and draft evidence/formal vocabulary | User requested starter; no P1 algorithms before P0 |
| B006 | ZIP only, no git remote/init/publish | User requested archive |
| B007 | CI provisioning from upstream release; checkout action SHA pinned | Initial config unrun; release asset checksum verification and broader security gates pending |

| B008 | Reuse-first, independent differential implementations | User approved; exact direct bootstrap experiment pins, broader inventory pending P0 |
| B009 | Draft 7 as synthetic validation spike, Python interpreted and compiled validators plus Rust candidate | Chosen for common supported dialect; does not determine target OpenAPI dialect |
| B010 | Strict candidate gate; no automatic xfail or selection | Known mismatch preserved; affected adoption blocked |
| B011 | No fabricated Cargo.lock; explicit first resolution | Cargo missing; review resulting lock and compatibility before adoption/release |
