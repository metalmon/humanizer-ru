//! Ритм предложений: дисперсия длины, а не средняя, плюс типографика.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/burstiness.py` правило
//! в правило. Закрывает пункты чеклиста «вариативность длины предложений —
//! не средняя, а ДИСПЕРСИЯ» и «ноль длинных тире».
//!
//! Стандартное отклонение — популяционное (делитель `n`, не `n-1`). Бриф этой
//! задачи требовал выборочного (`statistics.stdev`, `n-1`) — проверено по
//! исходнику: `burstiness.py:91` зовёт `statistics.pstdev`, т.е. популяционное.
//! Реализовано по исходнику, о расхождении с брифом сообщено контроллеру (см.
//! task-5-report.md). Для `n < 2` Python явно подставляет `0.0` вместо вызова
//! `pstdev` (там `n == 0` бросило бы исключение) — здесь то же самое: ветка
//! `n < 2` никогда не считает дисперсию, а сразу берёт `0.0`.
//!
//! Входной текст — уже отфильтрованная автором проза (`markdown::strip_foreign`
//! вызывается на уровне `analyze()`, не здесь, как и сказано в задаче).

use crate::lang::ru::rules::burstiness::{STACCATO_MAX_WORDS, STACCATO_MIN_RUN};
use crate::markers::LINEAR_ENGINE_ONLY;
use crate::segment::{count_words, sentences};
use fancy_regex::Regex;
use std::sync::LazyLock;

/// Метрики ритма одного текста (`burstiness.py:RhythmStats`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RhythmStats {
    pub sentences: usize,
    pub words: usize,
    /// Средняя длина предложения в словах.
    pub mean_len: f64,
    /// Стандартное отклонение длины (популяционное).
    pub stdev_len: f64,
    /// Коэффициент вариации = stdev/mean — главный показатель.
    pub cv_len: f64,
    pub min_len: usize,
    pub max_len: usize,
    /// Доля предложений короче 5 слов.
    pub short_share: f64,
    /// Доля предложений длиннее 25 слов.
    pub long_share: f64,
    /// Длинных тире «—».
    pub em_dash: usize,
    /// Многоточий (символ «…» и литеральные «...»).
    pub ellipsis: usize,
    /// Скобочных ремарок.
    pub parentheses: usize,
    /// Вопросительных предложений.
    pub questions: usize,
    /// Цепочек из 3+ обрывков подряд (каталог #49).
    pub staccato_runs: usize,
    /// Длина самой длинной такой цепочки.
    pub staccato_max: usize,
}

/// Общий на `burstiness.rs` и `structure.rs` (у обоих статичные простые
/// паттерны без lookaround/backreference — ошибка здесь это баг в коде, не
/// во входных данных хоста, см. такой же `compile` в `segment.rs`/`markers.rs`).
///
/// Предел возвратов объявлен тем же числом, что в `markers.rs`/`readiness.rs`
/// — не умолчанием зависимости: порог крейта один на все четыре модуля с
/// регексами, иначе он молча разъедется с версией `fancy-regex` (ревью
/// ветки, Important 4). Сегодня он недостижим (линейный движок, см.
/// [`crate::markers::LINEAR_ENGINE_ONLY`]), но держать его объявленным
/// дешевле, чем вспоминать про него после первого lookaround.
pub(crate) fn compile(pattern: &str) -> Regex {
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(crate::markers::MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("регекс не скомпилировался: {pattern:?}: {e}"))
}

/// Реплика диалога: строка начинается (после пробелов) с тире или кавычки —
/// обрывки там законны, цепочка не считается.
static DIALOG_RE: LazyLock<Regex> = LazyLock::new(|| compile(r#"^\s*[-–—«"']"#));
/// Пункт списка или markdown-заголовок — тоже не в счёт.
static SKIP_LINE_RE: LazyLock<Regex> = LazyLock::new(|| compile(r"^\s*(?:(?:[-*•]|\d+[.)])\s+|#)"));

/// `(число цепочек, длина самой длинной)`. Цепочка не переходит через строку.
pub fn staccato_runs(text: &str) -> (usize, usize) {
    let mut runs: Vec<usize> = Vec::new();
    let unescaped = text.replace('\\', "");
    for line in unescaped.split('\n') {
        if line.trim().is_empty() || SKIP_LINE_RE.is_match(line).expect(LINEAR_ENGINE_ONLY) {
            continue;
        }
        let mut cur = 0usize;
        for s in sentences(line) {
            let st = s.trim();
            let n = count_words(st);
            if n == 0 {
                continue;
            }
            let last_forbidden = st.chars().next_back().is_some_and(|c| "?!:;".contains(c));
            if n <= STACCATO_MAX_WORDS
                && !DIALOG_RE.is_match(st).expect(LINEAR_ENGINE_ONLY)
                && !last_forbidden
            {
                cur += 1;
            } else {
                if cur >= STACCATO_MIN_RUN {
                    runs.push(cur);
                }
                cur = 0;
            }
        }
        if cur >= STACCATO_MIN_RUN {
            runs.push(cur);
        }
    }
    let longest = runs.iter().copied().max().unwrap_or(0);
    (runs.len(), longest)
}

/// Округление как `round()` в Python (3.x): до ближайшего представимого
/// десятичного значения с `ndigits` знаками после запятой, корректно
/// округлённое по истинному двоичному значению (ровно то же свойство, что
/// даёт CPython через David Gay's dtoa) — форматирование `f64` в Rust тоже
/// печатает корректно округлённое десятичное представление, поэтому
/// достаточно отформатировать и распарсить обратно, без ручного round-half-even.
///
/// Неразобранная строка — нарушенный инвариант расчёта, а не вход хоста:
/// сюда приходят только конечные метрики (частные проверенных на ноль
/// величин), и `inf`/`NaN` среди них недостижимы. Поэтому паника, а не
/// тихий возврат исходного значения: та же причина, по которой паникует
/// `score::pyround_int` — молчаливый откат спрятал бы сломанный инвариант и
/// отдал бы хосту неокруглённое число как округлённое (ревью ветки, Minor 6).
pub(crate) fn pyround(value: f64, ndigits: usize) -> f64 {
    let formatted = format!("{value:.ndigits$}");
    formatted
        .parse()
        .unwrap_or_else(|_| panic!("нечисловой аргумент округления: {value} -> {formatted:?}"))
}

/// Используется и `structure.rs` (там же своя пара mean/stdev для абзацев) —
/// одна реализация на оба модуля, чтобы не разойтись в мелочах округления.
pub(crate) fn population_stdev(values: &[usize], mean: f64) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let n = values.len() as f64;
    let variance = values
        .iter()
        .map(|&x| {
            let d = x as f64 - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    variance.sqrt()
}

/// Ритм предложений текста (`burstiness.py:rhythm`).
pub fn rhythm(text: &str) -> RhythmStats {
    let sents = sentences(text);
    let all_lengths: Vec<usize> = sents.iter().map(|s| count_words(s)).collect();
    let lengths: Vec<usize> = all_lengths.into_iter().filter(|&n| n > 0).collect();
    let n = lengths.len();
    let total_words: usize = lengths.iter().sum();

    let (runs, longest) = staccato_runs(text);
    let mean = if n > 0 {
        total_words as f64 / n as f64
    } else {
        0.0
    };
    let stdev = population_stdev(&lengths, mean);
    let cv = if mean != 0.0 { stdev / mean } else { 0.0 };

    RhythmStats {
        sentences: n,
        words: total_words,
        mean_len: pyround(mean, 1),
        stdev_len: pyround(stdev, 1),
        cv_len: pyround(cv, 3),
        min_len: lengths.iter().copied().min().unwrap_or(0),
        max_len: lengths.iter().copied().max().unwrap_or(0),
        short_share: if n > 0 {
            pyround(
                lengths.iter().filter(|&&x| x < 5).count() as f64 / n as f64,
                3,
            )
        } else {
            0.0
        },
        long_share: if n > 0 {
            pyround(
                lengths.iter().filter(|&&x| x > 25).count() as f64 / n as f64,
                3,
            )
        } else {
            0.0
        },
        em_dash: text.matches('—').count(),
        ellipsis: text.matches('…').count() + text.matches("...").count(),
        parentheses: text.matches('(').count(),
        questions: sents.iter().filter(|s| s.trim_end().ends_with('?')).count(),
        staccato_runs: runs,
        staccato_max: longest,
    }
}
