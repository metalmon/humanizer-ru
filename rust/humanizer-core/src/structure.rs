//! Структурные метрики уровня документа: burstiness абзацев и listicle-сигнатура.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/structure.py` правило в
//! правило. Дополняет `burstiness.rs` (там ритм ПРЕДЛОЖЕНИЙ) метриками уровня
//! ДОКУМЕНТА: одинаковая длина абзацев и засилье списков выдают шаблонную
//! генерацию, даже когда каждое предложение по отдельности вычищено.
//!
//! `title_case_headings` зовёт морфологию (задача 8, `morphology.rs`): полная
//! ветка Python (`_is_common_noun_capitalized`) смотрит `is_known` и теги
//! имени собственного (`Name`/`Surn`/`Geox`/`Orgn`/`Patr`) у `pymorphy3`.
//! Под фичей `morphology` предикат ниже зовёт `crate::morphology`; без неё
//! (сборка `--features ru` без `morphology`) разбора слов нет вовсе — ветка
//! после проверок «с заглавной» и «не служебное слово» отвечает «нет», как
//! было до задачи 8, так что `title_case_headings` даёт 0, а не падает на
//! отсутствующем модуле. Поле больше не исключено из сверки с Python в
//! харнессе (`scripts/test_rust_parity.py`) — задача 8 сняла исключение.
//!
//! Абзацы режутся по `\n\s*\n`, как `re.split` в Python: это НЕ `str::split`
//! по пустой строке — `\s` внутри может поглотить несколько пустых строк или
//! строку из одних пробелов между двумя `\n`, и ровно так же устроено здесь
//! через regex (`fancy-regex`, без lookaround/backreference, обычный
//! `find_iter` вместо отсутствующего в крейте метода `split`).
//!
//! `count_title_case_headings`, `is_truncated` и подсчёт строк-пунктов списка
//! в `structure_stats` режут текст на строки через `split_python_lines` —
//! порт `str.splitlines()` Python, а не `str::split('\n')`: Python считает
//! границей строки не только `\n`, но и `\r`, `\r\n` (ОДНОЙ границей, не
//! двумя), `\v` (`\x0b`), `\f` (`\x0c`), `\x1c`, `\x1d`, `\x1e`, NEL (`\u{85}`),
//! LS (`\u{2028}`) и PS (`\u{2029}`). Это не экзотика: LS/PS переживают
//! копирование текста из веб-страниц и rich-text редакторов. Разница заметна
//! не только в побочных полях — она переворачивает `is_truncated`: текст
//! «...хватило слов.\u{2028}Коротко тут» без единого `\n` Python считает
//! НЕоборванным (`splitlines()` видит «Коротко тут» отдельной короткой
//! строкой и попадает под исключение «меньше 4 слов»), а `split('\n')` видел
//! бы его одной длинной строкой без знака конца предложения — `is_truncated`
//! дал бы `true` (измерено и заведено регрессией, см. task-5-report.md,
//! Important 2). `markdown.rs` сюда не относится: соответствующий ему
//! `_classify` в `markdown.py` сам режет через `text.split("\n")`, не
//! `splitlines()`, так что `markdown.rs`'s `split('\n')` уже верен.
//!
//! Абзацы режутся отдельно, по `\n\s*\n` (`re.split` в Python, см.
//! `split_blank_lines`) — это именно буквальный `\n`, Python тоже не зовёт
//! тут `splitlines()`, так что `split_python_lines` сюда не подставляется.

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::burstiness::{compile, population_stdev, pyround};
use crate::markers::LINEAR_ENGINE_ONLY;
use crate::segment::sentences;

// Пороги `PARA_CV_AI`/`PARA_MIN_COUNT`/`LISTICLE_SHARE_AI`/`LISTICLE_MIN_ITEMS`
// из `lang::ru::rules::structure` в Python нужны только `structure_verdict`
// (вердикт/презентация), которого нет в интерфейсе этой задачи — метрики
// `structure_stats`/`is_truncated` их не используют. Уже проверено, что в
// `rules.rs` эти константы присутствуют (см. отчёт), на случай будущей задачи.

/// Метрики структуры документа (`structure.py:StructureStats`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StructureStats {
    /// Число непустых абзацев (разделитель — пустая строка).
    pub paragraphs: usize,
    /// Средняя длина абзаца в предложениях.
    pub para_mean_sent: f64,
    /// Коэффициент вариации длин абзацев (burstiness абзацев).
    pub para_cv: f64,
    /// Строк-пунктов списка.
    pub list_items: usize,
    /// Доля строк-пунктов среди непустых строк.
    pub listicle_share: f64,
    /// Заголовки в английском Title Case (паттерн #56). См. doc-комментарий
    /// модуля — без морфологии всегда 0.
    pub title_case_headings: usize,
    /// Текст оборван на полуслове (паттерн #57).
    pub truncated_ending: bool,
}

/// Строка-пункт списка: маркер «- * •» или «1. / 1)» в начале строки.
static LIST_RE: LazyLock<Regex> = LazyLock::new(|| compile(r"^\s*(?:[-*•]|\d+[.)])\s+\S"));
/// Слово кириллицей для разбора заголовков (дефис внутри слова не рвёт его).
static WORD_RE: LazyLock<Regex> = LazyLock::new(|| compile(r"[А-Яа-яЁё][А-Яа-яЁё-]*"));

/// Служебные слова в заголовках пишутся строчными и в английском Title Case,
/// поэтому их регистр ничего не говорит.
const STOPWORDS: &[&str] = &[
    "и", "в", "на", "с", "к", "по", "для", "из", "о", "об", "а", "но", "или", "у", "за",
];

/// Теги имени собственного (OpenCorpora, `structure.py:_PROPER_TAGS`) —
/// заглавная буква у слова с одним из них законна, в счёт `title_case_headings`
/// не идёт. Как и `STOPWORDS` выше, не генератор задачи 2: `_PROPER_TAGS` —
/// не калиброванный порог, а список имени граммем, которого нет в
/// `lang::ru::rules` (найдено и перенесено вручную, как и `STOPWORDS`).
///
/// `pub(crate)`, не приватная: `facts.py:_is_proper` (задача 5 этапа 2)
/// сверяет те же пять тегов для той же цели (законная заглавная буква, а не
/// одна и та же проверка, переписанная второй копией) — состав сверен
/// словно построчно между `facts.py` и `structure.py` (задача 1 этапа 2,
/// риск расхождения измерен и равен нулю).
#[cfg(feature = "morphology")]
pub(crate) const PROPER_TAGS: &[&str] = &["Name", "Surn", "Geox", "Orgn", "Patr"];

fn find_words(s: &str) -> Vec<&str> {
    WORD_RE
        .find_iter(s)
        .map(|m| m.expect(LINEAR_ENGINE_ONLY).as_str())
        .collect()
}

/// Разделители `str.splitlines()` Python (см. doc-комментарий модуля).
fn is_line_terminator(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// Порт `str.splitlines()` без `keepends` (терминаторы в результат не
/// попадают, как и в Python по умолчанию). `\r\n` — ОДНА граница, не две:
/// после одинокого `\r` подглядываем следующий символ и, если это `\n`,
/// поглощаем оба. Текст без завершающего терминатора не даёт хвостовой
/// пустой строки (`"a\n".splitlines() == ["a"]`, не `["a", ""]`) — и пустой
/// вход даёт пустой список (`"".splitlines() == []`), а не список из одной
/// пустой строки, как было бы у `"".split('\n')`.
fn split_python_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some(&(idx, c)) = chars.peek() {
        if is_line_terminator(c) {
            lines.push(&text[start..idx]);
            chars.next();
            let mut end = idx + c.len_utf8();
            if c == '\r' {
                if let Some(&(idx2, '\n')) = chars.peek() {
                    chars.next();
                    end = idx2 + '\n'.len_utf8();
                }
            }
            start = end;
        } else {
            chars.next();
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Непересекающиеся куски `text`, разрезанного по `\n\s*\n` (`re.split`).
fn split_blank_lines(text: &str) -> Vec<&str> {
    static PARA_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| compile(r"\n\s*\n"));
    let mut pieces = Vec::new();
    let mut last = 0usize;
    for found in PARA_SPLIT_RE.find_iter(text) {
        let m = found.expect(LINEAR_ENGINE_ONLY);
        pieces.push(&text[last..m.start()]);
        last = m.end();
    }
    pieces.push(&text[last..]);
    pieces
}

/// Слово с заглавной, которое словарь знает как нарицательное: «Жизнь»,
/// «Образование». Имена собственные и незнакомые словарю слова не в счёт.
/// Порт `structure.py:_is_common_noun_capitalized`.
#[cfg(feature = "morphology")]
fn is_common_noun_capitalized(word: &str) -> bool {
    let is_upper_first = word.chars().next().is_some_and(|c| c.is_uppercase());
    if !is_upper_first {
        return false;
    }
    let lower = word.to_lowercase();
    if STOPWORDS.contains(&lower.as_str()) {
        return false;
    }
    if !crate::morphology::is_known(&lower) {
        return false;
    }
    let grammemes = crate::morphology::first_parse_grammemes(&lower);
    !PROPER_TAGS.iter().any(|t| grammemes.contains(*t))
}

/// Без фичи `morphology` разбора слов нет вовсе (см. doc-комментарий модуля):
/// после проверок регистра и служебных слов ветка всегда отвечает «нет», как
/// и до задачи 8 — `title_case_headings` остаётся 0, сборка не падает.
#[cfg(not(feature = "morphology"))]
fn is_common_noun_capitalized(word: &str) -> bool {
    let is_upper_first = word.chars().next().is_some_and(|c| c.is_uppercase());
    if !is_upper_first {
        return false;
    }
    if STOPWORDS.contains(&word.to_lowercase().as_str()) {
        return false;
    }
    false
}

/// Заголовки, где с заглавной стоит не только первое слово: «Ранняя Жизнь и
/// Образование». В русском так не пишут, это калька с английского.
fn count_title_case_headings(text: &str) -> usize {
    let lines: Vec<&str> = split_python_lines(text);
    let mut hits = 0usize;
    for (i, &raw) in lines.iter().enumerate() {
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        let is_md_heading = s.starts_with('#');
        let last_ok = s.chars().next_back().is_some_and(|c| !".!?:;,".contains(c));
        let next_blank = i + 1 >= lines.len() || lines[i + 1].trim().is_empty();
        let looks_like_heading = s.chars().count() <= 80
            && last_ok
            && next_blank
            && !LIST_RE.is_match(raw).expect(LINEAR_ENGINE_ONLY);
        if !(is_md_heading || looks_like_heading) {
            continue;
        }
        let words = find_words(s);
        if words.len() < 3 {
            continue;
        }
        let capitalized_common = words[1..]
            .iter()
            .filter(|w| is_common_noun_capitalized(w))
            .count();
        if capitalized_common >= 2 {
            hits += 1;
        }
    }
    hits
}

/// Текст оборван на полуслове: модель упёрлась в лимит токенов, а человек
/// скопировал как есть. Последняя содержательная строка прозы обязана
/// заканчиваться знаком конца предложения.
pub fn is_truncated(text: &str) -> bool {
    let lines: Vec<&str> = split_python_lines(text)
        .into_iter()
        .map(str::trim_end)
        .filter(|ln| !ln.trim().is_empty())
        .collect();
    let Some(&last) = lines.last() else {
        return false;
    };
    if last.starts_with('#')
        || LIST_RE.is_match(last).expect(LINEAR_ENGINE_ONLY)
        || last.starts_with('|')
        || last.starts_with('>')
        || last.starts_with("```")
    {
        return false; // заголовок, пункт списка, таблица: пунктуация не нужна
    }
    if find_words(last).len() < 4 {
        return false; // подпись, дата, короткая пометка
    }
    const SENTENCE_END: &str = ".!?\u{2026}:\u{00BB})\"'*_";
    !last
        .chars()
        .next_back()
        .is_some_and(|c| SENTENCE_END.contains(c))
}

/// Структурные метрики документа (`structure.py:structure_stats`).
pub fn structure_stats(text: &str) -> StructureStats {
    let paras: Vec<&str> = split_blank_lines(text)
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let sent_lens: Vec<usize> = paras
        .iter()
        .map(|p| sentences(p).len())
        .filter(|&n| n > 0)
        .collect();
    let n = sent_lens.len();
    let total: usize = sent_lens.iter().sum();

    let mean = if n > 0 { total as f64 / n as f64 } else { 0.0 };
    let stdev = population_stdev(&sent_lens, mean);
    let cv = if mean != 0.0 { stdev / mean } else { 0.0 };

    let lines: Vec<&str> = split_python_lines(text)
        .into_iter()
        .filter(|ln| !ln.trim().is_empty())
        .collect();
    let list_items = lines
        .iter()
        .filter(|ln| LIST_RE.is_match(ln).expect(LINEAR_ENGINE_ONLY))
        .count();
    let share = if lines.is_empty() {
        0.0
    } else {
        list_items as f64 / lines.len() as f64
    };

    StructureStats {
        paragraphs: n,
        para_mean_sent: pyround(mean, 1),
        para_cv: pyround(cv, 3),
        list_items,
        listicle_share: pyround(share, 3),
        title_case_headings: count_title_case_headings(text),
        truncated_ending: is_truncated(text),
    }
}
