//! Паритетные тесты спанов правок. Источник правды —
//! `skills/humanizer-ru/scripts/humanizer_metrics/editorial.py:101-154`
//! (`REVIEW_RULES`, `review_spans`, `describe_review`).
//! Второй эталон — `docs/facts.js`; при расхождении выигрывает Python.
//!
//! Все значения получены прогоном настоящего Python (не из брифа), и
//! переведены из кодовых точек в байты. Каждый прогон задокументирован в
//! `task-4-report.md`.
//!
//! Весь файл закрыт фичей `ru`: без неё `review` не существует.
#![cfg(feature = "ru")]

use humanizer_core::markers::Span;
use humanizer_core::review::{describe_review, review_spans, ReviewScan, ReviewSpan};

#[test]
fn removed_hedge_is_a_review_span() {
    // «возможно» (вид «возможность», PROBABILITY) пропадает из правки.
    // Python (`review_spans`): один change, kind «возможность», текст —
    // целое предложение (окно −38/+46 символов от совпадения, обрезанное по
    // границе предложения, целиком укладывается в короткий текст).
    let ReviewScan {
        spans: hits,
        truncated,
    } = review_spans("Это, возможно, поможет.", "Это поможет.");
    assert!(!truncated);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "возможность");
    assert_eq!(hits[0].text, "Это, возможно, поможет");
    assert_eq!(hits[0].span, Span { start: 0, end: 40 });
    assert_eq!(
        describe_review(&hits[0]),
        "Сверьте фрагмент (исходник) «Это, возможно, поможет». \
         Изменился маркер «возможность» (1 → 0)."
    );
}

#[test]
fn repeated_cue_prefers_the_unmatched_one() {
    // «если» встречается дважды в исходнике и один раз в правке. Первое
    // вхождение исходника («Если нет оплаты, заказ отменяется») дословно
    // совпадает с единственным вхождением правки — оно НЕ репортится.
    // «Почти правильная» реализация взяла бы просто первое вхождение
    // (`groups[side][0]`) и получила бы его же — тест должен это отличить
    // от настоящего поведения Python, которое явно предпочитает
    // НЕСОВПАВШИЙ фрагмент: второе вхождение исходника.
    let ReviewScan {
        spans: hits,
        truncated,
    } = review_spans(
        "Если нет оплаты, заказ отменяется. Если нет оплаты, возврат невозможен.",
        "Если нет оплаты, заказ отменяется.",
    );
    assert!(!truncated);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "условие");
    assert_eq!(hits[0].text, "Если нет оплаты, возврат невозможен");
    assert_eq!(
        hits[0].span,
        Span {
            start: 63,
            end: 128
        }
    );
    assert_eq!(
        describe_review(&hits[0]),
        "Сверьте фрагмент (исходник) «Если нет оплаты, возврат невозможен». \
         Изменился маркер «условие» (2 → 1)."
    );
}

#[test]
fn duration_kind_is_described_separately() {
    // «длительность» — вид, который `review_spans` никогда не производит
    // (его добавляет `facts.py` отдельно, вне области этой задачи, поверх
    // `durations`, а не поверх `REVIEW_RULES`/`context_changes`). Он и не
    // входит в `CONTEXT_MESSAGES` (все 7 его ключей — из `context_changes`).
    // Поэтому `describe_review` обязан обработать его через общую ветку
    // (как любой неизвестный вид), а не завести для него собственную
    // формулировку — дублировать то, что уже видно в lost/added, не нужно.
    // Сообщение сверено настоящим Python (`describe_review`).
    let item = ReviewSpan {
        kind: "длительность".to_string(),
        text: "5 дней".to_string(),
        span: Span { start: 0, end: 10 },
        before: 0,
        after: 1,
    };
    assert_eq!(
        describe_review(&item),
        "Сверьте фрагмент (правка) «5 дней». Изменился маркер «длительность» (0 → 1)."
    );
}

#[test]
fn masked_space_suppression_survives_byte_shift() {
    // Ловушка из брифа: «равнозначное» отрицание подавляется сравнением
    // ПОЗИЦИЙ В ЗАГЛУШЕННОМ тексте, а не в тексте хоста. Инлайн-код
    // `` `abc` `` перед отрицанием сдвигает байтовые позиции заглушенного
    // текста относительно хоста на 5 байт (5 символов ограды → GAP, который
    // занимает 2 байта вместо 1 байта ASCII) — ровно тот случай, когда
    // перевод координат ДО сравнения тихо проваливает подавление. Сверено
    // настоящим Python (`context_changes`/`review_spans`): обе позиции
    // («не» в заглушенном after — байт 28, «не» в тексте хоста after — байт
    // 23) не совпадают, и тем не менее Python не репортит НИ ОДНОГО change.
    let ReviewScan {
        spans: hits,
        truncated,
    } = review_spans(
        "Без комиссии. Оформим заказ.",
        "`abc` комиссию не берём, оформим заказ.",
    );
    assert!(!truncated);
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn contextual_change_uses_its_own_message() {
    // `review_spans` обязан склеивать находки REVIEW_RULES с находками
    // `context_changes` (в этом примере REVIEW_RULES ничего не находит),
    // а `describe_review` — использовать готовую формулировку из
    // `CONTEXT_MESSAGES`, а не общую ветку с «before → after». Фикстура и
    // байтовый спан {0, 35} — те же, что в
    // `tests/context_review.rs::free_service_removed_is_reported`; сообщение
    // сверено настоящим Python (`describe_review`).
    let ReviewScan {
        spans: hits,
        truncated,
    } = review_spans("Доставка бесплатно. Итого 500 рублей.", "Итого 500 рублей.");
    assert!(!truncated);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "бесплатная услуга");
    assert_eq!(hits[0].text, "Доставка бесплатно");
    assert_eq!(hits[0].span, Span { start: 0, end: 35 });
    assert_eq!(
        describe_review(&hits[0]),
        "Проверьте, сохранилось ли предложение бесплатной услуги из исходника «Доставка бесплатно»."
    );
    // Финальный разбор этапа 2, Important 1: `before`/`after` у контекстных
    // видов — питоновские `1 - side`/`side`, не нули. Сверено живым Python:
    // `{"kind":"бесплатная услуга","side":"before",…,"before":1,"after":0}`.
    assert_eq!((hits[0].before, hits[0].after), (1, 0), "{hits:?}");
}

#[test]
fn contextual_change_from_the_revision_reports_the_revision_side() {
    // Вторая половина Important 1: единственный контекстный вид, который
    // Python берёт из ПРАВКИ («изменение состояния», `add(…, 1, …)` в
    // `context_review.py:153`), обязан дать `before: 0, after: 1` — иначе
    // потребитель переведёт его позиции по исходнику. Значения сняты живым
    // Python: `{"side":"after","start":0,"end":22,…,"before":0,"after":1}`,
    // кодоточечный конец 22 — это байт 42 правки.
    let ReviewScan {
        spans: hits,
        truncated,
    } = review_spans("Сервис является бесплатным.", "Сервис стал бесплатным.");
    assert!(!truncated);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].kind, "изменение состояния");
    assert_eq!(hits[0].text, "Сервис стал бесплатным");
    assert_eq!(hits[0].span, Span { start: 0, end: 42 });
    assert_eq!((hits[0].before, hits[0].after), (0, 1), "{hits:?}");
}
