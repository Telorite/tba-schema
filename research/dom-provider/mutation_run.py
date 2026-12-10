#!/usr/bin/env python3
"""Implementation mutation testing for the DOM provider.

Each mutant is a textual change to a scratch copy of the provider;
the semantic suites must fail (detect) it. Usage:
  python3 mutation_run.py <provider-dir> <work-root>
Exit 0 iff every mutant is detected.
"""
import shutil
import subprocess
import sys
import os
from pathlib import Path

PROVIDER = Path(sys.argv[1]).resolve()
WORK = Path(sys.argv[2]).resolve()
WORK.mkdir(parents=True, exist_ok=True)

MUTANTS = [
    (
        "M1-sentinel-removed",
        "src/parser.rs",
        'push(sentinel);',
        '',
        'push(sentinel);',
    ),
    (
        "M2-always-const-disabled",
        "src/parser.rs",
        'eq_ignore_ascii_case("always")',
        'eq_ignore_ascii_case("nevermatch")',
        'eq_ignore_ascii_case("always")',
    ),
    (
        "M3-example-clause-not-skipped",
        "src/parser.rs",
        "fn clause_is_example_or_suffix(tokens: &[Tok<'_>]) -> bool {",
        'fn clause_is_example_or_suffix(clause: &[Tok]) -> bool {\n    #[allow(unreachable_code)]\n    return false;',
        "fn clause_is_example_or_suffix(tokens: &[Tok<'_>]) -> bool {",
    ),
    (
        "M4-by-default-disabled",
        "src/parser.rs",
        'let is_by_default =',
        'let is_by_default = false &&',
        'let is_by_default =',
    ),
    (
        "M5-quoted-numerics-dropped",
        "src/parser.rs",
        'filter(|t| t.1 || t.2)',
        'filter(|t| (t.1 || t.2) && !t.0.chars().all(|c| c.is_ascii_digit()))',
        'filter(|t| t.1 || t.2)',
    ),
    (
        "M6-conditional-accepted-as-default",
        "src/parser.rs",
        'if starts_conditional || trailing_conditional {',
        'if false && (starts_conditional || trailing_conditional) {',
        'if starts_conditional || trailing_conditional {',
    ),
]

def apply_mutant(dst: Path, rel: str, old: str, new: str, marker: str) -> bool:
    p = dst / rel
    s = p.read_text()
    if marker not in s:
        print(f"  MARKER MISSING in {rel}: {marker}")
        return False
    s2 = s.replace(old, new)
    if s2 == s:
        print(f"  NO-OP replacement in {rel}")
        return False
    p.write_text(s2)
    return True

def main() -> int:
    results = []
    for name, rel, old, new, marker in MUTANTS:
        dst = WORK / name
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(PROVIDER, dst, ignore=shutil.ignore_patterns("target"))
        if not apply_mutant(dst, rel, old, new, marker):
            results.append((name, "SETUP-FAILED"))
            continue
        env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / f"{name}-target"))
        proc = subprocess.run(
            [
                "cargo", "+stable", "test", "--offline", "--locked",
                "--test", "semantic_regressions",
                "--test", "semantic_oracle",
                "--test", "semantic_ast_mutations",
                "--test", "semantic_holdout",
            ],
            cwd=dst, env=env, capture_output=True, text=True, timeout=1200,
        )
        detected = proc.returncode != 0
        results.append((name, "DETECTED" if detected else "MISSED"))
        print(f"{name}: {'DETECTED' if detected else 'MISSED'}")
        shutil.rmtree(WORK / f"{name}-target", ignore_errors=True)
        shutil.rmtree(dst, ignore_errors=True)
    missed = [n for n, r in results if r != "DETECTED"]
    print(f"summary: {len(results) - len(missed)}/{len(results)} detected")
    return 1 if missed else 0

if __name__ == "__main__":
    sys.exit(main())
