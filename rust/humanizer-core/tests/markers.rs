//! Паритетные тесты хард-банов и маркеров.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/markers.py`.

use humanizer_core::lang::ru::rules::GENRE_MUTED_BANS;
use humanizer_core::markdown::mask_foreign;
use humanizer_core::markers::{effective_hard_bans, mute_by_genre, scan_hard_bans, scan_markers};

#[test]
fn hard_bans_fire_with_positions() {
    let hits = scan_hard_bans("Стоит отметить, что данный подход является ключевым.");
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    assert!(names.contains(&"Стоит отметить, что"));
    assert!(names.contains(&"Данный/Данная/Данное"));
    assert!(names.contains(&"Является"));
    assert_eq!(hits[0].spans.len(), hits[0].count);
}

#[test]
fn range_idiom_is_not_a_false_range() {
    assert!(scan_hard_bans("прочитал от корки до корки").is_empty());
    assert!(!scan_hard_bans("от стратегии до реализации").is_empty());
}

#[test]
fn freq_ban_below_threshold_stays_soft() {
    // «Является» банится по плотности 1/500 слов, одиночное вхождение остаётся мягким
    let hits = scan_hard_bans("Это является примером.");
    assert!(effective_hard_bans(hits, 600).is_empty());
}

#[test]
fn genre_filter_mutes_legal_bans() {
    let hits = scan_hard_bans("Данный договор является заключённым.");
    assert!(mute_by_genre(hits, "legal", GENRE_MUTED_BANS).len() < 2);
}

// Review Focus 3: CRLF от хоста
#[test]
fn crlf_text_still_matches_newline_anchored_markers() {
    let text = "Первая строка\r\n**Жирный подзаголовок**\r\nДальше текст";
    let hits = scan_markers(&mask_foreign(text));
    assert!(hits.iter().any(|h| h.name.contains("жирный подзаголовок")));
    let span = &hits[0].spans[0];
    assert_eq!(&text[span.start..span.end], "\r\n**Жирный подзаголовок**");
}

// Review Focus 2: патологический вход
#[test]
fn pathological_input_finishes_in_time() {
    let text = "не просто ".repeat(20_000);
    let start = std::time::Instant::now();
    let _ = scan_hard_bans(&text);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}
