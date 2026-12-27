//! Паритетные тесты готовности текста к отправке.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/editorial.py:readiness()`.

use humanizer_core::readiness::readiness;

#[test]
fn unfilled_placeholder_is_found() {
    let hits = readiness("Переносим встречу на [укажите новую дату].");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, "placeholder");
    assert_eq!(hits[0].text, "[укажите новую дату]");
}

#[test]
fn chat_wrapper_line_is_found() {
    let hits = readiness("Вот вариант письма:\n\nДобрый день.\n\nХотите, я сделаю короче?");
    let kinds: Vec<&str> = hits.iter().map(|h| h.kind.as_str()).collect();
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
    assert!(readiness("Звоните [Телефон].\n\n[Телефон]: +7-999-000-00-00").is_empty());
}

#[test]
fn n_after_operator_is_arithmetic_not_a_field() {
    assert!(readiness("Итого = [n] дней").is_empty());
    assert!(!readiness("Срок [n] дней").is_empty());
}

#[test]
fn span_is_a_byte_offset_not_a_codepoint_offset() {
    // Кириллический префикс: 8 кодовых точек «Привет, » занимают 14 байт
    // (6 кириллических букв по 2 байта + «, » по 1 байту) — codepoint-офсет
    // и byte-офсет здесь физически разные числа. Если бы readiness.rs по
    // ошибке вернул кодоточечную позицию (как даёт сам Python), это
    // совпало бы с ожиданием только случайно — для ASCII-текста, не для
    // этого (проверено `python -c "...readiness(...)"`: Python тоже кладёт
    // кодоточечный `start=8`, байтовый эквивалент того же среза — 14).
    let text = "Привет, [имя].";
    let hits = readiness(text);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].span.start, "Привет, ".len());
    assert_eq!(&text[hits[0].span.start..hits[0].span.end], "[имя]");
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
    let hits = readiness(text);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].span.start, 29);
    assert_eq!(&text[hits[0].span.start..hits[0].span.end], "[Имя]");
}
