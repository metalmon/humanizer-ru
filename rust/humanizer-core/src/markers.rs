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
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Одно попадание бана/маркера: как `markers.py:MarkerHit`, но `marker` здесь
/// назван `name` (см. интерфейс задачи 3) и позиции — байтовые, а не
/// кодоточечные.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerHit {
    pub category: String,
    pub name: String,
    pub count: usize,
    pub spans: Vec<Span>,
}

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2), который сам
    // сверяется с Python; ошибка компиляции здесь — баг в генераторе или в
    // этом модуле, а не во входных данных хоста, поэтому паника на старте
    // процесса уместна (в отличие от паники на самом поиске, см. find_all).
    // Лимит отката оставлен библиотечным (1_000_000 в fancy-regex 0.22) — на
    // патологическом вводе (`pathological_input_finishes_in_time`) его
    // хватает, чтобы уложиться в бюджет теста без доп. настройки.
    Regex::new(pattern)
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
        .map(|&(name, pattern)| CompiledHardBan { name, regex: compile(pattern) })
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
            CompiledMarker { category, name, regex }
        })
        .collect()
});

/// Непересекающиеся совпадения `re` в `text`, в порядке возрастания позиции —
/// как `re.finditer` в Python. На `Err` (упор в библиотечный лимит возвратов
/// `fancy-regex`) поиск останавливается на уже найденном, не паникуя: движок
/// не отдаёт на откуп хосту решение о панике на его собственном тексте.
fn find_all(regex: &Regex, text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    for found in regex.find_iter(text) {
        match found {
            Ok(m) => spans.push(Span { start: m.start(), end: m.end() }),
            Err(_) => break,
        }
    }
    spans
}

/// Находит конструкции из HARD BANS. Любое попадание — провал (до частотных
/// порогов, см. [`effective_hard_bans`]).
pub fn scan_hard_bans(masked: &str) -> Vec<MarkerHit> {
    HARD_BAN_REGEXES
        .iter()
        .filter_map(|ban| {
            let spans = find_all(&ban.regex, masked);
            (!spans.is_empty()).then(|| MarkerHit {
                category: "HARD BAN".to_string(),
                name: ban.name.to_string(),
                count: spans.len(),
                spans,
            })
        })
        .collect()
}

/// Прогоняет лексические категории «Быстрого сканера». Возвращает только
/// попадания, в порядке категорий и паттернов из `rules.rs`.
pub fn scan_markers(masked: &str) -> Vec<MarkerHit> {
    MARKER_REGEXES
        .iter()
        .filter_map(|marker| {
            let spans = find_all(&marker.regex, masked);
            (!spans.is_empty()).then(|| MarkerHit {
                category: marker.category.to_string(),
                name: marker.name.to_string(),
                count: spans.len(),
                spans,
            })
        })
        .collect()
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
