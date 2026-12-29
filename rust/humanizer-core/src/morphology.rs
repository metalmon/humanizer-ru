//! Морфология: соотношение существительных к глаголам через `rs-morphy4`.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/morphology.py`. Закрывает
//! пункт чеклиста «соотношение существительных к глаголам ≤ 2.5:1» — тот,
//! который браузерный `docs/scan.js` прямо объявляет неизмеримым без словаря
//! (см. его doc-комментарий): он не умеет определять часть речи слова.
//!
//! Словарь `rs-morphy4` вшит в бинарь через `include_bytes!` (формат
//! pymorphy 2.4, теги OpenCorpora) — крейт самодостаточен, файлов с диска не
//! читает. `MorphAnalyzer` разбирает словарь не бесплатно, поэтому здесь один
//! экземпляр на процесс (`LazyLock`), как и у Python (`get_morph()`,
//! `functools.lru_cache(maxsize=1)`).
//!
//! `rs-morphy4` ранжирует разборы по той же вероятностной модели P(t|w)
//! (`p_t_given_w.intdawg`), по которой ранжирует и `pymorphy3` — оба читают
//! один и тот же снимок частот OpenCorpora. Поэтому первый разбор совпадает
//! чаще, чем можно было бы ждать от двух независимых реализаций, но
//! реализация сравнения (ranking.rs в `rs-morphy4`) своя, не портирована
//! построчно из pymorphy3 — гарантии побитового совпадения нет. Расхождение
//! измерено на корпусе, см. `rust/PARITY.md`.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use rs_morphy4::{MorphAnalyzer, Parse, Tag};

use crate::burstiness::pyround;
use crate::lang::ru::rules::morphology::{NOMINAL_SUFFIXES, NOUN, VERBAL};
use crate::segment::tokenize;

/// Один анализатор на процесс: `MorphAnalyzer::default()` разбирает встроенный
/// словарь не бесплатно (~15,7 МБ несжатых данных), а раздел и структура
/// делят его же (см. doc-комментарий модуля).
static MORPH: LazyLock<MorphAnalyzer> = LazyLock::new(MorphAnalyzer::default);

/// `morphology.py:MorphStats`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MorphStats {
    pub nouns: usize,
    /// Глаголы + инфинитивы + деепричастия + причастия как глагольные формы.
    pub verbs: usize,
    pub noun_verb_ratio: f64,
    /// Отглагольные существительные (потенциальный канцелярит).
    pub nominalizations: usize,
    pub tokens: usize,
}

/// Первый (наиболее вероятный) разбор слова — `m.parse(w)[0]` в Python.
/// `MorphAnalyzer::parse` сама нормализует регистр и пробелы (см. её
/// doc-комментарий в `rs-morphy4`), как и `pymorphy3.MorphAnalyzer.parse`.
/// Для валидного кириллического слова `rs-morphy4` всегда отдаёт хотя бы один
/// разбор (словарь или подстановка по суффиксу) — `None` здесь практически
/// недостижимо, но крейт не паникует на тексте хоста ни при каких условиях.
fn first_parse(word: &str) -> Option<Parse> {
    MORPH.parse(word).ok()?.into_iter().next()
}

/// `_is_cyrillic_word` (`morphology.py`): хотя бы одна буква токена лежит в
/// диапазоне кириллических строчных «а»–«я» (после приведения регистра) или
/// это «ё» — отдельно, потому что «ё» вне диапазона «а»–«я» по кодовой точке.
fn is_cyrillic_word(tok: &str) -> bool {
    tok.chars().any(|c| {
        let lower = c.to_lowercase().next().unwrap_or(c);
        ('а'..='я').contains(&lower) || lower == 'ё'
    })
}

/// `morphology.py:morph_stats`. Токенизация — на ВСЁМ тексте (`segment::tokenize`,
/// порт `razdel.tokenize`), не на предложениях: так же, как и у Python
/// `razdel.tokenize(text)` внутри `morph_stats`.
pub fn morph_stats(prose: &str) -> MorphStats {
    let (mut nouns, mut verbs, mut nominal, mut total) = (0usize, 0usize, 0usize, 0usize);
    for tok in tokenize(prose) {
        if !is_cyrillic_word(tok) {
            continue;
        }
        total += 1;
        let Some(parse) = first_parse(tok) else {
            continue;
        };
        let pos = parse.tag.pos.as_str();
        if NOUN.contains(&pos) {
            nouns += 1;
            if NOMINAL_SUFFIXES
                .iter()
                .any(|suf| parse.normal_form.ends_with(suf))
            {
                nominal += 1;
            }
        } else if VERBAL.contains(&pos) {
            verbs += 1;
        }
    }
    // `ratio = (nouns / verbs) if verbs else float(nouns)` — на пустом тексте
    // (verbs=0, nouns=0) даёт 0.0, а не деление на ноль (Review Focus 1).
    let ratio = if verbs > 0 {
        nouns as f64 / verbs as f64
    } else {
        nouns as f64
    };
    MorphStats {
        nouns,
        verbs,
        noun_verb_ratio: pyround(ratio, 2),
        nominalizations: nominal,
        tokens: total,
    }
}

/// Слово известно словарю — `p.is_known` в Python для первого разбора.
/// `MorphAnalyzer::word_is_known` проверяет точное вхождение в словарь
/// (регистр/пробелы/ё нормализуются, предсказания по суффиксу не считаются) —
/// та же ветка `dictionary.parse_with_yo`, что отдаёт `.parse()` первой, когда
/// она непуста (`rs-morphy4` src/analysis/base.rs): для обычных слов это
/// эквивалент `p.is_known` у `pymorphy3`. Бежит мимо этой эквивалентности
/// горстка синтетических разборов (превосходная степень на «наи-», повтор
/// через дефис, наречие-композит) — они возвращаются из `.parse()` раньше
/// словарной ветки и в `word_is_known` не попадают; на корпусе это
/// расхождение измерено в `rust/PARITY.md`.
pub fn is_known(word: &str) -> bool {
    MORPH.word_is_known(word).unwrap_or(false)
}

/// Нормальная форма (лемма) первого разбора — `p.normal_form` в Python.
/// Разбор слова не бывает пустым для непустого входа (см. `first_parse`),
/// но на крайний случай возвращает само слово — не паникует и не обрезает.
pub fn normal_form(word: &str) -> String {
    first_parse(word)
        .map(|p| p.normal_form)
        .unwrap_or_else(|| word.to_string())
}

/// Часть речи первого разбора (код OpenCorpora: `NOUN`, `VERB`, ...) —
/// `p.tag.POS` в Python. Пустая строка на недостижимый случай пустого разбора
/// (см. `first_parse`) — `rs_morphy4::Tag::default().pos` тоже не пуст
/// (`"UNKN"`), но сюда попадать не должно вовсе.
pub fn pos(word: &str) -> String {
    first_parse(word).map(|p| p.tag.pos).unwrap_or_default()
}

/// Кириллические токены, которые `morph_stats` подаёт на разбор — тот же
/// фильтр, что `_is_cyrillic_word` в Python. Публична ради харнесса
/// (`humanizer-parity`, отдельный крейт): без списка самих слов нельзя было
/// бы сверить `pos`/`normal_form`/`is_known` пословно, только агрегат
/// `MorphStats` — а решение 4 брифа задачи 8 требует именно послойной сверки.
pub fn cyrillic_tokens(text: &str) -> Vec<&str> {
    tokenize(text)
        .into_iter()
        .filter(|t| is_cyrillic_word(t))
        .collect()
}

/// Граммемы первого разбора слова — `set(p.tag.grammemes)` в Python. Не часть
/// публичного интерфейса задачи (`is_known`/`normal_form`/`pos`): нужна
/// исключительно `structure.rs::is_common_noun_capitalized` для проверки тегов
/// имени собственного (`_PROPER_TAGS & set(p.tag.grammemes)` в `structure.py`),
/// поэтому `pub(crate)`, не `pub`.
pub(crate) fn first_parse_grammemes(word: &str) -> BTreeSet<String> {
    first_parse(word)
        .map(|p| p.tag.grammemes)
        .unwrap_or_default()
}

/// Граммемы ВСЕХ разборов слова, в порядке `rs-morphy4` — `[set(p.tag.grammemes)
/// for p in m.parse(w)]` в Python. Нужна `humanizer-gram` (соседний крейт):
/// в отличие от `first_parse_grammemes`, ограниченного первым, самым
/// вероятным разбором, проверки согласования обязаны видеть ВСЕ возможные
/// прочтения многозначного слова, иначе будут ложно отвергать корректный
/// текст по форме, которую `rs-morphy4` отранжировал не первой.
///
/// `rs-morphy4` не зовёт `Tag::fix_rare_cases` сама (`parse()` отдаёт
/// `loc2`/`gen2`/`acc2`/`voct` как есть) — здесь оно применено к каждому
/// разбору: без приведения «году» не даёт ни одного `loct` ни в одном
/// разборе, хотя именно он нужен проверкам согласования.
///
/// Пустой вектор, если слово не разбирается вовсе (`MORPH.parse` вернула
/// ошибку или пустой список — например, на пустой строке); не паникует ни
/// на пустом вводе, ни на не-кириллице, ни на одной пунктуации.
pub fn parses_grammemes(word: &str) -> Vec<BTreeSet<String>> {
    MORPH
        .parse(word)
        .unwrap_or_default()
        .into_iter()
        .map(|p| Tag::fix_rare_cases(&p.tag.grammemes))
        .collect()
}

/// То же, что [`parses_grammemes`] (та же проверка на каждый разбор, то же
/// приведение редких падежей через `Tag::fix_rare_cases`, то же молчание
/// без паники на незнакомом слове/пустой строке/не-кириллице), но рядом с
/// граммемами каждого разбора — его часть речи (код OpenCorpora: `NOUN`,
/// `ADJF`, `PRTS`, ...). `rs_morphy4::Tag` хранит часть речи в отдельном
/// поле `pos`, не как ещё одну граммему в `grammemes` (см. doc-комментарий
/// `Tag::grammemes` в `rs-morphy4`: «the part of speech is stored
/// separately») — `parses_grammemes` её поэтому в принципе не могла бы
/// отдать, сколько её выход ни проецируй.
///
/// Не замена [`parses_grammemes`]: у неё свой потребитель
/// (`humanizer-gram::numeral`, уже прошедший ревью), и менять её сигнатуру
/// или поведение ради новой нужды — повод тронуть принятый код без
/// необходимости. Эта функция — для проверок, которым часть речи самого
/// разбора важна (`humanizer-gram::agreement`: фильтр пары по части речи
/// до пересечения грамматических категорий — у многозначного слова вроде
/// «новых» есть разбор и как прилагательного, и как существительного, и
/// без части речи их было бы не различить).
pub fn parses_tagged(word: &str) -> Vec<(String, BTreeSet<String>)> {
    MORPH
        .parse(word)
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.tag.pos, Tag::fix_rare_cases(&p.tag.grammemes)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_cases_are_normalized_to_basic_ones() {
        let parses = parses_grammemes("году");
        assert!(parses.iter().any(|g| g.contains("loct")), "{parses:?}");
    }

    /// Четыре вырожденных входа без хорошего разбора: незнакомое слово,
    /// пустая строка, одна буква, одна пунктуация. Это тест только на
    /// отсутствие паники — доказательство есть сам факт, что цикл дочитан
    /// до конца (см. doc-комментарий `parses_grammemes`). Утверждения про
    /// отсутствие редких кодов падежа здесь намеренно НЕТ: у этих четырёх
    /// слов редкому падежу просто неоткуда взяться (проверено вручную —
    /// `"."` разбирается в `Tag::new("PNCT", &[])`, `"ё"` падает в
    /// `Tag::default()`, оба с заведомо пустым набором граммем), так что
    /// такое утверждение было бы истинным независимо от того, зовёт ли
    /// `parses_grammemes` `Tag::fix_rare_cases` — т.е. никого бы не
    /// сторожило. Сторож приведения — отдельным тестом ниже, на словах, у
    /// которых редкий падеж реально приходит из разбора.
    #[test]
    fn unknown_word_does_not_panic() {
        for word in ["ззззщщщ", "", "ё", "."] {
            parses_grammemes(word);
        }
    }

    /// Сторож `Tag::fix_rare_cases` в `parses_grammemes`: слова, у которых
    /// `rs-morphy4` реально отдаёт редкий второй падеж (`loc2`/`gen2`) —
    /// локатив на «-у» без предлога «о» («в лесу́», «на берегу́») — в
    /// отличие от `unknown_word_does_not_panic`, где редкому падежу
    /// неоткуда взяться. Без вызова `Tag::fix_rare_cases` этот тест падает:
    /// проверено снятием вызова в `parses_grammemes` и прогоном
    /// `cargo test -p humanizer-core --all-features -- morphology::tests`
    /// (см. отчёт задачи 1 — сколько из восьми слов дали протечку).
    #[test]
    fn rare_case_words_do_not_leak_rare_codes() {
        const RARE: [&str; 7] = ["gen1", "gen2", "acc1", "acc2", "loc1", "loc2", "voct"];
        for word in [
            "году",
            "берегу",
            "саду",
            "ряду",
            "часу",
            "лесу",
            "углу",
            "краю",
        ] {
            for grammemes in parses_grammemes(word) {
                for rare in RARE {
                    assert!(!grammemes.contains(rare), "{word:?}: {grammemes:?}");
                }
            }
        }
    }

    /// [`parses_tagged`] несёт часть речи рядом с граммемами (которых в
    /// самих граммемах нет — см. её doc-комментарий) и так же приводит
    /// редкие падежи, как [`parses_grammemes`] («году» без приведения не
    /// дал бы `loct» ни на одном разборе — тот же сторож, что у
    /// `rare_cases_are_normalized_to_basic_ones`, только через новую
    /// функцию).
    #[test]
    fn parses_tagged_carries_pos_and_normalizes_rare_cases() {
        let parses = parses_tagged("году");
        assert!(
            parses
                .iter()
                .any(|(pos, g)| pos == "NOUN" && g.contains("loct")),
            "{parses:?}"
        );
    }

    /// То же вырожденное множество входов, что у
    /// `unknown_word_does_not_panic`, для новой функции.
    #[test]
    fn parses_tagged_does_not_panic_on_unknown_input() {
        for word in ["ззззщщщ", "", "ё", "."] {
            parses_tagged(word);
        }
    }
}
