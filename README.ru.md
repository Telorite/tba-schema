# TBA Schema

Независимый Rust-инструментарий для извлечения и сравнения схем Telegram Bot API, расследования расхождений, проверки реального API и генерации формально проверяемого контракта в Lean.

**Статус:** bootstrap 0.1.1, reuse-first; исследования P0 собраны, maintainer review ещё не проведён. Текущая публичная документация сообщает Bot API 10.5, но это не принятый контракт и не утверждение о cloud deployment. Официальный OpenAPI не подтверждён; P1 заблокирован до P0-07.

В этой ветке (PR #2 в `Telorite/tba-schema`, `feat/cpp-provider`, ещё не замержена): C++-экстрактор, строящий observed IR из закреплённых исходников TDLib (Clang AST dumps); офлайн differential gates Draft 7 (синтетический корпус и вендоренный закреплённый официальный набор) зелёны в CI; экспериментальный codegen (`tba-codegen`) по IR, генерирующий компилирующийся SDK-крейт в стиле Teloxide с измеренной структурной/wire-паритетностью против teloxide-fork; абстрактные Lean-модели (нормализация десятичных чисел и счётчики покрытия) под двухуровневым аудитом аксиом. Ничто из этого не является принятым контрактом, production backend или доказательством refinement.

[English README](README.md) · [Итоговый отчёт P0](docs/p0-report.ru.md) · [Исходная спецификация](spec/project-v0.1.ru.md) · [Правила агентов](AGENTS.md) · [Задачи P0](docs/p0.md)

D/O/C извлекаются независимо; runtime и SDK — отдельные виды свидетельств. Нельзя голосовать источниками, превращать Unknown в ExplicitlyAbsent или закрывать инцидент ответом агента. Принятая норма и наблюдаемое поведение сохраняются отдельно. Lean — канонический принятый контракт, а Rust — транспорт свидетельств и реализация.

## Запуск

Установи Rustup и Elan, затем явно установи toolchain:

```sh
rustup toolchain install 1.85.1 --profile minimal --component rustfmt --component clippy
(cd verification && elan toolchain install leanprover/lean4:v4.19.0)
./scripts/provision.sh
cargo run --offline --locked -- --help
cargo run --offline --locked -- status
./scripts/check.sh
```

Корневой CLI сообщает статус, а также содержит `tba-codegen`: он понижает закреплённый documented IR Bot API 10.5.0 (`research/p0/cpp/documented-ir.json`) через валидированный resolved contract в детерминированный экспериментальный SDK-крейт (426 объектов, 194 метода; tagged unions, трейты Payload/Requester, `Client` с подключаемым Transport, multipart form fields и рендер тела; см. [`docs/codegen.md`](docs/codegen.md)). C++-экстрактор в `research/p0/cpp/extractor/` строит observed IR из закреплённых Clang-дампов TDLib; `check_evidence` проверяет 21 056 свойств semantic diff. Тестовые Rust/Python JSON Schema валидаторы офлайн гоняют синтетический (104 строки) и вендоренный официальный Draft 7 наборы; оставшиеся расхождения моделирования записаны как инциденты, а не скрыты. Реальный `Cargo.lock` включён и проверен locked/offline с Rust 1.85.1; это не выбор production-зависимости. Python wheel hashes не закреплены. Lean содержит черновой словарь и абстрактные доказанные модели (нормализация десятичных чисел, включая uniqueness, и счётчики покрытия), а не верифицированный контракт Telegram или доказательство refinement фактического Rust source.

```sh
cargo run --offline --locked --bin tba-codegen -- \
  --input research/p0/cpp/documented-ir.json --out target/codegen-out
```

MIT по умолчанию. Части взаимодействия с GPL-кодом выделяются в отдельный контур под совместимой GPL-лицензией; конкретная версия определяется после выбора зависимости. [Лицензирование](docs/licensing.md).

## Reuse-first и дифференциальные проверки

[Матрица зависимостей](docs/dependencies.md) · [Политика дифференциальных тестов](docs/differential.md) · [Дополнение к спеке](spec/reuse-differential-v0.1.1.md) · [Фактические проверки](docs/bootstrap-validation.md)

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
```

Минимизируем собственный код, а не количество зависимостей. Независимые реализации получают одинаковые сырые входы, сравниваются попарно и с независимо заданным ожидаемым результатом. Совпадение не доказательство; расхождение — отдельный инцидент. В P0 измерены docs-парсеры, C++ frontends и JSON Schema validators; остальная матрица явно помечена как непроверенная или заблокированная в [сводном отчёте](docs/p0-report.ru.md). Source-linked proofs, официальный OpenAPI и maintainer review остаются нерешёнными. Известные несовпадения не скрываются ради зелёного gate. В этой ветке офлайн differential jobs зелёны в CI: синтетический и вендоренный официальный корпуса Draft 7 проходят через три независимые линии с честными знаменателями (unsupported-границы записаны, а не отброшены молча), оставшиеся расхождения моделирования зафиксированы как инциденты в `research/coverage-ledger.json`; bootstrap check не является P0 release gate.
