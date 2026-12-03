# P0 C++ frontend experiment

The tracked harnesses and minimal positive/negative controls live here. The
Telegram Bot API server, TDLib checkout, generated headers, build directories,
compile database, Clang AST dumps, `cpp_ls` checkout/binary and generated
diagnostic output are not vendored. Their exact pins and the allowed summary
results are recorded in
[`../../manifests/p0-cpp-2026-12-02.toml`](../../manifests/p0-cpp-2026-12-02.toml)
and [`../../reports/P0-03-05-cpp-report.md`](../../reports/P0-03-05-cpp-report.md).

## External setup

Run only when the external source/toolchain provisioning is explicitly
authorized. The source clones and all generated files belong under ignored
`target/research/p0-cpp/`:

```sh
mkdir -p target/tmp
export TMPDIR="$PWD/target/tmp"
ROOT="$PWD/target/research/p0-cpp"
mkdir -p "$ROOT"
git clone --recurse-submodules https://github.com/tdlib/telegram-bot-api.git \
  "$ROOT/telegram-bot-api"
git -C "$ROOT/telegram-bot-api" checkout --detach \
  5df614c91dab8662cfbb24a501ec89949fdcfebb
git -C "$ROOT/telegram-bot-api" submodule update --init --recursive
git -C "$ROOT/telegram-bot-api/td" checkout --detach \
  f10611ee1f03f91ddae8185483a1ccfd3d664668
git clone https://github.com/CppCXY/cpp_ls.git "$ROOT/cpp_ls"
git -C "$ROOT/cpp_ls" checkout --detach \
  892bd7d99a6f8d6fae9ff4084cd229812f4c983b

cmake -S "$ROOT/telegram-bot-api" -B "$ROOT/build-server" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DCMAKE_CXX_COMPILER=/usr/bin/clang++
cmake --build "$ROOT/build-server" --target tl_generate_common -j2
cmake --build "$ROOT/build-server" --target telegram-bot-api/Client.o -j2
cp research/p0/cpp/cppls.toml "$ROOT/telegram-bot-api/.cppls.toml"
cargo fetch --manifest-path "$ROOT/cpp_ls/Cargo.toml" --locked
CARGO_TARGET_DIR="$ROOT/cpp_ls-target" \
  cargo +stable build --manifest-path "$ROOT/cpp_ls/Cargo.toml" \
  --locked --offline --release -p cpp_inspect --bin cpp_inspect
```

The server repository declares BSL-1.0; its source and generated outputs remain
external. The checked-in `.cppls.toml` is only a local research configuration
template and is copied into the external checkout by the explicit command
above.

## First-party harnesses

After preparing the external inputs and the packages in
[`requirements.txt`](requirements.txt), run from the project root:

```sh
export TBA_CPP_RESEARCH_ROOT="$PWD/target/research/p0-cpp"
python3 -m venv "$TBA_CPP_RESEARCH_ROOT/tree-sitter-venv"
"$TBA_CPP_RESEARCH_ROOT/tree-sitter-venv/bin/python" -m pip install \
  -r research/p0/cpp/requirements.txt
export PYTHON="$TBA_CPP_RESEARCH_ROOT/tree-sitter-venv/bin/python"
"$PYTHON" research/p0/cpp/check_clang_tus.py
"$PYTHON" research/p0/cpp/check_tree_sitter.py
```

Generate the filtered AST input for the selected specimen metrics:

```sh
"$PYTHON" research/p0/cpp/generate_clang_ast.py
"$PYTHON" research/p0/cpp/reproduce_specimen_metrics.py
```

`reproduce_cpp_ls_metrics.py` additionally requires the pinned external
`cpp_ls` source and built `cpp_inspect` binary at the manifest paths. The
scripts write ASTs, diagnostics and parser output only under the ignored
research root. Those outputs can include source-derived text, so they are not
retained in Git. Python wheel hashes were not captured; a clean checkout alone
does not recreate the full toolchain or dependency artifacts.
