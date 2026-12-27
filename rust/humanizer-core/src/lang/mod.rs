//! Контракт языкового пакета: что язык обязан предоставить сканеру, чтобы
//! прогнать баны, маркеры, жанровый фильтр и готовность письма.
//!
//! Пороги конкретных метрик (`score`/`burstiness`/`structure`/`lexical`/
//! `repeats`/`markdown`/`morphology`) намеренно НЕ часть этого контракта: это
//! калибровка алгоритма, одна на все языки, а не словарь конкретного языка.
//! Код читает их напрямую из `<lang>::rules::<модуль>` (см. `ru::rules`),
//! когда модули burstiness.rs/score.rs и остальные появятся.

/// Один элемент `LanguagePack::markers`: экранированная фраза (подстрока,
/// ищется литерально) или готовый регекс. Объявляется руками — это тип, а не
/// калиброванное значение (см. markers.py:scan_markers, три ветки разбора).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    /// Литеральная фраза. В Python ищется через `re.escape`; экранирование
    /// на стороне Rust — забота того, кто компилирует регекс (задача 3).
    Literal,
    /// Готовый регекс (кортеж `(метка, паттерн)` или элемент `"re:..."`).
    Regex,
}

/// Правила одного языка: баны, маркеры, жанровые фильтры, готовность письма.
/// Экземпляр — статические данные из `<lang>::rules`, собранные в
/// `<lang>::mod.rs` (см. `ru::RU`).
pub struct LanguagePack {
    pub hard_bans: &'static [(&'static str, &'static str)],
    // (категория, имя, паттерн, MarkerKind) — не (&str, &str, MarkerKind), как
    // в брифе задачи 2: markers.py:scan_markers даёт для элементов-кортежей
    // РАЗНЫЕ label и pat (например "стал символом" и сам регекс), двух строк
    // без потерь не хватает. См. самопроверку в task-2-report.md.
    pub markers: &'static [(&'static str, &'static str, &'static str, MarkerKind)],
    pub freq_bans: &'static [(&'static str, usize)],
    pub genre_muted_bans: &'static [(&'static str, &'static [&'static str])],
    pub genre_muted_categories: &'static [(&'static str, &'static [&'static str])],
    pub genres: &'static [&'static str],
    pub function_words: &'static [&'static str],
    pub readiness: &'static [(&'static str, &'static str)],
    pub readiness_labels: &'static [(&'static str, &'static str)],
    pub readiness_actions: &'static [(&'static str, &'static str)],
    pub non_russian_share: f64,
    pub non_russian_warning: &'static str,
}

#[cfg(feature = "ru")]
pub mod ru;
