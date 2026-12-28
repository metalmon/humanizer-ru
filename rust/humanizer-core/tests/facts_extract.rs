//! TDD для `facts::extract_facts`/`numeric_facts`/`markup_counts` (задача 5
//! этапа 2). Ожидаемые значения измерены прогоном настоящего
//! `skills/humanizer-ru/scripts/humanizer_metrics/facts.py` на тех же
//! текстах (не придуманы), см. `task-5-report.md`.

#![cfg(feature = "morphology")]

use humanizer_core::facts::{extract_facts, quotes};

fn hard(text: &str) -> Vec<String> {
    let mut v: Vec<String> = extract_facts(text).hard.into_iter().collect();
    v.sort();
    v
}

/// Классы фактов из доккомментария `facts.py`: число (знак, десятичный
/// разделитель), величина (диапазон+единица длительности), число словами,
/// месяц, ссылка, код, имя. Измерено: `PYTHONIOENCODING=utf-8 python -c
/// "...facts.extract_facts(...)..."` на этом же тексте (см. отчёт задачи 5).
#[test]
fn number_keeps_sign_separator_and_range() {
    let text = "Прирост -12.5%, диапазон 10-20 часов, сорок клиентов, \
                дата 5 июня. Ссылка example.com. Код `GPT-4`. Стэнфорд сделал \
                первый сервис.";
    let facts = hard(text);
    assert_eq!(
        facts,
        vec![
            "величина:-12.5 %".to_string(),
            "величина:10-20 ч".to_string(),
            "имя:стэнфорд".to_string(),
            "код:GPT-4".to_string(),
            "месяц:июн".to_string(),
            "ссылка:example.com".to_string(),
            "число словами:сорок".to_string(),
            "число:-12.5".to_string(),
            "число:10-20".to_string(),
            "число:5".to_string(),
        ]
    );
}

/// Имя в начале предложения опознаётся по тегам pymorphy/`rs-morphy4` и по
/// словарю (`is_known`), а не по одной заглавной букве: «Жизнь» в начале
/// предложения — известное словарю нарицательное, не имя; «Стэнфорд» в
/// начале предложения — не опознано словарём (или несёт тег имени), поэтому
/// имя. Измерено на тексте «Жизнь прекрасна. Стэнфорд открыл лабораторию.».
#[test]
fn capitalized_common_noun_is_not_a_name() {
    let text = "Жизнь прекрасна. Стэнфорд открыл лабораторию.";
    assert_eq!(hard(text), vec!["имя:стэнфорд".to_string()]);
}

/// «два», «половина», «вдвое» — мягкие количества: попадают в `soft`, не в
/// `hard`. Измерено на тексте «У нас два варианта: решить половину задач
/// или ускориться вдвое.».
#[test]
fn soft_quantity_is_collected_but_not_hard() {
    let text = "У нас два варианта: решить половину задач или ускориться вдвое.";
    let f = extract_facts(text);
    let mut soft: Vec<String> = f.soft.into_iter().collect();
    soft.sort();
    assert_eq!(
        soft,
        vec![
            "вдвое".to_string(),
            "два".to_string(),
            "половина".to_string()
        ]
    );
    assert!(
        f.hard.is_empty(),
        "мягкие количества не должны попасть в hard: {:?}",
        f.hard
    );
}

/// Review Focus 5 плана этапа: длинная пара и предел возвратов на паттерне
/// с DOTALL (ограды кода, `FENCE_RE`). Объявленный предел — обязан дать
/// либо верный быстрый ответ (что и происходит: `FENCE_RE` без lookaround,
/// `fancy-regex` делегирует его линейному движку, у которого предела
/// возвратов как категории не существует — измерено отдельно, см.
/// doc-комментарий `facts.rs`), либо громкую ошибку — но НИКОГДА тихо
/// неверный счёт. Текст: 4000 оград кода (много коротких пар) плюс одна
/// длинная пара на ~80 КБ "почти-ограды" внутри (линии ровно с одним или
/// двумя обратными апострофами — не закрывают ограду, FENCE_RE требует
/// {3,}).
#[test]
fn long_text_with_many_fences_finishes_loudly_or_in_time() {
    let mut text = String::new();
    for i in 0..4000 {
        text.push_str(&format!(
            "```\nfn f{i}() {{}}\n```\n# Заголовок {i}\n- пункт {i}\n"
        ));
    }
    // Одна длинная пара: открыли один раз, долго не закрывали — ограда
    // содержит много строк, ПОЧТИ похожих на закрывающую (1-2 апострофа),
    // настоящая структура/выделение внутри должны быть вырезаны вместе с
    // оградой.
    text.push_str("```\n");
    for i in 0..20_000 {
        text.push_str(&format!(
            "`` строка {i} не закрывает ограду\n# не заголовок {i}\n"
        ));
    }
    text.push_str("```\n");

    let start = std::time::Instant::now();
    let (structure, emphasis) = humanizer_core::facts::markup_counts(&text);
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs() < 10,
        "markup_counts должна укладываться в разумное время, заняла {elapsed:?}"
    );
    // Заголовки/пункты списков ВНЕ оград: 4000 "# Заголовок" + 4000 "- пункт".
    // Внутри обеих оград (коротких и длинной) ничего считаться не должно.
    assert_eq!(structure["заголовок"], 4000);
    assert_eq!(structure["пункт списка"], 4000);
    assert_eq!(emphasis["жирный"], 0);
    assert_eq!(emphasis["курсив"], 0);
}

/// Цитата от трёх слов опознаётся (`quotes`, `facts.py:_quotes`), а слово
/// сразу после открывающей кавычки опознаётся как начало предложения
/// (`SENTENCE_BOUNDARY_RE`, ручной перенос — см. doc-комментарий `facts.rs`,
/// находка 2): известное словарю нарицательное «Жизнь» сразу после «: «»
/// не становится именем. Измерено на тексте «Он сказал: «Жизнь непроста».
/// Иванов согласился.».
#[test]
fn quote_opens_a_sentence_and_is_itself_collected() {
    let text = "Он сказал: «Жизнь непроста». Иванов согласился.";
    assert_eq!(hard(text), vec!["имя:иванов".to_string()]);
    assert!(
        quotes(text).is_empty(),
        "двухсловная цитата короче порога в 3 слова"
    );

    let quoted_text = "Директор сказал так: \"Стэнфорд открыл лабораторию\" и ушёл.";
    assert_eq!(hard(quoted_text), vec!["имя:стэнфорд".to_string()]);
    let mut qs: Vec<String> = quotes(quoted_text).into_iter().collect();
    qs.sort();
    assert_eq!(qs, vec!["стэнфорд открыл лабораторию".to_string()]);
}
