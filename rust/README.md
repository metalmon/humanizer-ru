# humanizer-rust-core

Встраиваемый Rust-порт сканера `skills/humanizer-ru/scripts/humanizer_metrics/`.
Источник правды — Python-реализация; каждый модуль переносится «правило в
правило» и проверяется харнессом паритета на `eval/corpus`.

## Состав воркспейса

- `humanizer-core` — библиотека без побочных эффектов: никакого чтения файлов
  с диска, никаких путей в конфиге. Хост подключает её как обычную crate-зависимость.
- `humanizer-parity` — отдельный бинарь для сверки с Python. Через него
  в дерево зависимостей `humanizer-core` не попадает `serde_json`: он нужен
  только для печати JSON в харнесс и живёт в отдельном члене воркспейса.

## Паритет с Python

```
python scripts/test_rust_parity.py --module markdown
python scripts/test_rust_parity.py --all
```

Харнесс собирает `humanizer-parity`, гонит его по `eval/corpus/{raw,human,humanized,literary,modern}/*.txt`
и построчно сверяет результат с Python-реализацией.

## Сборка и проверки

```
cd rust
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```
