//! Границы чужого текста в Markdown: код, цитаты, короткие «ёлочки».
//!
//! Порт «правило в правило» из `skills/humanizer-ru/scripts/humanizer_metrics/markdown.py`.
//! Сканер измеряет слова автора. Листинг кода, markdown-цитата через «>» и
//! короткая цитата в ёлочках — это чужие слова, их баны и маркеры не в счёт.
//! Один построчный разбор состояния по правилам CommonMark, а не регулярка по
//! одному примеру: соседний вариант той же границы (ограда внутри строки кода,
//! закрытие оградой длиннее открывающей, продолжение цитаты без «>») иначе
//! остаётся дырой. Таблица вариантов — `scripts/test_markers.py`.
//!
//! Две проекции одного текста:
//! - lexical (`mask_foreign`): чужое заменено заглушкой [`GAP`] посимвольно,
//!   переводы строк на месте. Смещения и номера строк совпадают с исходником,
//!   фразовые регексы не склеивают слова через заглушку (она не буква).
//! - prose (`strip_foreign`): чужое вырезано целиком. Для ритма, морфологии и
//!   структуры: заглушки ломали бы длину предложений и подсчёт абзацев.
//!
//! Правила:
//! - Ограда кода: 3+ обратных кавычек или тильд с отступом до 3 пробелов в
//!   начале строки. Закрывает ограда того же символа не короче открывающей.
//!   Кавычки внутри строки кода оградой не являются. Незакрытая ограда не
//!   маскируется вовсе: для сканера ложное срабатывание дешевле спрятанного
//!   абзаца.
//! - Цитата: строка с «>» в начале (отступ до 3 пробелов). Ленивое
//!   продолжение: следующие непустые строки без «>» остаются цитатой, пока не
//!   встретится пустая строка, заголовок, пункт списка или ограда.
//! - Инлайн-код: серия обратных кавычек закрывается серией той же длины в
//!   пределах строки.
//! - Короткая цитата в ёлочках (до [`QUOTE_MAX_WORDS`] слов) заглушается
//!   только в lexical: так цитируют слово или оборот. Длинная остаётся под
//!   сканером, это прямая речь или пересказ, её маркеры на совести автора. В
//!   prose ёлочки не трогаем, они внутри предложений автора.

use fancy_regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

/// Заглушка чужого текста в lexical-проекции.
pub const GAP: char = '·';
/// Порог длины цитаты в ёлочках в словах: до него цитата считается короткой.
pub const QUOTE_MAX_WORDS: usize = 12;

static FENCE_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})(.*)$").unwrap());
static FENCE_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})\s*$").unwrap());
static QUOTE_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}>").unwrap());
// Строки, которые прерывают ленивое продолжение цитаты (CommonMark 5.1):
// заголовок, пункт списка, горизонтальная линия, ограда.
static BLOCK_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^ {0,3}(?:#{1,6}\s|[-*+]\s|\d{1,9}[.)]\s|(?:-{3,}|\*{3,}|_{3,})\s*$|`{3,}|~{3,})")
        .unwrap()
});
static INLINE_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(`+)(?!`)([^`\n]+?)\1(?!`)").unwrap());
static QUOTE_MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"«[^«»]*»").unwrap());

/// Каждый небуквенный символ строки (кроме перевода строки) заменяется на [`GAP`].
fn blank(s: &str) -> String {
    s.chars().map(|c| if c == '\n' { c } else { GAP }).collect()
}

/// Заменяет в `text` все непересекающиеся совпадения `re` на `f(совпадение)`.
fn replace_regex(re: &Regex, text: &str, f: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for caps in re.captures_iter(text) {
        let m = caps.unwrap().get(0).unwrap();
        out.push_str(&text[last..m.start()]);
        out.push_str(&f(m.as_str()));
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// Пары (первая, последняя) строк закрытых блоков кода, включая ограды.
fn fence_ranges(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let caps = match FENCE_OPEN.captures(lines[i]).unwrap() {
            Some(c) => c,
            None => {
                i += 1;
                continue;
            }
        };
        let fence = caps.get(1).unwrap().as_str();
        let info = caps.get(2).unwrap().as_str();
        let ch = fence.chars().next().unwrap();
        // Инфо-строка ограды из кавычек не может содержать кавычки (CommonMark).
        if ch == '`' && info.contains('`') {
            i += 1;
            continue;
        }
        let need = fence.chars().count();
        let mut j = i + 1;
        let mut close_at = None;
        while j < lines.len() {
            if let Some(c) = FENCE_CLOSE.captures(lines[j]).unwrap() {
                let cfence = c.get(1).unwrap().as_str();
                if cfence.chars().next().unwrap() == ch && cfence.chars().count() >= need {
                    close_at = Some(j);
                    break;
                }
            }
            j += 1;
        }
        match close_at {
            None => i += 1, // незакрытая ограда: обычная строка
            Some(j) => {
                ranges.push((i, j));
                i = j + 1;
            }
        }
    }
    ranges
}

fn quote_lines(lines: &[&str], in_code: &HashSet<usize>) -> HashSet<usize> {
    let mut quoted = HashSet::new();
    let mut inside = false;
    for (i, line) in lines.iter().enumerate() {
        if in_code.contains(&i) {
            inside = false;
            continue;
        }
        if QUOTE_LINE.is_match(line).unwrap() {
            inside = true;
            quoted.insert(i);
        } else if inside && !line.trim().is_empty() && !BLOCK_START.is_match(line).unwrap() {
            quoted.insert(i); // ленивое продолжение абзаца цитаты
        } else {
            inside = false;
        }
    }
    quoted
}

fn classify(text: &str) -> (Vec<&str>, HashSet<usize>, HashSet<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut in_code = HashSet::new();
    for (a, b) in fence_ranges(&lines) {
        in_code.extend(a..=b);
    }
    let quoted = quote_lines(&lines, &in_code);
    (lines, in_code, quoted)
}

/// Короткая цитата в ёлочках заглушается целиком, длинная остаётся как есть.
fn blank_short_quote(m: &str) -> String {
    let inner = {
        let mut chars = m.chars();
        chars.next();
        chars.next_back();
        chars.as_str()
    };
    if inner.split_whitespace().count() <= QUOTE_MAX_WORDS {
        blank(m)
    } else {
        m.to_string()
    }
}

/// lexical: код, цитаты и короткие ёлочки заглушены, смещения сохранены.
pub fn mask_foreign(text: &str) -> String {
    let (lines, in_code, quoted) = classify(text);
    let out: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if in_code.contains(&i) || quoted.contains(&i) {
                blank(line)
            } else {
                replace_regex(&INLINE_CODE, line, blank)
            }
        })
        .collect();
    replace_regex(&QUOTE_MARKS, &out.join("\n"), blank_short_quote)
}

/// prose: код и цитаты вырезаны, инлайн-код удалён, ёлочки на месте.
pub fn strip_foreign(text: &str) -> String {
    let (lines, in_code, quoted) = classify(text);
    let kept: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !in_code.contains(i) && !quoted.contains(i))
        .map(|(_, line)| replace_regex(&INLINE_CODE, line, |_| String::new()))
        .collect();
    kept.join("\n")
}
