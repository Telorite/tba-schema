# P0-09 — повтор upstream JSON Schema validators, 2026-12-03

**Статус:** research evidence only. Никакой валидатор не выбран; DIFF-001–009
остаются открытыми. Python `jsonschema` остаётся исключённым из будущих
candidates; его прежние прогоны — только историческая линия.

## fastjsonschema / DIFF-008

Проверены release tag `v2.22.3` (`9d3f5ee74d0749ef4abf695f370437aca5f9d56c`)
и upstream master (`5902aeb846aaac02f161425ed08ecfd55e5dc226`). Оба запуска
использовали pinned JSON-Schema-Test-Suite
`e2a68a15cd490750fd6b95e604e4054d7d978d1f`, локальные suite resources и
обработчики, запрещающие сетевой fallback. Ошибки компиляции фиксировались
как execution errors, а не как `valid=false`.

### Минимизированный случай

В `id-legacy.json`, группа `URN ref with nested pointer ref`, достаточно
следующей структуры:

```json
{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "allOf": [{"$ref": "urn:uuid:deadbeef-4321-ffff-ffff-1234feebdaed"}],
  "definitions": {
    "foo": {
      "$id": "urn:uuid:deadbeef-4321-ffff-ffff-1234feebdaed",
      "definitions": {"bar": {"type": "string"}},
      "allOf": [{"$ref": "#/definitions/bar"}]
    }
  }
}
```

Для instance `"bar"` ожидается valid, для `12` — invalid. Без локального
изменения обе версии завершали compilation с
`JsonSchemaDefinitionException: Unresolvable ref: bar` (release — 2 instances,
master — 2 instances). Harness не создаёт этот эффект: raw suite case и
минимизированная структура воспроизводят его; `urllib.request.urlopen`
запрещён, а соответствующая resource уже находится в локальной schema store.
Наблюдаемая причина — `urllib.parse.urljoin(URN, "#/definitions/bar")`
возвращает только `#/definitions/bar`, теряя URN base перед генерацией ссылки.

Семь контрольных URI/anchor-групп проходили на обеих исходных версиях.
Ещё две `id-legacy` группы (`refs with relative uris and defs` и `relative
refs with absolute uris and defs`) падали в release, но проходят на master:
между tag и master влит PR [#235](https://github.com/horejsek/python-fastjsonschema/pull/235)
(merge commit `deff36e64afc10ad41c16f086acad88f3869251b`), исправивший обход
subschema-массивов. Это отдельное исправление, не исправление URN pointer.

В обоих ignored upstream worktrees создана локальная, не отправленная правка:
сохранять текущий base URI при разрешении fragment-only JSON Pointer `#/…`;
добавлен тест `test_urn_base_uri_with_nested_pointer_ref` с положительным и
отрицательным instance. Первая пробная версия сохраняла base для любого `#…`
и сломала контроль `URN base URI with URN and anchor ref`; условие было
сужено до `#/…`, после чего все семь anchor/URI controls прошли.

После узкой правки focused run дал:

| Checkout | До локальной правки | После локальной правки |
|---|---|---|
| `v2.22.3` | 3/10 групп с execution error | 2/10 групп с execution error; остались две relative-URI группы, отсутствующий в release обход массивов |
| upstream master | 1/10 группа с execution error | 0/10 ошибок; все ожидаемые outcomes совпали |

Полный применимый Draft 7 suite — 285 групп / 972 instances; 19 format,
309 incompatible-dialect, 13 optional и 4 proposal групп исключены в runner:

| Checkout / состояние | fastjsonschema ran / errors / mismatches | Остальные результаты |
|---|---:|---|
| Release до локальной правки | 964 / 8 / 0 | Python historical lane 972/0/0; Rust 0.33.0 972/0/1 |
| Release после локальной правки | 966 / 6 / 0 | Остались две relative-URI группы; Rust 0.33.0 mismatch сохраняется |
| Master до локальной правки | 970 / 2 / 0 | Одна URN nested-pointer группа; Rust 0.33.0 mismatch сохраняется |
| Master после локальной правки | 972 / 0 / 0 | Rust 0.33.0 mismatch сохраняется; общий strict report всё ещё exit 1 |

Это source-level подтверждение узкого поведения библиотеки, но не решение о
dependency, не upstream submission и не disposition DIFF-008. Telegram
runtime/live test для дефекта JSON Schema resolver не нужен и не выполнялся.

Upstream suite command из `Makefile` — `python -m pytest -W default
--benchmark-skip`; эквивалентный полный запуск по `tests/` завершился exit 0
до и после правки:

| Checkout | До | После |
|---|---|---|
| `v2.22.3` | 4754 passed, 12 skipped, 415 xfailed, 970 xpassed | 4755 passed, 12 skipped, 415 xfailed, 970 xpassed |
| master | 5698 passed, 12 skipped, 335 xfailed, 805 xpassed | 5699 passed, 12 skipped, 335 xfailed, 805 xpassed |

В обоих worktrees полный Pylint завершился exit 12 (9.90/10) из-за
диагностик в других upstream modules; для изменённого `ref_resolver.py`
сообщений нет (Pylint target из Makefile не включает tests). `git diff --check`
прошёл; отдельный `pylint fastjsonschema.ref_resolver` завершился exit 0
(10.00/10) на обеих версиях. В upstream checkout
нет `CONTRIBUTING.md`; `Makefile` задаёт pytest для `test` и Pylint для `lint`.
Поиск issues по `URN`/`urljoin` совпадений не дал. Открытый PR
[#224](https://github.com/horejsek/python-fastjsonschema/pull/224) касается
пустых JSON Pointer tokens и уникальности generated validator names — это
смежная область resolver, но не данный URN-base случай.

### Rust `jsonschema` / DIFF-005 и DIFF-006

Проверены tag `rust-v0.64.1`
(`608a28be9c1caece320005387e659b1a9e55c096`) и upstream master
(`883785c3cb37ed5a8f6bf3240bab35096a900fb0`). Toolchain — Rust/Cargo 1.85.1.
Harness передавал исходные JSON-тексты напрямую в
`serde_json::from_str::<Value>`; промежуточного `f64` в harness нет.
Четыре `cargo run --locked --offline` комбинации успешно скомпилированы и
выполнены после отдельной подготовки scratch dependency locks. Это targeted
repro, не полный Rust upstream suite и не полный license audit внешнего графа.

| Версия | `arbitrary-precision` | DIFF-005: negative minimum (ожидание false) | DIFF-006: `-4.5 multipleOf 1.5` (ожидание true) |
|---|---|---:|---:|
| 0.64.1 | off | true | true |
| 0.64.1 | on | false | true |
| upstream master | off | true | true |
| upstream master | on | false | true |

При выключенном feature сам `serde_json` теряет исходную точность при разборе
`-9223372036854775809` и представляет instance как
`-9.223372036854776e+18`; это отдельная parsing/representation limitation.
С feature on DIFF-005 больше не воспроизводится в этих двух ревизиях.
DIFF-006 в обеих ревизиях совпадает с suite expectation в обеих конфигурациях.
Старый результат Rust 0.33.0 сохраняется как историческое evidence; инциденты
не закрываются этим повтором.

## Артефакты и границы воспроизведения

Изменённые upstream source files, upstream suite logs, Draft 7 JSON reports,
Rust scratch harnesses и их generated `Cargo.lock` остаются локально под
ignored `target/research/upstream/`. Их SHA-256, source revisions, команды и
результаты записаны в
[`../manifests/json-schema-draft7.toml`](../manifests/json-schema-draft7.toml).
В Git не добавлялись raw upstream source trees или suite snapshots. P0 gate
остаётся красным; P1 заблокирован.
