//! Балл чистоты 0-100 и полоса вердикта.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/score.py`
//! (`cleanliness_score`, `_band`, `_plural`, `_per100`) правило в правило.
//! Ни один ИМЕНОВАННЫЙ порог здесь не записан руками: все они приходят из
//! [`crate::lang::ru::rules::score`] и соседних разделов `rules`, куда их
//! печатает генератор (`scripts/export_web_rules.py --rust`).
//!
//! Но безымянные калибровочные числа в формулах штрафов — инлайновые
//! литералы, и иначе быть не может: в Python они тоже инлайновые
//! (`score.py:165` — `min(45, 12 * hard_phrase)`), имени у них нет, значит
//! генератору нечего экспортировать. Таких чисел шестнадцать:
//!
//! | Штраф | Числа |
//! |---|---|
//! | 1. хард-баны (фразы) | `12` за штуку, потолок `45` |
//! | 2. артефакты копипасты | `60` |
//! | 3. мягкие маркеры | множитель `2.0`, потолок `30` |
//! | 4. длинное тире | допуск `2.0`, множитель `3.0`, потолок `8` |
//! | 5. ровный ритм | множитель `30.0`, потолок `20` |
//! | 6. номинальность | шаг `0.5`, множитель `3.0` |
//! | 7. ровные абзацы | множитель `20.0`, потолок `10` |
//! | 8. листикл | множитель `30.0`, потолок `12` |
//!
//! **Перекалибровка в Python сюда сама не доедет.** Эти числа держит один
//! гейт — дословное сравнение `penalties` в
//! `scripts/test_rust_parity.py --all` (755 случаев: корпус и синтетика ×
//! пять жанров): строка причины собирается из того же вычисления, что и
//! сам штраф, поэтому сдвиг любого из шестнадцати чисел валит гейт на первом
//! же случае, где соответствующий штраф начисляется — а для потолков на
//! первом, где он в потолок упирается. Правка `score.py` без правки этого
//! файла красным станет там, а не при сборке.
//!
//! Строки причин (`penalties`) и заметок (`notes`) собираются теми же
//! f-строками, что в Python, и сравниваются с ним дословно: расхождение в
//! строке означает расхождение в расчёте, потому что числа в неё подставлены
//! из того же вычисления, что и сам штраф.
//!
//! Русские названия полос («чисто»/«правка»/«рерайт», `score.py:_band`)
//! генератор печатает в `rules::score::BAND_*_NAME`, получая их вызовом
//! самого `_band()` на представительных баллах (задача 10, решение 1) — не
//! переписывая литералом. [`Band::as_str`] — единственное место, где эти три
//! константы читаются; сам [`Band`] остаётся перечислением, а не строкой,
//! чтобы сравнение полос (`==`) не зависело от того, как хост решит её
//! напечатать.

use crate::lang::ru::rules::burstiness::{CV_HUMAN_TARGET, STACCATO_MIN_RUN};
use crate::lang::ru::rules::lexical::LEX_MIN_TOKENS;
#[cfg(feature = "morphology")]
use crate::lang::ru::rules::morphology::NV_TARGET;
use crate::lang::ru::rules::repeats::REPEAT_MIN_PHRASES;
#[cfg(feature = "morphology")]
use crate::lang::ru::rules::score::NV_PENALTY_MAX;
use crate::lang::ru::rules::score::{
    BAND_CLEAN, BAND_CLEAN_NAME, BAND_EDIT, BAND_EDIT_NAME, BAND_REWRITE_NAME, CHAT_WRAP_CATEGORY,
    CHAT_WRAP_EACH, CHAT_WRAP_MAX, COPY_PASTE_CATEGORY, DENSITY_MIN_WORDS, EM_DASH_NAME,
    HUMAN_ZERO_SHARE, LEX_MUTED_GENRES, LEX_PENALTY_MAX, LEX_SLOPE, LEX_THRESHOLD, REPEAT_SHOW,
    SIGNATURE_CATEGORY, SIGNATURE_FIRST, SIGNATURE_MAX, SIGNATURE_NEXT, STACCATO_PENALTY,
    STACCATO_PENALTY_MAX, STERILE_MIN_WORDS,
};
use crate::lang::ru::rules::structure::{
    LISTICLE_MIN_ITEMS, LISTICLE_SHARE_AI, PARA_CV_AI, PARA_MIN_COUNT,
};
use crate::lang::ru::rules::{GENRE_MUTED_BANS, GENRE_MUTED_CATEGORIES};
use crate::markers::{effective_hard_bans, mute_by_genre, MarkerHit};
use crate::{Analysis, Genre};

/// Полоса вердикта: `score.py:_band` на порогах `BAND_CLEAN`/`BAND_EDIT`.
/// Это перечисление, а не строка (см. doc-комментарий модуля).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Band {
    /// `score >= BAND_CLEAN` — следы ИИ не мешают, не править.
    Clean,
    /// `score >= BAND_EDIT` — точечная правка.
    Edit,
    /// Ниже `BAND_EDIT` — полный рерайт.
    Rewrite,
}

impl Band {
    /// Полоса по уже посчитанному баллу — `score.py:_band`. Публична, потому
    /// что гейт паритета считает полосу по баллу БЕЗ штрафа за номинальность
    /// (`scripts/test_rust_parity.py`, та же схема, что в
    /// `scripts/test_web_parity.py:147-151`) и обязан звать ту же функцию,
    /// что и сам отчёт, а не повторять пороги у себя.
    pub fn from_score(score: u8) -> Band {
        let score = score as usize;
        if score >= BAND_CLEAN {
            Band::Clean
        } else if score >= BAND_EDIT {
            Band::Edit
        } else {
            Band::Rewrite
        }
    }

    /// Русское название полосы, как его печатает Python (`score.py:_band`) и
    /// кладёт в JSON `ScanReport.as_dict()["band"]`. Строки — сгенерированные
    /// константы `rules::score::BAND_*_NAME` (см. doc-комментарий модуля), не
    /// литералы: CLI (задача 10) обязан печатать именно эту строку и в
    /// тексте, и в JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Band::Clean => BAND_CLEAN_NAME,
            Band::Edit => BAND_EDIT_NAME,
            Band::Rewrite => BAND_REWRITE_NAME,
        }
    }
}

/// Результат `cleanliness_score`: `score.py:ScoreResult` без `band` (полоса
/// считается от `score` и живёт в `Report`).
pub(crate) struct ScoreResult {
    pub score: u8,
    pub penalties: Vec<(String, i32)>,
    pub notes: Vec<String>,
}

/// `repr(float)` как в Python: кратчайшая запись, читающаяся обратно в то же
/// значение, НО с обязательной дробной частью — Rust печатает `1.0` как «1»,
/// Python как «1.0», и причина штрафа разошлась бы на целом CV.
///
/// Экспоненциальной записи здесь не бывает: сюда приходят только значения,
/// уже округлённые до 2-3 знаков (`cv_len`, `para_cv`, `noun_verb_ratio`), и
/// пороги-константы — все в диапазоне, где Python repr печатает десятичную
/// запись. Нечисла (`inf`/`NaN`) недостижимы: `cv_len`/`para_cv` — частные
/// конечных величин с проверенным нулём, `noun_verb_ratio` при нуле глаголов
/// равен числу существительных (см. `morphology.rs`).
fn pyfloat(value: f64) -> String {
    let s = format!("{value}");
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

/// `round()` Python 3 для целого результата: округление половин к чётному по
/// истинному двоичному значению. `format!("{:.0}")` в Rust даёт ровно это
/// (проверено на 0.5/1.5/2.5/3.5/4.5 и отрицательных — см. тест
/// `pyround_int_rounds_halves_to_even`), поэтому ручного round-half-even не
/// нужно; `f64::round()` здесь НЕЛЬЗЯ — он округляет половины от нуля.
///
/// `inf`/`NaN` сюда прийти не может: все шесть вызовов стоят под условием,
/// которое уже доказало конечность аргумента (`nv > NV_TARGET`,
/// `cv < CV_HUMAN_TARGET` и т.д.), а сами метрики конечны по построению.
/// Поэтому неразобранная строка — нарушенный инвариант расчёта, а не вход
/// хоста, и глотать его нулём нельзя (ревью задачи 9, Minor): ноль здесь
/// превратился бы в «штрафа нет» и молча исказил балл.
fn pyround_int(value: f64) -> i64 {
    let formatted = format!("{value:.0}");
    formatted
        .parse()
        .unwrap_or_else(|_| panic!("нечисловой аргумент округления: {value} -> {formatted:?}"))
}

/// `score.py:_per100`.
fn per100(count: usize, words: usize) -> f64 {
    if words == 0 {
        0.0
    } else {
        count as f64 / words as f64 * 100.0
    }
}

/// `score.py:_plural`.
fn plural<'a>(n: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    if n % 10 == 1 && n % 100 != 11 {
        return one;
    }
    if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        return few;
    }
    many
}

/// Сумма `count` по попаданиям, прошедшим предикат.
fn count_where(hits: &[MarkerHit], pred: impl Fn(&MarkerHit) -> bool) -> usize {
    hits.iter().filter(|h| pred(h)).map(|h| h.count).sum()
}

/// Число РАЗНЫХ имён оборотов в категории (`len({h.marker for h in ...})`).
fn distinct_names(hits: &[MarkerHit], category: &str) -> usize {
    let mut names: Vec<&str> = hits
        .iter()
        .filter(|h| h.category == category)
        .map(|h| h.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    names.len()
}

/// `score.py:cleanliness_score`. Жанр обязателен (в Python он `str | None`, но
/// в конвейер его всегда кладёт `scan_report`, подставляя `marketing`).
pub(crate) fn cleanliness_score(report: &Analysis, genre: Genre) -> ScoreResult {
    let genre_str = genre.as_str();
    let words = if report.rhythm.words == 0 {
        1
    } else {
        report.rhythm.words
    };
    let markers = mute_by_genre(report.markers.clone(), genre_str, GENRE_MUTED_CATEGORIES);
    let dash_muted = GENRE_MUTED_BANS
        .iter()
        .find(|&&(g, _)| g == genre_str)
        .is_some_and(|&(_, names)| names.contains(&EM_DASH_NAME));

    let mut penalties: Vec<(String, i32)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut score = 100.0f64;
    let mut charge = |score: &mut f64, pen: usize, reason: String| {
        *score -= pen as f64;
        penalties.push((reason, -(pen as i32)));
    };

    // 1. Фразовые хард-баны (кроме тире).
    let eff_bans = mute_by_genre(
        effective_hard_bans(report.hard_bans.clone(), report.rhythm.words),
        genre_str,
        GENRE_MUTED_BANS,
    );
    let hard_phrase = count_where(&eff_bans, |h| h.name != EM_DASH_NAME);
    if hard_phrase > 0 {
        let pen = (12 * hard_phrase).min(45);
        charge(&mut score, pen, format!("хард-баны (фразы): {hard_phrase}"));
    }

    // 2. Артефакты копипасты из чат-бота.
    let copy_paste = count_where(&markers, |h| h.category == COPY_PASTE_CATEGORY);
    if copy_paste > 0 {
        charge(&mut score, 60, format!("артефакты копипасты: {copy_paste}"));
    }

    // 3. Мягкие маркеры (кроме копипасты и «штучных» категорий) по плотности.
    let soft = count_where(&markers, |h| {
        h.category != COPY_PASTE_CATEGORY
            && h.category != SIGNATURE_CATEGORY
            && h.category != CHAT_WRAP_CATEGORY
    });
    if soft > 0 {
        let pen =
            (pyround_int(2.0 * per100(soft, words.max(DENSITY_MIN_WORDS))).max(0) as usize).min(30);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!("маркеры: {soft} ({:.1}/100 слов)", per100(soft, words)),
            );
        }
    }

    // 3б. Почерк модели и обвязка чата: по числу разных оборотов.
    let sig = distinct_names(&markers, SIGNATURE_CATEGORY);
    if sig > 0 {
        let pen = (SIGNATURE_FIRST + SIGNATURE_NEXT * (sig - 1)).min(SIGNATURE_MAX);
        charge(
            &mut score,
            pen,
            format!(
                "почерк модели: {sig} {}",
                plural(sig, "оборот", "оборота", "оборотов")
            ),
        );
    }
    let wrap = distinct_names(&markers, CHAT_WRAP_CATEGORY);
    if wrap > 0 {
        let pen = (CHAT_WRAP_EACH * wrap).min(CHAT_WRAP_MAX);
        charge(
            &mut score,
            pen,
            format!(
                "обвязка чата: {wrap} {}",
                plural(wrap, "след", "следа", "следов")
            ),
        );
    }

    // 4. Длинное тире по плотности с допуском ~2 на 100 слов.
    let dash_density = if dash_muted {
        0.0
    } else {
        per100(report.rhythm.em_dash, words)
    };
    if dash_density > 2.0 {
        let pen = (pyround_int(3.0 * (dash_density - 2.0)).max(0) as usize).min(8);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!(
                    "тире: {} ({dash_density:.1}/100 слов)",
                    report.rhythm.em_dash
                ),
            );
        }
    }

    // 5. Ровный ритм.
    let cv = report.rhythm.cv_len;
    if report.rhythm.sentences >= 4 && cv < CV_HUMAN_TARGET {
        let pen =
            (pyround_int((CV_HUMAN_TARGET - cv) / CV_HUMAN_TARGET * 30.0).max(0) as usize).min(20);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!(
                    "ровный ритм (CV={}, цель ≥{})",
                    pyfloat(cv),
                    pyfloat(CV_HUMAN_TARGET)
                ),
            );
        }
    }

    // 5б. Рваная медитативность.
    let runs = report.rhythm.staccato_runs;
    if runs > 0 {
        let pen = (STACCATO_PENALTY * runs).min(STACCATO_PENALTY_MAX);
        charge(
            &mut score,
            pen,
            format!(
                "рваная медитативность: {runs} {} обрывков по {STACCATO_MIN_RUN}+ подряд (самая длинная {})",
                plural(runs, "цепочка", "цепочки", "цепочек"),
                report.rhythm.staccato_max
            ),
        );
    }

    // 5в. Лексическое разнообразие. floor, а не round: см. score.py.
    let lex = &report.lexical;
    if !LEX_MUTED_GENRES.contains(&genre_str)
        && lex.tokens >= LEX_MIN_TOKENS
        && lex.mattr > LEX_THRESHOLD
    {
        let pen = ((((lex.mattr - LEX_THRESHOLD) * LEX_SLOPE as f64).floor()).max(0.0) as usize)
            .min(LEX_PENALTY_MAX);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!(
                    "лексическое разнообразие (MATTR={:.3}, порог {})",
                    lex.mattr,
                    pyfloat(LEX_THRESHOLD)
                ),
            );
        }
    }

    // 6. Номинальность. Без фичи `morphology` разбора нет вовсе, и штраф не
    //    снимается молча: `Report::unmeasured` объявляет его неизмеренным
    //    (см. lib.rs) — ровно так же, как это делает браузерный docs/scan.js.
    #[cfg(feature = "morphology")]
    if let Some(morph) = report.morph.as_ref() {
        let nv = morph.noun_verb_ratio;
        if nv > NV_TARGET {
            let pen =
                (pyround_int((nv - NV_TARGET) / 0.5 * 3.0).max(0) as usize).min(NV_PENALTY_MAX);
            if pen > 0 {
                charge(
                    &mut score,
                    pen,
                    format!(
                        "номинальность (сущ./глаг.={}, цель ≤{})",
                        pyfloat(nv),
                        pyfloat(NV_TARGET)
                    ),
                );
            }
        }
    }

    // 7. Ровные по длине абзацы.
    let st = &report.structure;
    if st.paragraphs >= PARA_MIN_COUNT && st.para_cv < PARA_CV_AI {
        let pen =
            (pyround_int((PARA_CV_AI - st.para_cv) / PARA_CV_AI * 20.0).max(0) as usize).min(10);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!(
                    "ровные абзацы (CV={}, цель ≥{})",
                    pyfloat(st.para_cv),
                    pyfloat(PARA_CV_AI)
                ),
            );
        }
    }

    // 8. Listicle-сигнатура.
    if st.list_items >= LISTICLE_MIN_ITEMS && st.listicle_share > LISTICLE_SHARE_AI {
        let pen =
            (pyround_int((st.listicle_share - LISTICLE_SHARE_AI) * 30.0).max(0) as usize).min(12);
        if pen > 0 {
            charge(
                &mut score,
                pen,
                format!(
                    "листикл ({} пунктов, {}% строк)",
                    st.list_items,
                    (st.listicle_share * 100.0) as i64
                ),
            );
        }
    }

    // Заметка о стерильности (не штраф).
    if hard_phrase == 0
        && copy_paste == 0
        && soft == 0
        && sig == 0
        && wrap == 0
        && words >= STERILE_MIN_WORDS
    {
        let share = HUMAN_ZERO_SHARE
            .iter()
            .find(|&&(limit, _)| words < limit)
            .map_or(HUMAN_ZERO_SHARE[HUMAN_ZERO_SHARE.len() - 1].1, |&(_, s)| s);
        notes.push(format!(
            "стерильно: ни одного маркера. Так пишет {share:.0}% людей на тексте \
             в {words} слов, остальные {:.0}% что-нибудь да используют. \
             Цель не ноль, а типичная для жанра частота: вычищать дальше незачем",
            100.0 - share
        ));
    }

    // Заметка о повторе фраз между абзацами (не штраф).
    let phrases = &report.repeats.phrases;
    if phrases.len() >= REPEAT_MIN_PHRASES {
        let shown = phrases
            .iter()
            .take(REPEAT_SHOW)
            .map(|p| format!("«{p}»"))
            .collect::<Vec<_>>()
            .join(", ");
        let more = if phrases.len() > REPEAT_SHOW {
            format!(" и ещё {}", phrases.len() - REPEAT_SHOW)
        } else {
            String::new()
        };
        notes.push(format!(
            "повтор фраз между абзацами: {shown}{more}. В счёт не входит: у людей так \
             бывает в новостях и справках. Если повтор не нарочный, оставьте фразу в одном месте"
        ));
    }

    let final_score = pyround_int(score).clamp(0, 100) as u8;
    ScoreResult {
        score: final_score,
        penalties,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyround_int_rounds_halves_to_even() {
        // `f64::round()` дал бы 1/3/3/5 — отсюда и запрет на него в pyround_int.
        assert_eq!([0.5, 1.5, 2.5, 3.5, 4.5].map(pyround_int), [0, 2, 2, 4, 4]);
        assert_eq!([-2.5, -4.5].map(pyround_int), [-2, -4]);
    }

    #[test]
    fn pyfloat_keeps_fraction_like_python_repr() {
        assert_eq!(pyfloat(0.35), "0.35");
        assert_eq!(pyfloat(2.5), "2.5");
        assert_eq!(pyfloat(0.0), "0.0");
        assert_eq!(pyfloat(3.0), "3.0");
        assert_eq!(pyfloat(0.312), "0.312");
    }

    #[test]
    fn plural_matches_score_py() {
        assert_eq!(plural(1, "a", "b", "c"), "a");
        assert_eq!(plural(11, "a", "b", "c"), "c");
        assert_eq!(plural(3, "a", "b", "c"), "b");
        assert_eq!(plural(13, "a", "b", "c"), "c");
        assert_eq!(plural(25, "a", "b", "c"), "c");
    }

    #[test]
    fn bands_follow_generated_thresholds() {
        assert_eq!(Band::from_score(BAND_CLEAN as u8), Band::Clean);
        assert_eq!(Band::from_score(BAND_CLEAN as u8 - 1), Band::Edit);
        assert_eq!(Band::from_score(BAND_EDIT as u8), Band::Edit);
        assert_eq!(Band::from_score(BAND_EDIT as u8 - 1), Band::Rewrite);
    }
}
