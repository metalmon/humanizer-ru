//! Паритетные тесты лексического разнообразия и повтора фраз между абзацами.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/lexical.py`
//! и `repeats.py`.
//!
//! Весь файл закрыт фичей `ru`: без неё `lexical`/`repeats` не существуют.
#![cfg(feature = "ru")]

use humanizer_core::lexical::{lexical_stats, lexical_tokens};
use humanizer_core::repeats::repeat_stats;

#[test]
fn tokenizer_is_deliberately_primitive() {
    // нижний регистр, ё → е, кириллица с внутренними дефисами; латиница и цифры не в счёт
    assert_eq!(
        lexical_tokens("Кто-то, Ещё 42 times"),
        vec!["кто-то", "еще"]
    );
}

#[test]
fn mattr_is_zero_below_window() {
    // Проверено: `lexical_stats("два слова")` в Python тоже даёт mattr=0.0
    // (2 словоформы < LEX_WINDOW=40).
    assert_eq!(lexical_stats("два слова").mattr, 0.0);
}

#[test]
fn repeated_phrase_between_paragraphs_is_found() {
    let text = "Мы планируем открыть офис в мае этого года.\n\nИтак: мы планируем открыть офис в мае этого года.";
    let stats = repeat_stats(text);
    assert_eq!(stats.phrases.len(), 1);
    // Проверено по Python: ровно эта фраза, дословно.
    assert_eq!(
        stats.phrases[0],
        "мы планируем открыть офис в мае этого года"
    );
}

// Review Focus 1: пустой текст и текст из одних пробелов не должны делить на
// ноль ни в MATTR (lexical_stats), ни в repeat_stats.
#[test]
fn empty_text_yields_zero_mattr_without_panic() {
    for text in ["", "   ", "\n\n\t "] {
        assert_eq!(lexical_stats(text).mattr, 0.0);
        assert!(repeat_stats(text).phrases.is_empty());
    }
}

// Ревью задачи 6, Minor: `to_lowercase()` юникодный и некоторые кодовые точки
// (классика — `İ`, LATIN CAPITAL LETTER I WITH DOT ABOVE) разворачивает в
// несколько символов («i» + COMBINING DOT ABOVE). Закрепляет инвариант из
// doc-комментария `lexical::is_token_letter`: раз ни одна буква класса
// `а-я`/`ё` так не разворачивается, такое расширение ГДЕ-ТО ЕЩЁ в строке не
// должно сдвигать границы кириллических токенов и не должно паниковать.
// Проверено отдельно по Python (`'İ'.lower()` даёт тот же `'i' + U+0307'`,
// что и Rust `to_lowercase()`): `lexical_tokens` даёт `["кот", "собака"]`,
// `repeat_stats` на той же паре абзацев — ту же фразу, что и здесь.
#[test]
fn tokenizer_survives_multi_char_lowercasing_elsewhere() {
    assert_eq!(lexical_tokens("Кот İ собака"), vec!["кот", "собака"]);

    let line = "Кот İ собака идёт по улице рано утром смотреть на небо \
                каждый день без сна и отдыха снова.";
    let text = format!("{line}\n\n{line}");
    let stats = repeat_stats(&text);
    assert_eq!(stats.phrases.len(), 1);
    assert_eq!(
        stats.phrases[0],
        "собака идет по улице рано утром смотреть на небо каждый день без сна и отдыха снова"
    );
}
