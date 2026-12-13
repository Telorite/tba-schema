#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Measure resource baseline for extractor and codegen on pinned inputs.

Runs each binary in its own interpreter invocation so RUSAGE_CHILDREN
peak RSS is per-process. Builds are explicit prerequisites (offline):

  cargo build --release --offline --manifest-path \
      research/p0/cpp/extractor/Cargo.toml --bin tba-cpp-extractor
  cargo build --offline --bin tba-codegen

The report is a measurement record for this machine/input sizes, not a
gate: timings vary by machine. Output hashes prove the measured runs
produced the committed artifacts.
"""
import argparse
import hashlib
import json
import platform
import resource
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--extractor-bin", type=Path,
                        default=ROOT / "research/p0/cpp/extractor/target/release/tba-cpp-extractor")
    parser.add_argument("--codegen-bin", type=Path, default=ROOT / "target/debug/tba-codegen")
    parser.add_argument("--extractor-root", type=Path, default=ROOT / "target/research/p0-cpp")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--workdir", type=Path, default=ROOT / "target/profile-run")
    args = parser.parse_args()
    for label, binary in (("extractor", args.extractor_bin), ("codegen", args.codegen_bin)):
        if not binary.is_file():
            raise SystemExit(f"{label} binary not found: {binary} (build it first, offline)")
    extractor_out = args.workdir / "observed-ir.json"
    codegen_out = args.workdir / "codegen"
    results = []
    # RUSAGE_CHILDREN accumulates within one interpreter, so each
    # measurement runs in a fresh child interpreter instead.
    for label, cmd, inputs, outputs in (
        ("extractor-release", [str(args.extractor_bin), "--root", str(args.extractor_root),
                               "--out", str(extractor_out)],
         [args.extractor_root / "telegram-bot-api/telegram-bot-api/Client.h",
          args.extractor_root / "telegram-bot-api/telegram-bot-api/Client.cpp"],
         [extractor_out]),
        ("codegen-debug", [str(args.codegen_bin), "--input",
                           str(ROOT / "research/p0/cpp/documented-ir.json"),
                           "--out", str(codegen_out)],
         [ROOT / "research/p0/cpp/documented-ir.json"],
         [codegen_out / "lib.rs", codegen_out / "report.json"]),
    ):
        for p in inputs:
            if not p.exists():
                raise SystemExit(f"{label}: required input missing: {p}")
        # Remove stale outputs so a no-op binary cannot be credited with
        # files from a previous run.
        for p in outputs:
            if p.exists():
                p.unlink()
        child = (
            "import subprocess,resource,time,sys,json;"
            "t0=time.perf_counter();"
            "p=subprocess.run(sys.argv[2:],capture_output=True,text=True);"
            "ru=resource.getrusage(resource.RUSAGE_CHILDREN);"
            "print(json.dumps({'exit':p.returncode,'wall':round(time.perf_counter()-t0,3),"
            "'user':round(ru.ru_utime,3),'sys':round(ru.ru_stime,3),"
            "'rss_mib':round(ru.ru_maxrss/1024,1),'stderr':p.stderr.strip().splitlines()[-3:]}))"
        )
        proc = subprocess.run([sys.executable, "-c", child, label, *cmd],
                              capture_output=True, text=True)
        if proc.returncode != 0:
            raise SystemExit(f"measurement child failed for {label}: {proc.stderr}")
        measured = json.loads(proc.stdout.strip().splitlines()[-1])
        if measured["exit"] != 0:
            raise SystemExit(f"{label}: binary exited {measured['exit']}: {measured['stderr']}")
        missing = [str(p) for p in outputs if not p.exists()]
        if missing:
            raise SystemExit(f"{label}: expected outputs missing after successful run: {missing}")
        results.append({
            "label": label,
            "command": " ".join(cmd),
            "exit_code": measured["exit"],
            "wall_seconds": measured["wall"],
            "user_seconds": measured["user"],
            "sys_seconds": measured["sys"],
            "peak_rss_mib": measured["rss_mib"],
            "inputs": {
                str(p): {"bytes": p.stat().st_size,
                         "sha256": hashlib.sha256(p.read_bytes()).hexdigest()}
                for p in inputs if p.exists()
            },
            "outputs": {
                str(p): {"bytes": p.stat().st_size,
                         "sha256": hashlib.sha256(p.read_bytes()).hexdigest()}
                for p in outputs if p.exists()
            },
            "stderr_tail": measured["stderr"],
        })
    report = {
        "scope": "resource baseline on pinned inputs (extractor cached dumps, no --refresh; codegen from documented IR)",
        "generated_by": "scripts/profile_baseline.py",
        "machine": {"platform": platform.platform(), "python": platform.python_version()},
        "results": results,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for r in results:
        print(f"{r['label']}: exit={r['exit_code']} wall={r['wall_seconds']}s "
              f"user={r['user_seconds']}s sys={r['sys_seconds']}s rss={r['peak_rss_mib']}MiB")
    return 0 if all(r["exit_code"] == 0 for r in results) else 1


if __name__ == "__main__":
    sys.exit(main())
