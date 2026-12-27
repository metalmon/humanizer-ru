//! Встраиваемое ядро сканера humanizer-ru.
//!
//! Самодостаточная библиотека: не читает файлы с диска и не держит путей
//! в конфиге. Хост передаёт текст напрямую. Модули переносятся с
//! Python-эталона `skills/humanizer-ru/scripts/humanizer_metrics/` один за
//! другим, каждый сверяется с Python на `eval/corpus` отдельным харнессом.

pub mod lang;
pub mod markdown;
#[cfg(feature = "ru")]
pub mod markers;
#[cfg(feature = "ru")]
pub mod segment;
