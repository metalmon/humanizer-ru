//! Лексическое разнообразие: MATTR по словоформам на начале текста.
//!
//! Порт `skills/humanizer_metrics/lexical.py` правило в правило. Токенизация
//! здесь нарочно примитивная (словоформы, не леммы — морфологии в браузере
//! нет) и повторена в `docs/scan.js` байт в байт: нижний регистр, `ё` → `е`,
//! слово это кириллица с внутренними дефисами («кто-то», «северо-запад»).
//! Латиница и цифры не считаются: в русском тексте это имена, бренды и
//! числа, их разнообразие о стиле не говорит. Не улучшать — см. doc-комментарий
//! Python-эталона, почему это намеренное упрощение, а не недосмотр.
//!
//! MATTR (Covington & McFall, 2010) — среднее по всем окнам длины
//! [`lang::ru::rules::lexical::LEX_WINDOW`][crate::lang::ru::rules::lexical::LEX_WINDOW]
//! доли разных словоформ. Сумма копится в целых числах и делится один раз,
//! как в Python/JS — так все три стороны дают одно и то же число с плавающей
//! точкой без накопленной разницы округлений. Результат НЕ округляется:
//! штраф в `score.py` считается от точного числа.
//!
//! `LEX_MIN_TOKENS` в интерфейсе этой задачи не используется: в Python он
//! читается только в `score.py` (решение «короче — признак не считается»
//! относится к штрафу, не к самому замеру) — здесь производится лишь сырой
//! `LexicalStats`, гейт придёт вместе со `score.rs`.

use std::collections::HashMap;

use crate::lang::ru::rules::lexical::{LEX_MAX_TOKENS, LEX_WINDOW};

/// Метрики лексического разнообразия текста (`lexical.py:LexicalStats`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct LexicalStats {
    /// Кириллических словоформ в тексте всего.
    pub tokens: usize,
    /// MATTR по первым `LEX_MAX_TOKENS` словоформам; `0.0`, если слов меньше
    /// окна. Не округляется.
    pub mattr: f64,
}

/// Кириллическая буква токенизации: `а`-`я` или `ё` (после нижнего регистра).
/// `pub(crate)`: тот же символьный класс нужен `repeats.rs` для своего
/// токенизатора (`[а-яё]+(?:-[а-яё]+)*` — общая первая альтернатива обоих
/// регексов Python), раздваивать проверку незачем.
///
/// Инвариант, на котором держится разбор посимвольно (и в этой функции, и в
/// вызывающем её `lexical_tokens`/`repeats::repeat_runs`): ни одна буква
/// класса `а-я`/`ё` в заглавной форме (`А`-`Я`, `Ё`) не разворачивается
/// юникодным `to_lowercase()` в несколько кодовых точек. Это НЕ общее
/// свойство `to_lowercase()` — классический контрпример `İ` (LATIN CAPITAL
/// LETTER I WITH DOT ABOVE, U+0130) даёт два символа (`i` + U+0307
/// COMBINING DOT ABOVE), причём то же самое делает и Python `str.lower()`
/// (проверено: `'İ'.lower() == 'i̇'` в обоих языках). Раз `İ` не
/// кириллица, `is_token_letter` всё равно её отвергнет вне зависимости от
/// того, расширилась она или нет — но инвариант именно для КИРИЛЛИЧЕСКИХ
/// букв не очевиден сам по себе, поэтому закреплён явно здесь, а не только
/// в памяти ревьюера: `tests/lexical.rs::tokenizer_survives_multi_char_lowercasing_elsewhere`
/// гоняет текст с `İ` рядом с кириллицей и проверяет, что токенизация не
/// паникует и не съезжает по границам.
pub(crate) fn is_token_letter(c: char) -> bool {
    ('а'..='я').contains(&c) || c == 'ё'
}

/// Словоформы для MATTR (`lexical.py:lexical_tokens`). Порт в `docs/scan.js`
/// обязан дать тот же список.
///
/// Ручной разбор вместо регекса: паттерн Python —
/// `[а-яё]+(?:-[а-яё]+)*` — это ровно «цепочка кириллических букв, затем
/// ноль и более групп из дефиса и ещё одной такой цепочки», что дешевле и
/// надёжнее написать как явный проход по символам, чем тащить `fancy-regex`
/// в фичу, которой он иначе не нужен бы.
///
/// `to_lowercase()` юникодный (может развернуть один символ в несколько) —
/// безопасно здесь именно потому, что ни один символ класса токена не из
/// таких (см. doc-комментарий [`is_token_letter`]); расширение где-то ещё в
/// строке просто сдвигает индексы `chars`, но мы и так индексируем уже
/// лишь ПОСЛЕ `to_lowercase()`, без привязки к исходным байтовым смещениям.
pub fn lexical_tokens(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase();
    let chars: Vec<char> = lowered.chars().collect();
    let n = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < n {
        if !is_token_letter(chars[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && is_token_letter(chars[j]) {
            j += 1;
        }
        let mut token: String = chars[i..j].iter().collect();
        i = j;
        // (?:-[а-яё]+)*: дефис продолжает токен, только если за ним сразу
        // идёт кириллическая буква — иначе дефис не поглощается вовсе
        // (следующий проход внешнего while его просто пропустит).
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
        tokens.push(token.replace('ё', "е"));
    }
    tokens
}

/// Moving-average type-token ratio. `window` здесь аргумент (не константа),
/// как в Python/JS — так тест может проверить границу `n < window` напрямую.
///
/// Review Focus 1: `n < window` — обязательная ветка, не оптимизация. Без
/// неё `(n - window + 1) * window` при `n < window` считался бы в `usize` и
/// панически исчезал в отрицательные числа (пустой текст — ровно этот
/// случай: `n = 0`).
pub fn mattr(tokens: &[String], window: usize) -> f64 {
    let n = tokens.len();
    if n < window {
        return 0.0;
    }
    let mut counts: HashMap<&str, i64> = HashMap::new();
    for t in &tokens[..window] {
        *counts.entry(t.as_str()).or_insert(0) += 1;
    }
    let mut distinct = counts.len() as i64;
    let mut total = distinct;
    for i in window..n {
        let new = tokens[i].as_str();
        let old = tokens[i - window].as_str();
        let c = counts.entry(new).or_insert(0);
        *c += 1;
        if *c == 1 {
            distinct += 1;
        }
        let c_old = counts.get_mut(old).expect("старый токен уже учтён в окне");
        *c_old -= 1;
        if *c_old == 0 {
            distinct -= 1;
        }
        total += distinct;
    }
    total as f64 / ((n - window + 1) as f64 * window as f64)
}

/// Лексическая статистика текста (`lexical.py:lexical_stats`).
pub fn lexical_stats(text: &str) -> LexicalStats {
    let toks = lexical_tokens(text);
    let window_slice = &toks[..toks.len().min(LEX_MAX_TOKENS)];
    LexicalStats {
        tokens: toks.len(),
        mattr: mattr(window_slice, LEX_WINDOW),
    }
}
