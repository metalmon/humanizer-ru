//! Паритетные тесты `title_case_headings`, конкретно ветки
//! `is_common_noun_capitalized`, которую задача 8 довела до разбора
//! (`structure.py:_is_common_noun_capitalized`). Весь файл под фичей
//! `morphology`: без неё ветка всегда отвечает «нет» (см. doc-комментарий
//! `structure.rs`), и эти два случая не показательны.
//!
//! Источник правды — `python -c "...structure_stats(...)..."`
//! (см. task-8-report.md, Minor 2 ревью): до этого теста правильность ветки
//! `is_known`/`PROPER_TAGS` держалась только на "срабатывает на 4 файлах из
//! 48" из `rust/PARITY.md`, что по диффу не воспроизвести.
#![cfg(feature = "morphology")]

use humanizer_core::structure::structure_stats;

#[test]
fn proper_names_in_heading_do_not_count() {
    // "Ивана"/"Петровича"/"Сидорова" — имя, отчество, фамилия: все с тегами
    // Name/Patr/Surn, заглавная буква законна. Python: title_case_headings == 0.
    let s = structure_stats("Поездка Ивана Петровича Сидорова");
    assert_eq!(s.title_case_headings, 0);
}

#[test]
fn common_nouns_in_heading_count_as_title_case() {
    // "Жизнь"/"Образование" — известные нарицательные без тега имени
    // собственного: калька с английского Title Case. Python:
    // title_case_headings == 1.
    let s = structure_stats("Ранняя Жизнь и Образование");
    assert_eq!(s.title_case_headings, 1);
}
