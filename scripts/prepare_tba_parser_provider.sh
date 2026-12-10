#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: prepare_tba_parser_provider.sh UPSTREAM_ARCHIVE PROVIDER_OUT PLAIN_HTML" >&2
  exit 64
fi
archive=$1
provider=$2
plain_html=$3
script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tba_repo=$(cd "$script_dir/.." && pwd)
patch_dir="$tba_repo/research/p0/docs"

sha256_file() { sha256sum "$1" | awk '{print $1}'; }
expect_sha() {
  local file=$1 expected=$2 label=$3 actual
  actual=$(sha256_file "$file")
  if [[ "$actual" != "$expected" ]]; then
    echo "$label SHA-256 mismatch: expected $expected, got $actual" >&2
    exit 1
  fi
}
expect_sha "$archive" e01c49a4e685945dca91eca546c941c7915cdc36ee38ed0a5703012633b5cdaa "upstream tba-parser archive"
expect_sha "$plain_html" 2d8be93c21e827d3c9fba747a31f50ed83587a452ede07172f6a25321552bcb1 "Bot API 10.5 HTML source"
expect_sha "$patch_dir/tba-parser-projection.patch" a8e42e98f33ae3b09d4730c9268d02aad0e0105f9a4e4cc18aa2e35a7dc91cc8 "projection patch"
expect_sha "$patch_dir/tba-no-markdown.patch" 4feeba79ac047ceb84dfa94343986c85e1738a78c80862b247964079bfc418cc "no-markdown patch"
expect_sha "$patch_dir/tba-typed-permissive.patch" ed4f504e7ec773fc5148af679eaf99c11a035513a4294c1a4dae550de6b81fcd "typed-permissive patch"
expect_sha "$patch_dir/tba-heading-whitespace.patch" a999ed802a074c93f4abdfb4d781c176f0a7b05b71ac6e22fbec1fa001dd495b "heading-whitespace patch"
expect_sha "$patch_dir/tba-split-text-nodes.patch" 2c4ca57871b6f0855db005465b1fb67ade1208eb104eb14c5651b1c48092986b "split-text-nodes patch"
expect_sha "$patch_dir/tba-doc-links.patch" f6689272c48f079f70d4650700fddb0f851b9686088634f9a714b697fb49e10c "doc-links patch"
expect_sha "$patch_dir/tba-description-md.patch" d594076620a479913fae2208f46e86be1eaaf6fdbfde0da3058b6881268f7a96 "description-md patch"
expect_sha "$patch_dir/tba-semantic-fixes.patch" b84f12c7bac2c32cbd0a5783b1a2bf6a1da0de281f1e26de6dd0361350544af3 "semantic-fixes patch"

mkdir -p "$provider"
if find "$provider" -mindepth 1 -maxdepth 1 -print -quit | grep -q .; then
  echo "provider output must be empty: $provider" >&2
  exit 1
fi

tar -xzf "$archive" --strip-components=1 --no-same-owner -C "$provider"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-parser-projection.patch"
CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$provider/target" \
  cargo +stable check --offline --manifest-path "$provider/Cargo.toml"
expect_sha "$provider/Cargo.lock" 5da2ab704722f8ff63a916d0825a3e61333d7fb968e49f7b654ef3cd50f65b26 "reqwest-free projection lock"

patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-no-markdown.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-typed-permissive.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-heading-whitespace.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-split-text-nodes.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-doc-links.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-description-md.patch"
patch --batch --forward -p1 -d "$provider" < "$patch_dir/tba-semantic-fixes.patch"
CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$provider/target" \
  cargo +stable check --offline --manifest-path "$provider/Cargo.toml"
expect_sha "$provider/Cargo.lock" 0ec5ff97a1fc0887f290e7f29840d88148b66da949258001037464cdcd233a29 "final typed provider lock"

CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$provider/target" \
  cargo +stable test --locked --offline --manifest-path "$provider/Cargo.toml"
TBA_DOCS_HTML="$plain_html" CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$provider/target" \
  cargo +stable test --locked --offline --manifest-path "$provider/Cargo.toml" \
  --test pinned_docs pinned_docs_are_consumable_without_serialization -- --ignored --exact

printf 'Prepared provider: %s\nFinal Cargo.lock SHA-256: ' "$provider"
sha256_file "$provider/Cargo.lock"
