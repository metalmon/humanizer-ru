//! Публичный API сканера: балл, полоса, границы измерения, конвертеры спанов.
//!
//! Ожидаемые значения не придуманы: каждое снято прогоном Python-эталона
//! (`humanizer_metrics.scan_report`) на том же входе — см. task-9-report.md.
//!
//! Весь файл закрыт фичей `ru`: без неё `Scanner` не существует вовсе (см.
//! doc-комментарий крейта), и тесты публичного API проверять нечего.
#![cfg(feature = "ru")]

use humanizer_core::{Band, Genre, Scanner};

#[test]
fn clean_text_lands_in_clean_band() {
    // Python: score=100, band="чисто", penalties=[].
    let r = Scanner::ru().scan(
        "Мы планируем открыть офис в мае. Адрес пришлём отдельно.",
        Genre::Marketing,
    );
    assert_eq!(r.band, Band::Clean);
    assert_eq!(r.score, 100);
    assert!(r.penalties.is_empty(), "{:?}", r.penalties);
}

#[test]
fn slop_text_lands_in_rewrite_band() {
    // Python: score=39, band="рерайт",
    // penalties=[("хард-баны (фразы): 4", -45), ("маркеры: 4 (28.6/100 слов)", -16)].
    let r = Scanner::ru().scan(
        "В современном мире стоит отметить, что данный подход является не просто решением, а стратегией.",
        Genre::Marketing,
    );
    assert_eq!(r.band, Band::Rewrite);
    assert_eq!(r.score, 39);
    assert!(r.penalties.iter().any(|(reason, _)| reason.contains("бан")));
    assert_eq!(
        r.penalties,
        vec![
            ("хард-баны (фразы): 4".to_string(), -45),
            ("маркеры: 4 (28.6/100 слов)".to_string(), -16),
        ]
    );
}

// Review Focus 5: текст не на русском.
#[test]
fn english_text_warns_instead_of_panicking() {
    // Python: cyrillic=0.0, warning="текст не похож на русский, метрики не применимы".
    let r = Scanner::ru().scan(
        "This is an English letter about the meeting tomorrow.",
        Genre::Marketing,
    );
    assert!(r.warning.is_some());
    assert!(r.cyrillic < 0.3);
    assert_eq!(
        r.warning.as_deref(),
        Some("текст не похож на русский, метрики не применимы")
    );
}

// Review Focus 1: пустой текст и текст из одних пробелов.
#[test]
fn empty_text_scans_without_panic() {
    for text in ["", "   ", "\n", "\r\n\t  "] {
        let r = Scanner::ru().scan(text, Genre::Marketing);
        assert_eq!(r.words, 0, "{text:?}");
        // Python: пустая проза — ни одной буквы, доля кириллицы 0.0, значит
        // предупреждение о языке стоит и здесь (наблюдено, не предположено).
        assert_eq!(r.cyrillic, 0.0, "{text:?}");
        assert!(r.warning.is_some(), "{text:?}");
        assert_eq!(r.score, 100, "{text:?}");
    }
}

// Review Focus 4: эмодзи и символы вне BMP.
#[test]
fn spans_convert_to_utf16_without_splitting_surrogates() {
    let text = "🎯 Стоит отметить, что план готов.";
    let r = Scanner::ru().scan(text, Genre::Marketing);
    let span = &r.hard_bans[0].spans[0];
    assert!(text.is_char_boundary(span.start) && text.is_char_boundary(span.end));
    let utf16 = span.to_utf16(text);
    assert_eq!(utf16.start, text[..span.start].encode_utf16().count());
    assert_eq!(utf16.end, text[..span.end].encode_utf16().count());
    // Python считает позиции в кодовых точках: «Стоит отметить» начинается со
    // второй (эмодзи — одна кодовая точка, пробел — вторая).
    assert_eq!(span.to_chars(text).start, 2);
    // Эмодзи вне BMP занимает 2 единицы UTF-16, пробел — 1.
    assert_eq!(utf16.start, 3);
}

#[test]
fn utf16_conversion_never_lands_inside_a_surrogate_pair() {
    use humanizer_core::markers::Span;
    // Каждый байт внутри четырёхбайтового 😀, включая середину, обязан
    // отображаться на границу ЦЕЛОГО символа, а не в середину пары.
    let text = "а😀б";
    for byte in 0..=text.len() {
        let got = Span {
            start: byte,
            end: byte,
        }
        .to_utf16(text);
        // 1 ('а') ... 3 (после 😀) ... 4 ('б') — 2 внутри пары недостижимо.
        assert!(
            [0usize, 1, 3, 4].contains(&got.start),
            "байт {byte} отобразился в {}",
            got.start
        );
    }
}

#[test]
fn unknown_genre_is_rejected() {
    // Genre — перечисление, неизвестный жанр не представим; строковый разбор
    // живёт в CLI. Проверяем только, что все пять жанров доходят до отчёта.
    let scanner = Scanner::ru();
    for genre in Genre::ALL {
        assert_eq!(scanner.scan("Данный подход.", genre).genre, genre);
    }
}

// Ревью задачи 9, Critical: спаны отдаются в координатах ТЕКСТА ХОСТА, а не
// заглушенной проекции `mask_foreign`, по которой попадания ищутся. Перед
// маркером стоит инлайн-код: `print()` заглушается двухбайтовым GAP, и
// заглушенный текст становится длиннее исходного в байтах при том же числе
// символов — спан из координат `masked` указал бы мимо.
#[test]
fn spans_address_the_host_text_not_the_masked_projection() {
    let text = "Код: `print()` и далее стоит отметить, что всё.";
    let r = Scanner::ru().scan(text, Genre::Marketing);
    let hit = r
        .hard_bans
        .iter()
        .find(|h| h.name == "Стоит отметить, что")
        .expect("хард-бан «Стоит отметить, что» обязан найтись");
    let span = hit.spans[0];
    // Срез САМОГО text спаном обязан быть найденной фразой. Пройти по
    // посторонней причине такое утверждение не может: в координатах `masked`
    // здесь был бы байт 41, а не 32.
    assert_eq!(&text[span.start..span.end], "стоит отметить");
    // И ни один спан отчёта не должен ни выходить за текст, ни резать символ.
    for h in r.hard_bans.iter().chain(r.markers.iter()) {
        for s in &h.spans {
            assert!(
                s.end <= text.len()
                    && text.is_char_boundary(s.start)
                    && text.is_char_boundary(s.end),
                "{}: спан {s:?} вне границ символов text",
                h.name
            );
            assert!(!text[s.start..s.end].is_empty(), "{}: пустой спан", h.name);
        }
    }
}

// Усечение списка попаданий обязано дойти и до warning, и до unmeasured —
// анти-цель №1 крейта. На нормальном тексте флаг снят.
//
// Под фичей: без `morphology` штраф за номинальность не измеряется, и
// `unmeasured` законно содержит "nominality" — обратный контракт проверяет
// `without_morphology_nominality_is_declared_unmeasured` ниже.
#[cfg(feature = "morphology")]
#[test]
fn healthy_text_declares_nothing_unmeasured() {
    let r = Scanner::ru().scan("Данный подход является решением.", Genre::Marketing);
    assert!(r.unmeasured.is_empty(), "{:?}", r.unmeasured);
}

// Зеркало предыдущего теста для сборки `--no-default-features --features ru`:
// граница измерения объявлена, а не замолчана.
#[cfg(not(feature = "morphology"))]
#[test]
fn without_morphology_nominality_is_declared_unmeasured() {
    let r = Scanner::ru().scan("Данный подход является решением.", Genre::Marketing);
    assert!(r.morph.is_none());
    assert_eq!(r.unmeasured, vec!["nominality".to_string()]);
    assert!(
        !r.penalties
            .iter()
            .any(|(reason, _)| reason.starts_with("номинальность")),
        "{:?}",
        r.penalties
    );
}

#[test]
fn backtrack_limit_reaches_warning_and_unmeasured() {
    // Патологический вход: «не просто» без завершающего «а» заставляет
    // ленивый `[^.!?]{1,40}?` хард-бана «Не просто X, а Y» перебирать длины
    // на каждой позиции. На такой длине движок упирается в MAX_BACKTRACKS.
    let text = "не просто ".repeat(50_000);
    let r = Scanner::ru().scan(&text, Genre::Marketing);
    assert!(
        r.unmeasured.contains(&"hard_bans".to_string()),
        "усечение не объявлено: unmeasured={:?}",
        r.unmeasured
    );
    let warning = r.warning.expect("усечение обязано попасть в warning");
    assert!(
        warning.contains(humanizer_core::TRUNCATED_WARNING),
        "warning={warning:?}"
    );
}
