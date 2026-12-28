//! TDD для `facts::extract_facts`/`numeric_facts`/`markup_counts` (задача 5
//! этапа 2). Ожидаемые значения измерены прогоном настоящего
//! `skills/humanizer-ru/scripts/humanizer_metrics/facts.py` на тех же
//! текстах (не придуманы), см. `task-5-report.md`.

#![cfg(feature = "morphology")]

use humanizer_core::facts::{extract_facts, quotes};

fn hard(text: &str) -> Vec<String> {
    let mut v: Vec<String> = extract_facts(text).facts.hard.into_iter().collect();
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
    let scan = extract_facts(text);
    let mut soft: Vec<String> = scan.facts.soft.into_iter().collect();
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
        scan.facts.hard.is_empty(),
        "мягкие количества не должны попасть в hard: {:?}",
        scan.facts.hard
    );
}

/// `markup_counts` на длинном тексте с множеством оград кода (много
/// коротких пар плюс одна длинная ~1 МБ пара с «почти-оградами» внутри —
/// линии ровно с 1-2 обратными апострофами, FENCE_RE требует {3,}) — верный
/// счёт в разумное время. `FENCE_RE` без lookaround (см. doc-комментарий
/// `facts.rs`): `Err`/усечение здесь структурно не достижимы вовсе, это НЕ
/// тест на Review Focus 5 (предел возвратов) — см.
/// `hedge_re_backtrack_limit_is_signaled_not_swallowed` ниже для паттерна,
/// который действительно может упереться в предел.
#[test]
fn markup_counts_handles_many_fences_correctly_and_quickly() {
    let mut text = String::new();
    for i in 0..4000 {
        text.push_str(&format!(
            "```\nfn f{i}() {{}}\n```\n# Заголовок {i}\n- пункт {i}\n"
        ));
    }
    text.push_str("```\n");
    for i in 0..20_000 {
        text.push_str(&format!(
            "`` строка {i} не закрывает ограду\n# не заголовок {i}\n"
        ));
    }
    text.push_str("```\n");

    let start = std::time::Instant::now();
    let scan = humanizer_core::facts::markup_counts(&text);
    let elapsed = start.elapsed();

    assert!(
        !scan.truncated,
        "FENCE_RE/STRUCTURE_RE/EMPHASIS_RE[жирный] не несут лукэраунд — усечение здесь не ожидается"
    );
    assert!(
        elapsed.as_secs() < 10,
        "markup_counts должна укладываться в разумное время, заняла {elapsed:?}"
    );
    assert_eq!(scan.structure["заголовок"], 4000);
    assert_eq!(scan.structure["пункт списка"], 4000);
    assert_eq!(scan.emphasis["жирный"], 0);
    assert_eq!(scan.emphasis["курсив"], 0);
}

/// Review Focus 5 плана этапа: предел возвратов. Ревью задачи 5 установило,
/// что единственный паттерн, который реально нужно нагружать — один из
/// пяти с lookaround (`NUMBER_RE`, `UNIT_RE`, `HEDGE_RE`, `TIME_PATTERN`,
/// `EMPHASIS_RE["курсив"]`), не `FENCE_RE` (у него lookaround нет, см.
/// doc-комментарий `facts.rs`). Измерено отдельно (временный пробник, не в
/// поставке): `HEDGE_RE` на тексте из ~10 000 повторов «слово от слово »
/// (~270 КБ) уже упирается в настоящий `MAX_BACKTRACKS = 1_000_000` —
/// дешевле всего нагрузить из пяти (у `NUMBER_RE` порог нашёлся только
/// между 688 КБ и 1.49 МБ на похожей конструкции).
///
/// Текст построен так, что имя «Стэнфорд» стоит ДО патологического хвоста:
/// усечение `HEDGE_RE` не должно тихо утащить за собой остальные факты —
/// `TOKEN_RE`-проход (и, значит, детекция имён) независим от того, куда
/// дошёл `HEDGE_RE`.
#[test]
fn hedge_re_backtrack_limit_is_signaled_not_swallowed() {
    let mut text = String::from("Стэнфорд объявил: ");
    for _ in 0..10_000 {
        text.push_str("слово от слово ");
    }

    let scan = extract_facts(&text);

    assert!(
        scan.truncated,
        "ожидался поднятый флаг усечения: HEDGE_RE на этом входе обязан упереться в MAX_BACKTRACKS"
    );
    assert!(
        scan.facts.hard.contains("имя:стэнфорд"),
        "усечение HEDGE_RE не должно молча терять факты, найденные независимым проходом: {:?}",
        scan.facts.hard
    );
}

/// Цитата от трёх слов опознаётся (`quotes`, `facts.py:_quotes`), а слово
/// сразу после открывающей кавычки опознаётся как начало предложения
/// (`SENTENCE_BOUNDARY_RE`, ручной перенос — см. doc-комментарий `facts.rs`):
/// известное словарю нарицательное «Жизнь» сразу после «: «» не становится
/// именем. Измерено на тексте «Он сказал: «Жизнь непроста». Иванов
/// согласился.».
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

/// `CLAIM_PHRASE_RE` (ревью задачи 5 этапа 2: теперь экспортируется
/// генератором, как и `CODE_RE`/`QUOTE_MIN_WORDS`) — фразовые кванторы «до
/// сих пор»/«в мире»/«в России», отдельно от словарных `CLAIM_WORDS».
/// Измерено на тексте «Стэнфорд сделал первый в мире сервис.».
#[test]
fn claim_phrase_is_collected_separately_from_claim_words() {
    let text = "Стэнфорд сделал первый в мире сервис.";
    let scan = extract_facts(text);
    let mut claims: Vec<String> = scan.facts.claims.into_iter().collect();
    claims.sort();
    assert_eq!(
        claims,
        vec![
            "утверждение:в мире".to_string(),
            "утверждение:первый".to_string(),
        ]
    );
}
