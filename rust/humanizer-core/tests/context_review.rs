//! Паритетные тесты сопоставления условий между версиями текста.
//! Источник правды — `skills/humanizer-ru/scripts/humanizer_metrics/context_review.py:context_changes()`.
//! Второй эталон — `docs/facts.js` (contextChanges); при расхождении выигрывает Python.
//!
//! Весь файл закрыт фичей `ru`: без неё `context_review` не существует.
#![cfg(feature = "ru")]

use humanizer_core::context_review::context_changes;
use humanizer_core::markdown::mask_foreign;
use humanizer_core::markers::Span;

fn changes(
    before: &str,
    after: &str,
) -> (
    Vec<humanizer_core::context_review::ContextChange>,
    std::collections::HashSet<usize>,
) {
    let masked_before = mask_foreign(before);
    let masked_after = mask_foreign(after);
    context_changes((before, after), (&masked_before, &masked_after))
}

#[test]
fn free_service_removed_is_reported() {
    // «Доставка бесплатно» пропадает из правки, цена («500 рублей») —
    // общая для обеих версий. Значения сверены Python
    // (`context_changes`): ровно один change, kind «бесплатная услуга».
    let (hits, equivalent) = changes("Доставка бесплатно. Итого 500 рублей.", "Итого 500 рублей.");
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "бесплатная услуга");
    assert_eq!(hits[0].text, "Доставка бесплатно");
    assert_eq!(hits[0].span, Span { start: 0, end: 35 });
    assert!(equivalent.is_empty());
}

#[test]
fn imperative_pair_is_taken_from_the_table_not_inflected() {
    // «отказаться» есть в CONTEXT_COMMANDS («откажись»/«откажитесь») —
    // «вы вправе отказаться…» → «откажитесь…» распознаётся как смена
    // права выбора на указание. «продолжить» в таблице ОТСУТСТВУЕТ, хотя
    // «продолжите работу» — такая же грамматически правильная форма
    // повелительного наклонения. Если бы распознавание шло через
    // морфологию (rs-morphy4 умеет склонять «продолжить» тоже), этот тест
    // упал бы: нашлось бы два change вместо одного, и второй — про
    // «продолжить». Таблица COMMANDS не содержит этот глагол — значит его
    // форма не распознаётся, и так и должно быть (сверено Python: ровно
    // один change).
    let (hits, equivalent) = changes(
        "Вы вправе отказаться от доставки. Вы вправе продолжить работу.",
        "Откажитесь от доставки. Продолжите работу.",
    );
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "право выбора");
    assert_eq!(hits[0].text, "Вы вправе отказаться от доставки");
    assert_eq!(hits[0].span, Span { start: 0, end: 60 });
    assert!(equivalent.is_empty());
}

#[test]
fn equivalent_rewording_is_not_a_change() {
    // «без комиссии» → «комиссию не берём» — тот же смысл другими
    // словами. Без упоминания цены (`price_key` не срабатывает без
    // суммы в рублях) это не попадает в `changes` вовсе — только во
    // второй элемент (`equivalent`), позиция «не» в заглушенном «after»
    // (байтовое смещение 17, сверено Python: кодоточечная позиция 9 —
    // «Комиссию » занимает 8 кириллических букв + пробел).
    let (hits, equivalent) = changes(
        "Без комиссии оформим заказ.",
        "Комиссию не берём, оформим заказ.",
    );
    assert!(hits.is_empty(), "{hits:?}");
    assert_eq!(equivalent, std::collections::HashSet::from([17]));
}

#[test]
fn status_spans_come_in_text_order_not_hash_order() {
    // Финальный разбор этапа 2, Critical 1: `_statuses` в Python — `dict`,
    // то есть порядок вставки (позиционный, из `finditer`); обход
    // `HashMap` в Rust засеян случайно на каждый процесс, и при двух и
    // более строках статуса порядок спанов менялся от запуска к запуску.
    //
    // Пять квалифицирующихся строк выбраны нарочно: при возврате к
    // `HashMap`-итерации этот тест проходил бы по случайности лишь в
    // одном прогоне из 120 (5!), то есть красное — не «моргнуло».
    //
    // Значения сняты живым Python (`diff_facts(before, after)`,
    // `review_spans`): кодоточечные начала 0/18/35/97/115 переведены в
    // байты той же строки.
    let rows = [
        "заказ отправлен",
        "платёж оплачен",
        "акт принят",
        "договор подписан",
        "пропуск выдан",
        "отчёт готов",
        "заявка одобрена",
        "товар получен",
    ];
    let body = |mark: &str| {
        let mut text = String::new();
        for row in rows {
            text.push_str(mark);
            text.push(' ');
            text.push_str(row);
            text.push('\n');
        }
        text.push_str("✅ груз доставлен");
        text
    };
    let (before, after) = (body("❌"), body("✅"));

    let (hits, _) = changes(&before, &after);
    let spans: Vec<(usize, usize)> = hits.iter().map(|h| (h.span.start, h.span.end)).collect();
    assert!(hits.iter().all(|h| h.kind == "статус"), "{hits:?}");
    assert_eq!(
        spans,
        vec![(0, 33), (34, 65), (66, 89), (182, 215), (216, 245)],
        "спаны «статус» обязаны идти по позиции в тексте: {hits:?}"
    );
    // Сторона у контекстных видов фиксирована и доезжает до потребителя
    // (финальный разбор этапа 2, Important 1): все пять срезаны из
    // исходника.
    assert!(hits.iter().all(|h| h.side == 0), "{hits:?}");
}
