//! Хард-баны и маркеры лексики AI-текста.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/markers.py`
//! (`scan_hard_bans`, `scan_markers`, `effective_hard_bans`, `mute_by_genre`).
//! Сами паттерны и пороги в этом файле не живут — они приходят из
//! [`crate::lang::ru::rules`], куда их печатает генератор (задача 2). Здесь
//! только компиляция регексов, поиск совпадений и два фильтра (частотный
//! порог и жанровый список снятых банов/категорий).
//!
//! Жанр передаётся строкой, как в Python (`genre: &str`): перечисление
//! `Genre` появится в задаче 9 и будет отдавать сюда `Genre::as_str()`.

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::lang::ru::rules::{FREQ_BANS, HARD_BANS, MARKERS};
use crate::lang::MarkerKind;

/// Байтовый диапазон попадания. Текст от хоста не нормализуется (`\r`
/// сохраняется), поэтому спаны считаются по тому же тексту, что был передан
/// в `scan_hard_bans`/`scan_markers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Ближайшая граница символа не правее `byte` (и не правее конца строки).
/// Спаны самого крейта всегда на границе символа, но `Span` — публичная
/// структура с публичными полями: хост волен собрать её руками, и тогда
/// `&text[..byte]` паниковал бы посреди символа. Крейт не паникует на вход
/// хоста, поэтому смещение округляется вниз.
fn floor_boundary(text: &str, byte: usize) -> usize {
    let mut byte = byte.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

impl Span {
    /// Тот же диапазон в КОДОВЫХ ТОЧКАХ — единицы, в которых считает позиции
    /// Python (`markers.py:MarkerHit.positions`).
    ///
    /// `text` обязан быть тем же текстом, по которому спан получен.
    pub fn to_chars(&self, text: &str) -> Span {
        let count = |byte: usize| text[..floor_boundary(text, byte)].chars().count();
        Span {
            start: count(self.start),
            end: count(self.end),
        }
    }

    /// Тот же диапазон в единицах UTF-16 — то, чем меряют смещения JS, Java,
    /// C# и Win32 (`String.prototype.slice`, `TextRange`).
    ///
    /// Суррогатная пара не делится: считаются ЦЕЛЫЕ символы, и символ вне BMP
    /// добавляет к счёту сразу 2 (`char::len_utf16`). Поэтому граница никогда
    /// не приходится на середину пары — ни для эмодзи, ни для любого другого
    /// символа за пределами BMP.
    pub fn to_utf16(&self, text: &str) -> Span {
        let count = |byte: usize| {
            text[..floor_boundary(text, byte)]
                .chars()
                .map(char::len_utf16)
                .sum()
        };
        Span {
            start: count(self.start),
            end: count(self.end),
        }
    }
}

/// Одно попадание бана/маркера: как `markers.py:MarkerHit`, но `marker` здесь
/// назван `name` (см. интерфейс задачи 3) и позиции — байтовые, а не
/// кодоточечные.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MarkerHit {
    pub category: String,
    pub name: String,
    pub count: usize,
    pub spans: Vec<Span>,
}

/// Результат одного прогона сканера по всем паттернам категории (хард-баны
/// или маркеры). `truncated` — честный сигнал наружу: хотя бы один паттерн
/// упёрся в [`MAX_BACKTRACKS`] и не досмотрел текст до конца, поэтому
/// `hits`/`count` могут быть НЕДОСЧИТАНЫ относительно Python (у `re` такого
/// предела нет). Именованная структура, а не кортеж `(Vec<MarkerHit>, bool)`:
/// задача 9 обязана поднять этот флаг в `warning`/`unmeasured` отчёта, а
/// `.1` на стыке двух задач — источник молчаливо забытых полей.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MarkerScan {
    pub hits: Vec<MarkerHit>,
    pub truncated: bool,
}

/// Предел числа возвратов (backtracking) на один поиск следующего совпадения
/// в `fancy-regex`. Задан явно через `RegexBuilder`, а не оставлен
/// библиотечным значением по умолчанию: умолчание — деталь реализации
/// зависимости, которая может измениться в любой будущей версии `fancy-regex`
/// без предупреждения, а контракт этого модуля (предсказуемое время ИЛИ
/// честно объявленное `truncated = true`, но никогда не зависание и не
/// паника) обязан быть стабильным сам по себе, а не плыть вместе с чужим
/// умолчанием.
///
/// Значение численно совпадает с текущим умолчанием fancy-regex 0.22
/// (`RegexOptionsBuilder::backtrack_limit`, см. `src/lib.rs:683` пакета) —
/// измерено как достаточное на двух контрольных входах по ~200 КБ каждый
/// (`tests/markers.rs`): патологическом (20 000 повторов «не просто », все
/// 21 хард-бан проходят весь текст без единого исчерпания лимита, худший
/// случай ушёл в 1.08 с на одно попытку поиска) и на реалистичной длинной
/// прозе (повтор настоящего предложения с живыми банами внутри). Текст
/// длиннее на порядок — валидный повод этот предел выше не поднимать, а
/// получить и прочитать `truncated = true`.
///
/// `pub(crate)`, не приватная: тот же предел нужен `readiness.rs` (её
/// регексы собраны тем же `fancy-regex`, под тем же риском упереться в
/// умолчание зависимости) — один объявленный порог на весь крейт, а не
/// копия числа по модулям (task-7 review, Important 2).
pub(crate) const MAX_BACKTRACKS: usize = 1_000_000;

/// Сообщение паники для модулей с РУЧНЫМИ паттернами (`burstiness.rs`,
/// `structure.rs`, `segment.rs`): все их регексы написаны без lookaround и
/// обратных ссылок, поэтому `fancy-regex` делегирует поиск линейному движку
/// `regex`, у которого `Err` при поиске не бывает вовсе — ни по пределу
/// возвратов, ни иначе.
///
/// Инвариант держится не сам собой, а тем, что паттерны этих модулей
/// статичны и правятся руками. Поэтому ошибка поиска там — не вход хоста и
/// не усечение (`truncated` обещал бы сигнал, которого эти паттерны выдать
/// не могут), а нарушенный инвариант: один добавленный `(?!…)` в `LIST_RE`
/// тихо сдвинул бы `list_items`, `paragraphs` и `truncated_ending`. Паника
/// в тестах вместо тихо неверного ответа — ровно то, что нужно (ревью ветки,
/// Important 4).
pub(crate) const LINEAR_ENGINE_ONLY: &str =
    "паттерн обязан быть без lookaround/обратных ссылок: ошибка поиска здесь — \
     нарушенный инвариант модуля, а не усечение (markers::LINEAR_ENGINE_ONLY)";

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2), который сам
    // сверяется с Python; ошибка компиляции здесь — баг в генераторе или в
    // этом модуле, а не во входных данных хоста, поэтому паника на старте
    // процесса уместна (в отличие от паники на самом поиске, см. find_all).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн из rules.rs не скомпилировался: {pattern:?}: {e}"))
}

struct CompiledHardBan {
    name: &'static str,
    regex: Regex,
}

struct CompiledMarker {
    category: &'static str,
    name: &'static str,
    regex: Regex,
}

static HARD_BAN_REGEXES: LazyLock<Vec<CompiledHardBan>> = LazyLock::new(|| {
    HARD_BANS
        .iter()
        .map(|&(name, pattern)| CompiledHardBan {
            name,
            regex: compile(pattern),
        })
        .collect()
});

static MARKER_REGEXES: LazyLock<Vec<CompiledMarker>> = LazyLock::new(|| {
    MARKERS
        .iter()
        .map(|&(category, name, pattern, kind)| {
            let regex = match kind {
                // Паттерн уже несёт (?i) — см. doc-комментарий rules.rs.
                MarkerKind::Regex => compile(pattern),
                // Сырая фраза без экранирования и без (?i): ту же семантику,
                // что `re.escape(phrase)` + `re.IGNORECASE` в Python, здесь
                // даёт `fancy_regex::escape` плюс собранный вручную (?i).
                MarkerKind::Literal => compile(&format!("(?i){}", fancy_regex::escape(pattern))),
            };
            CompiledMarker {
                category,
                name,
                regex,
            }
        })
        .collect()
});

/// Непересекающиеся совпадения `re` в `text`, в порядке возрастания позиции —
/// как `re.finditer` в Python. На `Err` (упор в [`MAX_BACKTRACKS`]) поиск
/// останавливается на уже найденном и возвращает `truncated = true`: у
/// Python `re` такого предела нет и он эти совпадения находит, поэтому
/// дальнейшие позиции в `text` для ЭТОГО паттерна остаются непросмотренными
/// — count ниже настоящего, и об этом нужно сказать вызывающему, а не
/// проглотить молча через `break` без сигнала.
fn find_all(regex: &Regex, text: &str) -> (Vec<Span>, bool) {
    let mut spans = Vec::new();
    for found in regex.find_iter(text) {
        match found {
            Ok(m) => spans.push(Span {
                start: m.start(),
                end: m.end(),
            }),
            Err(_) => return (spans, true),
        }
    }
    (spans, false)
}

/// Находит конструкции из HARD BANS. Любое попадание — провал (до частотных
/// порогов, см. [`effective_hard_bans`]). `truncated` в результате — `true`,
/// если хотя бы один бан не досмотрел `masked` до конца (см. [`find_all`]);
/// задача 9 обязана прокинуть этот флаг дальше, в отчёт.
pub fn scan_hard_bans(masked: &str) -> MarkerScan {
    let mut truncated = false;
    let hits = HARD_BAN_REGEXES
        .iter()
        .filter_map(|ban| {
            let (spans, trunc) = find_all(&ban.regex, masked);
            truncated |= trunc;
            (!spans.is_empty()).then(|| MarkerHit {
                category: "HARD BAN".to_string(),
                name: ban.name.to_string(),
                count: spans.len(),
                spans,
            })
        })
        .collect();
    MarkerScan { hits, truncated }
}

/// Прогоняет лексические категории «Быстрого сканера». `hits` — только
/// попадания, в порядке категорий и паттернов из `rules.rs`; `truncated` —
/// как в [`scan_hard_bans`], но по таблице `MARKERS`.
pub fn scan_markers(masked: &str) -> MarkerScan {
    let mut truncated = false;
    let hits = MARKER_REGEXES
        .iter()
        .filter_map(|marker| {
            let (spans, trunc) = find_all(&marker.regex, masked);
            truncated |= trunc;
            (!spans.is_empty()).then(|| MarkerHit {
                category: marker.category.to_string(),
                name: marker.name.to_string(),
                count: spans.len(),
                spans,
            })
        })
        .collect();
    MarkerScan { hits, truncated }
}

/// Хард-баны после частотных порогов ([`FREQ_BANS`]): то, что реально
/// штрафуется/валит exit. Баны вне `FREQ_BANS` проходят как есть.
pub fn effective_hard_bans(hits: Vec<MarkerHit>, words: usize) -> Vec<MarkerHit> {
    hits.into_iter()
        .filter(|h| {
            let Some(&(_, per)) = FREQ_BANS.iter().find(|&&(name, _)| name == h.name) else {
                return true;
            };
            !(h.count < 2 || (h.count as f64) <= (words as f64) / (per as f64))
        })
        .collect()
}

/// Снимает попадания, законные для `genre` по таблице `table` (строки
/// `GENRE_MUTED_BANS` или `GENRE_MUTED_CATEGORIES` из `rules.rs`). Пустой или
/// неизвестный жанр ничего не снимает — умолчание остаётся строгим.
pub fn mute_by_genre(
    hits: Vec<MarkerHit>,
    genre: &str,
    table: &[(&str, &[&str])],
) -> Vec<MarkerHit> {
    let muted: &[&str] = table
        .iter()
        .find(|&&(g, _)| g == genre)
        .map_or(&[][..], |&(_, names)| names);
    hits.into_iter()
        .filter(|h| !muted.contains(&h.name.as_str()) && !muted.contains(&h.category.as_str()))
        .collect()
}
