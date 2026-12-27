//! Встраиваемое ядро сканера humanizer-ru.
//!
//! Самодостаточная библиотека: не читает файлы с диска и не держит путей
//! в конфиге. Хост передаёт текст напрямую. Модули переносятся с
//! Python-эталона `skills/humanizer-ru/scripts/humanizer_metrics/` один за
//! другим, каждый сверяется с Python на `eval/corpus` отдельным харнессом.

#[cfg(feature = "ru")]
pub mod burstiness;
pub mod lang;
#[cfg(feature = "ru")]
pub mod lexical;
pub mod markdown;
#[cfg(feature = "ru")]
pub mod markers;
#[cfg(feature = "morphology")]
pub mod morphology;
#[cfg(feature = "ru")]
pub mod readiness;
#[cfg(feature = "ru")]
pub mod repeats;
#[cfg(feature = "ru")]
pub mod segment;
#[cfg(feature = "ru")]
pub mod structure;
