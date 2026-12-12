# TBA Schema

[Telorite](https://github.com/Telorite) · [CI](https://github.com/Telorite/tba-schema/actions/workflows/ci.yml) · [English](README.md) · [Задачи P0](docs/p0.md) · [MIT](LICENSE)

Независимый Rust-инструментарий для извлечения и сравнения схем Telegram Bot API, расследования расхождений, проверки реального API и генерации формально проверяемого контракта в Lean.

**Статус:** bootstrap 0.1.1, reuse-first; исследования P0 собраны, maintainer review ещё не проведён. Текущая публичная документация сообщает Bot API 10.5, но это не принятый контракт и не утверждение о cloud deployment. Официальный OpenAPI не подтверждён; P1 заблокирован до P0-07.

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

На данном этапе CLI только сообщает статус; адаптеров, runtime-тестов, принятых норм Telegram и доказательств refinement нет. CLI использует Clap, черновые типы — Serde. Тестовые Rust/Python JSON Schema валидаторы проверены на синтетическом и закреплённом Draft 7 corpus; расхождения сохранены, строгий gate не зелёный. Реальный `Cargo.lock` включён в P0.1 и проверен locked/offline с Rust 1.85.1; это не выбор production-зависимости. Python wheel hashes не закреплены. Исторический изолированный bootstrap-run прошёл Rust и Lean checks; текущий P0.1 повтор прошёл Rust checks, но остановился на Lean: `lake` отсутствует в `PATH`. Aeneas не смог перевести фактический Rust source в проверяемый Lean. Это не доказательство refinement или контракта Telegram.

MIT по умолчанию. Части взаимодействия с GPL-кодом выделяются в отдельный контур под совместимой GPL-лицензией; конкретная версия определяется после выбора зависимости. [Лицензирование](docs/licensing.md).

## Reuse-first и дифференциальные проверки

[Матрица зависимостей](docs/dependencies.md) · [Политика дифференциальных тестов](docs/differential.md) · [Дополнение к спеке](spec/reuse-differential-v0.1.1.md) · [Фактические проверки](docs/bootstrap-validation.md)

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
```

Минимизируем собственный код, а не количество зависимостей. Независимые реализации получают одинаковые сырые входы, сравниваются попарно и с независимо заданным ожидаемым результатом. Совпадение не доказательство; расхождение — отдельный инцидент. В P0 измерены docs-парсеры, C++ frontends и JSON Schema validators; остальная матрица явно помечена как непроверенная или заблокированная в [сводном отчёте](docs/p0-report.ru.md). Source-linked proofs, официальный OpenAPI и maintainer review остаются нерешёнными. Известные несовпадения не скрываются ради зелёного gate.
