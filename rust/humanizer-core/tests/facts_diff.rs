//! TDD для `facts::diff_facts`/`visible_losses`/`facts_verdict` (задача 6
//! этапа 2) — сравнение версий, вторая половина факт-замка. `number_swaps`
//! сам — `pub(crate)`, наружу виден только через `FactsDiff::swapped`, здесь
//! не тестируется отдельно. Ожидаемые значения измерены прогоном настоящего
//! `skills/humanizer-ru/scripts/humanizer_metrics/facts.py:diff_facts` на тех
//! же текстах (не придуманы), см. `task-6-report.md`.

#![cfg(feature = "morphology")]

use humanizer_core::facts::{diff_facts, facts_verdict, visible_losses};

/// Жёсткая грань: в «после» появилось число, которого не было в «до» —
/// `ok() == false`. Измерено на паре «Встреча пройдёт в четверг.» →
/// «Встреча пройдёт в четверг, начнётся в 15:00.»: `added == ["число:15:00"]`.
#[test]
fn new_fact_breaks_the_hard_line() {
    let before = "Встреча пройдёт в четверг.";
    let after = "Встреча пройдёт в четверг, начнётся в 15:00.";
    let d = diff_facts(before, after);
    assert_eq!(d.added, vec!["число:15:00".to_string()]);
    assert!(d.lost.is_empty());
    assert!(!d.ok(), "появление нового числа обязано ронять ok()");
    assert!(d.requires_review());
}

/// Антицель задачи: потеря — сигнал «посмотри», но жёсткую грань НЕ валит.
/// Измерено на паре «Стэнфорд открыл лабораторию в четверг.» → «Открыли
/// лабораторию в четверг.»: `lost == ["имя:стэнфорд"]`, `added` пуст.
#[test]
fn lost_fact_does_not_break_the_hard_line() {
    let before = "Стэнфорд открыл лабораторию в четверг.";
    let after = "Открыли лабораторию в четверг.";
    let d = diff_facts(before, after);
    assert_eq!(d.lost, vec!["имя:стэнфорд".to_string()]);
    assert!(d.added.is_empty());
    assert!(d.ok(), "потеря факта не обязана ронять жёсткую грань");
    assert!(
        d.requires_review(),
        "потеря обязана поднять requires_review (одно из семи)"
    );
}

/// «Анна 30, Борис 50» → «Анна 50, Борис 30»: числа на месте, но стоят при
/// чужих именах — обмен опорами, только предупреждение (не роняет `ok`).
/// Измерено: `swapped == ["30 и 50"]`, `kept == 4`.
#[test]
fn numbers_swapping_anchors_is_reported() {
    let before = "Анна 30, Борис 50.";
    let after = "Анна 50, Борис 30.";
    let d = diff_facts(before, after);
    assert_eq!(d.swapped, vec!["30 и 50".to_string()]);
    assert_eq!(d.kept, 4);
    assert!(d.lost.is_empty() && d.added.is_empty());
    assert!(d.ok());
    assert!(d.requires_review());
}

/// Review Focus 2: совпадающие тексты. Самый вероятный источник ложных
/// потерь — если нормализация ключей чуть разойдётся сама с собой, текст
/// перестанет совпадать сам с собой. Измерено: `kept == 4` на тексте со
/// всеми классами фактов (число, величина, имя, ссылка).
#[test]
fn identical_texts_report_nothing_lost_or_added() {
    let text = "Стэнфорд объявил рост на 15% в четверг. Подробности на example.com.";
    let d = diff_facts(text, text);
    assert!(d.lost.is_empty() && d.added.is_empty());
    assert!(d.ok());
    assert!(!d.requires_review(), "идентичные тексты не просят ревью");
    assert_eq!(d.kept, 4);
}

/// Review Focus 1: пустой текст с любой стороны — паники нет, при пустом
/// «до» всё содержимое «после» становится `added`. Измерено на паре "" →
/// «Стэнфорд объявил рост на 15% в четверг.»: `added` несёт все три жёстких
/// факта, `kept == 0`. Симметрично — пустое «после» переносит их в `lost`,
/// а полностью пустая пара ничего не ломает.
#[test]
fn empty_side_does_not_panic() {
    let text = "Стэнфорд объявил рост на 15% в четверг.";

    let added_side = diff_facts("", text);
    let mut added = added_side.added.clone();
    added.sort();
    assert_eq!(
        added,
        vec![
            "величина:15 %".to_string(),
            "имя:стэнфорд".to_string(),
            "число:15".to_string(),
        ]
    );
    assert_eq!(added_side.kept, 0);
    assert!(!added_side.ok());

    let lost_side = diff_facts(text, "");
    let mut lost = lost_side.lost.clone();
    lost.sort();
    assert_eq!(
        lost,
        vec![
            "величина:15 %".to_string(),
            "имя:стэнфорд".to_string(),
            "число:15".to_string(),
        ]
    );
    assert!(lost_side.ok(), "потеря всего текста не роняет ok()");

    let both_empty = diff_facts("", "");
    assert!(both_empty.lost.is_empty() && both_empty.added.is_empty());
    assert!(both_empty.ok() && !both_empty.requires_review());
}

/// Review Focus 3: CRLF в «до» (хост вставил из Word) и LF в «после»
/// (пришло от модели) — разделители строк сами по себе не создают ни
/// потерь, ни появлений. Измерено: `kept == 3`, `lost`/`added` пусты.
#[test]
fn crlf_before_and_lf_after_is_not_a_difference() {
    let before = "Стэнфорд объявил рост на 15%.\r\nВстреча в четверг.\r\n";
    let after = "Стэнфорд объявил рост на 15%.\nВстреча в четверг.\n";
    let d = diff_facts(before, after);
    assert!(d.lost.is_empty() && d.added.is_empty());
    assert_eq!(d.kept, 3);
    assert!(d.ok() && !d.requires_review());
}

/// `visible_losses`: снятая оговорка-возможность без замены синонимом
/// остаётся в `lost`, но подавляется из ВИДИМОГО отчёта — она уже показана
/// спаном ревью с контекстом (`review_spans`, kind "возможность",
/// `before > after`). Измерено на паре «Решение может сработать в
/// четверг.» → «Решение сработает в четверг.»: `lost == ["оговорка:может"]`,
/// `visible_losses(...)` пуст.
#[test]
fn visible_losses_suppresses_probability_hedge_shown_by_review_span() {
    let before = "Решение может сработать в четверг.";
    let after = "Решение сработает в четверг.";
    let d = diff_facts(before, after);
    assert_eq!(d.lost, vec!["оговорка:может".to_string()]);
    assert!(d
        .review_spans
        .iter()
        .any(|s| s.kind == "возможность" && s.before > s.after));
    assert!(visible_losses(&d.lost, &d.review_spans).is_empty());
}

/// Та же оговорка, но в «после» остался синоним («вероятно») — потеря не
/// информативна и не попадает в `lost` вовсе (уже в `diff_facts`, до
/// `visible_losses`). Измерено: `lost` пуст, `review_spans` пуст.
#[test]
fn hedge_replaced_by_synonym_is_not_a_loss() {
    let before = "Решение может сработать в четверг.";
    let after = "Решение вероятно сработает в четверг.";
    let d = diff_facts(before, after);
    assert!(d.lost.is_empty());
    assert!(d.review_spans.is_empty());
}

/// Ревью задачи 6, Important 2: `visible_losses` опознаёт сторону «до» у
/// спана «возможность» эвристикой `before > after` (своего поля `side` у
/// `ReviewSpan` нет — решение задачи 4). Эта эвристика точна РОВНО потому,
/// что `review::review_spans` пропускает вид целиком, когда число вхождений
/// на обеих сторонах совпало (`review.rs:280-282`: `if groups[0].len() ==
/// groups[1].len() { continue; }`) — значит у ЛЮБОГО выпущенного спана вида
/// «возможность» `before != after`. Тест охраняет именно эту связку: если
/// тот `continue` когда-нибудь уйдёт (или вид «возможность» станет давать
/// равные счётчики по другой причине), эвристика `visible_losses` тихо
/// сломается — а этот тест упадёт первым.
///
/// НЕ обобщается на семь контекстных видов (`CONTEXT_MESSAGES`: «условия
/// оплаты», «статус», … — `review.rs::review_spans`, ветка `contextual`):
/// те намеренно несут `before == after == 0` (решение задачи 4, ни один из
/// семи не нуждается в счётчиках для `describe_review`). Но «возможность» —
/// вид `REVIEW_RULES`, не контекстный, и в семёрку контекстных попасть не
/// может.
#[test]
fn possibility_review_span_never_has_equal_before_and_after() {
    let pairs = [
        (
            "Решение может сработать в четверг.",
            "Решение сработает в четверг.",
        ),
        (
            "Решение сработает в четверг.",
            "Решение может сработать в четверг.",
        ),
        (
            "Может быть, встреча перенесётся, а может быть и нет.",
            "Встреча перенесётся.",
        ),
    ];
    let mut seen_possibility = false;
    for (before, after) in pairs {
        let d = diff_facts(before, after);
        for span in d.review_spans.iter().filter(|s| s.kind == "возможность") {
            seen_possibility = true;
            assert_ne!(
                span.before, span.after,
                "возможность обязана давать before != after: {span:?}"
            );
        }
    }
    assert!(
        seen_possibility,
        "ни одна пара не дала спан «возможность» — проверить фикстуры теста"
    );
}

/// Разметка и выделение: пропавший заголовок — потеря (`lost`, формат
/// «разметка:ВИД до→после»), снятое выделение — отдельное поле
/// `emphasis_lost` (только предупреждение). Измерено: «# Заголовок\nТекст
/// статьи.» → «Текст статьи.» даёт `lost == ["разметка:заголовок 1→0"]`;
/// «Это **важно** для всех.» → «Это важно для всех.» даёт
/// `emphasis_lost == ["выделение:жирный 1→0"]`.
#[test]
fn lost_heading_and_lost_emphasis_are_reported_separately() {
    let heading = diff_facts("# Заголовок\nТекст статьи.", "Текст статьи.");
    assert_eq!(heading.lost, vec!["разметка:заголовок 1→0".to_string()]);
    assert!(heading.emphasis_lost.is_empty());

    let bold = diff_facts("Это **важно** для всех.", "Это важно для всех.");
    assert!(bold.lost.is_empty());
    assert_eq!(bold.emphasis_lost, vec!["выделение:жирный 1→0".to_string()]);
}

/// `facts_verdict`: ветка по умолчанию (ничего не изменилось) и ветка
/// появившихся элементов — дословные подстроки Python-формулировок.
/// Измерено: verdict на идентичном тексте начинается с «Совпало извлечённых
/// элементов: 3»; на паре с новым числом — с «появились элементы, которых
/// нет в исходнике: 1».
#[test]
fn facts_verdict_matches_python_wording() {
    let text = "Стэнфорд объявил рост на 15% в четверг.";
    let same = facts_verdict(&diff_facts(text, text));
    assert!(
        same.starts_with("Совпало извлечённых элементов: 3;"),
        "{same:?}"
    );

    let with_added = facts_verdict(&diff_facts(
        "Встреча пройдёт в четверг.",
        "Встреча пройдёт в четверг, начнётся в 15:00.",
    ));
    assert!(
        with_added.starts_with("⚠ появились элементы, которых нет в исходнике: 1."),
        "{with_added:?}"
    );
}

/// Критическое место 2 задачи: усечение на ОДНОМ из шести источников
/// обязано дойти до `FactsDiff::truncated`, а не потеряться на стыке.
/// Реиспользует измеренный в задаче 5 триггер `HEDGE_RE`
/// (`extract_facts`, ~10 000 повторов «слово от слово ») — здесь он стоит в
/// «до», «после» короткий и чистый, так что единственный источник сигнала —
/// именно `extract_facts(before).truncated`, сложенный `|=` внутри
/// `diff_facts`.
#[test]
fn truncation_on_extract_facts_reaches_facts_diff() {
    let mut before = String::from("Стэнфорд объявил: ");
    for _ in 0..10_000 {
        before.push_str("слово от слово ");
    }
    let after = "Стэнфорд объявил рост.";

    let d = diff_facts(&before, after);

    assert!(
        d.truncated,
        "усечение HEDGE_RE на стороне before обязано дойти до FactsDiff::truncated"
    );
}
