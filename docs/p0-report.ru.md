# P0 — сводный отчёт по inventory и differential research

Дата фиксации: **2026-12-03 UTC**. Статус: **исследовательские измерения собраны; P0 review не проведён; P1 заблокирован**.

Этот отчёт сводит P0-01–06 и P0-08–11. Он не утверждает принятый контракт Telegram, не выбирает производственный backend и не заменяет независимое ревью. Все расхождения и ограничения сохранены; голоса источников не подсчитывались.

## Краткий вывод

- Зафиксированы текущие публичные документы Telegram с заявленной версией Bot API 10.5 и 625 связанными Markdown-страницами. Документы — одна линия происхождения; это хешированные ответы изменяемых URL, не подписанный и не атомарный release snapshot. Права на распространение не установлены, поэтому raw captures остаются в игнорируемом `target/research/`.
- Официальный OpenAPI не подтверждён: canonical `core.telegram.org/bots/api.json` вернул HTML-страницу Page not found с HTTP 200. Доступный `corefork`-кандидат заявляет OpenAPI 3.2.0 и Bot API 10.4, но его официальность, происхождение и права не подтверждены.
- Исследование C++ на закреплённых исходниках выполнено. Clang дал наиболее полные результаты в измеренном подмножестве; это рекомендация для ревью, не утверждённый выбор production backend. Проверка лицензий `cpp_ls` не прошла.
- Три документационных парсера повторно запущены на одном сохранённом HTML. `tba-parser` и GramIO выдали совпадающие имена 194 методов и 426 документированных типов; field-level diff измерил расхождения форм типов, ограничений и маркеров. Ark повторно завершился execution error, его trigger ранее локализован до конкретного поля и пути разбора; Butcher недоступен. Победитель/backend не выбран.
- Для пяти specimens собран provisional evidence record: 36 fields, 3 returns, 85 present / 5 unsupported / 0 unknown / 0 error. Структурные имена/типы/requiredness совпали, но обнаружены два literal-true поля, которые `tba-parser` проецирует как `default: true`, и две условные requiredness-ситуации, оставленные как prose/unsupported. Это исследование, не контракт и не P1.
- Те же пять specimens сравнены с четырьмя внешними SDK: aiogram 3.34.0, python-telegram-bot 22.8, grammY 1.48.0 (`@grammyjs/types` 5.2.0) и telegraf 4.16.3 (`@telegraf/types` 7.1.0). Из 144 SDK-field pairs 129 present, 15 absent; все отсутствия и оба отличия requiredness `sendMessage.chat_id` объяснены заявленной версией SDK (PTB 10.0, telegraf 7.1), а не противоречием. Остальные расхождения — representation/prose/unit/validation; SDK agreement не является независимым подтверждением, контракт и parser не выбраны.
- Draft 7 differential повторён с `fastjsonschema==2.22.3`, затем отдельно проверены upstream master и Rust `jsonschema` 0.64.1/master. Локальная upstream-only правка устраняет URN nested-pointer occurrence на master, но candidate/gate не выбран и strict gate остаётся красным.
- `./scripts/check.sh` повторно прошёл exit 0 с Nix-store Lean 4.35.0 / Lake 5.0.0-src в `PATH`: Rust checks, Lake build и axiom audit успешны. Проектная `verification/lean-toolchain` по-прежнему закрепляет 4.19.0, поэтому текущий Nix run не является проверкой именно закреплённой версии. Эти checks не доказывают Rust refinement и не связывают Lean-модель с Telegram. Aeneas не перевёл фактический Rust source; Hax `legacy-lean` закреплён отдельным research-only source pin, но его offline dependency/license audit остановился на отсутствующем в cache crate `extension-traits`, а сам backend не запускался.
- P0-07 (review и решение maintainer) не выполнен. До него P1 не начинать.

## Статусы P0

| Задача | Результат | Ограничение / остаток |
|---|---|---|
| P0-01 — официальные документы | **Выполнено с ограничениями.** HTML, Markdown и changelog сохранены локально; страницы и хеши перечислены в manifests. | Нет издательского immutable pin и разрешения на распространение; страницы собирались в разные моменты. |
| P0-02 — OpenAPI | **Исследовано; официальный источник не подтверждён.** Проверены canonical и corefork URL, формат, метаданные и заявленная версия. | Maintainer должен решить, достаточно ли свидетельств, чтобы зафиксировать официальный OpenAPI как недоступный для текущего среза. Corefork не повышать до official. |
| P0-03 — сервер и TDLib | **Выполнено для закреплённых исходников.** Сервер и TDLib, compile database и specimen locations зафиксированы в C++ отчёте. | Статический анализ локальной реализации не утверждает поведение облачного endpoint. |
| P0-04 — парсеры документации | **Field-level сравнение выполнено на общей копии HTML; comparator независимо перепроверен.** Два успешных результата дважды совпали по output hash; 194 метода и 426 документированных типов сопоставлены. Добавлен повторный компактный результат с сохранением вложенных `annotation_path`. | Статические замечания comparer исправлены тестами; TBA `one_of: []` и `Option=None` остаются неоднозначными в исходной проекции и не трактуются как явные значения. Ark повторно упал на parse; lineage частично общая; нет независимого review, полного license audit или решения о повторном использовании. |
| P0-05 — C++ frontends | **Измерения выполнены** на одной ревизии для Clang, `cpp_ls` и tree-sitter. | Clang — только рекомендация; проверка лицензий `cpp_ls` завершилась ошибками; backend не утверждён. |
| P0-06 — Rust/Lean/Aeneas | **Блокер подтверждён.** Charon извлёк LLBC, но две версии Aeneas не перевели фактический `src/evidence.rs` в проверяемый Lean. | Source-linked proof отсутствует. Hax commit `7e86dc5…` закреплён только в ignored research checkout; legacy backend и полная dependency/license closure не запускались/не проверены. |
| P0-07 — review и решение | **Черновик подготовлен; B012/B013 приняты как representation policy; общий review не проведён.** | Остальные решения maintainer ещё требуются; [черновик границ зависимостей и узкого P1](p0-07-decision-draft.ru.md) не утверждает P0/P1 и не выбирает parser/contract. |
| P0-08 — candidate pairs | **Матрица ниже уточнена; hash-пара исполнена на общем corpus.** | Несколько пар по-прежнему не имеют подходящих закреплённых кандидатов/зависимостей; наличие pin не означает одобрение. |
| P0-09 — differential | **Исследования и повтор upstream release/master выполнены; gate не пройден.** | Локальный URN-pointer patch — только в ignored upstream worktrees. DIFF-001–009 остаются открытыми до индивидуального review/disposition; автоматического закрытия нет. |
| P0-10 — расширенные сравнения | **Частично выполнено.** Docs extraction, C++, JSON Schema и ограниченный SHA-256 cross-check измерены; остальные области отмечены как непроверенные или заблокированные. | Нельзя переносить результаты одной области на другую. |
| P0-11 — provisional evidence records | **Выполнено как исследовательский spike.** Пять specimens, 36 fields, 3 returns; 85 present / 5 unsupported / 0 unknown / 0 error; 7 диагностик; author self-review — 0 mismatches в записанном scope. | Golden fixture написан вручную; self-review не заменяет second-person review. Обнаружены не записанные prose/unit/transport facets; B012/B013 фиксируют форму literal-true и conditional requiredness, но P1 не начат, parser/contract не выбран. |
| P0-12 — external SDK witnesses | **Выполнено как исследовательское сравнение.** Четыре SDK (aiogram 3.34.0, PTB 22.8, grammY 1.48.0, telegraf 4.16.3) сверены с теми же пятью specimens: 129/144 field pairs present, 15 absent; все 15 отсутствий и 2 requiredness-отличия объяснены заявленной версией SDK. | Ручное чтение деклараций без запуска SDK; PTB/telegraf version-skewed; два TypeScript type-пакета родственны; SDK return-классификации явно ручные. Verifier привязывает docs returns к P0-11 fixture; остальные различия не становятся контрактом. Second-person review нет. |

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

### Независимый review comparer

Статический review исходного comparer выявил четыре дефекта. Исправлен JSON-aware equality: `true`/`1` и вложенные аналоги различаются, тогда как `1`/`1.0` остаются численно равными. Явный `null` и пустой `enum` сохраняются там, где projection различает наличие ключа; у TBA projection `Option=None` сериализуется как `null`, а `one_of` — как `[]` и в случае отсутствия enum, поэтому эти sentinel-значения не объявляются source facts. Дубли имён/полей теперь являются fail-closed projection defects с индексами повторов. Все annotation differences и compact report сохраняют полный вложенный `annotation_path`.

19 синтетических тестов comparer прошли на Python 3.14.10. Повторное сравнение тех же двух hash-pinned projections сохранило агрегатные counts (2 method и 30 object-field shape differences; 3 method и 4 object-field enum differences; 279 default/const pairs) и добавило точные вложенные annotation paths. Исторический `docs-parser-differential.json` не перезаписывался; исправленный результат — `research/results/docs-parser-differential-comparator-review-2026-12-03.json`.

Независимость неполная: Ark и tba-parser содержат побайтно одинаковый `extractor.rs` (SHA-256 `17a928872315fa0a96ce19baa0d56d30c0e6444f5f68c9a76687ae633418de96`). GramIO использует портированную sentence-parser lineage того же семейства, хотя structural HTML extraction отличается. Две успешные реализации — не голосование и не основание объявить победителя.

Декларируемые package-level licenses: tba-parser и Ark — `MIT OR Apache-2.0`, GramIO — `MIT`. Это не полный аудит транзитивных зависимостей/redistribution. Source pins, повторные output hashes, lock hashes, команды и ограничения записаны в tracked `research/manifests/p0-docs-extraction-2026-12-03.toml` и `research/reports/P0-04-docs-parser-diff.md`; raw inputs, full parser outputs and third-party checkouts не перенесены в Git.

Для local-file research runner из tba-parser удалён прямой `reqwest` dependency (upstream parser files не менялись). На закреплённом source `cargo +stable check --offline` пересоздал ignored lock из 275 до 131 package entries; затем `cargo +stable run --locked --offline` на исходном HTML дал тот же projection SHA-256 `edb6fa2e…55732127`. Новый lock SHA-256 `5da2ab70…50f65b26`; уменьшенный dependency graph ещё не прошёл отдельный transitive license audit и не одобряет production/reuse.

### Provisional evidence records — 2026-12-03

`research/p0/semantics/extract_evidence.py` собрал provisional evidence records для пяти specimens из `docs/p0.md`: `getUpdates`, `User`, `getMe`, `sendMessage`, `LivePhoto`. Использованы уже закреплённые выходы `tba-parser` и GramIO; новые parser runs, сеть и изменения Teloxide не выполнялись. Golden fixture `research/p0/semantics/specimens.json` написан вручную по ячейкам сохранённого HTML, содержит только имена, короткие type-токены, requiredness, отдельные ограничения и номера строк; описания не сохраняются.

Получено **5 specimens, 36 fields, 3 returns**, 85 facet-наблюдений `present`, 5 `unsupported`, 0 `unknown`, 0 `error`. Имена/порядок полей, requiredness, нормализованные type shapes, три return type и multipart-классификация совпали у обеих проекций и с fixture. `getMe` явно не имеет параметров: 0/0, это `explicit_absence`, а не unknown.

Семь диагностик:

- `User.is_premium` и `User.added_to_attachment_menu` имеют в docs Type-ячейку `True`; `tba-parser` проецирует `boolean` с `default: true`, GramIO — `boolean` с `const: true`. Значение совпадает, но роль `default` не эквивалентна literal/const: отсутствие optional-поля нельзя молча заменять на `true`.
- `sendMessage.chat_id` и `sendMessage.direct_messages_topic_id` отмечены Optional, но описание добавляет условия обязательности; обе проекции оставляют `required: false`, условие остаётся `unsupported`.
- `getUpdates.timeout` имеет default `0` и prose “should be positive” без формального минимума; default сохранён, range помечен `unsupported`. Для контраста `getUpdates.limit` имеет согласованные default `100` и range `1..100`, а `sendMessage.text` — длину `1..4096`.
- GramIO-only маркеры `updateType` у `allowed_updates` и `formattable` у `text` записаны как one-sided markers, не как факт Telegram.

Это технический precursor к предложенному `P1-DOCS-EVIDENCE-01`, не сам slice. Maintainer зафиксировал два representation policy: **B012** — literal `True` как optional `boolean` + `const: true`, без default-заполнения отсутствия; **B013** — requiredness только из Required column, prose-условия остаются `unsupported`. Author self-review через отдельный cheerio re-parse того же HTML (та же parse5/htmlparser2 lineage, что и у GramIO) дал **0 mismatches** для 5 headings, 36 fields, 3 returns, source lines, declared types, requiredness и записанных facets. Это не second-person review; обнаружены не записанные prose/unit/transport facets, поэтому fixture остаётся selected-facet, а не полной семантической моделью. Подробности, команды и ограничения — в [P0-11 report](../research/reports/P0-11-provisional-evidence-records.md); результаты — `research/results/provisional-evidence-specimens-2026-12-03.json` и `research/results/specimen-self-review-2026-12-03.json`.

### External SDK witnesses — 2026-12-04

Те же пять specimens и тот же fixture сверены с четырьмя внешними SDK; значения fixture не менялись, SDK не запускались, сетевых запросов и правок Teloxide не было. Закреплены aiogram `v3.34.0` (`ef9db25b…`, Bot API 10.5, MIT), python-telegram-bot `v22.8` (`afb9fc48…`, Bot API 10.0; metadata `LGPL-3.0-only`, но `LICENSE` содержит GPLv3, а `LICENSE.dual` допускает GPLv3 или LGPLv3 — нужен отдельный reuse review), grammY `v1.48.0` (`6388c2ad…`, Bot API 10.5, MIT) с `@grammyjs/types` `5.2.0` (`e07aa4a9…`) и telegraf `v4.16.3` (`c591338a…`, Bot API 7.1, MIT) с `@telegraf/types` `7.1.0`. Оба type-пакета не имеют собственного заявления о версии Bot API; telegraf допускает `^7.1.0` и фиксирует `7.1.0` только в lockfile.

Получено **36 fields, 3 returns, 144 SDK-field pairs**: 129 present и 15 absent. Все 15 отсутствий объяснены заявленной версией SDK: у PTB нет `sendMessage.ephemeral_message_parameters` (10.2/10.3), у telegraf — шесть полей `sendMessage`, добавленных в 7.2–9.2, и весь объект `LivePhoto` из 10.0. Это version skew, а не отрицательное свидетельство о полях. Из 129 present pairs 127 совпали по requiredness; два отличия — `sendMessage.chat_id` у PTB и telegraf, где поле ещё обязательно до 10.4. Из 12 return pairs 7 target-compatible, 1 tuple (PTB `getUpdates`), 2 narrowed до `Message.TextMessage` (grammY/telegraf) и 2 version-skewed `getMe` (PTB `User`, telegraf `UserFromGetMe` вместо `BotFullInfo`).

Остальные расхождения классифицированы, но не повышены до контракта:

- literal `True` (`User.is_premium`, `User.added_to_attachment_menu`): Python SDK расширяют до `bool | None`, TypeScript сохраняют optional `true`; это поддерживает B012, но не доказывает её, тем более что type-пакеты родственны.
- `allowed_updates`: Python — открытый `str`, TypeScript — closed union ключей `Update`; с Teloxide и Go общий счёт 3:3, поэтому closedness не принимается.
- `parse_mode`: docs Type — `String`; grammY/telegraf сужают до трёх значений, Python оставляют открытую строку с sentinel.
- `chat_id`/`direct_messages_topic_id`: Optional-ячейка с prose-условием остаётся B013 `unsupported`; SDK условие не структурируют.
- `limit 1..100`, `timeout > 0`, `text 1..4096` остаются комментариями/константами без runtime validation; наличие `PollingLimit`/`MessageLimit` у PTB не означает enforcement.
- PTB переводит секунды в `timedelta`, а `RequestParameter.from_input` выдаёт total seconds: 1 для одной секунды и 1.5 для полутора секунд, то есть отправляемое значение может быть дробным, хотя docs называют поле Integer. Это наблюдение о представлении в SDK, не свидетельство того, что Telegram примет дробные значения.
- Комментарий telegraf про empty `allowed_updates` устарел внутри SDK: Bot API 7.0 (2023-12-29) уже требовал явной подписки для `message_reaction`/`message_reaction_count`. Это не свидетельство иного поведения 7.1; aiogram, PTB и grammY соответствуют текущим docs.
- tuple у PTB `getUpdates` и `Message.TextMessage` у grammY/telegraf — container/return narrowing; transport kwargs PTB (`read_timeout`, `write_timeout`, `connect_timeout`, `pool_timeout`, `api_kwargs`) исключены из wire-сравнения.
- Вне 36 полей: docs `BotFullInfo.is_bot` — `True`, aiogram объявляет `bool`, grammY — `true`; aiogram сохраняет deprecated-поля 10.3/10.5, PTB — pre-split поля `User`, grammY — deprecated `reply_to_message_id`. Эти поверхности не аудировались исчерпывающе.

Сравнение — ручное чтение pinned-деклараций, не исполнение SDK. Verifier разделяет tracked-matrix слой (сверяет docs-ячейки и три docs return с P0-11 fixture и пересчитывает агрегаты) и external-byte слой (хеши, line anchors и консервативные declaration-маркеры при наличии ignored inputs). Requiredness остаётся ручным чтением, marker check не является парсером Python/TypeScript. SDK `return_class` явно размечен как `manual_review`: проверяются source anchors и count consistency, но не семантическая корректность классификации. Совпадение SDK не доказывает корректность Telegram; расхождение само по себе не доказывает дефект. Подробности, полная матрица, line anchors и ограничения — в [P0-12 report](../research/reports/P0-12-provisional-sdk-witnesses.md), `research/results/sdk-witness-comparison-2026-12-04.json` и `research/manifests/p0-sdk-witnesses-2026-12-04.toml`.

### C++ и TDLib

- Bot API server: commit `5df614c91dab8662cfbb24a501ec89949fdcfebb`; TDLib submodule: `f10611ee1f03f91ddae8185483a1ccfd3d664668` (1.8.71). Обе upstream-позиции объявляют BSL-1.0.
- Compile database содержит 732 записи; измеренная область — 9 server translation units. Clang 23.1.5 принял **9/9 TU**, разрешил **14/14** выбранных вызовов и **15/15** sampled guard references. Это `-fsyntax-only` по compile flags проекта, не production build assertion.
- `cpp_ls` вернул сводку по 9/9 TU, но имел parse findings в валидном коде, разрешил 13/14 вызовов и 13/15 sampled guard references; 0/2 out-of-line serializer definitions представлены как semantic facts.
- tree-sitter-cpp извлёк 27/27 выбранных serializer keys, но whole-file parse errors есть в 2/9 TU и semantic resolution он не предоставляет.
- `cargo deny` на `cpp_ls` завершился exit 4: у части локальных workspace crates отсутствуют license поля, а ISC и CC0-1.0 не удовлетворили текущему allowlist. Репозиторий содержит MIT license, но это не заменяет разбор workspace/transitive graph и разрешение политики. Promotion `cpp_ls` требует отдельного license review.

В пределах проверенного specimen-набора Clang дал наиболее полную semantic reference. `cpp_ls` остаётся кандидатом на indexing/glue, tree-sitter — на синтаксическую навигацию. Это не утверждённое решение о backend или лицензировании.

### JSON Schema и инциденты

Исторический синтетический Draft 7 baseline (fastjsonschema 2.21.2): 22 случая, 5 случаев с pairwise disagreement и 5 с golden mismatch; неполных результатов нет. Corpus SHA-256 `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`.

Закреплённый JSON-Schema-Test-Suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`, suite license MIT. На применимом Draft 7 подмножестве без format assertion: **285 групп / 972 instances**:

| Валидатор, исторический run 2026-12-02 | Выполнено | Execution errors | Mismatches |
|---|---:|---:|---:|
| Python `jsonschema` 4.26.0 | 972 | 0 | 0 |
| `fastjsonschema` 2.21.2 | 948 | 24 | 26 |
| Rust `jsonschema` 0.33.0 | 972 | 0 | 1 |

После замечания о версии dependency suite повторён на `fastjsonschema==2.22.3` (upstream release от 2026-11-01; changelog 2.22.0 содержит исправление сравнения `enum`/`const`):

| Валидатор, повторный run 2026-12-03 | Выполнено | Execution errors | Mismatches |
|---|---:|---:|---:|
| Python `jsonschema` 4.26.0 | 972 | 0 | 0 |
| `fastjsonschema` 2.22.3 | 964 | 8 | 0 |
| Rust `jsonschema` 0.33.0 | 972 | 0 | 1 |

Повторный suite report сохранил 4 группы с ошибками/расхождением и 1 pairwise-disagreement instance; 19 format assertion, 309 несовместимых dialect, 13 optional и 4 proposal групп исключены как прежде. 8 errors fastjsonschema остались в трёх reference groups; точные факты в report. На прежнем синтетическом corpus fastjsonschema 2.22.3 имеет 2 disagreement/golden mismatch: `negative-min` и `multiple-decimal`. Strict gate **по-прежнему красный**. Два Python-движка используют общие CPython JSON/numeric semantics; Rust lane — отдельная реализация. Результаты не определяют победителя и не являются Telegram-семантикой.

Upstream changelog `2.22.0` отмечает исправление `enum`/`const` comparison. В exact synthetic occurrences DIFF-001–003 fastjsonschema 2.22.3 теперь совпадает с двумя другими lanes и golden expectation; DIFF-007 больше не имеет NUL codegen error; в focused DIFF-008 run осталось 3 ошибки из 10 reference groups. Это меняет текущую наблюдаемость, не закрывает инциденты. **DIFF-001–009 остаются открытыми** до индивидуального независимого review/disposition; Rust сохраняет один mismatch. Внешние issues не создавались; Telegram API не вызывался.

### Upstream source re-verification — 2026-12-03

Release `fastjsonschema v2.22.3` (`9d3f5ee…`) и upstream master
(`5902aeb…`) проверены на тех же pinned inputs. До локальной правки release
имел 3 ошибки из 10 focused `$ref` групп; master — одну (`URN ref with nested
pointer ref`), а две relative-URI ошибки уже были устранены после release в
merged PR #235. Семь URI/anchor controls проходили на обеих исходных версиях.

Проверяемая локальная правка сохраняет URN base только для JSON Pointer
fragment `#/…`; в обоих ignored worktrees добавлен положительный/отрицательный
regression test. Более широкая первая версия ломала отдельный URN-anchor
control, поэтому она была сужена и контроль повторён. После узкой правки
focused master — 10/10 без ошибок; release всё ещё имеет две relative-URI
ошибки, так как tag предшествует PR #235. Полные upstream pytest suites
завершились exit 0 до и после изменения. На official Draft 7 subset
fastjsonschema master перешёл с 2 execution errors к 0; release — с 8 к 6.
Общий strict report по-прежнему exit 1 из-за одного исторически оставшегося
Rust 0.33.0 mismatch. Это не upstream submission и не disposition DIFF-008.

Rust `jsonschema` `rust-v0.64.1` и upstream master проверены на raw JSON
литералах DIFF-005/006 с `arbitrary-precision` off/on. При feature on оба
результата совпадают с expected; при feature off DIFF-005 снова проявляется
из-за округления внутри `serde_json`, тогда как DIFF-006 совпадает. Это
targeted probe, не полный Rust upstream suite и не license audit полного
внешнего графа. Инциденты остаются открытыми. Полные pins, команды, хеши и
ограничения: [upstream re-verification report](../research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md).

## Матрица P0-08 / P0-10

Статусы отражают актуальные проверки по 2026-12-03, не одобрение зависимости.

| Область и candidate pair | Проверено | Результат | Статус / следующий предел |
|---|---|---|---|
| Docs extraction: Ark `tg-bot-api` ↔ GramIO; дополнительная пара tba-parser ↔ GramIO | Общий frozen HTML; field-level comparer, repeated output hashes, exact pins и lock hashes записаны | Ark повторно завершился parse error на `TransactionPartnerUser.subscription_period`; два успешных parser outputs сопоставлены по 997 parameters и 1 992 object fields. Структурные, annotation и marker differences перечислены отдельно; execution error и omitted currencies input не маскируются | Измерено на одном capture; общая lineage, не полный transitive license audit, Butcher недоступен. Нужны independent review, rights/provenance decision и maintainer choice; winner/backend не выбран. |
| Markdown AST: comrak ↔ markdown-rs | Общего AST fixture run и закреплённых source/dependency pins нет; кандидаты не установлены для этого spike | Не измерено. Python-Markdown в crawl использовался для link inventory, не как проверка этой пары | Не выполнено; требуется точный scope/dialect, source pins и audit обеих dependency closures. Не выводить результаты crawl на AST-интероперабельность. |
| C++ AST: Clang ↔ `cpp_ls`; tree-sitter supplementary | Одна закреплённая серверная revision и compile configuration | Числа и ошибки приведены выше; Clang покрыл измеренное семантическое подмножество полнее | Измерено ограниченно; лицензия `cpp_ls` не прошла audit; maintainer decision отсутствует. |
| OpenAPI validation: `oas3`/`openapiv3` ↔ `kin-openapi` | Нет общего parser/validator run и закреплённого dependency pair | Official OpenAPI не подтверждён; corefork schema — кандидат 3.2.0 / API 10.4. Validation не следует смешивать с import/lowering | Не выполнено; нужны source/dependency pins, подтверждённая dialect compatibility, provenance и license audit. |
| JSON Schema Draft 7: Rust `jsonschema` ↔ `fastjsonschema` (Python `jsonschema` — только historical lane) | Синтетический corpus, pinned official suite, fastjsonschema release/master, Rust 0.64.1/master focused raw-number probe | Baseline release suite: 8 errors; master: 2; локально patched master: 0 fastjsonschema errors, patched release: 6. Rust 0.33.0 сохраняет 1 mismatch; Rust 0.64.1/master feature-on matches DIFF-005/006. | Исследование выполнено; strict gate красный, DIFF-001–009 открыты. Local patch не продвигает candidate; внешние dependency graphs не полностью locked/audited. |
| Schema inclusion: `json-schema-diff` ↔ `jsonsubschema` | Нет закреплённых source/dependency pins и общего input/witness corpus | Не измерено; change classification и set inclusion не отождествлялись | Не выполнено; сначала нужны version/domain pins, license/dependency audit и witness protocol. |
| SDK conversion: `typify` ↔ существующие SDK generators | Нет принятого versioned contract, закреплённых generator sources или wire golden run | Не измерено; SDK surface не нормативен и не эквивалентен один-к-одному | Не выполнено; нельзя выбирать target output до P0 review и contract/version scope. |
| Hash: Rust `sha2` ↔ OpenSSL | Исторические 8 byte streams; harness и lock tracked | Исторически `sha2` 0.10.9 и OpenSSL/libcrypto 4.1.0 совпали на 8/8 streams и 3/3 стандартных vectors. Из clean checkout воспроизводятся 5 синтетических streams; два raw documentation captures намеренно не сохранены, поэтому полный исторический run повторить нельзя. | Executed-limited research pair; no production dependency selection. Harness, lock и ограничения: `research/p0/hash-spike/`, `research/reports/P0-10-hash-report.md`. |
| Proof extraction: Aeneas ↔ Hax | Две версии Aeneas проверены на фактическом source; Hax commit `7e86dc5a5aed5ac161028efb6bf8d5ef863231ca` закреплён в ignored research checkout. Offline `cargo deny` завершился exit 1 из-за отсутствующего в cache `extension-traits`; полный license audit не состоялся. | Charon извлёк LLBC; обе трансляции Aeneas завершились ошибкой. В Hax docs recommended `lean` использует Charon/Aeneas, а `legacy-lean` — Hax engine с делегированием импорта frontend output OCaml engine; legacy backend не запускался. | Заблокировано; source pin не означает dependency closure или license approval. Нужны явно подготовленные зависимости, полный license review и ограниченный backend run; source-linked proof отсутствует. |

## Toolchain, зависимости и воспроизводимость

- Текущий `./scripts/check.sh` 2026-12-03 с Nix-store Lean `4.35.0` / Lake `5.0.0-src` в `PATH` завершился exit 0: Rust fmt, Clippy, tests, Lake build и axiom audit пяти bootstrap theorems прошли. Команда использовала `PATH=/nix/store/2kbz20qdy9vdnc0ilrnmpnd551dk0z09-lean4-4.35.0/bin:$PATH TMPDIR=/tmp/opencode ./scripts/check.sh`; ignored log `target/research/nix-lean-check-2026-12-03.log`, SHA-256 `4e413db599f437562620b5009a565dea9336da06c798df640abe377733401374`. Project `verification/lean-toolchain` закрепляет `leanprover/lean4:v4.19.0`, поэтому этот запуск не заменяет точную проверку 4.19.0. Предыдущий запуск без Nix Lean завершился exit 127 (`lake: command not found`); исторически с Lean 4.19.0 полный script также был exit 0.
- Toolchain проекта: Rust/Cargo 1.85.1; Lean 4.19.0. Теоремы `unknown_not_absent`, `unknown_has_no_evidence`, `required_rejects_absence`, `optional_nonnullable_rejects_null`, `optional_nonnullable_accepts_absence` проверены Lean и не зависят от axioms. Это abstract bootstrap model, не доказательство Rust-кода, Telegram или реального сервера.
- Реальный `Cargo.lock` включён в P0.1, SHA-256 `e7261be1a2c1162c84876dfd768b1542a98f08c13b3a5c57127c8d319216a000`. `cargo +1.85.1 metadata`, `tree`, `test --all-targets` и `clippy --all-targets --all-features -D warnings` прошли с `--locked --offline`; hash до и после совпал. Это закрепляет реальное разрешение зависимостей, но не означает одобрение production backend.
- `cargo +stable deny --manifest-path Cargo.toml --config research/manifests/cargo-deny-license-audit.toml --offline --locked check licenses`: exit 0 (`licenses ok`) с предупреждениями о неиспользуемых разрешениях. Allowlist помечен research-only и не является общей политикой распространения. Это проверка Rust workspace graph, не полный audit Python/npm/внешних parser dependencies.
- Python 3.14.10: current versions are in `differential/requirements.txt`, SHA-256 `d041edd59713bc67cd9ff25631224c73948e38e6b140d2b4dba0176bf039344d`; `.venv/bin/python -m pip check` passed. Current `fastjsonschema` wheel SHA-256 `f670b443830b75aca3f00b75949efa20f4b2a80302ec7a21505c28dd54cffd43`. Historical requirements remain pinned at `research/manifests/requirements-json-schema-draft7-2026-12-02.txt`. This does not provide a complete wheel/platform lock or full Python dependency reproducibility.
- First-party manifests, harnesses и разрешённые минимизированные результаты находятся в tracked `research/`. Raw captures, external source checkouts, большие AST/parser outputs, build directories и локальные execution logs остаются ignored под `target/research/`; они не распространяются этим репозиторием.

## Артефакты и границы

Tracked first-party harnesses, manifests and permitted results:

- `research/README.md` documents the retention boundary and clean-checkout replay limits.
- `research/p0/json-schema/` contains the official-suite runner, focused DIFF-009 replay and DIFF-001–009 re-verification harnesses.
- `research/results/` retains historical and `fastjsonschema` 2.22.3 synthetic/official-suite reruns, focused incident re-verification, both documentation-comparer outputs and the five-stream SHA recheck; hashes are recorded in the research manifests.
- `research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md` records source pins, focused DIFF-008 results, before/after suite metrics, the local-only patch, Rust raw-literal matrix and external-checkout limitations.
- `research/p0/semantics/` contains the manual five-specimen golden fixture, evidence-record harness and tests; `research/results/provisional-evidence-specimens-2026-12-03.json` is the permitted result, summarized in `research/reports/P0-11-provisional-evidence-records.md`.
- `research/p0/sdk-witnesses/` contains the verifier, tests and retention/replay boundary for the four-SDK comparison; the permitted result is `research/results/sdk-witness-comparison-2026-12-04.json`, summarized in `research/reports/P0-12-provisional-sdk-witnesses.md`. Raw SDK archives/extractions remain ignored; only pins, hashes, line anchors and short type tokens are tracked.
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

Черновик предлагаемой политики и узкого evidence-only P1 находится в [отдельном документе](p0-07-decision-draft.ru.md). Он подготовлен для review и не является решением; production-парсер и Telegram-контракт не выбраны, P0 не пройден, P1 не разрешён.

1. Достаточно ли проверки canonical OpenAPI URL, чтобы считать официальный OpenAPI недоступным для этого среза (не утверждая глобальное отсутствие), или maintainer укажет иной официальный URL?
2. Принимать ли Clang только как измеренный semantic reference для текущего specimen-набора; остаётся ли `cpp_ls` исключённым до license metadata/allowlist review?
3. Считать ли текущий Ark commit непригодным для этого corpus после локализации ошибки, либо требуется исследовать другой exact revision; принимать ли частично lineage-shared пару `tba-parser`/GramIO только как исследовательскую?
4. Разрешить ли отдельно подготовить pinned Hax `legacy-lean` build/run после полного dependency/license audit (предыдущий offline audit заблокирован отсутствующим `extension-traits`), или оставить source-linked proof заблокированным до решения о toolchain/scope?
5. Какой scope и provenance допустимы для candidate OpenAPI 3.2/API 10.4 и raw documentation; права на распространение не выводить из доступности URL.
6. Рассмотреть DIFF-001–009 индивидуально, включая уже re-tested DIFF-009; не снимать strict gate голосованием и не менять ожидаемые значения.
7. Считать ли ограниченный `sha2` ↔ OpenSSL cross-check достаточным только для утилитарного P0 evidence (без выбора production dependency), или нужен иной input/platform scope?
8. B012/B013 уже фиксируют представление literal `True` и prose-условий; author self-review записанных значений завершён с 0 mismatches. Остаются second-person review и решение, какие prose/unit/transport facets добавлять или явно исключать. Это не означает P1 approval.

Следующий разрешённый шаг — **P0-07 review** этого evidence package и явные решения maintainer по ограниченному scope, не начало P1.
