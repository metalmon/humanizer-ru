//! Паритетные тесты ритма предложений и структуры документа.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/burstiness.py`
//! и `structure.py`.
//!
//! Весь файл закрыт фичей `ru`: без неё `burstiness`/`structure` не существуют.
#![cfg(feature = "ru")]

use humanizer_core::burstiness::rhythm;
use humanizer_core::structure::{is_truncated, structure_stats};

#[test]
fn rhythm_counts_dispersion_not_mean() {
    let s = rhythm("Короткое. А это предложение заметно длиннее предыдущего, в нём много слов.");
    assert_eq!(s.sentences, 2);
    assert!(s.cv_len > 0.3);
}

// Review Focus 1: пустой текст
#[test]
fn empty_text_does_not_divide_by_zero() {
    for text in ["", "   ", "\n\n\t "] {
        let s = rhythm(text);
        assert_eq!(s.sentences, 0);
        assert_eq!(s.cv_len, 0.0);
        let st = structure_stats(text);
        assert_eq!(st.paragraphs, 0);
        assert_eq!(st.para_cv, 0.0);
    }
}

#[test]
fn listicle_share_counts_bullet_lines() {
    let text = "Вступление\n\n- раз\n- два\n- три\n- четыре\n- пять\n- шесть";
    assert_eq!(structure_stats(text).list_items, 6);
}

// Проверено напрямую: `python3 -c "from humanizer_metrics.structure import is_truncated;
// print(is_truncated('Предложение обрывается на полу'))"` даёт True (4 слова по _WORD_RE,
// последний символ «у» не входит в список допустимых концов предложения) — догадка
// брифа подтвердилась измерением, подстановки не потребовалось.
#[test]
fn truncated_ending_is_detected() {
    assert!(is_truncated("Предложение обрывается на полу"));
    assert!(!is_truncated("Предложение закончено."));
}

// Ревью задачи 5, Important 2: `str.splitlines()` в Python режет строки не
// только по `\n`, но и по LS (U+2028) — переживает copy-paste из веб-страниц
// и rich-text редакторов. В этом тексте нет НИ ОДНОГО `\n`, только `\u{2028}`
// между предложениями. Измерено: `python3 -c "from humanizer_metrics.structure
// import is_truncated; print(is_truncated('Вводные слова тут достаточно
// длинные чтобы хватило слов. Коротко тут'))"` даёт `False` — Python
// видит «Коротко тут» отдельной короткой (< 4 слов) последней строкой и не
// считает текст оборванным. `str::split('\n')` видел бы один длинный кусок
// без знака конца предложения и перевернул бы результат в `true`.
#[test]
fn line_separator_u2028_splits_lines_like_python_splitlines() {
    let text = "Вводные слова тут достаточно длинные чтобы хватило слов.\u{2028}Коротко тут";
    assert!(!is_truncated(text));
    let st = structure_stats(text);
    assert_eq!(st.paragraphs, 1);
    assert!(!st.truncated_ending);
}
