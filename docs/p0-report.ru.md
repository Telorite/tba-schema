# P0 — сводный отчёт по inventory и differential research

Дата фиксации: **2026-12-03 UTC**. Статус: **исследовательские измерения собраны; P0 review не проведён; P1 заблокирован**.

Этот отчёт сводит P0-01–06 и P0-08–10. Он не утверждает принятый контракт Telegram, не выбирает производственный backend и не заменяет независимое ревью. Все расхождения и ограничения сохранены; голоса источников не подсчитывались.

## Краткий вывод

- Зафиксированы текущие публичные документы Telegram с заявленной версией Bot API 10.5 и 625 связанными Markdown-страницами. Документы — одна линия происхождения; это хешированные ответы изменяемых URL, не подписанный и не атомарный release snapshot. Права на распространение не установлены, поэтому raw captures остаются в игнорируемом `target/research/`.
- Официальный OpenAPI не подтверждён: canonical `core.telegram.org/bots/api.json` вернул HTML-страницу Page not found с HTTP 200. Доступный `corefork`-кандидат заявляет OpenAPI 3.2.0 и Bot API 10.4, но его официальность, происхождение и права не подтверждены.
- Исследование C++ на закреплённых исходниках выполнено. Clang дал наиболее полные результаты в измеренном подмножестве; это рекомендация для ревью, не утверждённый выбор production backend. Проверка лицензий `cpp_ls` не прошла.
- Три документационных парсера повторно запущены на одном сохранённом HTML. `tba-parser` и GramIO выдали совпадающие имена 194 методов и 426 документированных типов; field-level diff измерил расхождения форм типов, ограничений и маркеров. Ark повторно завершился execution error, его trigger ранее локализован до конкретного поля и пути разбора; Butcher недоступен. Победитель/backend не выбран.
- Draft 7 differential выполнен на синтетическом корпусе и закреплённом JSON Schema Test Suite. Локальная регистрация вложенного suite `$id` сняла первоначальный harness/network blocker DIFF-009 без сетевых запросов; остальные несовпадения и execution errors сохранены, строгий gate **не зелёный**.
- Исторический запуск `./scripts/check.sh` с provisioned Lean 4.19.0 и network isolation завершился exit 0: Rust checks, Lean build и axiom audit успешны. Текущий повтор без доступного `lake` проверил Rust часть, затем завершился exit 127; точный результат приведён ниже. Эти checks не доказывают Rust refinement и не связывают Lean-модель с Telegram. Aeneas не перевёл фактический Rust source; Hax `legacy-lean` закреплён отдельным research-only source pin, но его offline dependency/license audit остановился на отсутствующем в cache crate `extension-traits`, а сам backend не запускался.
- P0-07 (review и решение maintainer) не выполнен. До него P1 не начинать.

## Статусы P0

| Задача | Результат | Ограничение / остаток |
|---|---|---|
| P0-01 — официальные документы | **Выполнено с ограничениями.** HTML, Markdown и changelog сохранены локально; страницы и хеши перечислены в manifests. | Нет издательского immutable pin и разрешения на распространение; страницы собирались в разные моменты. |
| P0-02 — OpenAPI | **Исследовано; официальный источник не подтверждён.** Проверены canonical и corefork URL, формат, метаданные и заявленная версия. | Maintainer должен решить, достаточно ли свидетельств, чтобы зафиксировать официальный OpenAPI как недоступный для текущего среза. Corefork не повышать до official. |
| P0-03 — сервер и TDLib | **Выполнено для закреплённых исходников.** Сервер и TDLib, compile database и specimen locations зафиксированы в C++ отчёте. | Статический анализ локальной реализации не утверждает поведение облачного endpoint. |
| P0-04 — парсеры документации | **Field-level сравнение выполнено на общей копии HTML.** Два успешных результата дважды совпали по output hash; 194 метода и 426 документированных типов сопоставлены, discrepancy paths сохранены в `research/results/docs-parser-differential.json`. Ark повторно упал на parse; диагностика локализовала integer conversion. | Butcher source/license/lock недоступны; lineage частично общая; сторонний парсер не изменялся; нет независимого review, полного license audit или решения о повторном использовании. |
| P0-05 — C++ frontends | **Измерения выполнены** на одной ревизии для Clang, `cpp_ls` и tree-sitter. | Clang — только рекомендация; проверка лицензий `cpp_ls` завершилась ошибками; backend не утверждён. |
| P0-06 — Rust/Lean/Aeneas | **Блокер подтверждён.** Charon извлёк LLBC, но две версии Aeneas не перевели фактический `src/evidence.rs` в проверяемый Lean. | Source-linked proof отсутствует. Hax commit `7e86dc5…` закреплён только в ignored research checkout; legacy backend и полная dependency/license closure не запускались/не проверены. |
| P0-07 — review и решение | **Не выполнено.** | Требуется отдельное maintainer review и явное решение о пределах следующего этапа. |
| P0-08 — candidate pairs | **Матрица ниже уточнена; hash-пара исполнена на общем corpus.** | Несколько пар по-прежнему не имеют подходящих закреплённых кандидатов/зависимостей; наличие pin не означает одобрение. |
| P0-09 — differential | **Исследования выполнены; gate не пройден.** | DIFF-001–008 открыты; DIFF-009 перепроверен после исправления local resource index в harness и остаётся на review/disposition. |
| P0-10 — расширенные сравнения | **Частично выполнено.** Docs extraction, C++, JSON Schema и ограниченный SHA-256 cross-check измерены; остальные области отмечены как непроверенные или заблокированные. | Нельзя переносить результаты одной области на другую. |

## Источники и ключевые измерения

### Документация и OpenAPI

Первичные ответы от `core.telegram.org` на дату захвата:

| Представление | Размер | SHA-256 |
|---|---:|---|
| HTML `https://core.telegram.org/bots/api` | 912 807 B | `71dc0ac3f493a0b136eea1e836784ed755f73bff7ac2ddee04e5ffffa6c399e1` |
| Markdown `https://core.telegram.org/bots/api.md` | 41 344 B | `7e05087eb8ad4d613daaf9c2203b2e0a5e1ea1cb25b707bad595188120c06089` |
| HTML changelog | 227 263 B | `f369a5cb6fcac8f6645cb8e6187f922c0503c0c053b63e9de360e4e709fe9332` |
| Markdown changelog | 187 820 B | `ffe61253682930fa9bbbd2fb5e99df076b8933f9a6e2f7720052db3a1a5c0bec` |

Changelog сообщает Bot API 10.5 от 22.11.2026. HTML и Markdown — одна линия Telegram docs, не независимые подтверждения. Обход связанных Markdown-страниц дал **625/625 HTTP 200**, 194 метода, 426 типов и 5 index/root pages. Страницы собраны в интервале времени; общий граф не является атомарным snapshot.

`core.telegram.org/bots/api.json` вернул HTTP 200 с `text/html` и Page not found; его Markdown alternate вернул 404. `corefork.telegram.org/bots/api.json` вернул JSON, 1 976 865 B, SHA-256 `3139e8d5ee5c6d1e69f671b469dd243a2364922912004085f8d13adf8d2d37b4`; документ заявляет OpenAPI 3.2.0, `info.version=10.4`, 194 paths и 672 component schemas. Это не подтверждает его официальность или независимую generator lineage; current changelog уже сообщает 10.5. Лицензия/redistribution для документации и OpenAPI не установлена.

### Документационные парсеры

Общий вход — сохранённый HTML Bot API, 912 807 B, SHA-256 `71dc0ac3…c399e1`; повторный запуск парсеров сеть не использовал.

| Реализация | Результат |
|---|---|
| `teloxide/tba-parser`, commit `b28b23b983ddd9ae616e699f2b3792c833bc9868` | Exit 0 дважды на tracked runner; 194 метода, 426 объектов. Projection включает существующий `WithMultipart` и `docs_link`; SHA обоих запусков `edb6fa2e…55732127`. |
| `gramiojs/schema-parser`, commit `1eceae5b6adb8e7f7618a80e533404591f79dad6` | Exit 0 дважды в network namespace без сети; повторные outputs SHA `ae794b60…`, побайтно одинаковы. 194 метода, 429 объектов, из них 3 синтетических `APIResponse*`; 426 документированных типов. `currencies.json` намеренно не передавался. |
| `ark0f/tg-bot-api`, commit `8537bb4d61c50594fa67b412f77f3246a0ebda51` | Повторный запуск Exit 1: `ParseIntError { kind: InvalidDigit }`; output schema отсутствует; лог SHA `dfb15498…`. Изолированная инструментализация локализовала токен `invoice_payment` в `TransactionPartnerUser.subscription_period`: pattern `Can be` подбирает quoted discriminator, затем integer branch преобразует его в `i64`. Это execution error на данном входе, не нулевая coverage или отрицательный результат извлечения; upstream-код не исправлялся. |
| aiogram Butcher | Исходный репозиторий инструмента недоступен по проверенному адресу; license, pin и lock не подтверждены. Cached entities не являются запуском парсера на общем входе. |

Успешные выходы содержат одинаковые наборы имён **194/194 методов и 426/426 документированных типов**. Field-level diff и сравнение comparator хранятся в `research/reports/P0-04-docs-parser-diff.md`, `research/results/docs-parser-differential.json` и `research/p0/docs/`; хеши и точный scope — в `research/manifests/p0-docs-extraction-2026-12-03.toml`.

Из 997 общих method parameters и 1 992 object fields не найдено расхождений имён или requiredness. Измерены 2 method type-shape и 30 object-field shape differences: 2 method и 5 object currency-полей `string` против GramIO `Currencies` reference, а 25 upload-полей `string` против `InputFile | string`. `InputFile` — `unknown` в tba-parser и `file` в GramIO. 29 общих unions совпали по variant shapes. GramIO создал три synthetic `APIResponse*` wrapper; его семь ссылок `Currencies` остались без target object, поскольку optional currency input пропущен.

Раздельный annotation diff обнаружил enum расхождения на 3 method и 4 object-field paths; 279 object fields и 114 method returns имеют одинаковое значение, но разные роли `default` и `const`; дополнительные односторонние defaults и semantic markers перечислены в tracked JSON/report. 31 multipart-marked method совпали. Условие `sendMessage.chat_id` остаётся прозой. Ничто из этого не разрешает контрактный конфликт и не выбирает парсер.

Также сопоставлены descriptions и ссылки: 191/194 method descriptions и 394/426 object descriptions совпали побайтно; ещё 29 object descriptions совпали после схлопывания whitespace. Среди 997 parameter descriptions 987 совпали точно и 2 дополнительных — после whitespace normalization; среди 1 992 object-field descriptions точных совпадений 1 957 и ещё 6 после normalization. Оставшиеся текстовые различия перечислены путями без сохранения прозы. Совпали все 194 method и 426 common object URL fragments/anchors. В GramIO проверено 1 151 разрешённое reference: target anchors согласованы; 7 `Currencies` остаются unresolved из-за опущенного файла.

Version metadata представлено по-разному: SemVer `10.5.0` у tba-parser и структурированные major/minor `10.5` с датой `2026-11-22` у GramIO; major/minor совпадают. Только проекция tba-parser содержит `recent_changes`.

Независимость неполная: Ark и tba-parser содержат побайтно одинаковый `extractor.rs` (SHA-256 `17a928872315fa0a96ce19baa0d56d30c0e6444f5f68c9a76687ae633418de96`). GramIO использует портированную sentence-parser lineage того же семейства, хотя structural HTML extraction отличается. Две успешные реализации — не голосование и не основание объявить победителя.

Декларируемые package-level licenses: tba-parser и Ark — `MIT OR Apache-2.0`, GramIO — `MIT`. Это не полный аудит транзитивных зависимостей/redistribution. Source pins, повторные output hashes, lock hashes, команды и ограничения записаны в tracked `research/manifests/p0-docs-extraction-2026-12-03.toml` и `research/reports/P0-04-docs-parser-diff.md`; raw inputs, full parser outputs and third-party checkouts не перенесены в Git.

### C++ и TDLib

- Bot API server: commit `5df614c91dab8662cfbb24a501ec89949fdcfebb`; TDLib submodule: `f10611ee1f03f91ddae8185483a1ccfd3d664668` (1.8.71). Обе upstream-позиции объявляют BSL-1.0.
- Compile database содержит 732 записи; измеренная область — 9 server translation units. Clang 23.1.5 принял **9/9 TU**, разрешил **14/14** выбранных вызовов и **15/15** sampled guard references. Это `-fsyntax-only` по compile flags проекта, не production build assertion.
- `cpp_ls` вернул сводку по 9/9 TU, но имел parse findings в валидном коде, разрешил 13/14 вызовов и 13/15 sampled guard references; 0/2 out-of-line serializer definitions представлены как semantic facts.
- tree-sitter-cpp извлёк 27/27 выбранных serializer keys, но whole-file parse errors есть в 2/9 TU и semantic resolution он не предоставляет.
- `cargo deny` на `cpp_ls` завершился exit 4: у части локальных workspace crates отсутствуют license поля, а ISC и CC0-1.0 не удовлетворили текущему allowlist. Репозиторий содержит MIT license, но это не заменяет разбор workspace/transitive graph и разрешение политики. Promotion `cpp_ls` требует отдельного license review.

В пределах проверенного specimen-набора Clang дал наиболее полную semantic reference. `cpp_ls` остаётся кандидатом на indexing/glue, tree-sitter — на синтаксическую навигацию. Это не утверждённое решение о backend или лицензировании.

### JSON Schema и инциденты

Синтетический Draft 7 corpus: 22 случая, 5 случаев с pairwise disagreement и 5 с golden mismatch; неполных результатов нет. Corpus SHA-256 `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`.

Закреплённый JSON-Schema-Test-Suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`, suite license MIT. На применимом Draft 7 подмножестве без format assertion: **285 групп / 972 instances**:

| Валидатор | Выполнено | Execution errors | Mismatches |
|---|---:|---:|---:|
| Python `jsonschema` 4.26.0 | 972 | 0 | 0 |
| `fastjsonschema` 2.21.2 | 948 | 24 | 26 |
| Rust `jsonschema` 0.33.0 | 972 | 0 | 1 |

После локального indexing вложенных абсолютных `$id` suite resources повторный no-network прогон сохранил 27 pairwise-disagreement instances и 28 retained groups. Два Python-движка используют общие CPython JSON/numeric semantics; Rust lane — отдельная реализация. Результаты не определяют победителя и не являются Telegram-семантикой.

DIFF-001–008 остаются открытыми; DIFF-009 больше не блокируется harness для конкретного suite case и выдаёт ожидаемые значения, но также остаётся открытым до независимого review/disposition. В ошибках fastjsonschema осталось 24 instance (10 unresolved-ref groups и NUL codegen group); Rust сохраняет один mismatch. Ошибка исполнения, несовпадение валидатора и снятый локальной fixture регистрацией network-policy blocker не объединяются в один статус. Внешние issues не создавались; Telegram API не вызывался.

## Матрица P0-08 / P0-10

Статусы отражают актуальные проверки по 2026-12-03, не одобрение зависимости.

| Область и candidate pair | Проверено | Результат | Статус / следующий предел |
|---|---|---|---|
| Docs extraction: Ark `tg-bot-api` ↔ GramIO; дополнительная пара tba-parser ↔ GramIO | Общий frozen HTML; field-level comparer, repeated output hashes, exact pins и lock hashes записаны | Ark повторно завершился parse error на `TransactionPartnerUser.subscription_period`; два успешных parser outputs сопоставлены по 997 parameters и 1 992 object fields. Структурные, annotation и marker differences перечислены отдельно; execution error и omitted currencies input не маскируются | Измерено на одном capture; общая lineage, не полный transitive license audit, Butcher недоступен. Нужны independent review, rights/provenance decision и maintainer choice; winner/backend не выбран. |
| Markdown AST: comrak ↔ markdown-rs | Общего AST fixture run и закреплённых source/dependency pins нет; кандидаты не установлены для этого spike | Не измерено. Python-Markdown в crawl использовался для link inventory, не как проверка этой пары | Не выполнено; требуется точный scope/dialect, source pins и audit обеих dependency closures. Не выводить результаты crawl на AST-интероперабельность. |
| C++ AST: Clang ↔ `cpp_ls`; tree-sitter supplementary | Одна закреплённая серверная revision и compile configuration | Числа и ошибки приведены выше; Clang покрыл измеренное семантическое подмножество полнее | Измерено ограниченно; лицензия `cpp_ls` не прошла audit; maintainer decision отсутствует. |
| OpenAPI validation: `oas3`/`openapiv3` ↔ `kin-openapi` | Нет общего parser/validator run и закреплённого dependency pair | Official OpenAPI не подтверждён; corefork schema — кандидат 3.2.0 / API 10.4. Validation не следует смешивать с import/lowering | Не выполнено; нужны source/dependency pins, подтверждённая dialect compatibility, provenance и license audit. |
| JSON Schema Draft 7: Rust `jsonschema` ↔ Python `jsonschema` / `fastjsonschema` | Синтетический corpus и закреплённая официальная suite; второй suite run учёл вложенные абсолютные `$id` | 5 synthetic disagreements; в suite Python `jsonschema`: 0 mismatches, Rust `jsonschema`: 1, `fastjsonschema`: 26 mismatches и 24 execution errors из 972 instances. DIFF-009 local resolver blocker снят, прочие инциденты открыты | Выполнено как исследование; strict gate красный, независимый review ожидает, полные повторяемые Python wheel hashes отсутствуют. |
| Schema inclusion: `json-schema-diff` ↔ `jsonsubschema` | Нет закреплённых source/dependency pins и общего input/witness corpus | Не измерено; change classification и set inclusion не отождествлялись | Не выполнено; сначала нужны version/domain pins, license/dependency audit и witness protocol. |
| SDK conversion: `typify` ↔ существующие SDK generators | Нет принятого versioned contract, закреплённых generator sources или wire golden run | Не измерено; SDK surface не нормативен и не эквивалентен один-к-одному | Не выполнено; нельзя выбирать target output до P0 review и contract/version scope. |
| Hash: Rust `sha2` ↔ OpenSSL | Исторические 8 byte streams; harness и lock tracked | Исторически `sha2` 0.10.9 и OpenSSL/libcrypto 4.1.0 совпали на 8/8 streams и 3/3 стандартных vectors. Из clean checkout воспроизводятся 5 синтетических streams; два raw documentation captures намеренно не сохранены, поэтому полный исторический run повторить нельзя. | Executed-limited research pair; no production dependency selection. Harness, lock и ограничения: `research/p0/hash-spike/`, `research/reports/P0-10-hash-report.md`. |
| Proof extraction: Aeneas ↔ Hax | Две версии Aeneas проверены на фактическом source; Hax commit `7e86dc5a5aed5ac161028efb6bf8d5ef863231ca` закреплён в ignored research checkout. Offline `cargo deny` завершился exit 1 из-за отсутствующего в cache `extension-traits`; полный license audit не состоялся. | Charon извлёк LLBC; обе трансляции Aeneas завершились ошибкой. В Hax docs recommended `lean` использует Charon/Aeneas, а `legacy-lean` — Hax engine с делегированием импорта frontend output OCaml engine; legacy backend не запускался. | Заблокировано; source pin не означает dependency closure или license approval. Нужны явно подготовленные зависимости, полный license review и ограниченный backend run; source-linked proof отсутствует. |

## Toolchain, зависимости и воспроизводимость

- Текущий запуск `./scripts/check.sh` 2026-12-03 под Rust/Cargo 1.85.1, `CARGO_NET_OFFLINE=true` и `TMPDIR=$PWD/target/tmp` прошёл fmt, Clippy и workspace tests, затем завершился exit 127 на Lean (`lake: command not found`). Игнорируемый лог `target/research/p0-docs-extraction/project-check-final-2026-12-03.log`, SHA-256 `ebd519e2430c949357edbf8d00c2b7cff5fae9d09a9aae6c72ab1967f2796f20`. Исторически, с pinned Lean 4.19.0 `bin` в `PATH`, `RUSTUP_AUTO_INSTALL=0`, offline Cargo и network isolation полный скрипт завершился exit 0: Rust checks, Lean build и axiom audit пяти bootstrap theorems прошли. Лог того запуска: `target/research/p0-project-check-final.log`, SHA-256 `1e8f235108a33e6014ad2a841a44b9e9c2aec5636657d79bbdc3234b9ea23647`; прежний default-path failure: `target/research/p0-project-check-default-path-failure.log`, SHA-256 `4cb33636624081b1d0cb826be40468736ecdbd3195a9192ccb26a8f08331b808`.
- Toolchain проекта: Rust/Cargo 1.85.1; Lean 4.19.0. Теоремы `unknown_not_absent`, `unknown_has_no_evidence`, `required_rejects_absence`, `optional_nonnullable_rejects_null`, `optional_nonnullable_accepts_absence` проверены Lean и не зависят от axioms. Это abstract bootstrap model, не доказательство Rust-кода, Telegram или реального сервера.
- Реальный `Cargo.lock` включён в P0.1, SHA-256 `e7261be1a2c1162c84876dfd768b1542a98f08c13b3a5c57127c8d319216a000`. `cargo +1.85.1 metadata`, `tree`, `test --all-targets` и `clippy --all-targets --all-features -D warnings` прошли с `--locked --offline`; hash до и после совпал. Это закрепляет реальное разрешение зависимостей, но не означает одобрение production backend.
- `cargo +stable deny --manifest-path Cargo.toml --config research/manifests/cargo-deny-license-audit.toml --offline --locked check licenses`: exit 0 (`licenses ok`) с предупреждениями о неиспользуемых разрешениях. Allowlist помечен research-only и не является общей политикой распространения. Это проверка Rust workspace graph, не полный audit Python/npm/внешних parser dependencies.
- Python 3.14.10: версии пакетов приведены в `differential/requirements.txt`; его SHA-256 `44cce13982873d0707bcb3f30fe0f8a38edae193647543426b5f471df39bfc77`; `pip check` успешен. Wheel hashes/platform wheelhouse отсутствуют, поэтому полная воспроизводимость внешнего Python dependency installation не подтверждена.
- First-party manifests, harnesses и разрешённые минимизированные результаты находятся в tracked `research/`. Raw captures, external source checkouts, большие AST/parser outputs, build directories и локальные execution logs остаются ignored под `target/research/`; они не распространяются этим репозиторием.

## Артефакты и границы

Tracked first-party harnesses, manifests and permitted results:

- `research/README.md` documents the retention boundary and clean-checkout replay limits.
- `research/p0/json-schema/` contains the official-suite runner, focused DIFF-009 replay and DIFF-001–009 re-verification harnesses.
- `research/results/` retains the synthetic differential report, pre/post-index official-suite reports, focused incident results and the five-stream SHA recheck; hashes are recorded in the research manifests.
- `research/p0/hash-spike/` contains the isolated Rust harness/lock, deterministic corpus generator and OpenSSL recheck.
- `research/p0/cpp/` contains first-party Clang/tree-sitter/cpp_ls measurement harnesses and minimized controls; the detailed scoped summary is `research/reports/P0-03-05-cpp-report.md`.
- `research/reports/P0-06-hax-legacy-spike.md` retains the exact Hax source pin and offline dependency/license blockers; the external checkout and its generated artifacts are not included.
- `research/manifests/` records exact source/tool pins, artifact hashes, license notices and what remains intentionally external.

Ignored local evidence and logs:

- `target/research/docs-capture-2026-12-02/`: raw capture и manifests; `source-manifest.json` SHA-256 `2c87918ae6648bcb4369c2263646e36fe7c8292bf2a66c01b36fee79cf17b84b`, `page-manifest.csv` SHA-256 `20525d24e31efb0f388227d5e6051e263a606e93ff480f1bc8538e2b75027ec8`, `page-sha256.txt` SHA-256 `aa0bf57dae9a88f0fe7d214e3eb27848fecd930f97434faa3abb918ab9a5e8f0`.
- `target/research/p0-docs-extraction/P0-04-follow-up.md`: команды, pins, lock/output hashes и локализация Ark error по точному полю/token.
- Earlier ignored `target/research/p0-hash/P0-10-hash-report.md`: historical offline `sha2` ↔ OpenSSL common-byte run and recheck; superseded by the tracked scoped report at `research/reports/P0-10-hash-report.md`.
- `target/research/p0-hax/hax-license-audit-offline.log`: Hax `cargo deny` offline resolution failure, exit 1; SHA-256 `cbecb3d49f6158fb9ed4b5654c915582abd09d241a345d586312c424c7ab9980`; license audit did not complete.
- `research/reports/P0-03-05-cpp-report.md`: tracked scoped C++ measurements and controls; SHA-256 `a215473d2ff7cedd91392670c209d1253d6875649ac9f77e2c0debd03a264bbf`. Большие source-derived outputs и generated diagnostics остаются ignored под `target/research/p0-cpp/`.
- `target/research/p0-aeneas/P0-06-report.md`: Rust/Charon/Aeneas compatibility, source hash, команды и blockers; SHA-256 `48046b3582f1d1638a1162496bed8482f924c391417eb5ee0fa3e2429b058189`.
- Earlier ignored `target/research/p0-differential-final.json`: same synthetic Draft 7 baseline now tracked at `research/results/differential-synthetic.json`, SHA-256 `9d8d78a20b7f2f65bef11ea94c10706d6c7c3c0df0a233ecc8c438217259a249`.
- Earlier ignored official-suite reports are retained as tracked `research/results/official-json-schema-draft7-report.json` (SHA-256 `6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`) and `research/results/official-json-schema-draft7-report-before-local-resource-index.json` (SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`).
- `target/research/cargo-deny-project-license-audit.log`: project Cargo graph audit, exit 0; SHA-256 `6c55949d6597ccbbe4ad3a38ccbb219c91b200f2aad2ee7732880c9f265dba51`.

Распространение Telegram docs/OpenAPI bytes не разрешено этим отчётом. Никаких Bot API запросов к `api.telegram.org`, upstream issues, external writes, SDK PR edits или live tests не выполнялось.

## Оставшиеся решения / следующий шаг

P0 gate не считается пройденным: официальный OpenAPI не подтверждён/не классифицирован maintainer как недоступный; C++ рекомендация не утверждена и `cpp_ls` license gate не пройден; P0-04 остаётся с диагностированной ошибкой Ark и неполной независимостью; JSON Schema differential остаётся красным после снятия отдельного DIFF-009 harness blocker; Aeneas/legacy-Hax feasibility не разрешена; redistribution rights неизвестны.

### Решения, требующие P0-07 review

1. Достаточно ли проверки canonical OpenAPI URL, чтобы считать официальный OpenAPI недоступным для этого среза (не утверждая глобальное отсутствие), или maintainer укажет иной официальный URL?
2. Принимать ли Clang только как измеренный semantic reference для текущего specimen-набора; остаётся ли `cpp_ls` исключённым до license metadata/allowlist review?
3. Считать ли текущий Ark commit непригодным для этого corpus после локализации ошибки, либо требуется исследовать другой exact revision; принимать ли частично lineage-shared пару `tba-parser`/GramIO только как исследовательскую?
4. Разрешить ли отдельно подготовить pinned Hax `legacy-lean` build/run после полного dependency/license audit (предыдущий offline audit заблокирован отсутствующим `extension-traits`), или оставить source-linked proof заблокированным до решения о toolchain/scope?
5. Какой scope и provenance допустимы для candidate OpenAPI 3.2/API 10.4 и raw documentation; права на распространение не выводить из доступности URL.
6. Рассмотреть DIFF-001–009 индивидуально, включая уже re-tested DIFF-009; не снимать strict gate голосованием и не менять ожидаемые значения.
7. Считать ли ограниченный `sha2` ↔ OpenSSL cross-check достаточным только для утилитарного P0 evidence (без выбора production dependency), или нужен иной input/platform scope?

Следующий разрешённый шаг — **P0-07 review** этого evidence package и явные решения maintainer по ограниченному scope, не начало P1.
