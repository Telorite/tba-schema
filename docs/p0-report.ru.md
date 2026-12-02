# P0 — сводный отчёт по inventory и differential research

Дата фиксации: **2026-12-02 UTC**. Статус: **исследовательские измерения собраны; P0 review не проведён; P1 заблокирован**.

Этот отчёт сводит P0-01–06 и P0-08–10. Он не утверждает принятый контракт Telegram, не выбирает производственный backend и не заменяет независимое ревью. Все расхождения и ограничения сохранены; голоса источников не подсчитывались.

## Краткий вывод

- Зафиксированы текущие публичные документы Telegram с заявленной версией Bot API 10.5 и 625 связанными Markdown-страницами. Документы — одна линия происхождения; это хешированные ответы изменяемых URL, не подписанный и не атомарный release snapshot. Права на распространение не установлены, поэтому raw captures остаются в игнорируемом `target/research/`.
- Официальный OpenAPI не подтверждён: canonical `core.telegram.org/bots/api.json` вернул HTML-страницу Page not found с HTTP 200. Доступный `corefork`-кандидат заявляет OpenAPI 3.2.0 и Bot API 10.4, но его официальность, происхождение и права не подтверждены.
- Исследование C++ на закреплённых исходниках выполнено. Clang дал наиболее полные результаты в измеренном подмножестве; это рекомендация для ревью, не утверждённый выбор production backend. Проверка лицензий `cpp_ls` не прошла.
- Два документационных парсера обработали один и тот же сохранённый HTML. `tba-parser` и GramIO выдали совпадающие имена 194 методов и 426 документированных типов; есть структурные различия, общая линия происхождения частична. Для ошибки Ark локализовано конкретное поле и путь разбора, но upstream-кандидат не исправлялся; Butcher недоступен.
- Draft 7 differential выполнен на синтетическом корпусе и закреплённом JSON Schema Test Suite. Локальная регистрация вложенного suite `$id` сняла первоначальный harness/network blocker DIFF-009 без сетевых запросов; остальные несовпадения и execution errors сохранены, строгий gate **не зелёный**.
- Bootstrap-команда `./scripts/check.sh` прошла в network-isolated окружении: Rust проверки и Lean build/axiom audit успешны. Это не доказывает Rust refinement и не связывает Lean-модель с Telegram. Aeneas не перевёл фактический Rust source; Hax `legacy-lean` закреплён отдельным research-only source pin, но его offline dependency/license audit остановился на отсутствующем в cache crate `extension-traits`, а сам backend не запускался.
- P0-07 (review и решение maintainer) не выполнен. До него P1 не начинать.

## Статусы P0

| Задача | Результат | Ограничение / остаток |
|---|---|---|
| P0-01 — официальные документы | **Выполнено с ограничениями.** HTML, Markdown и changelog сохранены локально; страницы и хеши перечислены в manifests. | Нет издательского immutable pin и разрешения на распространение; страницы собирались в разные моменты. |
| P0-02 — OpenAPI | **Исследовано; официальный источник не подтверждён.** Проверены canonical и corefork URL, формат, метаданные и заявленная версия. | Maintainer должен решить, достаточно ли свидетельств, чтобы зафиксировать официальный OpenAPI как недоступный для текущего среза. Corefork не повышать до official. |
| P0-03 — сервер и TDLib | **Выполнено для закреплённых исходников.** Сервер и TDLib, compile database и specimen locations зафиксированы в C++ отчёте. | Статический анализ локальной реализации не утверждает поведение облачного endpoint. |
| P0-04 — парсеры документации | **Частично выполнено на общей копии HTML.** Два успешных результата сравнимы; причина Ark execution error диагностирована до конкретного поля и integer conversion. | Butcher source/license/lock недоступны; lineage не полностью независим; сторонний парсер не изменялся, решение о повторном использовании не принято. |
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
| `teloxide/tba-parser`, commit `b28b23b983ddd9ae616e699f2b3792c833bc9868` | Exit 0; 194 метода, 426 объектов. Выход SHA-256 `26fb458f056e24ef2c65be91fc253b5f5df188a6287ea05b54b39cba2d7fd434`. |
| `gramiojs/schema-parser`, commit `1eceae5b6adb8e7f7618a80e533404591f79dad6` | Exit 0 в network namespace без сети; 194 метода, 429 объектов, из них 3 синтетических `APIResponse*`; 426 документированных типов. Выход SHA-256 `ae794b60cd839172bf35b4625cfd1332ef774b9a55b3b5180d5797fb15ee6331`. |
| `ark0f/tg-bot-api`, commit `8537bb4d61c50594fa67b412f77f3246a0ebda51` | Exit 1: `ParseIntError { kind: InvalidDigit }`; output schema отсутствует. Изолированная инструментализация локализовала токен `invoice_payment` в описании `TransactionPartnerUser.subscription_period`: pattern `Can be` подбирает quoted discriminator, затем integer branch преобразует его в `i64`. Это execution error на данном входе, не нулевая coverage или отрицательный результат извлечения; upstream-код не исправлялся. |
| aiogram Butcher | Исходный репозиторий инструмента недоступен по проверенному адресу; license, pin и lock не подтверждены. Cached entities не являются запуском парсера на общем входе. |

Успешные выходы содержат одинаковые наборы имён **194/194 методов и 426/426 документированных типов**. Среди разобранных примеров оба структурируют `getUpdates.limit` как optional, default 100, range 1–100; возвращаемый `getMe` тип — `BotFullInfo`; условие `sendMessage.chat_id` остаётся прозой. Для `User.is_premium` один выход даёт `boolean` с `default=true`, другой — `boolean` с `const=true`; это различие модели/извлечения, не принятое утверждение о контракте. `sendMessage.text` также различается наличием `formattable` marker.

Независимость неполная: Ark и tba-parser содержат побайтно одинаковый `extractor.rs` (SHA-256 `17a928872315fa0a96ce19baa0d56d30c0e6444f5f68c9a76687ae633418de96`). GramIO использует портированную sentence-parser lineage того же семейства, хотя structural HTML extraction отличается. Две успешные реализации — не голосование и не основание объявить победителя.

Декларируемые package-level licenses: tba-parser и Ark — `MIT OR Apache-2.0`, GramIO — `MIT`. Это не полный аудит транзитивных зависимостей/redistribution. Pins, harness lock hashes, команды и Ark log приведены в `target/research/p0-docs-extraction/P0-04-follow-up.md`.

### C++ и TDLib

- Bot API server: commit `5df614c91dab8662cfbb24a501ec89949fdcfebb`; TDLib submodule: `f10611ee1f03f91ddae8185483a1ccfd3d664668` (1.8.71). Обе upstream-позиции объявляют BSL-1.0.
- Compile database содержит 732 записи; измеренная область — 9 server translation units. Clang 23.1.5 принял **9/9 TU**, разрешил **14/14** выбранных вызовов и **15/15** sampled guard references. Это `-fsyntax-only` по compile flags проекта, не production build assertion.
- `cpp_ls` вернул сводку по 9/9 TU, но имел parse findings в валидном коде, разрешил 13/14 вызовов и 13/15 sampled guard references; 0/2 out-of-line serializer definitions представлены как semantic facts.
- tree-sitter-cpp извлёк 27/27 выбранных serializer keys, но whole-file parse errors есть в 2/9 TU и semantic resolution он не предоставляет.
- `cargo deny` на `cpp_ls` завершился exit 4: у части локальных workspace crates отсутствуют license поля, а ISC и CC0-1.0 не удовлетворили текущему allowlist. Репозиторий содержит MIT license, но это не заменяет разбор workspace/transitive graph и разрешение политики. Promotion `cpp_ls` требует отдельного license review.

Clang рекомендуется как semantic reference только в пределах проверенного specimen-набора. `cpp_ls` остаётся кандидатом на indexing/glue, tree-sitter — на синтаксическую навигацию. Это не утверждённое решение о backend или лицензировании.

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

Статусы относятся к исполнению на 2026-12-02, не к одобрению зависимости.

| Область и candidate pair | Проверено | Результат | Статус / следующий предел |
|---|---|---|---|
| Docs extraction: Ark `tg-bot-api` ↔ GramIO; дополнительная пара tba-parser ↔ GramIO | Общий frozen HTML; source commits и harness locks зафиксированы | Ark завершился parse error на `TransactionPartnerUser.subscription_period`; причина в широком `Can be` enum pattern и `i64` parse. tba-parser/GramIO сравнили 194 метода/426 типов и несколько семантических различий | Частично выполнено; общая lineage, не полный transitive license audit, Butcher недоступен. Нет winner/production selection. |
| Markdown AST: comrak ↔ markdown-rs | Общего AST fixture run и закреплённых source/dependency pins нет; кандидаты не установлены для этого spike | Не измерено. Python-Markdown в crawl использовался для link inventory, не как проверка этой пары | Не выполнено; требуется точный scope/dialect, source pins и audit обеих dependency closures. Не выводить результаты crawl на AST-интероперабельность. |
| C++ AST: Clang ↔ `cpp_ls`; tree-sitter supplementary | Одна закреплённая серверная revision и compile configuration | Числа и ошибки приведены выше; Clang покрыл измеренное семантическое подмножество полнее | Измерено ограниченно; лицензия `cpp_ls` не прошла audit; maintainer decision отсутствует. |
| OpenAPI validation: `oas3`/`openapiv3` ↔ `kin-openapi` | Нет общего parser/validator run и закреплённого dependency pair | Official OpenAPI не подтверждён; corefork schema — кандидат 3.2.0 / API 10.4. Validation не следует смешивать с import/lowering | Не выполнено; нужны source/dependency pins, подтверждённая dialect compatibility, provenance и license audit. |
| JSON Schema Draft 7: Rust `jsonschema` ↔ Python `jsonschema` / `fastjsonschema` | Синтетический corpus и закреплённая официальная suite; второй suite run учёл вложенные абсолютные `$id` | 5 synthetic disagreements; в suite Rust/Python reference: 0/0 mismatches, fastjsonschema: 26 mismatches и 24 execution errors из 972 instances. DIFF-009 local resolver blocker снят, прочие инциденты открыты | Выполнено как исследование; strict gate красный, независимый review ожидает, полные повторяемые Python wheel hashes отсутствуют. |
| Schema inclusion: `json-schema-diff` ↔ `jsonsubschema` | Нет закреплённых source/dependency pins и общего input/witness corpus | Не измерено; change classification и set inclusion не отождествлялись | Не выполнено; сначала нужны version/domain pins, license/dependency audit и witness protocol. |
| SDK conversion: `typify` ↔ существующие SDK generators | Нет принятого versioned contract, закреплённых generator sources или wire golden run | Не измерено; SDK surface не нормативен и не эквивалентен один-к-одному | Не выполнено; нельзя выбирать target output до P0 review и contract/version scope. |
| Hash: Rust `sha2` ↔ OpenSSL | Одинаковые 8 byte streams; exact spike lock/tool hashes зафиксированы | `sha2` 0.10.9 и system OpenSSL/libcrypto 4.1.0: 8/8 digests совпали; 3/3 стандартных vectors совпали | Executed-limited research pair; no production dependency selection. Подробности и hashes: `target/research/p0-hash/P0-10-hash-report.md`. |
| Proof extraction: Aeneas ↔ Hax | Две версии Aeneas проверены на фактическом source; Hax commit `7e86dc5a5aed5ac161028efb6bf8d5ef863231ca` закреплён в ignored research checkout. Offline `cargo deny` завершился exit 1 из-за отсутствующего в cache `extension-traits`; полный license audit не состоялся. | Charon извлёк LLBC; обе трансляции Aeneas завершились ошибкой. В Hax docs recommended `lean` использует Charon/Aeneas, а `legacy-lean` — Hax engine с делегированием импорта frontend output OCaml engine; legacy backend не запускался. | Заблокировано; source pin не означает dependency closure или license approval. Нужны явно подготовленные зависимости, полный license review и ограниченный backend run; source-linked proof отсутствует. |

## Toolchain, зависимости и воспроизводимость

- Повтор `./scripts/check.sh` без Lean toolchain в `PATH` дошёл до Lean-шага и завершился exit 127 (`lake: command not found`); Rust fmt, Clippy и workspace tests до этого прошли. С pinned Lean 4.19.0 `bin` в `PATH`, `TMPDIR="$PWD/target/tmp"`, `RUSTUP_AUTO_INSTALL=0`, `CARGO_NET_OFFLINE=true` и network isolation команда завершилась exit 0: rustfmt, Clippy, workspace tests, Lean build и axiom audit пяти bootstrap theorems прошли. Успешный лог `target/research/p0-project-check-final.log`, SHA-256 `1e8f235108a33e6014ad2a841a44b9e9c2aec5636657d79bbdc3234b9ea23647`; лог неудачного запуска `target/research/p0-project-check-default-path-failure.log`, SHA-256 `4cb33636624081b1d0cb826be40468736ecdbd3195a9192ccb26a8f08331b808`.
- Toolchain проекта: Rust/Cargo 1.85.1; Lean 4.19.0. Теоремы `unknown_not_absent`, `unknown_has_no_evidence`, `required_rejects_absence`, `optional_nonnullable_rejects_null`, `optional_nonnullable_accepts_absence` проверены Lean и не зависят от axioms. Это abstract bootstrap model, не доказательство Rust-кода, Telegram или реального сервера.
- Реальный `Cargo.lock` сгенерирован и локально использовался с `--locked`; SHA-256 `e7261be1a2c1162c84876dfd768b1542a98f08c13b3a5c57127c8d319216a000`. На момент отчёта он **untracked**, поэтому clean checkout не обеспечивает этот lock до отдельного review/добавления.
- `cargo deny ... check licenses` для workspace проекта: exit 0 (`licenses ok`); есть предупреждения о неиспользованных разрешениях в audit allowlist. Это проверка Rust workspace graph, не полный audit Python/npm/внешних parser dependencies.
- Python 3.14.10: точные версии пакетов приведены в `differential/requirements.txt` и report; `pip check` успешен. Хешированного wheel lock/platform wheelhouse нет.
- В `target/research/` находятся ignored результаты и locks для исследований. Они не являются частью распространяемого пакета; копирование raw документации в tracked files не выполнялось.

## Артефакты и границы

Основные локальные (ignored) результаты:

- `target/research/docs-capture-2026-12-02/`: raw capture и manifests; `source-manifest.json` SHA-256 `2c87918ae6648bcb4369c2263646e36fe7c8292bf2a66c01b36fee79cf17b84b`, `page-manifest.csv` SHA-256 `20525d24e31efb0f388227d5e6051e263a606e93ff480f1bc8538e2b75027ec8`, `page-sha256.txt` SHA-256 `aa0bf57dae9a88f0fe7d214e3eb27848fecd930f97434faa3abb918ab9a5e8f0`.
- `target/research/p0-docs-extraction/P0-04-follow-up.md`: команды, pins, lock/output hashes и локализация Ark error по точному полю/token.
- `target/research/p0-hash/P0-10-hash-report.md`: offline `sha2` ↔ OpenSSL common-byte run and recheck, versions, dependency license metadata и artifact hashes; SHA-256 `404ad841f3264be07425bd4eb6fab63f83bc2effc8e38e0dde989f9b876b802a`.
- `target/research/p0-hax/P0-06-hax-legacy-spike.md`: exact Hax research pin, lock hashes, backend topology и offline dependency-resolution blocker; SHA-256 `d5d427449ab35b21ca241bb40533f915c290b35480216aa92b17b936e318e90c`.
- `target/research/p0-hax/hax-license-audit-offline.log`: Hax `cargo deny` offline resolution failure, exit 1; SHA-256 `cbecb3d49f6158fb9ed4b5654c915582abd09d241a345d586312c424c7ab9980`; license audit did not complete.
- `target/research/p0-cpp/REPORT.md`: измерения C++ и controls; SHA-256 `df576f1049f2f58c2025e191f75b24ab3a6159c5f194717d77651a6aa131c391`.
- `target/research/p0-aeneas/P0-06-report.md`: Rust/Charon/Aeneas compatibility, source hash, команды и blockers; SHA-256 `48046b3582f1d1638a1162496bed8482f924c391417eb5ee0fa3e2429b058189`.
- `target/research/p0-differential-final.json`: синтетический Draft 7 report, SHA-256 `9d8d78a20b7f2f65bef11ea94c10706d6c7c3c0df0a233ecc8c438217259a249`.
- `target/research/official-json-schema-draft7-report.json`: updated suite report, SHA-256 `6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`; pre-index report preserved as `official-json-schema-draft7-report-before-local-resource-index.json`, SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`.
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
