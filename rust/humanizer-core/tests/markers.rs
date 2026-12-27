//! Паритетные тесты хард-банов и маркеров.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/markers.py`.
//!
//! Весь файл закрыт фичей `ru`: без неё `markers` не существует.
#![cfg(feature = "ru")]

use humanizer_core::lang::ru::rules::GENRE_MUTED_BANS;
use humanizer_core::markdown::mask_foreign;
use humanizer_core::markers::{effective_hard_bans, mute_by_genre, scan_hard_bans, scan_markers};

#[test]
fn hard_bans_fire_with_positions() {
    let scan = scan_hard_bans("Стоит отметить, что данный подход является ключевым.");
    assert!(!scan.truncated);
    let names: Vec<&str> = scan.hits.iter().map(|h| h.name.as_str()).collect();
    assert!(names.contains(&"Стоит отметить, что"));
    assert!(names.contains(&"Данный/Данная/Данное"));
    assert!(names.contains(&"Является"));
    assert_eq!(scan.hits[0].spans.len(), scan.hits[0].count);
}

#[test]
fn range_idiom_is_not_a_false_range() {
    assert!(scan_hard_bans("прочитал от корки до корки").hits.is_empty());
    assert!(!scan_hard_bans("от стратегии до реализации").hits.is_empty());
}

#[test]
fn freq_ban_below_threshold_stays_soft() {
    // «Является» банится по плотности 1/500 слов, одиночное вхождение остаётся мягким
    let hits = scan_hard_bans("Это является примером.").hits;
    assert!(effective_hard_bans(hits, 600).is_empty());
}

#[test]
fn genre_filter_mutes_legal_bans() {
    let hits = scan_hard_bans("Данный договор является заключённым.").hits;
    assert!(mute_by_genre(hits, "legal", GENRE_MUTED_BANS).len() < 2);
}

// Review Focus 3: CRLF от хоста
#[test]
fn crlf_text_still_matches_newline_anchored_markers() {
    let text = "Первая строка\r\n**Жирный подзаголовок**\r\nДальше текст";
    let scan = scan_markers(&mask_foreign(text));
    assert!(!scan.truncated);
    assert!(scan
        .hits
        .iter()
        .any(|h| h.name.contains("жирный подзаголовок")));
    let span = &scan.hits[0].spans[0];
    assert_eq!(&text[span.start..span.end], "\r\n**Жирный подзаголовок**");
}

// Review Focus 2: патологический вход. Раньше тест выбрасывал результат
// (`let _ = ...`) и проверял только время — он оставался зелёным что при
// честном подсчёте, что при молчаливом усечении на первой же ошибке
// `fancy-regex`. Теперь сверяем число попаданий с тем, что на этом же
// тексте даёт Python (ground truth — см. task-3-report.md: прогон
// `humanizer_metrics.scan_hard_bans` на точно таком же `text` даёт 0
// попаданий, 0.19 с), и отдельно требуем `truncated == false`: совпадение
// числа попаданий само по себе не доказывает, что поиск не оборвался —
// усечённый до нуля результат на входе, где Python тоже даёт ноль, выглядел
// бы так же, если бы не явный флаг.
#[test]
fn pathological_input_finishes_in_time() {
    let text = "не просто ".repeat(20_000);
    let start = std::time::Instant::now();
    let scan = scan_hard_bans(&text);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));

    let total_hits: usize = scan.hits.iter().map(|h| h.count).sum();
    assert_eq!(total_hits, 0, "Python на этом входе находит 0 попаданий");
    assert!(
        !scan.truncated,
        "лимит возвратов не должен исчерпываться на этом входе"
    );
}

// Review Focus 2 (продолжение): предел возвратов обязан держать не только
// вырожденный никогда-не-совпадающий ввод выше, но и настоящую длинную
// прозу того же порядка байт (~200 КБ), где баны реально срабатывают тысячи
// раз подряд, а не ни разу. Берём предложение с тремя живыми банами
// («Стоит отметить», «Данный», «Является») и повторяем его до сопоставимого
// размера — если бы MAX_BACKTRACKS был занижен, это бы и всплыло здесь.
#[test]
fn realistic_long_document_is_not_truncated() {
    let text = "Стоит отметить, что данный подход является ключевым. ".repeat(2_000);
    let scan = scan_hard_bans(&text);
    assert!(
        !scan.truncated,
        "честная длинная проза не должна упираться в лимит возвратов"
    );
    let total_hits: usize = scan.hits.iter().map(|h| h.count).sum();
    assert_eq!(total_hits, 3 * 2_000);
}
