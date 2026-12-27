//! Русский языковой пакет: склейка `rules.rs` в [`LanguagePack`].
//!
//! Калиброванных значений здесь нет — всё приходит из `rules`, которую
//! печатает `scripts/export_web_rules.py --rust` один в один с
//! `skills/humanizer-ru/scripts/humanizer_metrics/`. Руками — только сборка
//! структуры, то есть то, чего в Python нет вообще.

pub mod rules;

use super::LanguagePack;

/// Готовый языковой пакет для русского текста.
pub const RU: LanguagePack = LanguagePack {
    hard_bans: rules::HARD_BANS,
    markers: rules::MARKERS,
    freq_bans: rules::FREQ_BANS,
    genre_muted_bans: rules::GENRE_MUTED_BANS,
    genre_muted_categories: rules::GENRE_MUTED_CATEGORIES,
    genres: rules::GENRES,
    function_words: rules::FUNCTION_WORDS,
    readiness: rules::READINESS,
    readiness_labels: rules::READINESS_LABELS,
    readiness_actions: rules::READINESS_ACTIONS,
    non_russian_share: rules::NON_RUSSIAN_SHARE,
    non_russian_warning: rules::NON_RUSSIAN_WARNING,
};
