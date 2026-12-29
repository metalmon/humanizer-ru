//! Тесты входа `check`: пустой текст, не-русский текст и то, что спаны
//! находок указывают в исходный текст хоста — а не в его маскированную
//! проекцию.
//!
//! Три теста `*_before_a_numeral_keeps_the_correct_span` — правка задачи 3
//! после ревью (сомнение №1 отчёта): `check` строит находки в координатах
//! `mask_foreign(text)`, а `mask_foreign` сохраняет число СИМВОЛОВ, но не
//! БАЙТОВ (`GAP` — два байта в UTF-8, маскируемый ASCII-символ мог быть
//! один). Без перевода через `MaskedOffsets` `text.get(f.start..f.end)`
//! либо подсвечивает не ту фразу, либо падает в `None`, если перед
//! числительным раньше по тексту встретилась маскируемая ASCII-разметка —
//! инлайн-код, огороженный блок кода или короткая цитата в «ёлочках». Три
//! теста ниже — по одному на каждый случай, с точным сравнением вырезанной
//! из `text` фразы, а не только проверкой «индекс не вне границ» (такую
//! проверку `None` тоже бы прошёл, если на нём остановиться).

use humanizer_gram::check;

#[test]
fn empty_and_non_russian_text_yield_nothing() {
    assert!(check("").is_empty());
    assert!(check("   \n  ").is_empty());
    assert!(check("Good afternoon, 5 files are attached.").is_empty());
}

#[test]
fn findings_spans_point_into_the_host_text() {
    let text = "Передано 5 экземпляр заказчику";
    for f in check(text) {
        assert!(text.get(f.start..f.end).is_some(), "{f:?} вне текста");
    }
}

/// Общая проверка для трёх тестов ниже: ровно одна находка, и её спан —
/// точно фраза `expected_phrase` в исходном `text` (не где-то рядом, не
/// `None`).
fn assert_single_finding_spans_phrase(text: &str, expected_phrase: &str) {
    let findings = check(text);
    assert_eq!(findings.len(), 1, "{findings:?}\nв {text:?}");
    let f = &findings[0];
    let expected_start = text
        .find(expected_phrase)
        .unwrap_or_else(|| panic!("фикстура обязана содержать {expected_phrase:?}: {text:?}"));
    let expected_end = expected_start + expected_phrase.len();
    assert_eq!(
        text.get(f.start..f.end),
        Some(expected_phrase),
        "{f:?} не указывает на {expected_phrase:?} в {text:?}"
    );
    assert_eq!((f.start, f.end), (expected_start, expected_end));
}

#[test]
fn inline_code_before_a_numeral_keeps_the_correct_span() {
    // ASCII-содержимое инлайн-кода (`npm run build`, 15 символов) целиком
    // заглушается `GAP` — каждый однобайтовый символ становится двубайтовым,
    // смещения ПОСЛЕ этого фрагмента в `masked` уезжают от `text` на число
    // заглушенных символов. Без перевода спан найденной фразы либо вырезал
    // бы не её, либо вовсе не попал на границу символа `text`.
    assert_single_finding_spans_phrase(
        "См. `npm run build` — принято 5 экземпляр без накладной.",
        "5 экземпляр",
    );
}

#[test]
fn fenced_code_block_before_a_numeral_keeps_the_correct_span() {
    // Огороженный блок кода маскируется целиком (все три строки — ограды и
    // содержимое), посимвольно, тем же механизмом `blank`, что инлайн-код.
    assert_single_finding_spans_phrase(
        "```\nfn main() {}\n```\nПередано 5 экземпляр заказчику.",
        "5 экземпляр",
    );
}

#[test]
fn short_quote_before_a_numeral_keeps_the_correct_span() {
    // Короткая цитата в «ёлочках» (не длиннее QUOTE_MAX_WORDS слов)
    // заглушается вместе с самими кавычками-ёлочками; ASCII-содержимое
    // внутри даёт тот же байтовый сдвиг, что инлайн-код и ограда.
    assert_single_finding_spans_phrase(
        "«build it now» — принято 5 экземпляр без накладной.",
        "5 экземпляр",
    );
}
