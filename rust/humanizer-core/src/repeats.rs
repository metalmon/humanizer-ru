//! Повтор фразы между абзацами: модель пересказывает сама себя.
//!
//! Порт `skills/humanizer_metrics/repeats.py` правило в правило: одна и та же
//! цепочка из `REPEAT_N` словоформ дословно стоит в двух разных строках
//! текста. Это заметка для правки, не штраф (см. doc-комментарий
//! Python-эталона) — сканер только показывает фразы.
//!
//! Токенизация своя, не из `lexical.rs`, и повторена в `docs/scan.js` байт в
//! байт:
//! - абзац это непустая строка — деление ровно `text.split('\n')`, БЕЗ
//!   [`split_python_lines`][crate::structure], который правилен для
//!   `structure.py` (там Python зовёт `splitlines()`), но не для
//!   `repeats.py` (там `text.split("\n")`, `repeats.py:99`);
//! - строки-заголовки Markdown не считаются;
//! - цитаты в «ёлочках», „лапках“ и "прямых" кавычках вырезаются целиком
//!   (заменяются на `" . "`) ДО разбиения на строки — чужие слова автор
//!   повторяет законно;
//! - слово это кириллица с внутренними дефисами после нижнего регистра и
//!   ё → е, как в `lexical.rs`;
//! - латиница, цифры и ОДИН конкретный набор из 16 знаков пунктуации рвут
//!   цепочку; любой другой символ (запятая, апостроф, одиночный дефис не
//!   перед кириллицей и т.д.) не матчится токенизатором Python вовсе и
//!   цепочку НЕ рвёт — скан просто пропускает его. Это не опечатка в
//!   док-комментарии модуля (там названы только «латиница, цифры, скобки,
//!   кавычки и знаки конца предложения»): запятая намеренно не в списке.
//! - n-грамма с менее чем `REPEAT_MIN_CONTENT` полнозначными словами не
//!   считается;
//! - смотрим только первые `REPEAT_MAX_TOKENS` словоформ.
//!
//! Ручной разбор вместо регекса, как в `lexical.rs`: обе ветки токенизации
//! (цитаты, строки-заголовки, три категории токена) — это точные классы
//! символов без lookaround и backreference, дешевле написать явным проходом,
//! чем заводить `fancy-regex` в фиче, которой он для этого модуля не нужен.
//!
//! `REPEAT_MIN_PHRASES` в интерфейсе этой задачи не используется — как и
//! `LEX_MIN_TOKENS` у `lexical.rs`, он читается только в `score.py` (порог
//! для заметки «текст пересказывает сам себя», не для самого списка фраз).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::lang::ru::rules::repeats::{REPEAT_MAX_TOKENS, REPEAT_MIN_CONTENT, REPEAT_N};
use crate::lang::ru::rules::FUNCTION_WORDS;
use crate::lexical::is_token_letter;

/// Заметка о повторе фразы между абзацами (`repeats.py:RepeatStats`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RepeatStats {
    /// Словоформ просмотрено (не больше `REPEAT_MAX_TOKENS`).
    pub tokens: usize,
    /// Разные повторённые фразы, в порядке текста.
    pub phrases: Vec<String>,
}

static FUNCTION_WORDS_SET: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| FUNCTION_WORDS.iter().copied().collect());

/// Латиница/цифры своей альтернативы токенизатора (`[a-z0-9]+`) — строка уже
/// приведена к нижнему регистру, поэтому проверять `is_ascii_uppercase` не
/// нужно.
fn is_latin_digit(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

/// 16 знаков третьей альтернативы токенизатора Python
/// (`[.!?…;:()\[\]\"«»“”„]`), каждый — токен длины 1. Запятой и апострофа
/// здесь нет НАМЕРЕННО (см. doc-комментарий модуля).
const REPEAT_BREAK_PUNCT: &str = ".!?\u{2026};:()[]\"\u{00AB}\u{00BB}\u{201C}\u{201D}\u{201E}";

/// Вырезает цитаты в «ёлочках», „лапках“ и "прямых" кавычках, заменяя каждую
/// целиком на `" . "` (`repeats.py:_QUOTE_RE.sub`). Спан не переходит через
/// перевод строки и не поглощает вложенное открытие той же пары — ровно как
/// в регексе Python: `[^«»\n]*` (аналогично для остальных двух пар)
/// останавливается на первом `«`, `»` или `\n`, и если это не закрывающая
/// кавычка, совпадение в этой точке не состоялось вовсе, скан просто уходит
/// на символ дальше.
fn strip_quoted_spans(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let (open, close) = match c {
            '\u{00AB}' => ('\u{00AB}', '\u{00BB}'), // « ... »
            '\u{201E}' => ('\u{201E}', '\u{201C}'), // „ ... “
            '"' => ('"', '"'),
            _ => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        let mut j = i + 1;
        let mut end = None;
        while j < n {
            let cj = chars[j];
            if cj == close {
                end = Some(j);
                break;
            }
            if cj == '\n' || cj == open {
                break;
            }
            j += 1;
        }
        if let Some(end) = end {
            out.push_str(" . ");
            i = end + 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Строка-заголовок Markdown (`repeats.py:_HEADING_RE`: `^[ \t]*#{1,6}[ \t]`).
fn is_heading_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    let start = i;
    while i < chars.len() && chars[i] == '#' && i - start < 6 {
        i += 1;
    }
    let hashes = i - start;
    hashes >= 1 && i < chars.len() && (chars[i] == ' ' || chars[i] == '\t')
}

/// Цепочки подряд идущих кириллических словоформ строки
/// (`repeats.py:_runs`). Латиница/цифры и знаки пунктуации рвут цепочку;
/// любой другой символ, не матчащийся ни одной из трёх альтернатив
/// токенизатора Python, пропускается и цепочку НЕ рвёт.
///
/// `to_lowercase()` здесь юникодный, как и в `lexical.rs::lexical_tokens` —
/// безопасно по той же причине: ни одна буква класса `is_token_letter`
/// (`а-я`/`ё`) не разворачивается в несколько кодовых точек (см.
/// doc-комментарий [`crate::lexical::is_token_letter`]; контрпример вроде
/// `İ` → `i` + COMBINING DOT ABOVE нерелевантен — не кириллица, токенизатор
/// отверг бы её в любом случае). Покрыто тестом
/// `tests/lexical.rs::tokenizer_survives_multi_char_lowercasing_elsewhere`.
fn repeat_runs(line: &str) -> Vec<Vec<String>> {
    let lowered = line.to_lowercase();
    let chars: Vec<char> = lowered.chars().collect();
    let n = chars.len();
    let mut runs: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if is_token_letter(c) {
            let mut j = i;
            while j < n && is_token_letter(chars[j]) {
                j += 1;
            }
            let mut token: String = chars[i..j].iter().collect();
            i = j;
            while i < n && chars[i] == '-' {
                let start = i + 1;
                let mut k = start;
                while k < n && is_token_letter(chars[k]) {
                    k += 1;
                }
                if k == start {
                    break;
                }
                token.push('-');
                token.extend(&chars[start..k]);
                i = k;
            }
            cur.push(token.replace('ё', "е"));
        } else if is_latin_digit(c) {
            while i < n && is_latin_digit(chars[i]) {
                i += 1;
            }
            if !cur.is_empty() {
                runs.push(std::mem::take(&mut cur));
            }
        } else if REPEAT_BREAK_PUNCT.contains(c) {
            i += 1;
            if !cur.is_empty() {
                runs.push(std::mem::take(&mut cur));
            }
        } else {
            i += 1; // не матчится ни одной альтернативой — цепочку не рвёт
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs
}

/// Повторённые между абзацами фразы (`repeats.py:repeat_stats`). Порт в
/// `docs/scan.js` обязан дать тот же список.
pub fn repeat_stats(text: &str) -> RepeatStats {
    let text = strip_quoted_spans(text);
    let mut budget = REPEAT_MAX_TOKENS;
    let mut where_lines: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut order: Vec<(usize, usize, Vec<String>)> = Vec::new();
    let mut pos = 0usize;

    for (li, line) in text.split('\n').enumerate() {
        if budget == 0 {
            break;
        }
        if is_heading_line(line) {
            continue;
        }
        for run in repeat_runs(line) {
            let take = run.len().min(budget);
            let run = &run[..take];
            budget -= run.len();
            if run.len() >= REPEAT_N {
                for i in 0..=(run.len() - REPEAT_N) {
                    let chunk = &run[i..i + REPEAT_N];
                    let key = chunk.join(" ");
                    where_lines.entry(key).or_default().insert(li);
                    order.push((li, pos + i, chunk.to_vec()));
                }
            }
            pos += run.len() + 1; // разрыв: следующая цепочка не продолжает эту
            if budget == 0 {
                break;
            }
        }
    }
    let seen = REPEAT_MAX_TOKENS - budget;

    let repeated = |words: &[String]| -> bool {
        let key = words.join(" ");
        let lines_seen = where_lines.get(&key).map_or(0, HashSet::len);
        lines_seen >= 2
            && words
                .iter()
                .filter(|w| !FUNCTION_WORDS_SET.contains(w.as_str()))
                .count()
                >= REPEAT_MIN_CONTENT
    };

    let mut phrases: Vec<String> = Vec::new();
    let mut keys: HashSet<String> = HashSet::new();
    let mut cur: Vec<String> = Vec::new();
    let mut cur_key = String::new();
    let mut prev: (isize, isize) = (-1, -2);
    for (li, p, words) in &order {
        if !repeated(words) {
            continue;
        }
        let (li, p) = (*li as isize, *p as isize);
        if prev == (li, p - 1) && !cur.is_empty() {
            cur.push(
                words
                    .last()
                    .expect("words — срез длины REPEAT_N > 0")
                    .clone(),
            );
        } else {
            if !cur.is_empty() && !keys.contains(&cur_key) {
                keys.insert(cur_key.clone());
                phrases.push(cur.join(" "));
            }
            cur = words.clone();
            cur_key = words.join(" ");
        }
        prev = (li, p);
    }
    if !cur.is_empty() && !keys.contains(&cur_key) {
        phrases.push(cur.join(" "));
    }
    RepeatStats {
        tokens: seen,
        phrases,
    }
}
