//! Факт-замок: что из фактов исходника дожило до результата.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/facts.py` — только
//! извлечение из ОДНОГО текста (`extract_facts`, `numeric_facts`,
//! `markup_counts`, `_quotes`); сравнение двух извлечений (`diff_facts`,
//! `number_swaps`, `FactsDiff`) вне области этой задачи (задача 6 этапа 2).
//! Второй эталон — `docs/facts.js`; при расхождении выигрывает Python (см.
//! doc-комментарий модуля в `facts.py`).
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
//! утверждения («первый», «впервые») — в [`Facts::claims`]. Оговорки
//! («обычно», «от 5000») — в [`Facts::hedges`]. Все три поля существуют
//! здесь (интерфейс задачи), но их СРАВНЕНИЕ (что добавилось/пропало между
//! двумя извлечениями) — задача 6, не эта.
//!
//! # Два непортированных места — находки, не подстановки
//!
//! 1. **`CLAIM_PHRASE_RE`** (`facts.py:138`, `\bдо сих пор\b|\bв мире\b|\bв
//!    россии\b`) — именованная константа Python, но `scripts/export_web_rules.py`
//!    не печатает её в `rules.rs` (сверено построчно со списком экспорта:
//!    остальные 18 констант задачи там есть, этой — нет; вероятный пропуск
//!    задачи 2, а не структурное препятствие — паттерн такой же простой, как
//!    `MONTH_RE` рядом). Переносить его сюда вручную значило бы ровно то, что
//!    запрещает бриф («ни одно значение из Python не пишется в Rust руками»):
//!    структурной причины, почему это НЕЛЬЗЯ экспортировать, нет. Поэтому
//!    [`extract_facts`] не детектирует кванторы-ФРАЗЫ «до сих пор»/«в мире»/
//!    «в России» — только кванторы-СЛОВА из [`crate::lang::ru::rules::CLAIM_WORDS`]
//!    («первый», «впервые», …). Нужен прогон генератора с добавленным ключом
//!    `claim_phrase_re`, а не правка этого файла.
//! 2. **Паттерн начала предложения** внутри `facts.py:_sentence_starts`
//!    (`r"[.!?…:;—–][*_]*\s+[*_«\"„“(]*|[«\"„“(]|\n"`) — в отличие от (1), у
//!    этого паттерна в Python НЕТ имени: он анонимный литерал внутри тела
//!    функции, а не атрибут модуля (`facts.СТОЛБЕЦ`), поэтому
//!    `export_web_rules.py` структурно не может его подхватить тем же
//!    механизмом, что и остальные — ему нечего печатать по имени. Это та же
//!    ситуация, что и у `crate::structure::PROPER_TAGS`/`STOPWORDS`
//!    (`structure.rs:87-97`): не калиброванное значение, а кусок грамматики
//!    разбора, который генератор не видит. Перенесён сюда вручную тем же
//!    способом и с той же пометкой, что и они — см. `SENTENCE_BOUNDARY_RE`.
//!    Без него детектор начала предложения видел бы только позицию 0 и
//!    начала строк Markdown — любое начало предложения ПОСЛЕ первого в
//!    абзаце осталось бы незамеченным, и известные словарю нарицательные с
//!    заглавной посреди текста массово уходили бы в «имя:» — поэтому
//!    перенос, а не пропуск, в отличие от (1).
//!
//! # Байтовые позиции и две внутренние проекции текста
//!
//! Наружу (поле [`Facts::durations`]) смотрят байтовые смещения ТОГО ЖЕ
//! `text`, что получил [`extract_facts`] — как и везде в крейте. Внутри
//! функция считает по `body`: `text` с кодом (`CODE_RE`) и ссылками
//! (`URL_RE`) заглушенными символом [`crate::markdown::GAP`] посимвольно (та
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
//! # Предел возвратов: один паттерн объявлен паникой, не усечением
//!
//! Все регексы собраны через `RegexBuilder` с общим
//! `crate::markers::MAX_BACKTRACKS` (как и везде в крейте). Разбор по
//! паттернам (вручную, по тексту каждого — тот же метод, что в
//! `context_review.rs`):
//!
//! - без lookaround/обратных ссылок (`CODE_RE`, `MONTH_RE`, `URL_RE`,
//!   `QUOTE_RE`, все 4 `STRUCTURE_RE`, `EMPHASIS_RE["жирный"]`, `FENCE_RE`,
//!   `LINE_LEAD_RE`, `TOKEN_RE`, `SENTENCE_BOUNDARY_RE`) — `fancy-regex`
//!   делегирует их линейному движку `regex`, у которого `Err` при поиске не
//!   бывает вовсе; утверждается `.expect(LINEAR_ENGINE_ONLY)`, как в
//!   `structure.rs`/`context_review.rs`. Для `FENCE_RE` (Review Focus 5
//!   плана: длинная пара, `DOTALL`) это проверено и измерено отдельно —
//!   см. ниже;
//! - с lookaround (`NUMBER_RE`, `UNIT_RE`, `HEDGE_RE`, `TIME_PATTERN`,
//!   `EMPHASIS_RE["курсив"]`) — измерено ЭМПИРИЧЕСКИ (не только по виду
//!   паттерна: у `fancy-regex` 0.22 lookbehind всегда «тяжёлый» для
//!   собственного движка, а lookahead с фиксированной шириной класса символов
//!   иногда делегируется линейному всё равно — см. `price`/`price_captures`
//!   в `context_review.rs` про ту же развилку), что `Err` на патологическом
//!   входе достижим у всех пяти (патологика — временный пробник,
//!   `rust/humanizer-core/tests/_tmp_fence_probe.rs`, удалён после измерения,
//!   не часть поставки). Интерфейс задачи у [`extract_facts`]/[`numeric_facts`]/
//!   [`markup_counts`] — без поля `truncated` (в отличие от `MarkerScan`/
//!   `ReadinessScan`/`ReviewScan`, не часть контракта этой задачи), поэтому
//!   здесь используется ВТОРАЯ из двух форм, явно допущенных брифом для
//!   Review Focus 5 («объявленный предел И громкая ошибка» — не усечение, а
//!   паника с названным пределом и длиной входа, как `price_captures`).
//!   Реалистичный текст эту панику не достигает (`MAX_BACKTRACKS` =
//!   1_000_000 откалиброван на ~200 КБ патологического текста в
//!   `markers.rs`); входа, который его исчерпывает, в тестах этой задачи
//!   нет — только у искусственно сконструированных (сотни КБ однотипной
//!   патологии) из пробника.
//!
//! `FENCE_RE` (единственный пункт Review Focus этой задачи) — ЭМПИРИЧЕСКИ
//! измерено (тем же пробником), что `Err` на нём НЕ достижим ни на одной
//! паре (даже при `backtrack_limit = 1`, текст ~2 МБ, единственная пара без
//! закрытия вообще): паттерн без lookaround — у `regex`, которому его
//! делегирует `fancy-regex`, нет backtracking-а и предела возвратов как
//! категории вообще. Тест `long_text_with_many_fences_finishes_loudly_or_in_time`
//! (`tests/facts_extract.rs`) держит именно это: длинная одиночная пара и
//! много пар сразу укладываются в разумное время и дают верный счёт, а не
//! зависают и не ошибаются тихо.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use fancy_regex::{Captures, Match, Regex, RegexInput};

use crate::lang::ru::rules::{
    CLAIM_WORDS, DAY_KIND, EMPHASIS_RE, FENCE_RE, HARD_NUMERALS, HEDGE_RE, LINE_LEAD_RE, MONTH_RE,
    NUMBER_RE, QUOTE_RE, SOFT_QUANTITIES, STRUCTURE_RE, TIME_PATTERN, TIME_UNITS, TOKEN_RE,
    UNIT_RE, URL_RE,
};
use crate::markdown::{char_byte_offsets, mask_foreign, GAP};
use crate::markers::MAX_BACKTRACKS;
use crate::morphology::{first_parse_grammemes, is_known, normal_form};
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

/// Инлайн-код в бэктиках — `facts.py:CODE_RE`, `` r"`([^`\n]+)`" ``. Не
/// генератор задачи 2: однострочный буквальный паттерн без калибровки,
/// заведение его в `rules.rs` добавило бы девятнадцатую строку экспорта
/// ради одного литерала, который никогда не изменится независимо от
/// Python-эталона.
const CODE_RE: &str = r"`([^`\n]+)`";

/// Начало предложения — анонимный литерал `facts.py:_sentence_starts`. Не
/// переносится из `rules.rs`: там его нет и не может быть (см. doc-комментарий
/// модуля, находка 2) — перенесён вручную тем же способом, что
/// [`crate::structure::PROPER_TAGS`]/`STOPWORDS`.
const SENTENCE_BOUNDARY_RE: &str = r#"[.!?…:;—–][*_]*\s+[*_«"„“(]*|[«"„“(]|\n"#;

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2) или вручную
    // перенесённых литералов этого модуля (см. doc-комментарий) — ошибка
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
static HEDGE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(HEDGE_RE));
static NUMBER_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(NUMBER_RE));
static UNIT_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(UNIT_RE));
static TIME_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(TIME_PATTERN));
static QUOTE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(QUOTE_RE));
static FENCE_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(FENCE_RE));
static LINE_LEAD_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(LINE_LEAD_RE));
static TOKEN_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(TOKEN_RE));
static SENTENCE_BOUNDARY_REGEX: LazyLock<Regex> = LazyLock::new(|| compile(SENTENCE_BOUNDARY_RE));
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
pub struct Facts {
    /// "число:13", "имя:стэнфорд", "ссылка:…", "код:…", "месяц:…", "число словами:…".
    pub hard: HashSet<String>,
    /// "два", "половина" — нормальная форма, без префикса.
    pub soft: HashSet<String>,
    /// Все слова текста в нормальной форме (для алиасов задачи 6).
    pub words: HashSet<String>,
    /// "утверждение:первый" — только из [`CLAIM_WORDS`], без фразовых
    /// кванторов (находка 1 в doc-комментарии модуля).
    pub claims: HashSet<String>,
    /// "оговорка:обычно", "оговорка:от".
    pub hedges: HashSet<String>,
    /// Ключ "величина:…" → байтовый диапазон в ТОМ ЖЕ `text`, что получил
    /// [`extract_facts`] (не в `body`, см. doc-комментарий модуля).
    pub durations: HashMap<String, (usize, usize)>,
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
/// (лукэраунд, см. doc-комментарий модуля): на `Err` — громкая паника с
/// названным пределом и длиной входа, вторая из двух форм, допущенных
/// брифом для Review Focus 5 («объявленный предел И громкая ошибка»), а не
/// тихий недосчёт. Интерфейс задачи не несёт `truncated`, поэтому усечение
/// (как в `markers::find_all`) здесь недоступно как вариант.
fn find_all_fallible<'t>(regex: &Regex, text: &'t str, pattern_name: &str) -> Vec<Match<'t>> {
    let mut spans = Vec::new();
    for m in regex.find_iter(text) {
        match m {
            Ok(m) => spans.push(m),
            Err(e) => panic!(
                "{pattern_name}: движок regex упёрся в предел возвратов \
                 (MAX_BACKTRACKS={MAX_BACKTRACKS}) на входе длиной {} байт: {e}. \
                 Интерфейс задачи не несёт признака усечения — результат не может быть \
                 тихо неполным.",
                text.len()
            ),
        }
    }
    spans
}

/// Якорное совпадение `regex` РОВНО в позиции `pos` байта `text` — как
/// `Pattern.match(text, pos)` в Python (не `search`: без сканирования
/// вперёд). Полный `text` остаётся видим лукэраунду (в отличие от среза
/// `&text[pos..]`, который обнулил бы контекст слева). `Err` здесь
/// структурно достижим (`UNIT_RE`/`TIME_PATTERN` несут лукэраунд) — та же
/// громкая паника, что и у [`find_all_fallible`].
fn match_anchored<'t>(
    regex: &Regex,
    text: &'t str,
    pos: usize,
    pattern_name: &str,
) -> Option<Captures<'t, str>> {
    let input = RegexInput::new(text).from_pos(pos).anchored(true);
    regex.captures_input(input).unwrap_or_else(|e| {
        panic!(
            "{pattern_name}: движок regex упёрся в предел возвратов \
             (MAX_BACKTRACKS={MAX_BACKTRACKS}) на входе длиной {} байт, позиция {pos}: {e}",
            text.len()
        )
    })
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

/// Убирает ограды кода целиком (как `FENCE_RE.sub("", text)` в Python) —
/// позиции внутри оставшегося текста НЕ сохраняются (ограды просто вырезаны,
/// не заглушены), как и в Python: `markup_counts`/`_quotes` считают только
/// количества/содержимое, позициям хоста не нужны.
fn strip_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in find_all_linear(&FENCE_REGEX, text) {
        out.push_str(&text[last..m.start()]);
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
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
fn normalize_number(raw: &str) -> String {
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
/// Координаты (ключ → `(start,end)` в параметре `durations`) — байтовые смещения
/// ЭТОГО `text`, как он дан (без скрытой проекции внутри — в отличие от
/// [`extract_facts`], которая вызывает эту функцию уже на своём `body` и
/// переводит координаты сама).
///
/// `durations` — выходной параметр (как Python: он МУТИРУЕТСЯ вызовом, а не
/// читается): `Option<&HashMap<…>>` брифа — опечатка (из `&HashMap` нельзя
/// писать), здесь `&mut`, единственный смысл, сохраняющий поведение Python
/// (`durations[key] = (match.start(), end)`).
pub fn numeric_facts(
    text: &str,
    mut durations: Option<&mut HashMap<String, (usize, usize)>>,
) -> HashMap<String, String> {
    let mut result = HashMap::new();
    for number in find_all_fallible(&NUMBER_REGEX, text, "NUMBER_RE") {
        let raw = number.as_str();
        let value = normalize_number(raw);
        result.insert(format!("число:{value}"), raw.to_string());

        let mut end = number.end();
        let mut units: Vec<&'static str> = Vec::new();
        for _ in 0..2 {
            let Some(caps) = match_anchored(&UNIT_REGEX, text, end, "UNIT_RE") else {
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
            match_anchored(&TIME_REGEX, text, end, "TIME_RE")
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
                if let Some(map) = durations.as_deref_mut() {
                    map.insert(key, (number.start(), end));
                }
            }
        }
    }
    result
}

/// Количества структуры/выделения — `facts.py:markup_counts`. Только счёт
/// (`usize`), позиции хосту не нужны — как и в Python (`len(r.findall(...))`).
pub fn markup_counts(text: &str) -> (HashMap<String, usize>, HashMap<String, usize>) {
    let body = strip_fences(text);
    let structure = STRUCTURE_REGEXES
        .iter()
        .map(|(name, re)| ((*name).to_string(), find_all_linear(re, &body).len()))
        .collect();
    // EMPHASIS_RE["курсив"] несёт лукэраунд с обеих сторон (см.
    // doc-комментарий модуля) — единственная запись из шести регексов этой
    // функции, которой нужен fallible-путь; "жирный" без лукэраунда.
    let emphasis = EMPHASIS_REGEXES
        .iter()
        .map(|(name, re)| {
            let count = if *name == "курсив" {
                find_all_fallible(re, &body, "EMPHASIS_RE[курсив]").len()
            } else {
                find_all_linear(re, &body).len()
            };
            ((*name).to_string(), count)
        })
        .collect();
    (structure, emphasis)
}

/// Цитаты от `QUOTE_MIN_WORDS` слов — `facts.py:_quotes`. Не часть
/// интерфейса этой задачи (не в "Produces" брифа), но названа в шаге 3 как
/// подготовка для задачи 6 (`diff_facts` её использует) — портирована
/// целиком и сделана `pub`, чтобы не простаивать как мёртвый код до того,
/// как задача 6 её вызовет.
const QUOTE_MIN_WORDS: usize = 3;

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
/// (не прямой вызов [`crate::morphology::normal_form`]): Python складывает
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
/// вручную `SENTENCE_BOUNDARY_RE` см. doc-комментарий модуля (находка 2).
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
/// модуля про две находки (кванторы-фразы, начало предложения) и про
/// перевод позиций [`Facts::durations`] из координат `body` в координаты
/// `text`.
pub fn extract_facts(text: &str) -> Facts {
    let mut f = Facts::default();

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
    for m in find_all_fallible(&HEDGE_REGEX, &masked, "HEDGE_RE") {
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

    // Находка 1 (doc-комментарий модуля): CLAIM_PHRASE_RE не экспортирован
    // генератором — кванторы-фразы («до сих пор», «в мире», «в России») не
    // детектируются, только кванторы-слова ниже (CLAIM_WORDS).

    let mut body_durations: HashMap<String, (usize, usize)> = HashMap::new();
    let number_facts = numeric_facts(&body, Some(&mut body_durations));
    f.hard.extend(number_facts.into_keys());
    if !body_durations.is_empty() {
        let body_offsets = char_byte_offsets(&body);
        let text_offsets = char_byte_offsets(text);
        let to_text = |body_byte: usize| -> usize {
            let idx = body_offsets
                .binary_search(&body_byte)
                .expect("смещение совпадения всегда на границе символа body");
            text_offsets[idx]
        };
        for (key, (start, end)) in body_durations {
            f.durations.insert(key, (to_text(start), to_text(end)));
        }
    }

    // Допуск ±1 символ: множество позиций, а не перебор, иначе на длинном
    // тексте проверка квадратичная (facts.py:270-271).
    let starts = sentence_starts(&body);
    for tok in find_all_linear(&TOKEN_REGEX, &body) {
        let word = tok.as_str();
        if word.starts_with(|c: char| c.is_ascii_digit()) {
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

    f
}
