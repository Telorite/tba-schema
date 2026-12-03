# P0-03 / P0-05: C++ frontend comparison

## Result

For these pinned Telegram Bot API server sources, **Clang was the strongest
semantic reference in the measured subset**. It accepted all 9 server
translation units using the project's CMake compile commands and produced
resolved AST references for all 14 selected calls and all 15 sampled guard
identifiers. This is not a production backend selection.

`tree-sitter-cpp` is useful for fast, local syntax extraction: it recovered all
27 serializer keys below and its six specimen subtrees have no errors. It is
syntax-only, however, and the whole-file run reported errors in valid code.
`cpp_ls` offers useful indexing and cross-file lookups, but this run found a
valid-code parse mismatch, one unresolved selected call, two unresolved guard
references, and no semantic facts for either out-of-line serializer definition.
Do not treat these three tools' outputs as equivalent.

All work was read-only with respect to the Thessa project and Telegram: there
were no project edits, Telegram API requests, upstream writes, or issue
submissions. Checkouts, generated headers, probes, binaries, and reports are
under ignored `target/research/p0-cpp`; source checkouts and source-derived
outputs are not copied into Git.

## Pinned inputs and tool versions

| Input | Exact revision / version |
|---|---|
| Official `tdlib/telegram-bot-api` | `5df614c91dab8662cfbb24a501ec89949fdcfebb`, version 10.5, 2026-11-22 |
| `td` submodule | `f10611ee1f03f91ddae8185483a1ccfd3d664668`, version 1.8.71 |
| `cpp_ls` | `892bd7d99a6f8d6fae9ff4084cd229812f4c983b`; `cpp_inspect` crate 0.6.0 |
| Clang | `/usr/bin/clang++` 23.1.5 |
| `tree-sitter` / `tree-sitter-cpp` | 0.25.2 / 0.23.4 |
| Rust used for `cpp_ls` | stable 1.100.1 |
| CMake / Python | 4.5.1 / 3.14.10 |

The generated compile database has 732 entries total; this report's TU
denominator is specifically its **9 Bot API server `.cpp` entries**, not all
TDLib translation units. The `td` submodule was pinned and its generated API
headers were produced before parsing. Both repositories declare Boost
Software License 1.0; the server's `LICENSE_1_0.txt` SHA-256 is
`c9bff75738922193e67fa726fa225535870d2aa1059f91452c411736284ad566`.

Important source hashes:

| File | SHA-256 |
|---|---|
| `telegram-bot-api/Client.cpp` | `e9f7549116ac31fdfe7a66d49265aa482133c24309aea9aa088c7aa820f27cd6` |
| `telegram-bot-api/Client.h` | `2b0300336c4fbd4462c793a5f77a3b6f852e906bd044f155c09d66717f730e38` |
| `telegram-bot-api/WebhookActor.cpp` | `b64e2d62034b425673c644cddd47d2d5b87790f141805d2f87b23435fb5aabb7` |
| `td/td/generate/scheme/telegram_api.tl` | `d0fac4a5a2e2a4ace78dafaed2416179db54362671dddefa370429e41cce69d5` |

## Coverage and denominators

| Frontend / check | Denominator | Result |
|---|---:|---|
| Clang syntax + semantic analysis of server TUs | 9 TUs | **9/9 accepted**, 0 compiler errors |
| `cpp_ls` per-TU summary | 9 TUs | **9/9 returned** a summary; no missing target TU |
| `cpp_ls` cooked diagnostics | 9 TUs | 3 parse findings, all follow-ons at `Client.cpp:19419`; other 8 TUs had 0 |
| tree-sitter full-file roots | 9 TUs + 2 headers = 11 roots | 5 `ERROR` nodes, 2 missing nodes, 3/11 roots with `has_error` |
| tree-sitter TU roots only | 9 TUs | 2/9 roots with errors (`Client.cpp`, `WebhookActor.cpp`); no TU missing |
| Handler facts (`getMe`, `sendMessage`, `getUpdates`) | 3 | `cpp_ls` found 3/3 signatures |
| Registration-to-handler references | 3 | `cpp_ls` found 3/3 targets |
| Selected direct callsites | 14 | Clang **14/14** resolved; `cpp_ls` **13/14** |
| Sampled guard/output-condition identifiers | 15 | Clang **15/15** referenced; `cpp_ls` **13/15** |
| Direct serializer field keys | 27 | Clang and tree-sitter both extracted **27/27**, with identical key sets |
| Out-of-line serializer class definitions in `cpp_ls` facts | 2 | **0/2** indexed as semantic facts; syntax-tree grep does show the class nodes |

Clang used `-fsyntax-only` with each TU's own compile-database arguments, so it
performed compiler parsing and semantic analysis without code generation.
tree-sitter was run on raw source and is syntax-only. `cpp_ls` was treated as
its Rust parser plus semantic/index engine, not as Clang.

The tree-sitter whole-file failures do not overlap the six specimen subtrees:
`init_methods`, the three handlers, `JsonUser`, and `JsonLivePhoto` all have
clean local subtrees. Its two `Client.cpp` `ERROR` nodes are around the valid
pointer-to-member call at line 14400.
It also reports a missing node at EOF in that TU. In `WebhookActor.cpp`, the
three errors are semicolons after `SCOPE_EXIT` blocks (lines 111, 314, 594);
the header's one missing node is in `Client.h` at line 1651.

`cpp_ls`'s three findings at `Client.cpp:19419` are parser diagnostics around
a valid loop condition. They are not Clang
errors: Clang accepts the TU. `cpp_ls` reports no parse findings for the other
eight server TUs.

## Five specimen results

### 1. `getMe`

- Registration: `Client.cpp:222`, `"getme"` → `process_get_me_query`.
- Handler: `Client.cpp:14406`; `cpp_ls` fact has return type `td::Status` and
  parameter `PromisedQueryPtr &query`.
- Guard: one early rejection for an unavailable bot type with status 500
  (`14407–14409`); success constructs a `JsonUser` reply and passes it to
  `answer_query` (`14411`).
- No request fields are parsed in this handler.
- Clang resolves `answer_query`; `cpp_ls define` returns no target for that
  call. Its separate `JsonUser` type lookup returns the `Client.h:95`
  declaration, not the out-of-line definition.

### 2. `sendMessage`

- Registration: `Client.cpp:241`, `"sendmessage"` →
  `process_send_message_query`.
- Handler: `Client.cpp:14655`; `cpp_ls` reports the correct signature.
- The handler parses `chat_id` as a safe `int64`; if valid, it applies the
  unsent-message fast-path limit of 310 before continuing (`14656–14664`).
  It delegates message-text construction at `14666–14667`.
- The measured direct parse path reads six query names:
  `chat_id`, `text`, `parse_mode`, `entities`, `link_preview_options`, and the
  legacy `disable_web_page_preview`. `link_preview_options`, when present, is
  JSON-decoded and expects an object with `is_disabled`, `url`,
  `prefer_small_media`, `prefer_large_media`, and `show_above_text`
  (`12604–12631`). Empty text returns a 400 error (`12643–12645`).
- The `do_send_message` downstream path accepts further options; those
  additional options are outside this selected parse-field denominator.

### 3. `getUpdates`

- Registration: `Client.cpp:414`, `"getupdates"` →
  `process_get_updates_query`.
- Handler: `Client.cpp:17704`; `cpp_ls` reports the correct signature.
- Four request fields are handled: `offset` (default 0), `limit` (default 100,
  clamped 1–100), `timeout` (default 0, clamped 0–50), and `allowed_updates`
  (delegated to `update_allowed_update_types`) at `17711–17715`.
- There are three handler `if` guards: webhook conflict/early return
  (`17705–17709`), repeated-offset timeout adjustment (`17718–17720`), and
  repeated-offset limit reduction (`17721–17723`). The timeout ceiling is
  `LONG_POLL_MAX_TIMEOUT == 50` in `Client.h:1774`.
- All six selected direct calls in this handler are resolved by both Clang and
  `cpp_ls`.

### 4. `JsonUser`

- Definition: `Client.cpp:499–556`; used by `getMe` in full-bot-info mode.
- The serializer makes 22 direct object-field writes:
  `id`, `is_bot`, `first_name`, `last_name`, `username`, `language_code`,
  `is_premium`, `added_to_attachment_menu`, `active_usernames`,
  `can_join_groups`, `can_read_all_group_messages`, `supports_inline_queries`,
  `inline_query_placeholder`, `needs_inline_query_location`,
  `supports_guest_queries`, `can_connect_to_business`, `has_main_web_app`,
  `has_topics_enabled`, `has_topic_sidebar`,
  `allows_users_to_create_topics`, `can_manage_bots`, and
  `supports_join_request_queries`.
- Three keys are always written (`id`, `is_bot`, `first_name`); five are
  conditional on user information; 14 are in the `full_bot_info_` branch.
  Within that branch `active_usernames` and `inline_query_placeholder` have
  additional nonempty checks. Clang and tree-sitter agree on all 22 keys and
  their source locations.
- `cpp_ls facts --name JsonUser` on `Client.cpp` returns 0 facts;
  `members --class 'Client::JsonUser'` says `NotDeclaredHere`. Its syntax
  `grep` does expose the `ClassDef`, so this is a semantic-index gap, not total
  token loss.

### 5. `JsonLivePhoto`

- Definition: `Client.cpp:2581–2602`; one callsite emits this object under
  `"live_photo"` when the photo has video media.
- Five direct keys: `photo`, `duration`, `width`, `height`, and `mime_type`.
  The first four are always written; `mime_type` is guarded by a nonempty
  check. `json_store_file` additionally serializes the video file at line
  2595, so the five-key count is specifically direct object writes.
- Clang and tree-sitter agree on all five keys. `cpp_ls` resolves the
  `json_store_file` helper but has no `JsonLivePhoto` definition fact and does
  not resolve the sampled `mime_type_` guard reference.

### Resolution samples

The 14-call denominator covers the `getMe` response call, the
`sendMessage` handler and text-parser calls, all six `getUpdates` calls, and
the `JsonLivePhoto` file helper. `cpp_ls`'s only unresolved call is
`answer_query`; Clang's AST includes a referenced declaration for it.

The 15 guard/output-condition names were sampled at source locations, not
counted as 15 distinct branch conditions. `cpp_ls` misses
`inline_query_placeholder_` (`JsonUser`) and `mime_type_` (`JsonLivePhoto`);
Clang AST references resolve both. tree-sitter has no semantic-resolution
result and is therefore not scored as a miss in either denominator.

## Positive, negative, and incomplete controls

- **Positive:** the pinned real project, with generated headers, gives 9/9
  Clang TU successes. All six specimen subtrees are clean in tree-sitter.
- **Negative semantic control:** `probe-negative.cpp` is syntactically valid
  but calls the nonexistent `process_get_updates_typo`. Clang rejects it with
  “no member named”; `cpp_ls` emits one `undefined-field` finding at line 6;
  tree-sitter reports no syntax error. This illustrates syntax parsing versus
  semantic checking.
- **Incomplete control:** `probe-incomplete.cpp` ends inside a function-call
  argument list. Clang reports 5 syntax errors; tree-sitter reports one
  `ERROR` node and no missing nodes. `cpp_ls` diagnostics returns zero
  findings, while its summary says `cooked_reading: false`; it still exposes
  the preceding handler fact. Treat its empty diagnostics as incomplete, not
  as acceptance.

Probe SHA-256:

| Probe | SHA-256 |
|---|---|
| `probe-negative.cpp` | `4ca4fbef356c44df9ff98b943090cf74574a54e7c6b71e65aee5ba90c15c6786` |
| `probe-incomplete.cpp` | `7e2aacb3c3c1e78bc53c752f8daaf420c6e362adcb9b0497ffe139ad215be2d2` |

## Reproduction

The original run used the exact revisions and tool versions in
`research/manifests/p0-cpp-2026-12-02.toml`. Source checkouts, generated headers,
the compile database, AST dumps, parser outputs, and `cpp_inspect` binaries are
external/ignored inputs; none are vendored. After explicitly provisioning those
inputs in `target/research/p0-cpp` and generated build products, the tracked
harnesses are run from the project root:

```sh
export TBA_CPP_RESEARCH_ROOT="$PWD/target/research/p0-cpp"
export PYTHON="$TBA_CPP_RESEARCH_ROOT/tree-sitter-venv/bin/python"
"$PYTHON" research/p0/cpp/check_clang_tus.py
"$PYTHON" research/p0/cpp/check_tree_sitter.py
"$PYTHON" research/p0/cpp/generate_clang_ast.py
"$PYTHON" research/p0/cpp/reproduce_cpp_ls_metrics.py
"$PYTHON" research/p0/cpp/reproduce_specimen_metrics.py
```

`check_clang_tus.py` selects the 9 server translation units from the external
compile database, preserves their flags/includes, removes `-c` and `-o`, and
appends `-fsyntax-only`. The remaining scripts consume the separately generated
AST/index inputs and write source-derived output under the ignored research
root. The two small negative/incomplete controls are tracked in
`research/p0/cpp/`; no original server source or generated output is included.
The pinned source and toolchain details, license declarations and output policy
are recorded in the accompanying manifest. Python wheel hashes were not
captured, and a clean checkout alone is not sufficient to replay the experiment.

## Reuse recommendation and limitations

1. Use Clang with the project's compile database as the semantic source of
   truth for declarations, overloads, references, and guards. It is the only
   tested frontend here that accepted every target TU and resolved every
   selected semantic reference.
2. Use tree-sitter-cpp for fast syntax-level navigation and literal-key
   extraction, with explicit recovery/error reporting. Do not infer semantic
   binding from its nodes; its valid-code errors also show that versioned
   grammar coverage matters.
3. Keep `cpp_ls` as a potentially useful editor/index layer, but not the sole
   extractor for serializers or correctness-sensitive call graphs yet. In
   this pinned test it handled the negative control well and summarized all
   TUs, but its parse mismatch, two missing sampled guard references,
   unresolved `answer_query`, and absent nested serializer facts need
   fallbacks or validation.

The original machine-readable results and raw selected Clang AST dumps remain
ignored under `target/research/p0-cpp/`; they include source-derived diagnostics
and parser fragments and are not redistributed. The permitted summary metrics
and limitations are retained in this report and `docs/p0-report.ru.md`.
