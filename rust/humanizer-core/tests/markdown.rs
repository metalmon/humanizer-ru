//! Паритетные тесты границ чужого текста в Markdown.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/markdown.py`
//! и таблица вариантов в `scripts/test_markers.py`.

use humanizer_core::markdown::mask_foreign;

#[test]
fn fence_content_is_masked() {
    let text = "Текст\n```\nкод с словом является\n```\nЕщё текст";
    let masked = humanizer_core::markdown::mask_foreign(text);
    assert_eq!(masked.lines().count(), text.lines().count());
    assert_eq!(masked.chars().count(), text.chars().count());
    assert!(!masked.contains("является"));
}

#[test]
fn short_quote_is_masked_but_long_one_is_not() {
    assert!(!mask_foreign("Он сказал «это является важным».").contains("является"));
    assert!(mask_foreign(&format!("Он сказал «{}».", "слово ".repeat(13))).contains("слово"));
}

#[test]
fn strip_foreign_drops_code_and_keeps_quotes() {
    let text = "Абзац\n```\nкод\n```\nи «цитата из двух слов»";
    let prose = humanizer_core::markdown::strip_foreign(text);
    assert!(!prose.contains("код"));
    assert!(prose.contains("цитата"));
}

/// Регресс: прежняя реализация на `fancy-regex` разворачивала `Result` из
/// `captures_iter` безусловным `.unwrap()` — на строке из нескольких тысяч
/// обратных кавычек бэктрекинг-движок упирался в лимит возвратов и паниковал
/// (хост этот крейт встраивает и такой вход не фильтрует). Текущий разбор
/// инлайн-кода линейный (пары прогонов одинаковой длины), поэтому большой
/// прогон не просто не падает, а даёт тот же результат, что и Python `re`.
#[test]
fn many_backticks_do_not_panic_and_pair_correctly() {
    let text = format!("{}слово{}", "`".repeat(5000), "`".repeat(3));

    let masked = mask_foreign(&text);
    assert_eq!(masked.chars().count(), text.chars().count());
    assert!(!masked.contains("слово"));
    // Совпадение забирает последние 3 кавычки первого прогона и весь второй
    // прогон (3 кавычки): 5000 - 3 = 4997 кавычек остаются литералом.
    assert_eq!(masked.chars().filter(|&c| c == '`').count(), 4997);

    let prose = humanizer_core::markdown::strip_foreign(&text);
    assert_eq!(prose, "`".repeat(4997));
}
