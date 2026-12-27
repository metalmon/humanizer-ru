//! Паритетные тесты сегментации предложений и счёта слов.
//! Источник правды — `docs/scan.js:134-300` (перенос `razdel/segmenters/sentenize.py`
//! и `tokenize.py`), случаи — из комментария `docs/scan.js:134-141`.
//!
//! Весь файл закрыт фичей `ru`: без неё `segment` не существует.
#![cfg(feature = "ru")]

use humanizer_core::segment::{count_words, sentences};

#[test]
fn abbreviation_is_not_a_sentence_end() {
    assert_eq!(sentences("Удержан НДФЛ. Остаток переведён.").len(), 2);
    assert_eq!(sentences("См. т. е. пояснение ниже.").len(), 1);
}

#[test]
fn list_item_number_is_not_a_sentence() {
    assert_eq!(sentences("2. Первый пункт\n3. Второй пункт").len(), 2);
    assert_eq!(sentences("8.1. Подпункт договора").len(), 1);
}

// Бриф (task-4-brief.md) ожидал здесь 2 — по необмеренной догадке из
// комментария docs/scan.js:134-141. Фактически и razdel (Python), и сам
// docs/scan.js сходятся на 1: правило dash_right (docs/scan.js:259-261)
// склеивает «?» с «— спросила», потому что после тире идёт слово со строчной
// буквы — это одно предложение с репликой и атрибуцией, а не два. Проверено
// напрямую: `node -e "require('./docs/scan-rules.js'); require('./docs/scan.js');
// console.log(humanizerScanInternals.sentences('— Где князь? — спросила она.'))"`
// и `python3 -c "from razdel import sentenize; print(list(sentenize('...')))"`
// — оба дают один элемент. Решение по брифу: авторитет — измеренное значение.
#[test]
fn dialog_dash_keeps_sentence_together() {
    assert_eq!(sentences("— Где князь? — спросила она.").len(), 1);
}

// Бриф ожидал здесь 1 для «Уважаемый(ая)» — тоже необмеренная догадка.
// Фактически razdel.tokenize даёт 4 токена (Уважаемый, "(", ая, ")"), и оба
// счётчика слов — Python `burstiness._word_count` и порт в docs/scan.js
// (countWords) — считают 2 слова: скобки не склеивают «Уважаемый» и «ая» в
// один атом (ни одно из правил join в tokenize.py/docs/scan.js:280-289 для
// буква+открывающая_скобка/закрывающая_скобка+буква не подходит — в отличие
// от дефиса в «IT-хаба», скобка не входит в правило «other»/dash/underscore).
// Проверено тем же node- и python-вызовом, что и для dialog_dash выше.
#[test]
fn word_count_follows_razdel_tokenize() {
    assert_eq!(count_words("рабочий/учебный"), 2);
    assert_eq!(count_words("IT-хаба"), 1);
    assert_eq!(count_words("Уважаемый(ая)"), 2);
}

#[test]
fn newline_alone_is_not_a_boundary() {
    assert_eq!(sentences("первая строка\nвторая строка").len(), 1);
}
