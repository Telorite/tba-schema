# P0-07 — черновик решения по границам зависимостей и узкому P1

**Статус: черновик для maintainer review; B012/B013 приняты только как representation policy, остальное не принято.** Этот документ не утверждает P0, не разрешает P1, не выбирает production-парсер или Telegram-контракт и не меняет статусы DIFF-001–009. Измерения ниже ограничены зафиксированными входами, версиями и охватом из [P0-отчёта](p0-report.ru.md) и [реестра зависимостей](../inventory/dependencies.toml).

## Направление maintainer — 2026-12-03

В рабочей сессии maintainer указал продолжать работу над tooling для Teloxide и дальнейшее извлечение семантики. Это записано только как направление для продолжающегося **P0 research**: разрешено использовать уже имеющийся docs capture и строить evidence-only records для пяти specimens (P0-11). Это направление само по себе не завершает P0-07 review и не отмечает пункты раздела 5; отдельные representation decisions ниже фиксируют только B012/B013. Оно не одобряет `P1-DOCS-EVIDENCE-01`, exact parser pin, production-парсер или Telegram-контракт. P1 остаётся blocked до отдельного явного решения.

## Решения maintainer по представлению — 2026-12-03

Maintainer разрешил закрыть два открытых вопроса P0-11 как **policy решения для evidence-записей**, а не как принятый Telegram-контракт:

- **B012 — literal `True`.** Type-ячейка `True` представляется как optional `boolean` с ограничением `const: true`; `default: true` не используется, потому что default заполняет отсутствие, а literal/const действует только при наличии поля. Проекция `tba-parser` с `default: true` остаётся диагностикой потери роли; GramIO-проекция с `const: true` соответствует этой политике. Будущий Teloxide-маппинг должен сохранять различие «поле отсутствует» и «поле присутствует и равно true».
- **B013 — conditional requiredness.** Requiredness берётся только из столбца Required. Условия обязательности, выраженные лишь в prose (`sendMessage.chat_id`, `sendMessage.direct_messages_topic_id`), остаются `unsupported` и не превращаются ни в безусловную обязательность, ни в безусловную опциональность. Поле с неструктурированным условием не считается полностью специфицированным до отдельного решения.

Оба решения записаны в [журнале bootstrap-решений](decisions.md) как B012/B013. Они не являются независимым review всех значений fixture, не закрывают DIFF-001–009, не выбирают парсер и не разрешают P1. Fixture по-прежнему требует независимой проверки значений; решения касаются только формы будущей evidence-записи.

## 1. Предлагаемая политика использования

До отдельного одобрения maintainer все перечисленные сторонние реализации — исследовательские кандидаты. Одобрение измерения или локального запуска не означает одобрения зависимости в продукте.

1. Использовать зависимость только для названной операции и проверенного домена; фиксировать исходный ввод, версию/ревизию, настройки, coverage, ошибки и ограничения. Ошибка или пропуск — не отрицательный результат и не отсутствие факта.
2. Выход библиотеки считать свидетельством работы этой реализации, а не нормативной истиной. Сохранять отдельные raw evidence и решения; не выбирать победителя голосованием или автоматически по совпадению.
3. До продуктового использования требовать maintainer approval, проверенные транзитивные зависимости и лицензии, совместимость toolchain/MSRV, воспроизводимые pins, известные потери и план замены. Прямой pin или package-level license не закрывают эти проверки.
4. Не распространять документационные bytes или производные материалы, пока права не установлены. По умолчанию допустимы только локальные исследования уже имеющихся captures; не добавлять raw captures в Git.
5. Не запускать сеть из парсеров/валидаторов и не передавать им произвольные недоверенные схемы. Особенно `fastjsonschema`: это компиляция схемы в код, поэтому любое разрешённое исследовательское применение должно быть локальным и ограниченным по ресурсам.
6. Изменения в принятой семантике требуют независимых fixtures и, где применимо, доказательств/source-linked refinement. Текущий bootstrap Lean не доказывает Rust или поведение Telegram; source-linked Aeneas/Hax остаётся заблокированным.

## 2. Матрица предлагаемой допустимой области

«Допустимо» в таблице означает только предлагаемый исследовательский режим после review, а не уже выданное разрешение или выбор production-компонента.

| Область / кандидат | Предлагаемое допустимое использование | Trust limits и запрещённые выводы |
|---|---|---|
| Документы: `teloxide/tba-parser@b28b23b983ddd9ae616e699f2b3792c833bc9868` | Ограниченный offline extractor для сравнения и прототипа evidence-only импорта; предпочтительный кандидат для отдельного P1-эксперимента, если maintainer явно одобрит именно эту роль | Не выбран как production-парсер. Измерен на одном captured HTML; результат содержит parser-specific projection (`WithMultipart`, `docs_link`) и теряет различия, которые исходная сериализация уже свернула. Нужны независимый review, права на вход и полный license/dependency audit. |
| Документы: GramIO `schema-parser@1eceae5b6adb8e7f7618a80e533404591f79dad6` | Только второй диагностический extractor на тех же байтах, с отдельным отчётом расхождений | Lineage частично общая с семейством sentence parser; это не независимая нормативная oracle. Непереданный `currencies.json` оставил семь unresolved refs; присутствуют три synthetic wrappers. Успешный запуск не доказывает полноту. |
| Документы: Ark `tg-bot-api@8537bb4d61c50594fa67b412f77f3246a0ebda51` | Только evidence воспроизводимого execution error и исследование нового exact revision после отдельного разрешения | На текущем входе завершился ошибкой; пригодного schema output нет. Ошибка не равна нулевой coverage или дефекту Telegram. Не патчить upstream и не трактовать неудачу как сравнение. |
| Документы: aiogram Butcher | Пока не использовать как измеренный кандидат | Проверенные source pin, запуск на общем corpus и license/dependency audit отсутствуют. Cached entities не заменяют запуск. |
| OpenAPI: `corefork` snapshot `SHA-256 3139e8d5…d2d37b4`, заявленный OpenAPI 3.2 / API 10.4 | После отдельного provenance/license review — только локальный parser/validator experiment на exact snapshot и выбранном dialect | Официальность и generator lineage не установлены; snapshot отстаёт от захваченных docs 10.5. Не называть официальным контрактом, не считать независимым от документов и не включать в production. OpenAPI 3.2 и API version — разные сведения. |
| JSON Schema: Rust `jsonschema` и `fastjsonschema` | Только validator research для явно ограниченного Draft 7 corpus/suite; ближайшие повторные прогоны — Rust 0.64.1/upstream HEAD и fastjsonschema release/master | Python `jsonschema` 4.26 исключён maintainer-ом из будущего candidate set после review issue #247 и PR #1349/#1459/#1515; его старые результаты остаются историческими. У fastjsonschema/Rust текущие gates не зелёные; DIFF-001–009 остаются открытыми. Не выводить Telegram semantics из Draft 7. |
| JSON comparator в `research/p0/docs/compare_outputs.py` | Только диагностическое сравнение уже hash-pinned projections с известным форматом; отдельно сохранять исходные байты/проекции | `json.loads` преобразует дробные JSON-числа в `float`; точность до сравнения не проверена, влияние на текущий corpus не установлено. Численные annotation values нельзя считать окончательно сравнёнными; такие случаи — `unresolved`, пока не появится Decimal/lossless parsing и regressions. Comparator не является универсальной JSON equality библиотекой. |
| C++: Clang JSON AST | Только semantic reference в измеренном подмножестве server `5df614c91dab8662cfbb24a501ec89949fdcfebb`, TDLib `f10611ee1f03f91ddae8185483a1ccfd3d664668`, compile database и specimen set | 9/9 TU и выбранные resolved facts не доказывают полноту сервера или соответствие облаку. Не выбран production frontend; compile-only измерение не является production build. |
| C++: tree-sitter-cpp | Syntax/navigation evidence на измеренных узлах | Не разрешает типы/overloads и не заменяет semantic frontend; parse errors зафиксированы. Не делать выводов о semantic coverage. |
| C++: `cpp_ls` | Не продвигать; повторное исследование только после отдельного license review | Текущий `cargo deny` завершился ошибкой, есть gaps в license metadata/allowlist. Числа limited run не отменяют этот блокер. |
| SHA-256: `sha2` ↔ OpenSSL | Только проверка явно заданных одинаковых byte streams и vectors в исследовательском отчёте | 8/8 исторических streams и 3/3 vectors — конечное свидетельство; clean-checkout replay уже ограничен пятью синтетическими streams. Не выбирает production crate и не доказывает прочие алгоритмы/входные домены. |
| Доказательства: Lean bootstrap, Aeneas, Hax | Lean — только абстрактные уже проверенные lemmas; Aeneas/Hax — исследование feasibility после явного разрешения и закрытия blockers | Нет source-linked доказательства текущего Rust. Aeneas translations не прошли; Hax legacy backend не запускался и license/dependency audit неполон. Нельзя объявлять V01–V08 выполненными или менять TCB ради обхода blocker. |
| Markdown AST, OpenAPI validator pair, schema inclusion, SDK conversion и прочие неизмеренные кандидаты | Не использовать как evidence или product dependencies в рамках этого P1 draft | Нет exact common run и/или pins, domain, dependency/license audit. Не устанавливать кандидатов «на будущее» и не переносить результаты смежной области. |
| Утилиты, test/network и supply-chain кандидаты из `inventory/dependencies.toml` | Только уже имеющийся scaffold или конкретный одобренный harness; новый кандидат — после зафиксированной потребности и отдельной проверки | Bootstrap pins и успешный hash spike не являются blanket approval. В предложенном P1 нет сетевых/runtime tests, новых SDK/codegen dependencies или speculative dependency pile. |

## 3. Границы доверия

- **Источник:** официальный docs snapshot и OpenAPI snapshot — разные claims; HTML и Markdown документации имеют общую lineage. Capture нескольких страниц не является атомарным snapshot. Дата capture не устанавливает cloud version.
- **Извлечение и нормализация:** parser/AST/validator может терять или синтезировать структуру. Общая lineage, parser, numeric runtime или normalization создают common-mode risk. Совпадение реализаций не доказывает корректность.
- **Сравнение:** comparator проверяется отдельно от extractors. До решения проблемы float precision он не арбитрирует численные JSON annotations. `Unknown`/execution error/unsupported не превращать в absence, accept или reject.
- **Лицензии и reproducibility:** tracked direct pin, wheel hash или package license не равны полностью закрытому dependency graph, праву перераспространения входных данных или разрешению product use.
- **Формальная проверка и runtime:** независимые validator результаты не заменяют Lean proof; abstract Lean lemmas не заменяют source-linked refinement; локальный C++ анализ не доказывает cloud behavior.

## 4. Предложение для ограниченного P1

### Кандидат на approval: `P1-DOCS-EVIDENCE-01`

Узкий read-only эксперимент на уже захваченном Bot API docs corpus с пятью specimens из `docs/p0.md`: `getUpdates`, `User`, `getMe`, `sendMessage`, `LivePhoto`. Цель — проверить, можно ли получить детерминированные **provisional evidence records** с provenance/source location и явными состояниями `present`, `unknown`, `unsupported`, `error`; это не создание принятого контракта.

Это предложение является ограниченным исключением из текущего состояния «P1 blocked» только при завершённом P0-07 review и отдельном явном одобрении carve-out. Оно не снимает остальные P0 blockers и не означает, что общий P0 gate пройден. Если maintainer не одобрит такое scoped исключение, P1 остаётся заблокирован до выполнения общего P0 gate.

Рекомендуемый кандидат для этого эксперимента — `teloxide/tba-parser@b28b23b983ddd9ae616e699f2b3792c833bc9868` только как временный extractor. Уже полученный GramIO результат может служить диагностическим сравнением с явно отмеченной общей lineage, не normative oracle. **Этот выбор требует отдельного maintainer approval и не выбирает production-парсер.** Если он не одобрен, P1 не начинается и кандидат не заменяется автоматически.

Явно вне scope: выбор/фиксация production-парсера, принятие Telegram semantics, генерация SDK/schema, изменение Teloxide, новые cloud/live tests, сетевой fetch, перераспространение raw docs, закрытие инцидентов, реализация OpenAPI/C++/validator backend и утверждение любых V01–V08. Существующий comparator не используется для разрешения численных annotations до проверки точности.

### Минимальные ворота до начала

1. P0-07 review завершён, применимые решения записаны, а maintainer письменно одобрил этот точный scoped carve-out, slice, временную роль и exact parser pin; отдельно подтверждена локальная обработка уже имеющихся input bytes. Это разрешение не означает P0 complete или production adoption.
2. Зафиксированы hash и provenance всех входных bytes, версия claim, связность/неатомарность capture и scope пяти specimens; сети нет. Raw docs не публикуются, пока redistribution rights не установлены.
3. Для выбранного extractor проверены полная dependency closure, лицензии/notices, toolchain/MSRV и возможность воспроизведения. Package-level license недостаточна.
4. Зафиксированы ожидаемые поля и независимые source anchors/fixtures, coverage denominator, negative/incomplete controls и classification для unsupported/error/unknown. Существующие projections и вторичный parser не используются как единственный expected oracle.
5. Пройдены comparator regressions на числа, null/presence, duplicates и nested paths. Пока float parsing не исправлен/не ограничен и не проверен, численные значения маркируются unresolved и исключаются из correctness claims.
6. Результат побайтно воспроизводим для неизменных inputs/toolchain; report перечисляет losses, unresolved cases и hashes. Независимый reviewer проверил output и scope; новые incidents остаются individual.
7. Перед любым последующим семантическим P1 slice — новый maintainer approval, отдельные fixtures/proof obligations и source-linked Rust refinement для затронутой логики. Текущий Aeneas/Hax blocker не обходить.

Даже при выполнении этих условий разрешается только одобренный slice. P0 в целом остаётся **не пройденным**, а заблокированные/неизвестные инциденты блокируют выпуск контракта в затронутой области.

## 5. Что требуется решить maintainer

Ответ нужен по пунктам; молчание или принятие этого документа к сведению не считается approval.

- [ ] Принять / изменить / отклонить предлагаемую политику «research-only до отдельного одобрения».
- [ ] Разрешить / не разрешать scoped exception: начать только этот P1 slice после P0-07 review, пока общий P0 gate остаётся открытым.
- [ ] Разрешить / не разрешать `P1-DOCS-EVIDENCE-01` именно в описанном evidence-only scope.
- [ ] Разрешить / не разрешать указанный `tba-parser` pin как временный extractor, без выбора production-парсера.
- [ ] Подтвердить локальное использование существующего docs capture без commit/redistribution raw bytes до отдельной проверки прав.
- [ ] Уточнить, какие unresolved P0 decisions из [отчёта](p0-report.ru.md) должны быть закрыты до этого ограниченного slice; DIFF-001–009 в любом случае остаются открытыми до индивидуального disposition.
- [x] Python `jsonschema` исключён maintainer-ом из будущих candidates; исторические отчёты сохранены и прежние измерения не переинтерпретируются.
- [x] Принять B012: literal `True` = optional `boolean` + `const: true`, без default-заполнения отсутствия.
- [x] Принять B013: requiredness только из Required column; prose-условия остаются `unsupported` и блокируют полноту поля.

Статус после этих решений: **P0 review pending; P1 blocked; B012/B013 приняты только как representation policy; dependency, parser и contract decisions не приняты**.
