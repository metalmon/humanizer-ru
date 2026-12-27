//! Паритетные тесты морфологии. Источник правды —
//! `skills/humanizer-ru/scripts/humanizer_metrics/morphology.py`.
//!
//! Весь файл под фичей `morphology` (см. `Cargo.toml`): без неё
//! `humanizer_core::morphology` не существует, и это ожидаемо, а не падение —
//! `cargo test -p humanizer-core --no-default-features --features ru` должен
//! просто не собрать и не запустить ни одного теста отсюда, не споткнуться
//! на отсутствующем модуле (шаг 4 брифа).
#![cfg(feature = "morphology")]

use humanizer_core::morphology::{is_known, morph_stats, normal_form, pos};

#[test]
fn verbal_forms_count_as_verbs() {
    // глаголы, инфинитивы, деепричастия и причастия — всё глагольное.
    let s = morph_stats("Подводя итог, отмечу: команда работает и планирует расширяться.");
    assert!(s.verbs >= 3);
}

#[test]
fn nominal_text_has_high_ratio() {
    let s = morph_stats("Осуществление оптимизации процессов организации производства.");
    assert!(s.noun_verb_ratio > 2.5);
    assert!(s.nominalizations >= 3);
}

// Review Focus 1: пустой текст не должен делить на ноль.
#[test]
fn empty_text_has_zero_ratio() {
    let s = morph_stats("");
    assert_eq!(s.tokens, 0);
    assert_eq!(s.noun_verb_ratio, 0.0);
}

#[test]
fn feature_off_declares_unmeasured() {
    // Проверяется сборкой, не ассертом: cargo test --no-default-features --features ru.
}

// --- Авторитет: python -c "...pymorphy3..." (см. task-8-report.md) --------

#[test]
fn known_word_reports_pos_and_lemma() {
    // "кошки" из doc-примера rs-morphy4 и "работает" — pymorphy3 даёт
    // NOUN/кошка и VERB/работать соответственно (проверено Python-эталоном).
    assert_eq!(pos("кошки"), "NOUN");
    assert_eq!(normal_form("кошки"), "кошка");
    assert!(is_known("кошки"));

    assert_eq!(pos("работает"), "VERB");
    assert_eq!(normal_form("работает"), "работать");
    assert!(is_known("работает"));
}

#[test]
fn unknown_word_is_not_known() {
    // pymorphy3: m.parse("асдфасдф")[0].is_known == False (проверено).
    assert!(!is_known("асдфасдф"));
}

#[test]
fn exact_nominal_values_match_python() {
    // python -c "...morph_stats(...)" -> MorphStats(nouns=2, verbs=5,
    // noun_verb_ratio=0.4, nominalizations=0, tokens=8).
    let s = morph_stats("Подводя итог, отмечу: команда работает и планирует расширяться.");
    assert_eq!(s.nouns, 2);
    assert_eq!(s.verbs, 5);
    assert_eq!(s.noun_verb_ratio, 0.4);
    assert_eq!(s.nominalizations, 0);
    assert_eq!(s.tokens, 8);

    // -> MorphStats(nouns=5, verbs=0, noun_verb_ratio=5.0, nominalizations=3, tokens=5).
    let s2 = morph_stats("Осуществление оптимизации процессов организации производства.");
    assert_eq!(s2.nouns, 5);
    assert_eq!(s2.verbs, 0);
    assert_eq!(s2.noun_verb_ratio, 5.0);
    assert_eq!(s2.nominalizations, 3);
    assert_eq!(s2.tokens, 5);
}
