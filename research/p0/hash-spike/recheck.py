#!/usr/bin/env python3
"""Recheck the tracked synthetic SHA-256 corpus with sha2 and OpenSSL."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[3]
EXPECTED_VECTORS = {
    "empty.bin": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    "abc.bin": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    "million-a.bin": "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--corpus-dir", type=Path, default=ROOT / "target/research/p0-hash/corpus"
    )
    parser.add_argument(
        "--report",
        type=Path,
        default=ROOT / "target/research/p0-hash-recheck.json",
    )
    args = parser.parse_args()
    corpus = args.corpus_dir.resolve()
    files = sorted(corpus.glob("*.bin"))
    expected_names = {
        "empty.bin",
        "abc.bin",
        "utf8.bin",
        "binary.bin",
        "million-a.bin",
    }
    if {path.name for path in files} != expected_names:
        parser.error(f"synthetic corpus is incomplete: {corpus}")

    env = os.environ.copy()
    env["CARGO_NET_OFFLINE"] = "true"
    env["RUSTUP_AUTO_INSTALL"] = "0"
    env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target/research/p0-hash-target"))
    manifest = ROOT / "research/p0/hash-spike/Cargo.toml"
    rust = subprocess.run(
        [
            "cargo",
            "+stable",
            "run",
            "--manifest-path",
            str(manifest),
            "--locked",
            "--offline",
            "--",
            *(str(path) for path in files),
        ],
        cwd=ROOT,
        env=env,
        text=True,
        capture_output=True,
        check=True,
    )
    rust_digests = {}
    for line in rust.stdout.splitlines():
        digest, path = line.split(maxsplit=1)
        rust_digests[Path(path.strip()).name] = digest

    rows = []
    for path in files:
        openssl = subprocess.run(
            ["openssl", "dgst", "-sha256", str(path)],
            text=True,
            capture_output=True,
            check=True,
        )
        openssl_digest = openssl.stdout.strip().rsplit("=", 1)[-1].strip()
        rust_digest = rust_digests.get(path.name)
        rows.append(
            {
                "file": path.name,
                "bytes": path.stat().st_size,
                "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                "sha2": rust_digest,
                "openssl": openssl_digest,
                "standard_vector": EXPECTED_VECTORS.get(path.name),
            }
        )
    report = {
        "scope": "five tracked synthetic byte streams only; no Telegram captures",
        "rust_lock_sha256": hashlib.sha256(
            (ROOT / "research/p0/hash-spike/Cargo.lock").read_bytes()
        ).hexdigest(),
        "match": all(row["sha2"] == row["openssl"] for row in rows),
        "standard_vectors_match": all(
            row["sha2"] == expected
            for row in rows
            if (expected := EXPECTED_VECTORS.get(row["file"])) is not None
        ),
        "inputs": rows,
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(
        json.dumps(
            {
                "match": report["match"],
                "standard_vectors_match": report["standard_vectors_match"],
            }
        )
    )
    print(
        f"report={args.report} sha256={hashlib.sha256(args.report.read_bytes()).hexdigest()}"
    )
    return 0 if report["match"] and report["standard_vectors_match"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
