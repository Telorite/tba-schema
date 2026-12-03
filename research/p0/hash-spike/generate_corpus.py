#!/usr/bin/env python3
"""Generate the small deterministic synthetic byte corpus for the hash spike."""
import argparse
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path("target/research/p0-hash/corpus"),
    )
    args = parser.parse_args()
    args.output_dir.mkdir(parents=True, exist_ok=True)
    corpus = {
        "empty.bin": b"",
        "abc.bin": b"abc",
        "utf8.bin": (
            b"Telegram \xe2\x9c\x93 \xe2\x80\x94 "
            b"\xd1\x82\xd0\xb5\xd1\x81\xd1\x82 \xf0\x9f\xa7\xaa\n"
        ),
        "binary.bin": bytes(range(256)) + b"\x00\xff\x80",
        "million-a.bin": b"a" * 1_000_000,
    }
    for name, contents in corpus.items():
        (args.output_dir / name).write_bytes(contents)
        print(f"{name}: {len(contents)} bytes")


if __name__ == "__main__":
    main()
