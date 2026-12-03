# P0-10 hash pair — same-byte SHA-256 comparison

Date: 2026-12-02 UTC. Research-only, offline. No production dependency decision.

## Result

RustCrypto `sha2` 0.10.9 and OpenSSL 4.1.0 produced identical SHA-256 digests
for all **8/8** byte streams. Three standard test vectors (empty input, `abc`,
and one million `a` bytes) also matched their published digests. No disagreement
or execution error occurred.

This checks the two implementations on this finite corpus only. It does not
approve either project dependency, replace a source-hash audit, or validate
Telegram semantics.

## Implementations and dependency closure

- Rust: `sha2` 0.10.9, Rust/Cargo 1.100.1, built offline with
  `--locked --offline`. Its isolated research lock is
  `Cargo.lock`, SHA-256
  `a55fffd65542514cc2d8b2e4501abb714d315e6c9bd095ac44563efb9399f40e`.
  The crate archive SHA-256 is
  `a7507d819769d01a365ab707794a4084392c824f54a7a6a7862f8c3d0892b283`.
- OpenSSL: `/usr/bin/openssl`, version 4.1.0 (library 4.1.0), executable SHA-256
  `3c852df717ce7321bc9f38ceeb5c41244324e4d6a43a6b48ad0e5f274c3b52e0`.
  `/usr/lib/libcrypto.so.4` SHA-256:
  `2d6cb0b466c46ac0f853e63c9473a582a17bc525f30a7beb6de187019187d746`.
- `sha2` declares `MIT OR Apache-2.0`. Resolved Rust packages and declared
  licenses: `block-buffer 0.10.4` (MIT OR Apache-2.0), `cfg-if 1.0.5`
  (MIT OR Apache-2.0), `cpufeatures 0.2.17` (MIT OR Apache-2.0),
  `crypto-common 0.1.7` (MIT OR Apache-2.0), `digest 0.10.7`
  (MIT OR Apache-2.0), `generic-array 0.14.7` (MIT), `libc 0.2.191`
  (MIT OR Apache-2.0), `typenum 1.20.1` (MIT OR Apache-2.0), and
  `version_check 0.9.5` (MIT/Apache-2.0). This is metadata inspection for the
  isolated spike, not a distribution audit. The system OpenSSL tool and its
  dynamic dependencies are not added to the project.

## Historical eight-stream result

| Input | Bytes | SHA-256 |
|---|---:|---|
| Original project-local `corpus/empty.bin` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| Original project-local `corpus/abc.bin` | 3 | `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad` |
| Original project-local `corpus/utf8.bin` | 31 | `533275fc0fa02fd6ec156fb19a1c54a16d637cba731be99a9af1d8a8ad2f5df1` |
| Original project-local `corpus/binary.bin` | 259 | `5b67d615980723201de5639d0292c32bfaf00917752953cbfba14111ad6a6ffd` |
| Original project-local `corpus/million-a.bin` | 1,000,000 | `cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0` |
| Telegram HTML capture (not retained) | 912,807 | `71dc0ac3f493a0b136eea1e836784ed755f73bff7ac2ddee04e5ffffa6c399e1` |
| Corefork OpenAPI capture (not retained) | 1,976,865 | `3139e8d5ee5c6d1e69f671b469dd243a2364922912004085f8d13adf8d2d37b4` |
| Pre-index suite report | 30,357 | `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff` |

The historical 8/8 comparison included the two raw documentation captures above.
They are deliberately not retained because redistribution rights are unresolved.
The full historical 8-stream run therefore cannot be replayed from a clean
checkout. The five synthetic streams are regenerable; the pre-index suite
report is preserved under `research/results/`.

## Reproduction of the retained synthetic subset

From the project root, generate and compare the five synthetic files:

```sh
python3 research/p0/hash-spike/generate_corpus.py
python3 research/p0/hash-spike/recheck.py
```

`recheck.py` runs the isolated Rust spike using its tracked lockfile and compares
each digest with the system `openssl` executable. It checks all five streams,
including the three standard vectors; it does not fetch or reconstruct the two
omitted Telegram captures. The original captured digest lists were
`sha2.out` (SHA-256
`7c3ca43c811ef8182bc2ccdf1b38b2b29fe542baab04a99978906676ee6d6886`) and
`openssl.out` (SHA-256
`9a715130689cc10fbbcd5fc20696edf5bfd9f55e284e7c56041c91cc14f3e859`).
The isolated Cargo manifest SHA-256 is
`6d54ae4c03e6b3a0a03053f0618e20ce3d9c562a80213581e8a3c18e96c58185`.
The historical comparison returned success: 8 matching inputs, zero
differences, and 3/3 standard vectors matched. Clean-checkout replay is scoped
to the tracked five-stream synthetic subset.

## Recheck after suite report update

The official-suite report at the original path was replaced after the local
nested-`$id` harness correction. To preserve the originally measured bytes, the
hash pair was rerun against the preserved pre-index report named above. All
8/8 RustCrypto/OpenSSL outputs still matched. Captured recheck outputs:

- `sha2-rerun.out`, SHA-256
  `40a009ea50db7d2c776d14c07eb86e24261f88175a2acbca748c28e3e107dafd`
- `openssl-rerun.out`, SHA-256
  `4988487d83854a95be5d004364103a3ecb0320c7030ddc4437c06d8d4f508950`
