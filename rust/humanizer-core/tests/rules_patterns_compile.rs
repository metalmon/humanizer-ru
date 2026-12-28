//! Каждый регекс-паттерн из `lang::ru::rules` компилируется в `fancy-regex`
//! (целевой движок), а не только годится как Python `re`, из которого он
//! снят (`scripts/export_web_rules.py`). Источник проверки — сгенерированная
//! `ALL_PATTERNS`, не список имён в этом файле: `rust_pattern()` в генераторе
//! сам складывает в неё результат каждого своего вызова, так что новая
//! правка `build_rust()`, добавляющая паттерн, автоматически подпадает под
//! эту проверку, а правка, где-то пропустившая `rust_pattern()`, не попадёт
//! ни сюда, ни в rules.rs регексом вовсе — с ней разберётся тест полноты
//! в `test_export_rust.py`.
//!
//! История: до этого файла задача 2 этапа 2 полагалась на одноразовый
//! `zz_scratch_rules_compile.rs` (написан, прогнан — 47/47, удалён). Ревью
//! отметило верно: между тем коммитом и задачей, которая заведёт первого
//! потребителя этих констант, регрессия (паттерн, который Python `re`
//! принимает, а `fancy-regex` — нет) осталась бы незамеченной. Этот файл
//! закрывает окно постоянно, а не до следующего факт-замочного ревью.
//!
//! Весь файл закрыт фичей `ru`: без неё `lang::ru::rules` не существует.
#![cfg(feature = "ru")]

use humanizer_core::lang::ru::rules::ALL_PATTERNS;

#[test]
fn every_rules_pattern_compiles_in_fancy_regex() {
    assert!(
        !ALL_PATTERNS.is_empty(),
        "ALL_PATTERNS пуст — генератор перестал его заполнять, проверка ничего не проверяет"
    );
    let failures: Vec<String> = ALL_PATTERNS
        .iter()
        .enumerate()
        .filter_map(|(i, pattern)| {
            fancy_regex::RegexBuilder::new(pattern)
                .build()
                .err()
                .map(|e| format!("[{i}] {pattern:?}: {e}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} паттерн(ов) из rules::ALL_PATTERNS ({} всего) не скомпилировались в fancy-regex:\n{}",
        failures.len(),
        ALL_PATTERNS.len(),
        failures.join("\n"),
    );
}
