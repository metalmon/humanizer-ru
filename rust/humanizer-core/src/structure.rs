//! Структурные метрики уровня документа: burstiness абзацев и listicle-сигнатура.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/structure.py` правило в
//! правило. Дополняет `burstiness.rs` (там ритм ПРЕДЛОЖЕНИЙ) метриками уровня
//! ДОКУМЕНТА: одинаковая длина абзацев и засилье списков выдают шаблонную
//! генерацию, даже когда каждое предложение по отдельности вычищено.
//!
//! `title_case_headings` в этой задаче считается БЕЗ морфологии: полная ветка
//! Python (`_is_common_noun_capitalized`) зовёт `pymorphy3` (`is_known` +
//! теги имени собственного), а морфология в этом крейте приходит только в
//! задаче 8. До тех пор предикат ниже после проверок «с заглавной» и «не
//! служебное слово» всегда отвечает «нет» — значит `title_case_headings`
//! всегда 0, и задача 8 подставит вместо `false` настоящий разбор. Поле
//! исключено из сверки с Python в харнессе (`scripts/test_rust_parity.py`,
//! `ModuleSpec.exclude`) — задача 8 вернёт его в сравнение.
//!
//! Абзацы режутся по `\n\s*\n`, как `re.split` в Python: это НЕ `str::split`
//! по пустой строке — `\s` внутри может поглотить несколько пустых строк или
//! строку из одних пробелов между двумя `\n`, и ровно так же устроено здесь
//! через regex (`fancy-regex`, без lookaround/backreference, обычный
//! `find_iter` вместо отсутствующего в крейте метода `split`).
//!
//! `text.splitlines()` Python режет не только по `\n`, но и по CR и ряду
//! Unicode-разделителей строк — в этом модуле (как и в `markdown.rs`) строки
//! режутся по `\n` (`\r`, если есть, остаётся хвостом строки и срезается
//! вместе с прочими пробелами там, где Python делает `rstrip`/`strip`).
//! Единственное наблюдаемое расхождение — текст с ОДИНОКИМ `\r` без `\n`
//! (вне корпуса сверки, где CRLF уже нормализован харнессом в LF) — находка,
//! не часть этой задачи.

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::burstiness::{population_stdev, pyround};
use crate::segment::sentences;

// Пороги `PARA_CV_AI`/`PARA_MIN_COUNT`/`LISTICLE_SHARE_AI`/`LISTICLE_MIN_ITEMS`
// из `lang::ru::rules::structure` в Python нужны только `structure_verdict`
// (вердикт/презентация), которого нет в интерфейсе этой задачи — метрики
// `structure_stats`/`is_truncated` их не используют. Уже проверено, что в
// `rules.rs` эти константы присутствуют (см. отчёт), на случай будущей задачи.

/// Метрики структуры документа (`structure.py:StructureStats`).
#[derive(Debug, Clone, Copy, PartialEq)]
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

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern)
        .unwrap_or_else(|e| panic!("паттерн structure.rs не скомпилировался: {pattern:?}: {e}"))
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

fn find_words(s: &str) -> Vec<&str> {
    WORD_RE
        .find_iter(s)
        .filter_map(|m| m.ok())
        .map(|m| m.as_str())
        .collect()
}

/// Непересекающиеся куски `text`, разрезанного по `\n\s*\n` (`re.split`).
fn split_blank_lines(text: &str) -> Vec<&str> {
    static PARA_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| compile(r"\n\s*\n"));
    let mut pieces = Vec::new();
    let mut last = 0usize;
    for found in PARA_SPLIT_RE.find_iter(text) {
        let Ok(m) = found else { break };
        pieces.push(&text[last..m.start()]);
        last = m.end();
    }
    pieces.push(&text[last..]);
    pieces
}

/// Слово с заглавной, которое словарь знает как нарицательное: «Жизнь»,
/// «Образование». Без морфологии (см. doc-комментарий модуля) после проверок
/// регистра и служебных слов всегда «нет» — задача 8 подставит сюда разбор.
fn is_common_noun_capitalized(word: &str) -> bool {
    let is_upper_first = word.chars().next().is_some_and(|c| c.is_uppercase());
    if !is_upper_first {
        return false;
    }
    if STOPWORDS.contains(&word.to_lowercase().as_str()) {
        return false;
    }
    // Здесь Python зовёт get_morph().parse(...) и проверяет is_known плюс
    // _PROPER_TAGS. Задача 8.
    false
}

/// Заголовки, где с заглавной стоит не только первое слово: «Ранняя Жизнь и
/// Образование». В русском так не пишут, это калька с английского.
pub fn count_title_case_headings(text: &str) -> usize {
    let lines: Vec<&str> = text.split('\n').collect();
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
            && !LIST_RE.is_match(raw).unwrap_or(false);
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
    let lines: Vec<&str> = text
        .split('\n')
        .map(str::trim_end)
        .filter(|ln| !ln.trim().is_empty())
        .collect();
    let Some(&last) = lines.last() else {
        return false;
    };
    if last.starts_with('#')
        || LIST_RE.is_match(last).unwrap_or(false)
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

    let lines: Vec<&str> = text
        .split('\n')
        .filter(|ln| !ln.trim().is_empty())
        .collect();
    let list_items = lines
        .iter()
        .filter(|ln| LIST_RE.is_match(ln).unwrap_or(false))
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
