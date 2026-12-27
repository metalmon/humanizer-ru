//! Паритетные тесты готовности текста к отправке.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/editorial.py:readiness()`.
//!
//! Весь файл закрыт фичей `ru`: без неё `readiness` не существует.
#![cfg(feature = "ru")]

use humanizer_core::readiness::{lines, readiness};

#[test]
fn unfilled_placeholder_is_found() {
    let scan = readiness("Переносим встречу на [укажите новую дату].");
    assert!(!scan.truncated);
    assert_eq!(scan.hits.len(), 1);
    assert_eq!(scan.hits[0].kind, "placeholder");
    assert_eq!(scan.hits[0].text, "[укажите новую дату]");
}

#[test]
fn chat_wrapper_line_is_found() {
    let scan = readiness("Вот вариант письма:\n\nДобрый день.\n\nХотите, я сделаю короче?");
    let kinds: Vec<&str> = scan.hits.iter().map(|h| h.kind.as_str()).collect();
    assert_eq!(kinds, vec!["wrapper", "wrapper"]);
}

#[test]
fn markdown_link_definition_is_not_a_placeholder() {
    // [Телефон]: +7… — ссылочное определение, поле уже заполнено ниже.
    //
    // ПОДСТАНОВКА (брифу): адрес брифа «+7 999 000-00-00» содержит пробелы,
    // а `_LINK_DEFINITION` (editorial.py) допускает в адресе только ОДИН
    // непробельный токен — с пробелами эта строка вообще не распознаётся
    // как ссылочное определение, и реальный `readiness()` на входе брифа
    // возвращает ДВА хита `placeholder`, а не пустой список (проверено:
    // `python -c "...readiness('Звоните [Телефон].\n\n[Телефон]: +7 999
    // 000-00-00')"` -> непусто). Номер без пробелов —
    // `+7-999-000-00-00` — Python подтверждает пустой список, как и
    // ожидал бриф; это и есть ценность теста (ссылка гасит плейсхолдер).
    assert!(
        readiness("Звоните [Телефон].\n\n[Телефон]: +7-999-000-00-00")
            .hits
            .is_empty()
    );
}

#[test]
fn n_after_operator_is_arithmetic_not_a_field() {
    assert!(readiness("Итого = [n] дней").hits.is_empty());
    assert!(!readiness("Срок [n] дней").hits.is_empty());
}

#[test]
fn span_is_a_byte_offset_not_a_codepoint_offset() {
    // Кириллический префикс: 8 кодовых точек «Привет, » занимают 14 байт
    // (6 кириллических букв по 2 байта + «, » по 1 байту) — codepoint-офсет
    // и byte-офсет здесь физически разные числа. Если бы readiness.rs по
    // ошибке вернул кодоточечную позицию (как даёт сам Python) в `span`,
    // это совпало бы с ожиданием только случайно — для ASCII-текста, не
    // для этого (проверено `python -c "...readiness(...)"`: Python кладёт
    // кодоточечный `start=8`, байтовый эквивалент того же среза — 14).
    let text = "Привет, [имя].";
    let scan = readiness(text);
    assert_eq!(scan.hits.len(), 1);
    assert_eq!(scan.hits[0].span.start, "Привет, ".len());
    assert_eq!(scan.hits[0].char_start, 8);
    assert_eq!(
        &text[scan.hits[0].span.start..scan.hits[0].span.end],
        "[имя]"
    );
}

#[test]
fn span_survives_byte_length_drift_from_masked_inline_code() {
    // `mask_foreign` заменяет инлайн-код на символ «·» — 2 байта в UTF-8,
    // тогда как замаскированные ``print()`` (9 ASCII-символов) были 9
    // байтами: masked и text расходятся в байтах ДО плейсхолдера, не только
    // из-за кириллицы. Байтовая позиция хита в ОРИГИНАЛЕ (29) заметно
    // отличается и от кодоточечной позиции Python (21), и от байтовой длины
    // замаскированного префикса — перевод через общий кодоточечный индекс
    // обязан пережить оба источника расхождения сразу (проверено
    // `python -c "...readiness('Код: \`print()\` далее [Имя].')"` ->
    // start=21 кодовых точек == 29 байт текста).
    let text = "Код: `print()` далее [Имя].";
    let scan = readiness(text);
    assert_eq!(scan.hits.len(), 1);
    assert_eq!(scan.hits[0].span.start, 29);
    assert_eq!(scan.hits[0].char_start, 21);
    assert_eq!(
        &text[scan.hits[0].span.start..scan.hits[0].span.end],
        "[Имя]"
    );
}

#[test]
fn lines_print_codepoint_position_not_byte_offset() {
    // Review Important 3: editorial.py:86 печатает `h['start']` — кодовую
    // точку, не байт. На кириллическом тексте оба числа физически разные
    // (здесь 8 кодовых точек vs 14 байт, см. тест выше) — если бы lines()
    // по ошибке подставил `span.start` (байты), эта строка отличалась бы
    // от Python на любом реальном (не ASCII) входе. Проверено:
    // `python -c "...readiness_lines(readiness('Привет, [имя].'))"` ->
    // ровно эти три строки (кодоточечная позиция — 8).
    let text = "Привет, [имя].";
    let scan = readiness(text);
    let rendered = lines(&scan.hits);
    assert_eq!(
        rendered,
        vec![
            "Перед отправкой (мест для проверки: 1)".to_string(),
            "  Поле для заполнения [8]: [имя]".to_string(),
            "  Подставьте проверенные данные. В шаблоне поле можно оставить.".to_string(),
        ]
    );
}

// Review Important 2: предел возвратов теперь объявлен явно
// (`crate::markers::MAX_BACKTRACKS` через `RegexBuilder`), а не оставлен
// умолчанием `fancy-regex`. В отличие от `markers.rs::pathological_input_finishes_in_time`
// (у него `truncated` остаётся недоказанным — см. его doc-комментарий),
// здесь подобраны ДВЕ стороны границы на РЕАЛЬНОМ паттерне `placeholder`:
// длинный прогон «[» без закрытия заставляет `(?<!\])\[(?:...)` пробовать
// всю альтернацию на каждой позиции, и это по-настоящему упирается в
// MAX_BACKTRACKS начиная где-то между 20 000 и 25 000 повторов (замерено
// явной диагностикой, граница стабильна между прогонами — предел считает
// шаги бэктрекинга, не время). 15 000 ниже границы — честный подсчёт без
// усечения (Python на этом входе тоже даёт 0 попаданий); 50 000 — выше
// границы, это и есть доказательство, что Critical 1 чинит реальный, а не
// гипотетический случай: `truncated` РЕАЛЬНО поднимается в `true`, не
// только теоретически.
#[test]
fn pathological_bracket_spam_within_limit_is_not_truncated() {
    let text = "[".repeat(15_000);
    let start = std::time::Instant::now();
    let scan = readiness(&text);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(
        scan.hits.len(),
        0,
        "Python на этом входе находит 0 попаданий"
    );
    assert!(
        !scan.truncated,
        "15 000 повторов «[» — ниже границы MAX_BACKTRACKS"
    );
}

#[test]
fn pathological_bracket_spam_beyond_limit_is_honestly_truncated() {
    let text = "[".repeat(50_000);
    let start = std::time::Instant::now();
    let scan = readiness(&text);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "усечение обязано остановить поиск быстро, а не зависнуть"
    );
    assert!(
        scan.truncated,
        "50 000 повторов «[» — выше границы MAX_BACKTRACKS, \
         усечение обязано быть объявлено честно, а не проглочено молча"
    );
}

// Review Important 2 (продолжение): честная длинная проза с реально
// срабатывающими placeholder/wrapper/note на каждом повторе — проверено
// `python -c "...readiness(('Вот вариант письма:\nПереносим встречу на
// [укажите новую дату].\nПеред публикацией проверьте:\nХотите, я сделаю
// короче?\n\n' * 2000))"` -> 8000 хитов (2000+4000+2000), 0.04 с.
#[test]
fn realistic_long_document_is_not_truncated() {
    let block = "Вот вариант письма:\n\
                  Переносим встречу на [укажите новую дату].\n\
                  Перед публикацией проверьте:\n\
                  Хотите, я сделаю короче?\n\n";
    let text = block.repeat(2_000);
    let scan = readiness(&text);
    assert!(
        !scan.truncated,
        "честная длинная проза не должна упираться в лимит возвратов"
    );
    assert_eq!(scan.hits.len(), 8_000);
}
