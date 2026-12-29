//! Сегментация предложений и счёт слов: порт `docs/scan.js:134-300`.
//!
//! `docs/scan.js` — уже существующий перенос `razdel 0.5` (`sentenize.py` +
//! `tokenize.py`) в JS, правило в правило, с расхождением по счёту от
//! Python-эталона равным нулю на всём корпусе. Источник для ЭТОГО файла —
//! именно он, а не Python-пакет `razdel` напрямую (его тут нет и не будет —
//! проект самодостаточен, см. doc-комментарий `lib.rs`). Упрощённый делитель
//! до этого порта ломался именно на свежих моделью текстах: аббревиатура
//! «НДФЛ.» принималась за инициал, пункт списка «2.» резался в отдельное
//! предложение, URL в markdown-ссылке считался одним словом, «князь? —
//! спросила» резалось пополам. Эти случаи — тесты `tests/segment.rs`.
//!
//! Три ловушки порта (см. task-4-brief.md):
//! - Окно в 10 символов слева/справа от разделителя — это 10 КОДОВЫХ ТОЧЕК,
//!   как в Python/JS, а не 10 байт. Наружу (`sentences` -> `Vec<&str>`)
//!   границы обязаны быть байтовыми и попадать на границы символов — здесь
//!   это получается само собой, раз мы режем по таблице смещений символов.
//! - `isDigit` — не `char::is_numeric()`: набор явно перечислен в
//!   `docs/scan.js:170` (десятичные цифры Unicode плюс конкретные надстрочные,
//!   подстрочные и обведённые кружком/скобкой), скопирован сюда символ в
//!   символ (коды проверены скриптом на `docs/scan.js`, см. task-4-report.md).
//! - `isLower`/`isUpper` — это not посимвольная unicode-категория, а
//!   сравнение регистро-зависимого преобразования строки целиком
//!   (`t !== t.toUpperCase() && t === t.toLowerCase()`), как в `docs/scan.js`.
//!
//! Регексы собраны через `fancy-regex` (уже зависимость крейта под фичей
//! `ru`, см. `markers.rs`) — только он даёт `\p{L}`/`\p{Nd}`/`\p{Nl}`/`\p{No}`
//! без ручных таблиц Unicode, которые здесь пришлось бы содержать в коде
//! самим (а это находка под "никаких новых зависимостей", не решение в духе
//! проекта). Ни один паттерн здесь не использует lookaround/backreference —
//! `fancy-regex` занят только ради Unicode-классов, не ради бэктрекинга.
//!
//! Списки сокращений (`RZ_*_SOKRS`, `RZ_INITIALS`) в `lang::ru::rules` нет:
//! генератор задачи 2 их не печатает, потому что в Python они живут внутри
//! пакета `razdel`, а не в коде проекта. Перенесены сюда из `docs/scan.js`
//! построчно — см. отчёт.

use std::collections::HashSet;
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::markers::LINEAR_ENGINE_ONLY;

// --- Разделители и кавычки (docs/scan.js:142-146) -------------------------

/// Концы предложений: `.` `?` `!` `…`.
const RZ_ENDINGS: &str = ".?!\u{2026}";
/// Тире всех видов, которые ведут себя как разделитель.
const RZ_DASHES: &str = "\u{2011}\u{2013}\u{2014}\u{2212}-";
/// Закрывающие «ёлочки»/типографские кавычки.
const RZ_CLOSE_QUOTES: &str = "\u{00BB}\u{201D}\u{2019}";
/// Кавычки без направления открытия/закрытия (ASCII и немецкие).
const RZ_GENERIC_QUOTES: &str = "\"\u{201E}'";
/// Все кавычки: открывающие + закрывающие + генерические.
const RZ_QUOTES: &str = "\u{00AB}\u{201C}\u{2018}\u{00BB}\u{201D}\u{2019}\"\u{201E}'";
/// Закрывающие скобки.
const RZ_CLOSE_BRACKETS: &str = ")]}";
/// Символы, с которых может начинаться разделитель предложения.
const RZ_DELIMITERS: &str = ".?!\u{2026};\"\u{201E}'\u{00BB}\u{201D}\u{2019})]}";
/// Класс пунктуации для склейки атомов при счёте слов (`tokenize.py`).
const RZ_PUNCTS: &str =
    "\\/!#$%&*+,.:;<=>?@^_`|~\u{2116}\u{2026}\u{2011}\u{2013}\u{2014}\u{2212}-\u{00AB}\u{201C}\u{2018}\u{00BB}\u{201D}\u{2019}\"\u{201E}'([})]}";

// --- Сокращения (razdel/segmenters/sokr.py, перенесены из docs/scan.js) ---

const RZ_HEAD_SOKRS_LIST: &str = "букв ст трад лат венг исп кат укр нем англ фр итал греч евр араб яп слав кит рус русск латв словацк хорв mr mrs ms dr vs св арх зав зам проф акад кн корр ред гр ср чл им тов нач пол chap п пп ч чч гл стр абз пт no просп пр ул ш г гор д к корп пер обл эт пом ауд оф ком комн каб домовлад лит т рп пос с х пл bd о оз р а обр ум ок откр пс ps upd см напр доп юр физ тел сб внутр дифф гос отм";
const RZ_SOKRS_LIST: &str = "дес тыс млн млрд дол долл коп руб р проц га барр куб кв км см час мин сек в вв г гг с стр co corp inc изд ed др al сокр рис искл прим яз устар шутл";
const RZ_HEAD_PAIR_SOKRS_LIST: &str = "т|е т|к т|н и|о к|н к|п п|н к|т л|д";
const RZ_PAIR_SOKRS_LIST: &str =
    "т|п т|д у|е н|э p|m a|m с|г р|х с|ш з|д л|с ч|т ед|ч мн|ч повел|накл";
const RZ_INITIALS_LIST: &str = "дж ed вс";

static RZ_HEAD_SOKRS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| RZ_HEAD_SOKRS_LIST.split(' ').collect());
static RZ_SOKRS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut set: HashSet<&'static str> = RZ_SOKRS_LIST.split(' ').collect();
    set.extend(RZ_HEAD_SOKRS.iter().copied());
    set
});
static RZ_HEAD_PAIR_SOKRS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| RZ_HEAD_PAIR_SOKRS_LIST.split(' ').collect());
static RZ_PAIR_SOKRS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut set: HashSet<&'static str> = RZ_PAIR_SOKRS_LIST.split(' ').collect();
    set.extend(RZ_HEAD_PAIR_SOKRS.iter().copied());
    set
});
static RZ_INITIALS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| RZ_INITIALS_LIST.split(' ').collect());

// --- Регексы (docs/scan.js:157-170, 262-265) -------------------------------

fn compile(pattern: &str) -> Regex {
    // Паттерны здесь статические и простые (без lookaround/backreference),
    // ошибка компиляции — баг в этом файле, не во входных данных хоста.
    // Предел возвратов объявлен тем же числом, что в markers.rs/readiness.rs
    // /burstiness.rs — порог крейта один на все модули с регексами, а не
    // умолчание зависимости (ревью ветки, Important 4).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(crate::markers::MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн segment.rs не скомпилировался: {pattern:?}: {e}"))
}

const RZ_TOK_PATTERN: &str = r"([\p{L}\p{Nl}\p{No}_]+|\p{Nd}+|[^\p{L}\p{N}_\s])";

static RZ_FIRST_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!(r"^\s*{RZ_TOK_PATTERN}")));
static RZ_LAST_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!(r"{RZ_TOK_PATTERN}\s*$")));
static RZ_TOKEN: LazyLock<Regex> = LazyLock::new(|| compile(RZ_TOK_PATTERN));
static RZ_WORD: LazyLock<Regex> = LazyLock::new(|| compile(r"[\p{L}\p{Nl}\p{No}_]+|\p{Nd}+"));
static RZ_PAIR_SOKR: LazyLock<Regex> =
    LazyLock::new(|| compile(r"([\p{L}\p{N}_])\s*\.\s*([\p{L}\p{N}_])\s*$"));
static RZ_SMILE_PREFIX: LazyLock<Regex> = LazyLock::new(|| compile(r"^\s*[=:;]-?[)(]{1,3}"));
static RZ_ALPHA: LazyLock<Regex> = LazyLock::new(|| compile(r"^\p{L}+$"));
// str.isdigit(): десятичные цифры Unicode плюс явно перечисленные надстрочные,
// подстрочные и обведённые кружком/скобкой (docs/scan.js:170) — не
// char::is_numeric() (шире: дроби, числовые буквы) и не is_ascii_digit()
// (уже: только ASCII 0-9). Кодовые точки сверены скриптом на docs/scan.js,
// см. task-4-report.md.
static RZ_DIGIT_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^[\p{Nd}\u{00B2}\u{00B3}\u{00B9}\u{1369}-\u{1371}\u{19DA}\u{2070}\u{2074}-\u{2079}\u{2080}-\u{2089}\u{2460}-\u{2468}\u{2474}-\u{247C}\u{2488}-\u{2490}\u{24EA}\u{24F5}-\u{24FD}\u{24FF}\u{2776}-\u{277E}\u{2780}-\u{2788}\u{278A}-\u{2792}\u{10A40}-\u{10A43}\u{10E60}-\u{10E68}\u{11052}-\u{1105A}\u{1F100}-\u{1F10A}]+$",
    )
});
// (?i) — как флаг "i" в docs/scan.js:263; регекс сам охватывает и кириллицу,
// и латиницу регистронезависимо (как уже делают паттерны в lang::ru::rules).
static RZ_ATOM: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)([а-яё]+)|([a-z]+)|(\p{Nd}+)|(\S)"));
static RZ_SMILE: LazyLock<Regex> = LazyLock::new(|| compile(r"^[=:;]-?[)(]{1,3}$"));

/// `WORD_CHAR` (docs/scan.js:265) — буквы кириллицы/латиницы и ASCII-цифры,
/// без Unicode-классов: набор литеральный, регекс тут не нужен.
fn has_word_char(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_ascii_digit() || matches!(c, '\u{0410}'..='\u{042F}' | '\u{0430}'..='\u{044F}' | '\u{0401}' | '\u{0451}' | 'A'..='Z' | 'a'..='z'))
}

// --- Предикаты токенов (docs/scan.js:171-175) ------------------------------

/// `"X".includes(token)` из JS, но без ловушки `"".contains("")==true`:
/// `None`/пустой токен никогда не считается найденным.
fn str_contains_token(hay: &str, token: Option<&str>) -> bool {
    match token {
        Some(t) if !t.is_empty() => hay.contains(t),
        _ => false,
    }
}

fn is_alpha(t: Option<&str>) -> bool {
    t.is_some_and(|s| RZ_ALPHA.is_match(s).expect(LINEAR_ENGINE_ONLY))
}

fn is_digit_token(t: Option<&str>) -> bool {
    t.is_some_and(|s| RZ_DIGIT_CLASS.is_match(s).expect(LINEAR_ENGINE_ONLY))
}

/// `t !== t.toUpperCase() && t === t.toLowerCase()` — семантика
/// «регистр меняется при подъёме и не меняется при опускании», а не
/// посимвольная unicode-категория (для строки без букв обе половины дают
/// `false`, как и в JS). См. «ловушка 3» в doc-комментарии модуля.
fn is_lower(t: Option<&str>) -> bool {
    match t {
        Some(s) => s != s.to_uppercase() && s == s.to_lowercase(),
        None => false,
    }
}

fn is_upper(t: Option<&str>) -> bool {
    match t {
        Some(s) => s != s.to_lowercase() && s == s.to_uppercase(),
        None => false,
    }
}

fn is_lower_alpha(t: Option<&str>) -> bool {
    is_alpha(t) && is_lower(t)
}

fn is_sokr(t: Option<&str>) -> bool {
    is_digit_token(t) || !is_alpha(t) || is_lower(t)
}

fn is_bullet(t: &str) -> bool {
    is_digit_token(Some(t))
        || ".)".contains(t)
        || "\u{00A7}абвгдеabcdef".contains(t.to_lowercase().as_str())
        || (!t.is_empty() && t.chars().all(|c| "IVXML".contains(c)))
}

// --- Разделитель и правила razdel (docs/scan.js:176-224) -------------------

/// Один найденный разделитель предложения с окружением в 10 символов с
/// каждой стороны (`docs/scan.js`: объект `sp`). Поля — срезы исходного
/// текста (байтовые по построению, кодоточечные по смыслу окна).
struct Delim<'a> {
    text: &'a str,
    left: &'a str,
    right: &'a str,
    left_token: Option<&'a str>,
    right_token: Option<&'a str>,
    /// Char-индекс начала разделителя — конец текущего буфера предложения
    /// на момент принятия решения (нужен правилу `list_item`).
    start_char: usize,
    end_char: usize,
}

fn first_token(s: &str) -> Option<&str> {
    RZ_FIRST_TOKEN
        .captures(s)
        .expect(LINEAR_ENGINE_ONLY)?
        .get(1)
        .map(|m| m.as_str())
}

fn last_token(s: &str) -> Option<&str> {
    RZ_LAST_TOKEN
        .captures(s)
        .expect(LINEAR_ENGINE_ONLY)?
        .get(1)
        .map(|m| m.as_str())
}

/// `closeBound` (docs/scan.js:175): кавычка/скобка закрывает предложение,
/// только если слева не стоит собственный конец предложения.
fn close_bound(d: &Delim) -> Option<bool> {
    if str_contains_token(RZ_ENDINGS, d.left_token) {
        None
    } else {
        Some(true)
    }
}

/// `empty_side`.
fn rule_empty_side(d: &Delim, _buffer: &str) -> Option<bool> {
    (d.left_token.is_none() || d.right_token.is_none()).then_some(true)
}

/// `no_space_prefix`.
fn rule_no_space_prefix(d: &Delim, _buffer: &str) -> Option<bool> {
    (!d.right.starts_with(char::is_whitespace)).then_some(true)
}

/// `lower_right`.
fn rule_lower_right(d: &Delim, _buffer: &str) -> Option<bool> {
    is_lower_alpha(d.right_token).then_some(true)
}

/// `delimiter_right`.
fn rule_delimiter_right(d: &Delim, _buffer: &str) -> Option<bool> {
    if str_contains_token(RZ_GENERIC_QUOTES, d.right_token) {
        return None;
    }
    (str_contains_token(RZ_DELIMITERS, d.right_token)
        || RZ_SMILE_PREFIX.is_match(d.right).expect(LINEAR_ENGINE_ONLY))
    .then_some(true)
}

/// `sokr_left`.
fn rule_sokr_left(d: &Delim, _buffer: &str) -> Option<bool> {
    if d.text != "." {
        return None;
    }
    if let Some(caps) = RZ_PAIR_SOKR.captures(d.left).expect(LINEAR_ENGINE_ONLY) {
        let g1 = caps
            .get(1)
            .expect("группа 1 обязательна в RZ_PAIR_SOKR")
            .as_str()
            .to_lowercase();
        let g2 = caps
            .get(2)
            .expect("группа 2 обязательна в RZ_PAIR_SOKR")
            .as_str()
            .to_lowercase();
        let pair = format!("{g1}|{g2}");
        if RZ_HEAD_PAIR_SOKRS.contains(pair.as_str()) {
            return Some(true);
        }
        if RZ_PAIR_SOKRS.contains(pair.as_str()) {
            return is_sokr(d.right_token).then_some(true);
        }
    }
    let left = d.left_token?.to_lowercase();
    (RZ_HEAD_SOKRS.contains(left.as_str())
        || (RZ_SOKRS.contains(left.as_str()) && is_sokr(d.right_token)))
    .then_some(true)
}

/// `inside_pair_sokr`.
fn rule_inside_pair_sokr(d: &Delim, _buffer: &str) -> Option<bool> {
    if d.text != "." {
        return None;
    }
    let pair = format!(
        "{}|{}",
        d.left_token?.to_lowercase(),
        d.right_token?.to_lowercase()
    );
    RZ_PAIR_SOKRS.contains(pair.as_str()).then_some(true)
}

/// `initials_left`: инициал — одна заглавная буква («А.»), аббревиатура
/// вроде «НДФЛ.» им не считается (`Array.from(t).length === 1`, счёт по
/// символам, не по байтам).
fn rule_initials_left(d: &Delim, _buffer: &str) -> Option<bool> {
    if d.text != "." {
        return None;
    }
    let t = d.left_token?;
    ((is_upper(Some(t)) && t.chars().count() == 1)
        || RZ_INITIALS.contains(t.to_lowercase().as_str()))
    .then_some(true)
}

/// `list_item`: «2.», «8.1.», «б)» — буфер целиком состоит из «буллет»-
/// токенов (цифры, римские числа, буквы-маркеры) и не длиннее 20 символов.
fn rule_list_item(d: &Delim, buffer: &str) -> Option<bool> {
    if d.text != "." && d.text != ")" {
        return None;
    }
    if buffer.chars().count() > 20 {
        return None;
    }
    for m in RZ_TOKEN.find_iter(buffer) {
        match m {
            Ok(m) if is_bullet(m.as_str()) => {}
            _ => return None,
        }
    }
    Some(true) // пустой буфер — .every() на [] в JS тоже true
}

/// `close_quote`.
fn rule_close_quote(d: &Delim, _buffer: &str) -> Option<bool> {
    if !RZ_QUOTES.contains(d.text) {
        return None;
    }
    if RZ_CLOSE_QUOTES.contains(d.text) {
        return close_bound(d);
    }
    if RZ_GENERIC_QUOTES.contains(d.text) {
        return if d.left.ends_with(char::is_whitespace) {
            Some(true)
        } else {
            close_bound(d)
        };
    }
    None
}

/// `close_bracket`.
fn rule_close_bracket(d: &Delim, _buffer: &str) -> Option<bool> {
    if RZ_CLOSE_BRACKETS.contains(d.text) {
        close_bound(d)
    } else {
        None
    }
}

/// `dash_right`: «князь? — спросила» — после разделителя идёт тире, а за
/// тире слово со строчной буквы: реплика с атрибуцией, не конец абзаца.
fn rule_dash_right(d: &Delim, _buffer: &str) -> Option<bool> {
    if !str_contains_token(RZ_DASHES, d.right_token) {
        return None;
    }
    let m = RZ_WORD.find(d.right).expect(LINEAR_ENGINE_ONLY)?;
    is_lower_alpha(Some(m.as_str())).then_some(true)
}

type Rule = fn(&Delim, &str) -> Option<bool>;

/// 11 правил razdel в исходном порядке (docs/scan.js:177-224). Первое,
/// вернувшее `Some(true)`, останавливает перебор и склеивает буфер; если ни
/// одно не сработало — на этом месте граница предложения.
const RULES: [Rule; 11] = [
    rule_empty_side,
    rule_no_space_prefix,
    rule_lower_right,
    rule_delimiter_right,
    rule_sokr_left,
    rule_inside_pair_sokr,
    rule_initials_left,
    rule_list_item,
    rule_close_quote,
    rule_close_bracket,
    rule_dash_right,
];

fn should_glue(d: &Delim, buffer: &str) -> bool {
    RULES.iter().any(|rule| rule(d, buffer) == Some(true))
}

// --- sentences (docs/scan.js:225-249) --------------------------------------

/// Срез текста по char-индексам `[a, b)` через таблицу байтовых смещений
/// `byte_of` (длина `byte_of == n + 1`, где `n` — число символов в `text`).
fn char_slice<'a>(text: &'a str, byte_of: &[usize], a: usize, b: usize) -> &'a str {
    let n = byte_of.len() - 1;
    let a = a.min(n);
    let b = b.max(a).min(n);
    &text[byte_of[a]..byte_of[b]]
}

/// `step()` из `docs/scan.js:226-232`: решает судьбу буфера, накопленного
/// ДО разделителя `pending` (если он уже есть), перед тем как подвинуть
/// границу сегмента на `prev_now`. `have_buffer` — был ли вообще отдан хотя
/// бы один кусок текста (в JS это `buffer === null`).
#[allow(clippy::too_many_arguments)]
fn advance(
    text: &str,
    byte_of: &[usize],
    prev_now: usize,
    have_buffer: &mut bool,
    seg_start: &mut usize,
    pending: &mut Option<Delim>,
    ranges: &mut Vec<(usize, usize)>,
) {
    if !*have_buffer {
        *have_buffer = true;
        *seg_start = prev_now;
        return;
    }
    let d = pending
        .take()
        .expect("have_buffer=true подразумевает уже найденный разделитель");
    let buffer = char_slice(text, byte_of, *seg_start, d.start_char);
    if !should_glue(&d, buffer) {
        ranges.push((*seg_start, d.end_char));
        *seg_start = prev_now;
    }
}

/// Разбивает текст на предложения — порт `Segmenter.segment` из
/// `razdel/segmenters/base.py` через `docs/scan.js:225-249`. Границы — срезы
/// исходного `text` (байтовые, попадают на границы символов), не копии.
pub fn sentences(text: &str) -> Vec<&str> {
    let cps: Vec<char> = text.chars().collect();
    let n = cps.len();
    let mut byte_of = Vec::with_capacity(n + 1);
    let mut acc = 0usize;
    for c in &cps {
        byte_of.push(acc);
        acc += c.len_utf8();
    }
    byte_of.push(text.len());

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut seg_start = 0usize;
    let mut have_buffer = false;
    let mut pending: Option<Delim> = None;
    let mut prev = 0usize;

    let mut i = 0usize;
    while i < n {
        let mut len = 0usize;
        if matches!(cps[i], '=' | ':' | ';') {
            let j = if cps.get(i + 1) == Some(&'-') {
                i + 2
            } else {
                i + 1
            };
            let mut k = 0usize;
            while k < 3 && matches!(cps.get(j + k), Some(')') | Some('(')) {
                k += 1;
            }
            if k > 0 {
                len = j + k - i;
            }
        }
        if len == 0 && RZ_DELIMITERS.contains(cps[i]) {
            len = 1;
        }
        if len == 0 {
            i += 1;
            continue;
        }

        advance(
            text,
            &byte_of,
            prev,
            &mut have_buffer,
            &mut seg_start,
            &mut pending,
            &mut ranges,
        );

        let delim_start = i;
        let delim_end = i + len;
        let left = char_slice(text, &byte_of, delim_start.saturating_sub(10), delim_start);
        let delimiter = char_slice(text, &byte_of, delim_start, delim_end);
        let right = char_slice(text, &byte_of, delim_end, delim_end + 10);
        pending = Some(Delim {
            text: delimiter,
            left,
            right,
            left_token: last_token(left),
            right_token: first_token(right),
            start_char: delim_start,
            end_char: delim_end,
        });

        prev = delim_end;
        i = delim_end;
    }
    advance(
        text,
        &byte_of,
        prev,
        &mut have_buffer,
        &mut seg_start,
        &mut pending,
        &mut ranges,
    );
    ranges.push((seg_start, n));

    ranges
        .into_iter()
        .map(|(a, b)| char_slice(text, &byte_of, a, b).trim())
        .collect()
}

// --- count_words (docs/scan.js:262-302) -------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum AtomKind {
    Ru,
    Lat,
    Int,
    Punct,
    Other,
}

struct Atom<'a> {
    text: &'a str,
    kind: AtomKind,
    start: usize,
}

fn atoms_of(s: &str) -> Vec<Atom<'_>> {
    let mut out = Vec::new();
    for caps in RZ_ATOM.captures_iter(s) {
        let caps = caps.expect(LINEAR_ENGINE_ONLY);
        let m = caps.get(0).expect("матч RZ_ATOM всегда непустой");
        let kind = if caps.get(1).is_some() {
            AtomKind::Ru
        } else if caps.get(2).is_some() {
            AtomKind::Lat
        } else if caps.get(3).is_some() {
            AtomKind::Int
        } else if RZ_PUNCTS.contains(m.as_str()) {
            AtomKind::Punct
        } else {
            AtomKind::Other
        };
        out.push(Atom {
            text: m.as_str(),
            kind,
            start: m.start(),
        });
    }
    out
}

fn is_word_kind(kind: AtomKind) -> bool {
    matches!(kind, AtomKind::Other | AtomKind::Ru | AtomKind::Lat)
}

/// Общая форма правил 2+1+1+2 (`tokenize.py`, docs/scan.js:270-276): если
/// один из двух атомов на стыке — символ-разделитель (дефис/`_`/`.`,`/`//\`),
/// смотрим на пару атомов ПО ТУ СТОРОНУ разделителя.
fn rule2112(
    atoms: &[Atom],
    k: usize,
    is_delim: impl Fn(&str) -> bool,
    ok: impl Fn(&Atom, &Atom) -> bool,
) -> bool {
    let l1 = &atoms[k - 1];
    let r1 = &atoms[k];
    let pair = if is_delim(l1.text) {
        (k.checked_sub(2).map(|idx| &atoms[idx]), Some(r1))
    } else if is_delim(r1.text) {
        (Some(l1), atoms.get(k + 1))
    } else {
        return false;
    };
    matches!(pair, (Some(l), Some(r)) if ok(l, r))
}

fn no_punct(l: &Atom, r: &Atom) -> bool {
    l.kind != AtomKind::Punct && r.kind != AtomKind::Punct
}

fn both_int(l: &Atom, r: &Atom) -> bool {
    l.kind == AtomKind::Int && r.kind == AtomKind::Int
}

/// Правила склейки атомов на стыке `k-1 | k` (`tokenize.py`): дефис,
/// подчёркивание, дробное число, дробь, смайлы/многоточия/`--`/`**`, любой
/// символ рядом со словом (`OTHER`), `yahoo!`.
fn rz_join(atoms: &[Atom], k: usize, buffer: &str) -> bool {
    let l1 = &atoms[k - 1];
    let r1 = &atoms[k];

    if rule2112(atoms, k, |t| RZ_DASHES.contains(t), no_punct) {
        return true;
    }
    if rule2112(atoms, k, |t| t == "_", no_punct) {
        return true;
    }
    if rule2112(atoms, k, |t| t == "." || t == ",", both_int) {
        return true;
    }
    if rule2112(atoms, k, |t| t == "/" || t == "\\", both_int) {
        return true;
    }

    if l1.kind == AtomKind::Punct && r1.kind == AtomKind::Punct {
        let mut combo = String::with_capacity(buffer.len() + r1.text.len());
        combo.push_str(buffer);
        combo.push_str(r1.text);
        if RZ_SMILE.is_match(&combo).expect(LINEAR_ENGINE_ONLY) {
            return true;
        }
        if RZ_ENDINGS.contains(l1.text) && RZ_ENDINGS.contains(r1.text) {
            return true;
        }
        if (l1.text == "-" && r1.text == "-") || (l1.text == "*" && r1.text == "*") {
            return true;
        }
    }

    if l1.kind == AtomKind::Other && is_word_kind(r1.kind) {
        return true;
    }
    if is_word_kind(l1.kind) && r1.kind == AtomKind::Other {
        return true;
    }

    l1.text.to_lowercase() == "yahoo" && r1.text == "!"
}

/// Все токены текста — порт `razdel.tokenize` (`tokenize.py`): та же разбивка
/// на атомы и те же правила склейки на стыках (`rz_join`), что у
/// [`count_words`], но здесь возвращается сама подстрока каждого токена, а не
/// её счёт. Нужен только `morphology.rs`: Python `morph_stats` зовёт
/// `razdel.tokenize(text)` на ЦЕЛОМ тексте (не на предложении, как
/// `count_words`), и обратно отдаёт каждый токен — включая пунктуацию, её
/// отфильтровывает уже вызывающая сторона (`_is_cyrillic_word`).
///
/// Склеенные атомы всегда образуют непрерывный срез исходного текста: правило
/// склейки проверяет смежность байтовых смещений (`glued`), поэтому вместо
/// накопления `String` здесь достаточно двигать границы `[buf_start,
/// buf_end)` и в конце резать `text` один раз на токен — без копий.
///
/// Публична ради `humanizer-gram` (соседний крейт): проверкам согласования
/// нужно byte-смещение каждого токена в исходном тексте — чтобы указывать
/// место находки, а не только её текст. `tokenize` — тот же обход без
/// смещений, выражен через эту функцию, чтобы обход текста остался один.
///
/// Без `#[cfg(feature = "morphology")]`, в отличие от `tokenize`: модуль
/// `segment` целиком уже под фичей `"ru"` (не требует словаря `rs-morphy4`,
/// только `fancy-regex`), а сама функция не зовёт ничего морфологического —
/// ограничивать её `morphology` незачем, `humanizer-gram` должен дотянуться
/// до неё и без этой фичи.
pub fn tokenize_spans(text: &str) -> Vec<(usize, &str)> {
    let atoms = atoms_of(text);
    let mut tokens = Vec::new();
    let mut buf_start = 0usize;
    let mut buf_end = 0usize;
    let mut have_buf = false;
    for (k, a) in atoms.iter().enumerate() {
        let glued = k > 0 && {
            let prev = &atoms[k - 1];
            prev.start + prev.text.len() == a.start
        };
        if glued && rz_join(&atoms, k, &text[buf_start..buf_end]) {
            buf_end = a.start + a.text.len();
            continue;
        }
        if have_buf {
            tokens.push((buf_start, &text[buf_start..buf_end]));
        }
        buf_start = a.start;
        buf_end = a.start + a.text.len();
        have_buf = true;
    }
    if have_buf {
        tokens.push((buf_start, &text[buf_start..buf_end]));
    }
    tokens
}

#[cfg(feature = "morphology")]
pub(crate) fn tokenize(text: &str) -> Vec<&str> {
    tokenize_spans(text)
        .into_iter()
        .map(|(_, tok)| tok)
        .collect()
}

/// Счёт слов в предложении — порт `countWords` (`docs/scan.js:293-302`),
/// зеркало `burstiness._word_count` (razdel.tokenize + фильтр по
/// буквам/цифрам). «рабочий/учебный» — два слова (дробь не склеивает буквы),
/// «IT-хаба» — одно (дефис склеивает), «Уважаемый(ая)» — два (скобка не
/// входит ни в одно правило склейки — ни дефис, ни `_`, ни числа, ни `OTHER`,
/// так как сама классифицирована как `PUNCT`, а не `OTHER`).
pub fn count_words(sentence: &str) -> usize {
    let atoms = atoms_of(sentence);
    let mut words = 0usize;
    let mut buffer = String::new();
    for (k, a) in atoms.iter().enumerate() {
        let glued = k > 0 && {
            let prev = &atoms[k - 1];
            prev.start + prev.text.len() == a.start
        };
        if glued && rz_join(&atoms, k, &buffer) {
            buffer.push_str(a.text);
            continue;
        }
        if has_word_char(&buffer) {
            words += 1;
        }
        buffer.clear();
        buffer.push_str(a.text);
    }
    if has_word_char(&buffer) {
        words += 1;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_spans_offsets_point_into_the_text() {
        let text = "Уважаемый Иван, 5 экземпляров";
        for (at, tok) in tokenize_spans(text) {
            assert_eq!(&text[at..at + tok.len()], tok);
        }
    }
}
