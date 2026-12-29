//! Факт-замок: что из фактов исходника дожило до результата.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/facts.py`: извлечение
//! из ОДНОГО текста (`extract_facts`, `numeric_facts`, `markup_counts`,
//! `_quotes`, задача 5 этапа 2) и сравнение двух извлечений (`diff_facts`,
//! `number_swaps`, `visible_losses`, `facts_verdict`, `FactsDiff`, задача 6
//! этапа 2). Второй эталон — `docs/facts.js`; при расхождении выигрывает
//! Python (см. doc-комментарий модуля в `facts.py`).
//!
//! Классы фактов (дословно из доккомментария `facts.py`):
//! - число: значение с сохранением знака, десятичного разделителя, диапазона
//!   и даты;
//! - величина: число вместе с распознанной единицей (проценты, рубли,
//!   масштабы, длительность);
//! - число словами: крупные числительные («сорок», «тысяча»);
//! - месяц: названия месяцев как замена дате;
//! - ссылка: URL и адреса вида domain.tld/path;
//! - код: содержимое инлайн-кода в бэктиках;
//! - имя: слово с заглавной не в начале предложения, а в начале — по тегам
//!   pymorphy3/`rs-morphy4` (`Name`/`Surn`/`Geox`/`Orgn`/`Patr`, см.
//!   `crate::structure::PROPER_TAGS`) и незнакомые словарю слова, плюс
//!   любая латиница с заглавной.
//!
//! Мелкие количества («два», «половина», «вдвое») — мягкие факты: считаются
//! в [`Facts::soft`], но не валят проверку (идиоматичны в русском). Кванторы
//! утверждения («первый», «впервые», плюс фразы «до сих пор»/«в мире»/«в
//! России» из `CLAIM_PHRASE_RE`) — в [`Facts::claims`]. Оговорки («обычно»,
//! «от 5000») — в [`Facts::hedges`]. СРАВНЕНИЕ этих трёх полей между двумя
//! извлечениями — [`diff_facts`] (задача 6 этапа 2, ниже).
//!
//! # Непортированное место — находка, не подстановка
//!
//! Паттерн начала предложения внутри `facts.py:_sentence_starts`
//! (`r"[.!?…:;—–][*_]*\s+[*_«\"„“(]*|[«\"„“(]|\n"`) у Python НЕТ имени: он
//! анонимный литерал внутри тела функции, а не атрибут модуля
//! (`facts.СТОЛБЕЦ`), поэтому `scripts/export_web_rules.py` структурно не
//! может его подхватить тем же механизмом, что и остальные — ему нечего
//! печатать по имени. Та же ситуация, что у `crate::structure::PROPER_TAGS`/
//! `STOPWORDS` (`structure.rs:87-97`): не калиброванное значение, а кусок
//! грамматики разбора, который генератор не видит. Перенесён сюда вручную
//! тем же способом и с той же пометкой, что и они — см. `SENTENCE_BOUNDARY_RE`.
//!
//! (Ревью задачи 5 этапа 2, Important: `CLAIM_PHRASE_RE`, `CODE_RE` и
//! `QUOTE_MIN_WORDS` ранее тоже считались находками, но это было
//! непоследовательно применённым правилом — все три суть ИМЕНОВАННЫЕ
//! константы модуля `facts.py`, структурных препятствий к экспорту не было
//! ни у одной. Все три теперь в `scripts/export_web_rules.py`/`rules.rs`,
//! как и остальные 21 имя факт-замка.)
//!
//! # Байтовые позиции и две внутренние проекции текста
//!
//! Наружу (поле [`Facts::durations`]) смотрят байтовые смещения ТОГО ЖЕ
//! `text`, что получил [`extract_facts`] — как и везде в крейте. Внутри
//! функция считает по `body`: `text` с кодом (`CODE_RE`) и ссылками
//! (`URL_RE`) заглушенными символом `crate::markdown::GAP` посимвольно (та
//! же идея, что `mask_foreign`, — число СИМВОЛОВ сохраняется, число байт —
//! нет, `GAP` занимает 2 байта в UTF-8). Сопоставления [`numeric_facts`]
//! возвращает в координатах `body`; [`extract_facts`] переводит их позиции в
//! координаты `text` через ту же таблицу символ→байт
//! (`crate::markdown::char_byte_offsets`), какой для той же задачи
//! пользуются `markers.rs`/`readiness.rs`/`lib.rs` (другая пара строк, тот
//! же инвариант «число символов сохраняется», третьей копии таблицы не
//! заводится). Отдельно — `mask_foreign(body)` (вторая, не связанная с
//! `body` проекция) подаётся на вход только `HEDGE_RE`, как в Python
//! (`facts.py:261`); у совпадений `HEDGE_RE` наружу идёт текст, а не позиция,
//! поэтому вторая таблица не нужна.
//!
//! `numeric_facts` сама по себе работает в координатах СВОЕГО аргумента
//! `text` — перевод координат делает только [`extract_facts`], вызывающая
//! её на собственном `body`.
//!
//! # Предел возвратов: четвёртый `*Scan` в проекте
//!
//! Все регексы собраны через `RegexBuilder` с общим `crate::markers::MAX_BACKTRACKS`
//! (как и везде в крейте). Разбор по паттернам (вручную, по тексту каждого —
//! тот же метод, что в `context_review.rs`):
//!
//! - без lookaround/обратных ссылок (`CODE_RE`, `MONTH_RE`, `URL_RE`,
//!   `CLAIM_PHRASE_RE`, `QUOTE_RE`, все 4 `STRUCTURE_RE`,
//!   `EMPHASIS_RE["жирный"]`, `FENCE_RE`, `LINE_LEAD_RE`, `TOKEN_RE`,
//!   `SENTENCE_BOUNDARY_RE`) — `fancy-regex` делегирует их линейному движку
//!   `regex`, у которого `Err` при поиске не бывает вовсе; утверждается
//!   `.expect(LINEAR_ENGINE_ONLY)`, как в `structure.rs`/`context_review.rs`.
//!   Измерено отдельно для `FENCE_RE` (Review Focus 5 плана: длинная пара,
//!   `DOTALL`) — `Err` на нём НЕ достижим ни на одной паре (даже при
//!   `backtrack_limit = 1`, текст ~2 МБ, единственная незакрытая пара) —
//!   паттерн без lookaround, у `regex`, которому его делегирует
//!   `fancy-regex`, предела возвратов как категории вообще нет;
//! - с lookaround (`NUMBER_RE` — лукбихайнд; `UNIT_RE`/`TIME_PATTERN` —
//!   лукахед; `HEDGE_RE`, `EMPHASIS_RE["курсив"]` — оба) — `Err`
//!   ДОСТИЖИМ на реалистично малом входе: измерено, что уже ~135 КБ текста
//!   («слово от слово » тысячи раз) упирает `HEDGE_RE` в настоящий
//!   `MAX_BACKTRACKS = 1_000_000` (не только в патологике — ни один из этих
//!   паттернов не предполагает структурной гарантии линейности в духе
//!   `context_review::price`, у которого длина входа ограничена отдельно,
//!   до 400 кодовых точек). Все три публичные точки входа этого модуля
//!   могут дойти до такого паттерна на тексте хоста.
//!
//! Поэтому у `FactsScan`/`NumericFactsScan`/`MarkupCountsScan` есть поле
//! `truncated: bool` — ЧЕТВЁРТЫЙ случай одной и той же формы в проекте,
//! после `markers::MarkerScan`, `readiness::ReadinessScan` и
//! `review::ReviewScan`: именованная структура вместо кортежа (`.1` на
//! стыке с будущим потребителем — источник молчаливо забытых флагов, как
//! и у трёх предшественников), `Err` на лукэраунд-паттерне не паникует и не
//! теряет уже найденное — поиск останавливается на нём, `truncated`
//! поднимается в `true`.
//!
//! Первый уровень свода — [`diff_facts`] (задача 6, ниже): [`FactsDiff::truncated`]
//! складывает ОДНИМ `|=` ШЕСТЬ флагов, пришедших снизу — [`extract_facts`]
//! на `before`/`after` (2 — каждый уже несёт в себе `NumericFactsScan`),
//! [`markup_counts`] на `before`/`after` (2), `review::review_spans` (1) и
//! внутренний `number_swaps_scan` (1 — сама фолдит `PART_RE` и
//! [`numeric_facts`] по частям текста). Вызывающий ЭТОГО модуля (в конце
//! концов — задача 8/9, тот же общий свод, что и у
//! `MarkerScan`/`ReadinessScan`) обязан прокинуть `FactsDiff::truncated`
//! дальше, а не читать только `lost`/`added`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use fancy_regex::{Captures, Match, Regex, RegexInput};

use crate::lang::ru::rules::{
    ALIASES, CLAIM_PHRASE_RE, CLAIM_WORDS, CODE_RE, DAY_KIND, EMPHASIS_RE, FENCE_RE, HARD_NUMERALS,
    HEDGE_RE, LINE_LEAD_RE, MONTH_RE, NUMBER_RE, PART_RE, PROBABILITY, QUOTE_MIN_WORDS, QUOTE_RE,
    SOFT_QUANTITIES, STRUCTURE_RE, TIME_PATTERN, TIME_UNITS, TOKEN_RE, UNIT_LEMMAS, UNIT_RE,
    URL_RE,
};
use crate::markdown::{char_byte_offsets, mask_foreign, GAP};
use crate::markers::{Span, MAX_BACKTRACKS};
use crate::morphology::{first_parse_grammemes, is_known, normal_form, pos};
use crate::review::{describe_review, review_spans, ReviewSpan};
use crate::structure::PROPER_TAGS;

/// Паника для паттернов без lookaround/обратных ссылок — `Err` здесь
/// нарушенный инвариант МОДУЛЯ `facts`, а не усечение по входу хоста (см.
/// doc-комментарий модуля, раздел про предел возвратов). Отдельная константа
/// на модуль, а не переиспользование `markers::LINEAR_ENGINE_ONLY` — тем же
/// способом, каким `context_review.rs` завела свою копию: сообщение паники
/// обязано называть МОДУЛЬ, где паттерн реально нарушил инвариант.
const LINEAR_ENGINE_ONLY: &str = "паттерн обязан быть без lookaround/обратных ссылок: ошибка \
     поиска здесь — нарушенный инвариант модуля facts, а не усечение \
     (markers::MAX_BACKTRACKS не исчерпан)";

/// Начало предложения — анонимный литерал `facts.py:_sentence_starts`. Не
/// переносится из `rules.rs`: там его нет и не может быть (см. doc-комментарий
/// модуля) — перенесён вручную тем же способом, что
/// `crate::structure::PROPER_TAGS`/`STOPWORDS`.
const SENTENCE_BOUNDARY_RE: &str = r#"[.!?…:;—–][*_]*\s+[*_«"„“(]*|[«"„“(]|\n"#;

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2) или вручную
    // перенесённого литерала этого модуля (см. doc-комментарий) — ошибка
    // компиляции здесь баг генератора/модуля, а не вход хоста, поэтому
    // паника на старте процесса уместна (как в markers.rs/readiness.rs).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн facts.rs не скомпилировался: {pattern:?}: {e}"))
}

fn compile_pair(table: &'static [(&'static str, &'static str)]) -> Vec<(&'static str, Regex)> {
    table
        .iter()
        .map(|&(label, pattern)| (label, compile(&format!("(?i)^(?:{pattern})$"))))
        .collect()
}

static CODE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(CODE_RE));
static MONTH_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(MONTH_RE));
static URL_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(URL_RE));
static CLAIM_PHRASE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(CLAIM_PHRASE_RE));
static HEDGE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(HEDGE_RE));
static NUMBER_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(NUMBER_RE));
static UNIT_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(UNIT_RE));
static TIME_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(TIME_PATTERN));
static QUOTE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(QUOTE_RE));
static FENCE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(FENCE_RE));
static LINE_LEAD_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(LINE_LEAD_RE));
static TOKEN_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(TOKEN_RE));
static SENTENCE_BOUNDARY_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(SENTENCE_BOUNDARY_RE));
static PART_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(PART_RE));
/// `facts.py: PROBABILITY_HEDGE = re.compile("оговорка:" + PROBABILITY)` — без
/// `re.IGNORECASE` (строки `оговорка:…` уже в нижнем регистре, см.
/// [`is_probability_hedge`]). Якоря `^…$` добавлены при компиляции для
/// `fullmatch`-семантики — тем же приёмом, что [`compile_pair`].
static PROBABILITY_HEDGE_REGEX: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!("^оговорка:{PROBABILITY}$")));
static STRUCTURE_REGEXES: LazyLock<Vec<(&'static str, Regex)>> =
    LazyLock::new(|| STRUCTURE_RE.iter().map(|&(k, p)| (k, compile(p))).collect());
static EMPHASIS_REGEXES: LazyLock<Vec<(&'static str, Regex)>> =
    LazyLock::new(|| EMPHASIS_RE.iter().map(|&(k, p)| (k, compile(p))).collect());
/// Именованные варианты `TIME_UNITS`/`DAY_KIND` — для восстановления метки
/// (`"дн"`/`"ч"`/`"мин"`, `"раб"`/`"кал"`) по уже найденному тексту группы
/// `TIME_RE`, как `next(label for label, rx in …items() if re.fullmatch(rx, …))`
/// в Python. `^(?:…)$` добавлен при компиляции — сами фрагменты в `rules.rs`
/// не заякорены, это деталь ИСПОЛЬЗОВАНИЯ здесь, а не паттерна.
static TIME_UNIT_REGEXES: LazyLock<Vec<(&'static str, Regex)>> =
    LazyLock::new(|| compile_pair(TIME_UNITS));
static DAY_KIND_REGEXES: LazyLock<Vec<(&'static str, Regex)>> =
    LazyLock::new(|| compile_pair(DAY_KIND));

/// Факты одного текста — `facts.py:Facts`. Поля `claims`/`hedges` существуют
/// здесь по интерфейсу задачи; их сравнение между двумя извлечениями —
/// задача 6, не эта.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Facts {
    /// "число:13", "имя:стэнфорд", "ссылка:…", "код:…", "месяц:…", "число словами:…".
    pub hard: HashSet<String>,
    /// "два", "половина" — нормальная форма, без префикса.
    pub soft: HashSet<String>,
    /// Все слова текста в нормальной форме (для алиасов задачи 6).
    pub words: HashSet<String>,
    /// "утверждение:первый" (`CLAIM_WORDS`) и "утверждение:до сих пор"
    /// (`CLAIM_PHRASE_RE`).
    pub claims: HashSet<String>,
    /// "оговорка:обычно", "оговорка:от".
    pub hedges: HashSet<String>,
    /// Ключ "величина:…" → байтовый диапазон в ТОМ ЖЕ `text`, что получил
    /// [`extract_facts`] (не в `body`, см. doc-комментарий модуля).
    pub durations: HashMap<String, (usize, usize)>,
}

/// Результат [`extract_facts`] — по образцу `markers::MarkerScan`/
/// `readiness::ReadinessScan`/`review::ReviewScan` (см. doc-комментарий
/// модуля, «Предел возвратов»): `truncated` — хотя бы один из лукэраунд-
/// паттернов (`HEDGE_RE`, `NUMBER_RE`, `UNIT_RE`, `TIME_PATTERN`) упёрся в
/// `MAX_BACKTRACKS` и не досмотрел `body`/`masked` до конца — тогда
/// соответствующие множества/`durations` могут быть НЕДОСЧИТАНЫ
/// относительно Python.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct FactsScan {
    pub facts: Facts,
    pub truncated: bool,
}

/// Результат [`numeric_facts`] — та же форма, что [`FactsScan`]. Возвращает
/// ОБЕ карты значением (не выходной параметр в стиле C, как было раньше
/// одно ревью назад): единственный вызывающий внутри крейта — [`extract_facts`],
/// которая всё равно читает оба поля, а внешнему вызывающему заводить
/// пустую карту заранее ради одной мутации незачем.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct NumericFactsScan {
    pub facts: HashMap<String, String>,
    /// Ключ "величина:…" → байтовый диапазон в ЭТОМ `text` (аргумент
    /// [`numeric_facts`], не какая-то внешняя проекция).
    pub durations: HashMap<String, (usize, usize)>,
    pub truncated: bool,
}

/// Результат [`markup_counts`] — та же форма, что [`FactsScan`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MarkupCountsScan {
    pub structure: HashMap<String, usize>,
    pub emphasis: HashMap<String, usize>,
    pub truncated: bool,
}

/// Непересекающиеся совпадения `regex` в `text`, в порядке возрастания
/// позиции — `re.finditer` для паттернов, структурно не способных дать
/// `Err` (см. doc-комментарий модуля). Паникует на `Err` с указанием на
/// нарушенный инвариант, а не глотает его.
fn find_all_linear<'t>(regex: &Regex, text: &'t str) -> Vec<Match<'t>> {
    regex
        .find_iter(text)
        .map(|m| m.expect(LINEAR_ENGINE_ONLY))
        .collect()
}

/// То же самое через `captures_iter` — когда нужны ГРУППЫ совпадения
/// (`CODE_RE`, `MONTH_RE`), не только его границы.
fn captures_all_linear<'t>(regex: &Regex, text: &'t str) -> Vec<Captures<'t, str>> {
    regex
        .captures_iter(text)
        .map(|c| c.expect(LINEAR_ENGINE_ONLY))
        .collect()
}

/// То же самое, но для паттернов, у которых `Err` структурно ДОСТИЖИМ
/// (лукэраунд, см. doc-комментарий модуля): на `Err` поиск останавливается
/// на уже найденном, вторым элементом — честный флаг усечения (как
/// `markers::find_all`/`review.rs::occurrences`), а не проглоченная ошибка
/// и не паника.
fn find_all_fallible<'t>(regex: &Regex, text: &'t str) -> (Vec<Match<'t>>, bool) {
    let mut spans = Vec::new();
    for m in regex.find_iter(text) {
        match m {
            Ok(m) => spans.push(m),
            Err(_) => return (spans, true),
        }
    }
    (spans, false)
}

/// Якорное совпадение `regex` РОВНО в позиции `pos` байта `text` — как
/// `Pattern.match(text, pos)` в Python (не `search`: без сканирования
/// вперёд). Полный `text` остаётся видим лукэраунду (в отличие от среза
/// `&text[pos..]`, который обнулил бы контекст слева). Вторым элементом —
/// тот же честный флаг усечения, что у [`find_all_fallible`].
fn match_anchored<'t>(
    regex: &Regex,
    text: &'t str,
    pos: usize,
) -> (Option<Captures<'t, str>>, bool) {
    let input = RegexInput::new(text).from_pos(pos).anchored(true);
    match regex.captures_input(input) {
        Ok(caps) => (caps, false),
        Err(_) => (None, true),
    }
}

/// Полная метка (`&'static str`) среди `table` по уже найденному тексту
/// группы — порт Python-идиомы `next(label for label, rx in table.items()
/// if re.fullmatch(rx, text, re.I))`. Паникует, если ни одна метка не
/// подошла: `table` и регекс, из которого взят `text`, обязаны быть
/// синхронизированы (`TIME_RE` в `rules.rs` собран из тех же фрагментов,
/// что и `TIME_UNITS`/`DAY_KIND`) — расхождение здесь баг генератора, а не
/// вход хоста.
fn label_for(table: &[(&'static str, Regex)], text: &str) -> &'static str {
    table
        .iter()
        .find(|(_, re)| re.is_match(text).expect(LINEAR_ENGINE_ONLY))
        .map(|&(label, _)| label)
        .unwrap_or_else(|| {
            panic!("нет метки для {text:?}: TIME_RE рассинхронизирован с TIME_UNITS/DAY_KIND")
        })
}

/// Заменяет каждый `(start, end)` в `text` на [`GAP`], повторённый по числу
/// СИМВОЛОВ исходного фрагмента — как Python `"·" * len(m.group())`. Число
/// символов (а не байт) сохраняется, поэтому `text` и результат остаются
/// переводимы друг в друга через `char_byte_offsets` (см. doc-комментарий
/// модуля). `spans` обязаны быть непересекающимися и отсортированными —
/// гарантия `find_iter`, которым они получены.
fn blank(text: &str, spans: &[(usize, usize)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for &(start, end) in spans {
        out.push_str(&text[last..start]);
        for _ in text[start..end].chars() {
            out.push(GAP);
        }
        last = end;
    }
    out.push_str(&text[last..]);
    out
}

/// Вырезает все совпадения `regex` из `text` целиком — `regex.sub("", text)`
/// в Python, когда позиции оставшегося текста дальше не нужны (не склейка
/// байтовых позиций хоста, как у [`blank`]). Общая основа [`strip_fences`] и
/// [`number_anchors`] (там же, где Python зовёт `LINE_LEAD_RE.sub("", text)`).
fn remove_matches(regex: &Regex, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in find_all_linear(regex, text) {
        out.push_str(&text[last..m.start()]);
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// Убирает ограды кода целиком (как `FENCE_RE.sub("", text)` в Python) —
/// позиции внутри оставшегося текста НЕ сохраняются (ограды просто вырезаны,
/// не заглушены), как и в Python: `markup_counts`/`_quotes` считают только
/// количества/содержимое, позициям хоста не нужны.
fn strip_fences(text: &str) -> String {
    remove_matches(&FENCE_REGEX, text)
}

/// Заменяет каждое совпадение `regex` в `text` ровно одним пробелом —
/// `regex.sub(" ", text)` в Python. Длина не сохраняется (в отличие от
/// [`blank`], которая заглушает посимвольно ради байтовых позиций
/// [`extract_facts`]): единственный вызывающий, [`number_anchors`], делит
/// результат на части и ищет в них слова/числа, а не байтовые смещения
/// хоста.
fn replace_with_space(regex: &Regex, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in find_all_linear(regex, text) {
        out.push_str(&text[last..m.start()]);
        out.push(' ');
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// `re.split(PART_RE, text)` без групп — части МЕЖДУ совпадениями, как
/// `facts.py:_number_anchors`. `PART_RE` несёт лукэраунд (`(?!\d)`,
/// `(?=\s|$)`, см. doc-комментарий модуля, «Предел возвратов»): на `Err`
/// деление честно останавливается на уже найденном (последним куском идёт
/// весь непросмотренный хвост текста — та же идея, что в Python `re.split`
/// отдал бы, не дойдя до конца), вторым элементом — флаг усечения, как у
/// [`find_all_fallible`].
fn split_fallible<'t>(regex: &Regex, text: &'t str) -> (Vec<&'t str>, bool) {
    let mut parts = Vec::new();
    let mut last = 0;
    for found in regex.find_iter(text) {
        match found {
            Ok(m) => {
                parts.push(&text[last..m.start()]);
                last = m.end();
            }
            Err(_) => {
                parts.push(&text[last..]);
                return (parts, true);
            }
        }
    }
    parts.push(&text[last..]);
    (parts, false)
}

/// Нормализованный URL — `facts.py`: `re.sub(r"^https?://(?:www\.)?", "",
/// m.group(0).rstrip(".,;:").lower()).rstrip("/")`. Без регекса: сама
/// подстановка — фиксированные ASCII-префиксы/суффиксы, а не калибровка.
fn normalize_url(raw: &str) -> String {
    let mut s = raw.to_lowercase();
    while s.ends_with(['.', ',', ';', ':']) {
        s.pop();
    }
    for prefix in ["https://www.", "http://www.", "https://", "http://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    while s.ends_with('/') {
        s.pop();
    }
    s
}

/// Числовое значение после нормализации разделителей — `facts.py`:
/// пробелы-разделители тысяч убраны, `,` → `.`, `−` → `-`, ведущий `+`
/// снят; чистое целое приводится к канонической форме (без ведущих нулей,
/// "-0" → "0") строковой арифметикой, а не `i64`/`i128`: `NUMBER_RE` не
/// ограничивает длину цифровой строки сверху, и вход хоста не должен падать
/// на переполнении там, где Python (`int`, произвольная точность) не упал
/// бы никогда.
///
/// Публична ради `humanizer-gram` (соседний крейт): только видимость
/// меняется, поведение то же самое.
pub fn normalize_number(raw: &str) -> String {
    let mut value: String = raw
        .chars()
        .filter(|&c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
        .collect();
    value = value.replace(',', ".").replace('−', "-");
    let value = value.trim_start_matches('+');
    let neg = value.starts_with('-');
    let digits_only = value.strip_prefix('-').unwrap_or(value);
    if !digits_only.is_empty() && digits_only.chars().all(|c| c.is_ascii_digit()) {
        let trimmed = digits_only.trim_start_matches('0');
        let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
        return if neg && trimmed != "0" {
            format!("-{trimmed}")
        } else {
            trimmed.to_string()
        };
    }
    value.to_string()
}

/// Единица из группы 1 `UNIT_RE`, уже в нижнем регистре — `facts.py`:
/// цепочка `startswith`/`==`, переносится дословно (не калибровка, чистая
/// классификация формы).
fn classify_unit(raw: &str) -> &'static str {
    if raw.starts_with("процентн") {
        "п.п."
    } else if raw == "%" || raw.starts_with("процент") {
        "%"
    } else if raw == "₽" || raw.starts_with("руб") {
        "руб"
    } else if raw.starts_with("млн") || raw.starts_with("миллион") {
        "млн"
    } else if raw.starts_with("млрд") || raw.starts_with("миллиард") {
        "млрд"
    } else {
        "тыс"
    }
}

/// Числа, величины и длительности текста — `facts.py:numeric_facts`.
/// Координаты (`NumericFactsScan::durations`) — байтовые смещения ЭТОГО
/// `text`, как он дан (без скрытой проекции внутри — в отличие от
/// [`extract_facts`], которая вызывает эту функцию уже на своём `body` и
/// переводит координаты сама).
pub fn numeric_facts(text: &str) -> NumericFactsScan {
    let mut result = HashMap::new();
    let mut durations = HashMap::new();
    let mut truncated = false;

    let (numbers, trunc) = find_all_fallible(&NUMBER_REGEX, text);
    truncated |= trunc;
    for number in numbers {
        let raw = number.as_str();
        let value = normalize_number(raw);
        result.insert(format!("число:{value}"), raw.to_string());

        let mut end = number.end();
        let mut units: Vec<&'static str> = Vec::new();
        for _ in 0..2 {
            let (caps, trunc) = match_anchored(&UNIT_REGEX, text, end);
            truncated |= trunc;
            let Some(caps) = caps else {
                break;
            };
            let whole = caps
                .get(0)
                .expect("UNIT_RE: группа 0 — весь матч, всегда есть");
            let raw_unit = caps
                .get(1)
                .expect("UNIT_RE: группа 1 обязательна (не optional в паттерне)")
                .as_str()
                .to_lowercase();
            let unit = classify_unit(&raw_unit);
            units.push(unit);
            end = whole.end();
            if matches!(unit, "%" | "п.п." | "руб") {
                break;
            }
        }

        let duration = if units.is_empty() {
            let (caps, trunc) = match_anchored(&TIME_REGEX, text, end);
            truncated |= trunc;
            caps
        } else {
            None
        };
        if let Some(caps) = &duration {
            let whole = caps
                .get(0)
                .expect("TIME_RE: группа 0 — весь матч, всегда есть");
            if let Some(prefix) = caps.get(1) {
                units.push(label_for(&DAY_KIND_REGEXES, prefix.as_str()));
            }
            let raw_unit = caps
                .get(2)
                .expect("TIME_RE: группа 2 обязательна (не optional)");
            units.push(label_for(&TIME_UNIT_REGEXES, raw_unit.as_str()));
            end = whole.end();
        }

        if !units.is_empty() {
            let key = format!("величина:{value} {}", units.join(" "));
            result.insert(key.clone(), text[number.start()..end].to_string());
            if duration.is_some() {
                durations.insert(key, (number.start(), end));
            }
        }
    }
    NumericFactsScan {
        facts: result,
        durations,
        truncated,
    }
}

/// Количества структуры/выделения — `facts.py:markup_counts`. Только счёт
/// (`usize`), позиции хосту не нужны — как и в Python (`len(r.findall(...))`).
pub fn markup_counts(text: &str) -> MarkupCountsScan {
    let body = strip_fences(text);
    let structure = STRUCTURE_REGEXES
        .iter()
        .map(|(name, re)| ((*name).to_string(), find_all_linear(re, &body).len()))
        .collect();
    // EMPHASIS_RE["курсив"] несёт лукэраунд с обеих сторон (см.
    // doc-комментарий модуля) — единственная запись из шести регексов этой
    // функции, которой нужен fallible-путь; "жирный" без лукэраунда.
    let mut truncated = false;
    let emphasis = EMPHASIS_REGEXES
        .iter()
        .map(|(name, re)| {
            let count = if *name == "курсив" {
                let (matches, trunc) = find_all_fallible(re, &body);
                truncated |= trunc;
                matches.len()
            } else {
                find_all_linear(re, &body).len()
            };
            ((*name).to_string(), count)
        })
        .collect();
    MarkupCountsScan {
        structure,
        emphasis,
        truncated,
    }
}

/// Цитаты вне кода и блоков кода — `facts.py::_quotes`.
///
/// В Python это приватная `_quotes`; здесь `pub` по единственной причине —
/// её зовёт интеграционный тест `tests/facts_extract.rs` (внешний крейт,
/// `pub(crate)` ему недоступен). Других потребителей нет: хосту нужен
/// `Scanner::diff_facts`. Строка стоит здесь, чтобы следующий читатель не
/// решил, что поверхность крейта расширена зря (финальный разбор этапа 2,
/// мелочь 3).
pub fn quotes(text: &str) -> HashSet<String> {
    let without_fences = strip_fences(text);
    // CODE_RE.sub(" ", …) — код заменяется ПРОБЕЛОМ (не вырезается): так
    // кавычки по разные стороны инлайн-кода не склеиваются в одну цитату.
    let mut without_code = String::with_capacity(without_fences.len());
    let mut last = 0;
    for m in find_all_linear(&CODE_REGEX, &without_fences) {
        without_code.push_str(&without_fences[last..m.start()]);
        without_code.push(' ');
        last = m.end();
    }
    without_code.push_str(&without_fences[last..]);

    let mut result = HashSet::new();
    for caps in captures_all_linear(&QUOTE_REGEX, &without_code) {
        let group = (1..=4)
            .find_map(|i| caps.get(i))
            .expect("QUOTE_RE: ровно одна из четырёх групп обязана участвовать в совпадении");
        let quote: String = group
            .as_str()
            .chars()
            .filter(|&c| c != '*' && c != '_')
            .collect::<String>()
            .to_lowercase()
            .replace('ё', "е");
        let quote = quote.split_whitespace().collect::<Vec<_>>().join(" ");
        let quote = quote
            .trim_end_matches(['.', ',', ';', ':', '!', '?', '…'])
            .to_string();
        if quote.split_whitespace().count() >= QUOTE_MIN_WORDS {
            result.insert(quote);
        }
    }
    result
}

/// Нормальная форма слова для сравнения фактов — `facts.py:_norm`. Своя
/// (не прямой вызов `crate::morphology::normal_form`): Python складывает
/// до и после разбора регистр/«ё»/краевые дефисы, которых сам
/// `normal_form` не трогает (он — тонкая обёртка над первым разбором, эта
/// добавочная нормализация специфична для факт-замка).
fn norm(word: &str) -> String {
    let low = word.to_lowercase().replace('ё', "е");
    let trimmed = low.trim_matches('-');
    normal_form(trimmed).replace('ё', "е")
}

/// Позиции (байтовые смещения в `body`), с которых по мнению Python может
/// начинаться предложение — `facts.py:_sentence_starts`. Про перенесённый
/// вручную `SENTENCE_BOUNDARY_RE` см. doc-комментарий модуля.
fn sentence_starts(body: &str) -> HashSet<usize> {
    let mut starts = HashSet::from([0]);
    for m in find_all_linear(&SENTENCE_BOUNDARY_REGEX, body) {
        starts.insert(m.end());
    }
    for m in find_all_linear(&LINE_LEAD_REGEX, body) {
        starts.insert(m.end());
    }
    starts
}

/// Байтовое смещение символа, предшествующего `pos` в `body`; `pos`, если
/// `pos` уже в начале строки. Нужно для допуска в ±1 СИМВОЛ (не байт — у
/// кириллицы это 2 байта), которым `extract_facts` проверяет «начало
/// предложения ± декорация Markdown» (`facts.py`: `{s + d for s in … for d
/// in (-1, 0, 1)}`, множество кодовых точек Python).
fn prev_char_start(body: &str, pos: usize) -> usize {
    body[..pos]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(pos)
}

/// Байтовое смещение конца символа, начинающегося в `pos` (или `pos`, если
/// там конец строки) — вторая половина допуска ±1 символ, см.
/// [`prev_char_start`].
fn next_char_end(body: &str, pos: usize) -> usize {
    body[pos..]
        .chars()
        .next()
        .map(|c| pos + c.len_utf8())
        .unwrap_or(pos)
}

/// Слово с заглавной — имя собственное, а не одна заглавная буква —
/// `facts.py:_is_proper`.
fn is_proper(word: &str, at_start: bool) -> bool {
    if !word.chars().next().is_some_and(char::is_uppercase) {
        return false;
    }
    if word.is_ascii() {
        return true;
    }
    let lower = word.to_lowercase();
    let grammemes = first_parse_grammemes(&lower);
    if PROPER_TAGS.iter().any(|t| grammemes.contains(*t)) {
        return true;
    }
    if !is_known(&lower) {
        return true;
    }
    !at_start
}

/// Факты одного текста — `facts.py:extract_facts`. См. doc-комментарий
/// модуля про непортированное место (начало предложения) и про перевод
/// позиций [`Facts::durations`] из координат `body` в координаты `text`.
pub fn extract_facts(text: &str) -> FactsScan {
    let mut f = Facts::default();
    let mut truncated = false;

    // Код — первым: иначе URL захватит закрывающую кавычку и скроет текст
    // до следующей вставки кода (facts.py:247-250).
    let code_spans: Vec<(usize, usize)> = captures_all_linear(&CODE_REGEX, text)
        .into_iter()
        .map(|caps| {
            let whole = caps
                .get(0)
                .expect("CODE_RE: группа 0 — весь матч, всегда есть");
            let inner = caps.get(1).expect("CODE_RE: группа 1 обязательна").as_str();
            f.hard.insert(format!("код:{}", inner.trim()));
            (whole.start(), whole.end())
        })
        .collect();
    let body = blank(text, &code_spans);

    let url_spans: Vec<(usize, usize)> = find_all_linear(&URL_REGEX, &body)
        .into_iter()
        .map(|m| {
            f.hard
                .insert(format!("ссылка:{}", normalize_url(m.as_str())));
            (m.start(), m.end())
        })
        .collect();
    let body = blank(&body, &url_spans);

    for caps in captures_all_linear(&MONTH_REGEX, &body) {
        let month = (1..=3)
            .find_map(|i| caps.get(i))
            .expect("MONTH_RE: ровно одна из трёх групп обязана участвовать в совпадении")
            .as_str()
            .to_lowercase();
        f.hard.insert(format!("месяц:{month}"));
    }

    let masked = mask_foreign(&body);
    let (hedges, trunc) = find_all_fallible(&HEDGE_REGEX, &masked);
    truncated |= trunc;
    for m in hedges {
        let raw: String = m.as_str().split_whitespace().collect::<Vec<_>>().join(" ");
        let h = raw.to_lowercase();
        let h = if matches!(h.as_str(), "могут" | "может" | "возможно" | "может быть")
        {
            "может".to_string()
        } else if h.starts_with("ожида") {
            "ожидается".to_string()
        } else if h.starts_with("риск") {
            "риск".to_string()
        } else if h.ends_with(" из") {
            "один из".to_string()
        } else {
            h
        };
        f.hedges.insert(format!("оговорка:{h}"));
    }

    // CLAIM_PHRASE_RE без lookaround (см. doc-комментарий модуля) — тот же
    // find_all_linear, что и у CODE_RE/MONTH_RE выше.
    for m in find_all_linear(&CLAIM_PHRASE_REGEX, &body) {
        let phrase = m.as_str().to_lowercase().replace('ё', "е");
        f.claims.insert(format!("утверждение:{phrase}"));
    }

    let number_scan = numeric_facts(&body);
    truncated |= number_scan.truncated;
    f.hard.extend(number_scan.facts.into_keys());
    if !number_scan.durations.is_empty() {
        let body_offsets = char_byte_offsets(&body);
        let text_offsets = char_byte_offsets(text);
        let to_text = |body_byte: usize| -> usize {
            let idx = body_offsets
                .binary_search(&body_byte)
                .expect("смещение совпадения всегда на границе символа body");
            text_offsets[idx]
        };
        for (key, (start, end)) in number_scan.durations {
            f.durations.insert(key, (to_text(start), to_text(end)));
        }
    }

    // Допуск ±1 символ: множество позиций, а не перебор, иначе на длинном
    // тексте проверка квадратичная (facts.py:270-271).
    let starts = sentence_starts(&body);
    for tok in find_all_linear(&TOKEN_REGEX, &body) {
        let word = tok.as_str();
        // `tok[0].isdigit()` в Python юникодный (не только ASCII `0`-`9`) —
        // `char::is_numeric` та же широта, в отличие от `is_ascii_digit`
        // (ревью задачи 5 этапа 2, Minor).
        if word.starts_with(char::is_numeric) {
            continue;
        }
        let normal = norm(word);
        f.words.insert(normal.clone());
        if SOFT_QUANTITIES.contains(&normal.as_str()) {
            f.soft.insert(normal);
        } else if CLAIM_WORDS.contains(&normal.as_str()) {
            f.claims.insert(format!("утверждение:{normal}"));
        } else if HARD_NUMERALS.contains(&normal.as_str()) {
            f.hard.insert(format!("число словами:{normal}"));
        } else {
            let at_start = starts.contains(&tok.start())
                || starts.contains(&prev_char_start(&body, tok.start()))
                || starts.contains(&next_char_end(&body, tok.start()));
            if is_proper(word, at_start) {
                f.hard.insert(format!("имя:{normal}"));
            }
        }
    }

    FactsScan {
        facts: f,
        truncated,
    }
}

// ---------------------------------------------------------------------
// Задача 6 этапа 2: сравнение двух извлечений. Всё ниже — порт
// `facts.py:_alias_covered`/`_anchors`/`_number_anchors`/`number_swaps`/
// `diff_facts`/`visible_losses`/`facts_verdict`.
// ---------------------------------------------------------------------

/// Одна сущность под разными именами не считается новым фактом —
/// `facts.py:_alias_covered`. `fact` без префикса `"имя:"` никогда не
/// покрыт (как и в Python: `if not fact.startswith("имя:"): return False`).
fn alias_covered(fact: &str, before_words: &HashSet<String>) -> bool {
    let Some(name) = fact.strip_prefix("имя:") else {
        return false;
    };
    ALIASES
        .iter()
        .find(|&&(n, _)| n == name)
        .is_some_and(|&(_, aliases)| aliases.iter().any(|a| before_words.contains(*a)))
}

/// Опора части текста при одном числе — `facts.py:_anchors`: латиница,
/// незнакомые словарю слова и существительные (по первому разбору) — минус
/// лексика единиц (`UNIT_LEMMAS`): единицы не опора, они ходят вместе с
/// числом и в перечислении общие. `TOKEN_RE` без lookaround (см.
/// doc-комментарий модуля) — `find_all_linear` безопасен.
fn anchors(part: &str) -> HashSet<String> {
    let mut result = HashSet::new();
    for m in find_all_linear(&TOKEN_REGEX, part) {
        let tok = m.as_str();
        if tok.starts_with(char::is_numeric) {
            continue;
        }
        let lower = tok.to_lowercase();
        if tok.is_ascii() || !is_known(&lower) || pos(&lower) == "NOUN" {
            result.insert(normal_form(&lower).replace('ё', "е"));
        }
    }
    for lemma in UNIT_LEMMAS {
        result.remove(*lemma);
    }
    result
}

/// Опоры чисел, встречающихся в тексте один раз и одни в своей части —
/// `facts.py:_number_anchors`. `LINE_LEAD_RE`/`CODE_RE`/`URL_RE` здесь без
/// lookaround (см. doc-комментарий модуля) — `remove_matches`/
/// `replace_with_space` (оба через `find_all_linear`) безопасны. Второй
/// элемент — честный флаг усечения, сложенный ОДНИМ `|=` из [`PART_REGEX`]
/// (деление на части) и [`numeric_facts`] на каждой части.
fn number_anchors(text: &str) -> (HashMap<String, HashSet<String>>, bool) {
    let mut truncated = false;
    let leaded = remove_matches(&LINE_LEAD_REGEX, text);
    let coded = replace_with_space(&CODE_REGEX, &leaded);
    let body = replace_with_space(&URL_REGEX, &coded);

    let (parts, trunc) = split_fallible(&PART_REGEX, &body);
    truncated |= trunc;

    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut alone: HashMap<String, HashSet<String>> = HashMap::new();
    for part in &parts {
        let scan = numeric_facts(part);
        truncated |= scan.truncated;
        let numbers: Vec<String> = scan
            .facts
            .keys()
            .filter_map(|k| k.strip_prefix("число:"))
            .map(str::to_string)
            .collect();
        for n in &numbers {
            *seen.entry(n.clone()).or_insert(0) += 1;
        }
        if numbers.len() == 1 {
            alone.insert(numbers[0].clone(), anchors(part));
        }
    }
    let result = alone
        .into_iter()
        .filter(|(n, _)| seen.get(n) == Some(&1))
        .collect();
    (result, truncated)
}

/// Пары чисел, обменявшихся опорами, вместе с флагом усечения — порт
/// `facts.py:number_swaps`, используется [`diff_facts`] (шестой из шести
/// флагов, см. doc-комментарий модуля). Сдвиг только одного числа не
/// считается: его чаще всего даёт перефразировка, а не подмена.
///
/// Без отдельной публичной (или даже `pub(crate)`) обёртки
/// `number_swaps(before, after) -> Vec<String>`, которая отдавала бы только
/// список: ревью задачи 6 (Security) указало, что голый `Vec` без
/// `truncated` — приглашение им воспользоваться там, где сигнал об усечении
/// незаметно потеряется (четыре соседние функции файла —
/// [`extract_facts`]/[`numeric_facts`]/[`markup_counts`] — отдают наружу
/// `*Scan` именно затем, чтобы так не вышло). Внутри крейта такую обёртку
/// никто, кроме [`diff_facts`], не звал бы — диагноз подтвердило само
/// предупреждение компилятора `dead_code` на узившем видимость первом
/// варианте правки. Пятый `*Scan` ради одной функции заводить не стали (как
/// и предлагала ревью) — она просто не нужна отдельно от [`diff_facts`].
fn number_swaps_scan(before: &str, after: &str) -> (Vec<String>, bool) {
    let (b, trunc_b) = number_anchors(before);
    let (a, trunc_a) = number_anchors(after);
    let truncated = trunc_b | trunc_a;

    let mut common: Vec<String> = b.keys().filter(|k| a.contains_key(*k)).cloned().collect();
    common.sort();

    let mut moved: HashMap<String, String> = HashMap::new();
    for x in &common {
        for y in &common {
            if x == y {
                continue;
            }
            let bx = &b[x];
            let by = &b[y];
            let own: HashSet<&String> = bx.difference(by).collect();
            if own.is_empty() {
                continue;
            }
            let other: HashSet<&String> = by.difference(bx).collect();
            let ax = &a[x];
            if own.iter().any(|w| ax.contains(w.as_str())) {
                continue;
            }
            if other.iter().any(|w| ax.contains(w.as_str())) {
                moved.insert(x.clone(), y.clone());
                break;
            }
        }
    }

    let mut pairs: HashSet<String> = HashSet::new();
    for (x, y) in &moved {
        if moved.contains_key(y) {
            let mut pair = [x.clone(), y.clone()];
            pair.sort();
            pairs.insert(pair.join(" и "));
        }
    }
    let mut result: Vec<String> = pairs.into_iter().collect();
    result.sort();
    (result, truncated)
}

/// `оговорка:…` — снятая оговорка ВОЗМОЖНОСТИ (не любая) —
/// `facts.py: PROBABILITY_HEDGE.fullmatch(x)`. Паттерн несёт лукэраунд,
/// унаследованный от `PROBABILITY` (`(?!\s+показаться\b)`), но проверяется
/// не на произвольном тексте хоста, а на СТРУКТУРНО ОГРАНИЧЕННОМ домене:
/// веточная канонизация `extract_facts` (`facts.rs:745-760`) перед вставкой
/// в [`Facts::hedges`] порождает здесь РОВНО ОДНУ из четырёх литеральных
/// строк — `"может"` (ветка `"могут"|"может"|"возможно"|"может быть"`) или,
/// когда ни одна ветка канонизации не подошла, нетронутый `h` — а подойти
/// под `PROBABILITY` и не попасть ни в одну из веток `facts.rs:748-756`
/// может только `"вероятно"`, `"скорее всего"`, `"предположительно"`. Этот
/// набор КОНЕЧЕН и не растёт от входа хоста (хост не управляет тем, сколько
/// раз паттерн `PROBABILITY` повторится внутри одного совпадения
/// `HEDGE_REGEX` — совпадение само уже ограничено до него), — тот же довод
/// об ограниченности домена, которым `context_review.rs` оправдывает
/// `.expect()` на `price` (там граница — 400 кодовых точек входа, здесь —
/// перечислимый набор из четырёх строк). Поэтому `Err` здесь не
/// ПРЕДСТАВИМ, а не просто «не наблюдался»: паникуем, как и остальные
/// паттерны этого модуля без доказанной структурной возможности `Err`.
///
/// У функции РОВНО два вызывающих, и довод об ограниченности домена обязан
/// держаться у ОБОИХ (ревью задачи 6, Important 1, второй круг: первая
/// версия проверяла только путь [`diff_facts`] → `a.hedges`, но
/// [`visible_losses`] была публичной и принимала `lost: &[String]` —
/// произвольный срез, собранный вызывающим В ОБХОД канонизации, а значит и
/// в обход этого самого домена). Теперь [`visible_losses`] берёт
/// `&FactsDiff` (конструируется только [`diff_facts`], см.
/// `FactsDiff::non_exhaustive` в доккомментарии структуры) — оба вызывающих
/// получают строки из одного и того же канонизированного источника.
fn is_probability_hedge(hedge: &str) -> bool {
    PROBABILITY_HEDGE_REGEX
        .is_match(hedge)
        .expect("оговорка ограничена канонизацией `extract_facts`, Err структурно невозможен")
}

/// Сравнение «было/стало» — `facts.py:FactsDiff`. Поля дословно те же, что
/// у Python-датакласса. `review`/`ok`/`requires_review`/`status` — методы
/// (Rust не умеет в `@property`), а не поля.
///
/// `#[non_exhaustive]`: единственный конструктор — [`diff_facts`] (сама
/// внутри `facts.rs`, вне действия атрибута). Без этого поля, оставаясь
/// `pub` для чтения, разрешали бы ЛЮБОМУ внешнему крейту собрать
/// `FactsDiff { lost: vec![…], .. }` литералом в обход [`extract_facts`] —
/// а значит и в обход канонизации, на которой держится структурный довод
/// `is_probability_hedge` (ревью задачи 6, Important 1, второй круг):
/// `visible_losses` берёт `&FactsDiff`, но без `#[non_exhaustive]` это
/// осталось бы ограничением по соглашению, а не по типам. Эта правка — поверх
/// прямого указания ревью, не часть его буквального текста; названа явно в
/// отчёте задачи.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct FactsDiff {
    /// Были в `before`, пропали в `after`.
    pub lost: Vec<String>,
    /// Появились в `after`, в `before` не было.
    pub added: Vec<String>,
    /// Жёстких фактов `before`, доживших до `after`.
    pub kept: usize,
    pub soft_added: Vec<String>,
    /// Кванторы-утверждения, которых в `before` не было.
    pub claims_added: Vec<String>,
    /// Снятое выделение — только предупреждение.
    pub emphasis_lost: Vec<String>,
    /// Числа обменялись опорами — только предупреждение.
    pub swapped: Vec<String>,
    pub review_spans: Vec<ReviewSpan>,
    /// Сложены ОДНИМ `|=` шесть флагов усечения снизу — [`extract_facts`] на
    /// каждой стороне, [`markup_counts`] на каждой стороне, [`review_spans`]
    /// и внутренняя `number_swaps_scan` (сама фолдит `PART_RE` и
    /// [`numeric_facts`] по частям) — см. doc-комментарий модуля, «Предел
    /// возвратов», и [`diff_facts`]. Усечение на одном источнике не
    /// затирается следующим чистым.
    pub truncated: bool,
}

impl FactsDiff {
    /// Жёсткая грань факт-замка — РОВНО `added.is_empty()`, ничего больше
    /// (`facts.py:FactsDiff.ok`, строки 195-196). Анти-цель задачи:
    /// потери, обмены чисел, кванторы и спаны ревью сюда НЕ входят — это
    /// сделало бы сторож либо строже, либо мягче оригинала.
    pub fn ok(&self) -> bool {
        self.added.is_empty()
    }

    /// Любое из семи — сигнал «посмотри глазами», не жёсткий провал —
    /// `facts.py:FactsDiff.requires_review`.
    pub fn requires_review(&self) -> bool {
        !self.lost.is_empty()
            || !self.added.is_empty()
            || !self.claims_added.is_empty()
            || !self.swapped.is_empty()
            || !self.soft_added.is_empty()
            || !self.emphasis_lost.is_empty()
            || !self.review_spans.is_empty()
    }

    /// `facts.py:FactsDiff.as_dict`, ключ `"status"`.
    pub fn status(&self) -> &'static str {
        if self.requires_review() {
            "review_required"
        } else {
            "no_detected_changes"
        }
    }

    /// Подсказки редактору по спанам ревью, кроме длительностей — те уже
    /// показаны в `lost`/`added` — `facts.py:FactsDiff.review`.
    pub fn review(&self) -> Vec<String> {
        self.review_spans
            .iter()
            .filter(|item| item.kind != "длительность")
            .map(describe_review)
            .collect()
    }
}

/// В тексте отчёта снятая оговорка-возможность уже показана с контекстом —
/// `facts.py:visible_losses`. У Python-спанов `REVIEW_RULES` (не
/// контекстных) `side == "before"` ровно когда вхождений на стороне
/// «исходник» было БОЛЬШЕ, чем на «правке» (`review.rs::review_spans`
/// выбирает `side` тем же способом) — у [`ReviewSpan`] своего поля `side`
/// нет (находка задачи 4: ни один из семи контекстных видов в нём не
/// нуждался), но для вида «возможность» (всегда из `REVIEW_RULES`, не из
/// контекстных) эквивалент `before > after` точен.
///
/// Берёт `&FactsDiff` целиком, а не `lost: &[String]` + `spans:
/// &[ReviewSpan]` по отдельности (сигнатура брифа задачи 6; изменена ревью,
/// второй круг, Important 1): `lost`/`review_spans`, пришедшие полями
/// ОДНОГО [`FactsDiff`], по построению несут только канонизированные
/// `"оговорка:…"`-строки [`extract_facts`] — ровно на этом стоит `.expect()`
/// у `is_probability_hedge`. С парой разрозненных срезов вызывающий мог
/// передать вместо `lost` любой `Vec<String>` (например, отфильтрованный
/// или собранный вручную) — обойдя канонизацию, а с ней и границу, на
/// которую опирается `is_probability_hedge`. `FactsDiff` не конструируется
/// вне [`diff_facts`] (см. его `#[non_exhaustive]`), так что здесь дыры не
/// остаётся не только по соглашению, а по типам.
pub fn visible_losses(diff: &FactsDiff) -> Vec<String> {
    let probability_before = diff
        .review_spans
        .iter()
        .any(|h| h.kind == "возможность" && h.before > h.after);
    if probability_before {
        diff.lost
            .iter()
            .filter(|x| !is_probability_hedge(x))
            .cloned()
            .collect()
    } else {
        diff.lost.clone()
    }
}

const VERDICT_SCOPE: &str =
    "Смысл, единицы вне словаря и связь чисел с утверждениями требуют ручной сверки.";

/// Итоговая строка для хоста — `facts.py:facts_verdict`.
pub fn facts_verdict(d: &FactsDiff) -> String {
    if !d.added.is_empty() {
        return format!(
            "⚠ появились элементы, которых нет в исходнике: {}. {VERDICT_SCOPE}",
            d.added.len()
        );
    }
    if !d.swapped.is_empty() {
        return format!(
            "⚠ числа могли поменяться местами: {}. {VERDICT_SCOPE}",
            d.swapped.len()
        );
    }
    if !d.lost.is_empty() {
        return format!(
            "⚠ потеряно элементов исходника: {}. Проверьте, намеренно ли. {VERDICT_SCOPE}",
            d.lost.len()
        );
    }
    if !d.review_spans.is_empty() {
        return format!("⚠ изменились условия или связи между утверждениями. {VERDICT_SCOPE}");
    }
    if !d.claims_added.is_empty() || !d.soft_added.is_empty() || !d.emphasis_lost.is_empty() {
        return format!("⚠ появились кванторы или количества; проверьте контекст. {VERDICT_SCOPE}");
    }
    format!(
        "Совпало извлечённых элементов: {}; изменений в них не найдено. {VERDICT_SCOPE}",
        d.kept
    )
}

/// Сравнение «было/стало» — `facts.py:diff_facts`. `truncated` складывает
/// ШЕСТЬ источников одним `|=` (см. doc-комментарий модуля и
/// [`FactsDiff::truncated`]): [`extract_facts`] на `before`/`after` (2),
/// [`markup_counts`] на `before`/`after` (2), [`review_spans`] (1) и
/// внутренняя `number_swaps_scan` (1).
pub fn diff_facts(before: &str, after: &str) -> FactsDiff {
    let before_scan = extract_facts(before);
    let after_scan = extract_facts(after);
    let b = &before_scan.facts;
    let a = &after_scan.facts;
    let mut truncated = before_scan.truncated;
    truncated |= after_scan.truncated;

    // Снятая оговорка-возможность не в потерях, если в "after" остался
    // синоним (facts.py:382-384): "может" -> "вероятно" не информативная
    // потеря, "может" -> ничего — информативная.
    let mut hedges_lost: HashSet<String> = b.hedges.difference(&a.hedges).cloned().collect();
    if a.hedges.iter().any(|x| is_probability_hedge(x)) {
        hedges_lost.retain(|x| !is_probability_hedge(x));
    }

    let mut lost: Vec<String> = b.hard.difference(&a.hard).cloned().collect();
    lost.sort();
    let mut claims_lost: Vec<String> = b.claims.difference(&a.claims).cloned().collect();
    claims_lost.sort();
    lost.extend(claims_lost);
    let mut hedges_lost_sorted: Vec<String> = hedges_lost.into_iter().collect();
    hedges_lost_sorted.sort();
    lost.extend(hedges_lost_sorted);

    let qb = quotes(before);
    let qa = quotes(after);
    let mut quote_lost: Vec<String> = qb
        .difference(&qa)
        .map(|q| format!("цитата:«{q}»"))
        .collect();
    quote_lost.sort();
    lost.extend(quote_lost);

    // Порядок — порядок STRUCTURE_RE/EMPHASIS_RE (как итерация Python-словаря
    // по вставке), НЕ алфавитный: facts.py:389-390.
    let before_markup = markup_counts(before);
    let after_markup = markup_counts(after);
    truncated |= before_markup.truncated;
    truncated |= after_markup.truncated;
    for &(label, _) in STRUCTURE_RE {
        let bk = before_markup.structure[label];
        let ak = after_markup.structure[label];
        if ak < bk {
            lost.push(format!("разметка:{label} {bk}→{ak}"));
        }
    }

    let mut emphasis_lost = Vec::new();
    for &(label, _) in EMPHASIS_RE {
        let bk = before_markup.emphasis[label];
        let ak = after_markup.emphasis[label];
        if ak < bk {
            emphasis_lost.push(format!("выделение:{label} {bk}→{ak}"));
        }
    }

    let mut added: Vec<String> = a
        .hard
        .difference(&b.hard)
        .filter(|x| !alias_covered(x, &b.words))
        .cloned()
        .collect();
    added.sort();

    let mut claims_added: Vec<String> = a.claims.difference(&b.claims).cloned().collect();
    claims_added.sort();
    let mut quote_added: Vec<String> = qa
        .difference(&qb)
        .map(|q| format!("цитата:«{q}»"))
        .collect();
    quote_added.sort();
    claims_added.extend(quote_added);

    let mut soft_added: Vec<String> = a.soft.difference(&b.soft).cloned().collect();
    soft_added.sort();

    let kept = b.hard.intersection(&a.hard).count();

    let review_scan = review_spans(before, after);
    truncated |= review_scan.truncated;
    let mut spans = review_scan.spans;

    // Длительности, пропавшие/появившиеся без пары на другой стороне —
    // facts.py:393-397. Порядок внутри каждой стороны — по позиции начала
    // (Python проходит dict в порядке вставки numeric_facts — позиционном);
    // HashMap::iter() такого порядка не даёт, сортируем явно.
    //
    // Расхождение-причуда (не баг, не наблюдалось на корпусе): если один и
    // тот же ключ величины встретится в тексте ДВАЖДЫ, Python сохранит
    // позицию ПЕРВОЙ вставки (повторная запись по существующему ключу
    // порядок dict не меняет), но сам диапазон (start, end) — от
    // ПОСЛЕДНЕЙ (значение перезаписывается). Сортировка здесь — по байтам
    // уже лежащего в карте (перезаписанного) диапазона, то есть по позиции
    // последнего вхождения, а не первого, как у Python. Расходится с
    // питоновской причудой порядка вставки, а не с правильным поведением:
    // какое именно вхождение повторяющейся величины показать — вопрос,
    // которым сам Python не задавался (`numeric_facts` для такого случая
    // не специфицирован).
    let mut before_durations: Vec<(&String, &(usize, usize))> = b.durations.iter().collect();
    before_durations.sort_by_key(|&(_, &(start, _))| start);
    for (key, &(start, end)) in before_durations {
        if !a.durations.contains_key(key) {
            spans.push(ReviewSpan {
                kind: "длительность".to_string(),
                text: before[start..end].to_string(),
                span: Span { start, end },
                before: 1,
                after: 0,
            });
        }
    }
    let mut after_durations: Vec<(&String, &(usize, usize))> = a.durations.iter().collect();
    after_durations.sort_by_key(|&(_, &(start, _))| start);
    for (key, &(start, end)) in after_durations {
        if !b.durations.contains_key(key) {
            spans.push(ReviewSpan {
                kind: "длительность".to_string(),
                text: after[start..end].to_string(),
                span: Span { start, end },
                before: 0,
                after: 1,
            });
        }
    }

    let (swapped, swap_trunc) = number_swaps_scan(before, after);
    truncated |= swap_trunc;

    FactsDiff {
        lost,
        added,
        kept,
        soft_added,
        claims_added,
        emphasis_lost,
        swapped,
        review_spans: spans,
        truncated,
    }
}
