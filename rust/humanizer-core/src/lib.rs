//! Встраиваемое ядро сканера humanizer-ru.
//!
//! Самодостаточная библиотека: не читает файлы с диска и не держит путей
//! в конфиге. Хост передаёт текст напрямую. Модули переносятся с
//! Python-эталона `skills/humanizer-ru/scripts/humanizer_metrics/` один за
//! другим, каждый сверяется с Python на `eval/corpus` отдельным харнессом.
//!
//! Публичная точка входа — [`Scanner`] (фича `ru`): один объект на процесс,
//! метод [`Scanner::scan`] повторяет конвейер `scan_report()` из
//! `humanizer_metrics/__init__.py` и возвращает [`Report`].
//!
//! # Фичи
//!
//! - `ru` (по умолчанию) — русские правила. **Весь** публичный сканер закрыт
//!   этой фичей, включая ритм и структуру: `segment.rs` несёт русские списки
//!   сокращений, а `burstiness`/`structure` считаются поверх него. Без `ru`
//!   крейт собирается, но умеет только `markdown` (границы чужого текста) —
//!   `Scanner` из него не существует, чтобы API не обещал метрику, которой
//!   без языкового пакета нет.
//! - `morphology` (по умолчанию) — морфологический разбор. Без неё
//!   [`Report::morph`] равен `None`, штраф за номинальность не считается, а
//!   [`Report::unmeasured`] содержит `"nominality"`: граница измерения
//!   объявлена, а не замолчана (так же поступает браузерный `docs/scan.js`,
//!   у которого словаря нет вовсе).
//! - `serde` — выключена по умолчанию. Добавляет производную `Serialize` на
//!   все типы, пересекающие границу крейта: [`Report`], [`Band`], [`Genre`],
//!   [`markers::Span`], [`markers::MarkerHit`], [`markers::MarkerScan`],
//!   [`readiness::ReadinessHit`], [`readiness::ReadinessScan`] и пять
//!   структур метрик ([`burstiness::RhythmStats`],
//!   [`structure::StructureStats`], [`lexical::LexicalStats`],
//!   [`repeats::RepeatStats`], [`morphology::MorphStats`]). Формат выбирает
//!   хост: крейт тянет только `serde` с `derive`, без `serde_json` и прочего
//!   рантайма. `Deserialize` намеренно НЕ производится — потребителя у
//!   обратного разбора нет, а объявленная, но непроверенная десериализация —
//!   ровно та же пустая фича, какой `serde` была до этой правки.

#[cfg(feature = "ru")]
pub mod burstiness;
#[cfg(feature = "ru")]
pub mod context_review;
#[cfg(feature = "morphology")]
pub mod facts;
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
pub mod review;
#[cfg(feature = "ru")]
mod score;
#[cfg(feature = "ru")]
pub mod segment;
#[cfg(feature = "ru")]
pub mod structure;

#[cfg(feature = "ru")]
pub use score::Band;

#[cfg(feature = "ru")]
mod scanner {
    use crate::burstiness::{rhythm, RhythmStats};
    use crate::lang::ru::rules::{
        GENRE_MUTED_BANS, GENRE_MUTED_CATEGORIES, NON_RUSSIAN_SHARE, NON_RUSSIAN_WARNING,
    };
    use crate::lexical::{lexical_stats, LexicalStats};
    use crate::markdown::{mask_foreign, strip_foreign};
    use crate::markers::{effective_hard_bans, mute_by_genre, MarkerHit};
    use crate::readiness::{readiness, ReadinessHit};
    use crate::repeats::{repeat_stats, RepeatStats};
    use crate::score::{cleanliness_score, Band};
    use crate::structure::{structure_stats, StructureStats};

    #[cfg(feature = "morphology")]
    use crate::facts::FactsDiff;
    #[cfg(feature = "morphology")]
    use crate::morphology::{morph_stats, MorphStats};

    /// Предупреждение об усечении списка попаданий. В Python такого нет и быть
    /// не может: у `re` нет предела возвратов, он досчитывает любой текст до
    /// конца. В Rust предел объявлен явно (`markers::MAX_BACKTRACKS`), и когда
    /// движок в него упирается, список попаданий неполон — это обязано дойти
    /// до хоста и в [`Report::warning`], и в [`Report::unmeasured`], а не
    /// исчезнуть по дороге.
    pub const TRUNCATED_WARNING: &str =
        "движок регексов упёрся в предел возвратов, список попаданий неполон";

    /// Жанр регистра: снимает штрафы за обороты, законные для него
    /// (`markers.GENRE_MUTED_BANS`/`GENRE_MUTED_CATEGORIES`). Перечисление, а
    /// не строка: неизвестный жанр непредставим, разбор строки живёт в CLI
    /// хоста. Умолчание Python (`scan_report` без жанра) — [`Genre::Marketing`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize))]
    pub enum Genre {
        Marketing,
        Academic,
        Legal,
        Fiction,
        News,
    }

    impl Genre {
        /// Все жанры в порядке `rules::GENRES` — для перебора хостом и для
        /// теста `genres_match_generated_rules`, который и держит этот
        /// порядок привязанным к сгенерированным данным.
        pub const ALL: [Genre; 5] = [
            Genre::Marketing,
            Genre::Academic,
            Genre::Legal,
            Genre::Fiction,
            Genre::News,
        ];

        /// Имя жанра так, как его ждут таблицы `rules` (`GENRES`). Проверяется
        /// тестом против самих `GENRES`, чтобы переименование или перестановка
        /// в генераторе не превратились в тихую подмену жанра.
        pub fn as_str(self) -> &'static str {
            match self {
                Genre::Marketing => "marketing",
                Genre::Academic => "academic",
                Genre::Legal => "legal",
                Genre::Fiction => "fiction",
                Genre::News => "news",
            }
        }
    }

    /// Полный детерминированный прогон текста — `humanizer_metrics.Report`
    /// (результат `analyze()`), вход для [`cleanliness_score`]. Не публичен:
    /// наружу отдаётся собранный [`Report`], как `ScanReport` в Python.
    pub(crate) struct Analysis {
        pub hard_bans: Vec<MarkerHit>,
        pub markers: Vec<MarkerHit>,
        pub rhythm: RhythmStats,
        /// `None` без фичи `morphology` (см. doc-комментарий крейта).
        pub morph: Option<MorphStats>,
        pub structure: StructureStats,
        pub lexical: LexicalStats,
        pub repeats: RepeatStats,
    }

    /// Морфология без фичи `morphology` недоступна как тип тоже, но поле
    /// [`Report::morph`] обязано существовать и быть `None` — поэтому пустая
    /// структура-заглушка с тем же именем. Своих значений не несёт: её
    /// никогда не создают.
    #[cfg(not(feature = "morphology"))]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MorphStats {
        _never: core::convert::Infallible,
    }

    /// `Serialize` для заглушки выше: производную тут взять неоткуда (у
    /// `Infallible` её нет), а `Option<MorphStats>` в [`Report`] требует
    /// границы `Serialize` независимо от того, бывает ли `Some`. Тело —
    /// пустой `match` по невозможному значению: вызов недостижим по типам,
    /// а не по договорённости.
    #[cfg(all(not(feature = "morphology"), feature = "serde"))]
    impl serde::Serialize for MorphStats {
        fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
            match self._never {}
        }
    }

    /// Отчёт сканера — `humanizer_metrics.ScanReport` (поля `as_dict()`).
    ///
    /// Спаны внутри `hard_bans`, `markers` и `readiness` — байтовые смещения
    /// ТОГО ЖЕ текста, что был передан в [`Scanner::scan`] (не
    /// нормализованного: `\r` сохраняется), а НЕ его заглушенной проекции
    /// `mask_foreign`, по которой эти попадания на самом деле искались:
    /// `Scanner::scan` переводит их обратно через
    /// `crate::markdown::MaskedOffsets` (приватный для крейта, поэтому без
    /// intra-doc ссылки). Проверяется тестом
    /// `spans_address_the_host_text_not_the_masked_projection`, который режет
    /// `text` найденным спаном и сравнивает срез с самой фразой.
    ///
    /// Перевод в кодовые точки и UTF-16 —
    /// [`crate::markers::Span::to_chars`] и [`crate::markers::Span::to_utf16`].
    #[derive(Debug, Clone)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize))]
    pub struct Report {
        /// 0-100, выше = чище.
        pub score: u8,
        /// Полоса вердикта по `score`.
        pub band: Band,
        /// (причина, −очки) — дословно те же строки, что печатает Python.
        pub penalties: Vec<(String, i32)>,
        /// Замечания без штрафа — тоже дословно.
        pub notes: Vec<String>,
        pub genre: Genre,
        pub words: usize,
        /// После частотных порогов и жанрового фильтра.
        pub hard_bans: Vec<MarkerHit>,
        /// После жанрового фильтра.
        pub markers: Vec<MarkerHit>,
        /// Сколько снято жанром: (банов, маркеров).
        pub muted_by_genre: (usize, usize),
        pub readiness: Vec<ReadinessHit>,
        pub rhythm: RhythmStats,
        /// `None` без фичи `morphology`; тогда `unmeasured` содержит
        /// `"nominality"`.
        pub morph: Option<MorphStats>,
        pub structure: StructureStats,
        pub lexical: LexicalStats,
        pub repeats: RepeatStats,
        /// Доля кириллицы среди букв прозы.
        pub cyrillic: f64,
        /// Текст не похож на русский и/или список попаданий усечён. Несколько
        /// причин склеиваются через «; ».
        pub warning: Option<String>,
        /// Что осталось неизмеренным: `"nominality"` без фичи `morphology`,
        /// `"hard_bans"`/`"markers"`/`"readiness"` — если соответствующий
        /// прогон упёрся в предел возвратов регексов.
        pub unmeasured: Vec<String>,
    }

    /// Переводит спаны всех попаданий из координат заглушенного текста в
    /// координаты исходного. Вынесено отдельной функцией, а не циклом на
    /// месте: его нужно применить и к банам, и к маркерам, и забыть один из
    /// двух — ровно та ошибка, которую чинит ревью задачи 9.
    fn remap_spans(hits: &mut [MarkerHit], offsets: &crate::markdown::MaskedOffsets) {
        for hit in hits {
            for span in &mut hit.spans {
                span.start = offsets.to_text(span.start).0;
                span.end = offsets.to_text(span.end).0;
            }
        }
    }

    /// Сканер русского текста. Собственного состояния не держит: регексы и
    /// словарь морфологии живут в `LazyLock`-статиках своих модулей
    /// (markers.rs, readiness.rs, morphology.rs), по одному экземпляру на
    /// процесс. Смысл самого объекта — в том, что [`Scanner::ru`] эти статики
    /// ПРОГРЕВАЕТ: цена компиляции регексов и разбора словаря ложится на
    /// создание сканера, а не на первый `scan`. Поэтому структура пустая, и
    /// держать её в одном экземпляре не обязательно — повторный `ru()`
    /// ничего не пересоздаёт.
    #[derive(Debug, Clone, Copy)]
    pub struct Scanner {
        _private: (),
    }

    impl Scanner {
        /// Сканер русского текста: прогревает статики (см. [`Scanner`]).
        pub fn ru() -> Scanner {
            // Дешевле всего их инициализирует пустой вход.
            let _ = crate::markers::scan_hard_bans("");
            let _ = crate::markers::scan_markers("");
            let _ = readiness("");
            #[cfg(feature = "morphology")]
            let _ = crate::morphology::is_known("");
            Scanner { _private: () }
        }

        /// Полный отчёт по тексту — конвейер `scan_report()` из
        /// `humanizer_metrics/__init__.py`: заглушенный текст для банов и
        /// маркеров, проза для метрик, частотные пороги, жанровый фильтр,
        /// доля кириллицы, готовность письма.
        pub fn scan(&self, text: &str, genre: Genre) -> Report {
            // --- analyze() -------------------------------------------------
            let masked = mask_foreign(text);
            let prose = strip_foreign(text);
            let mut stats = rhythm(&prose);
            // Тире внутри короткой цитаты не типографика автора: считается по
            // заглушенному тексту, ритм — по прозе (`analyze()` в Python).
            stats.em_dash = masked.matches('—').count();
            let mut hard_ban_scan = crate::markers::scan_hard_bans(&masked);
            let mut marker_scan = crate::markers::scan_markers(&masked);
            // `scan_hard_bans`/`scan_markers` ищут по ЗАГЛУШЕННОМУ тексту и
            // отдают байтовые офсеты его, а не `text`: `mask_foreign`
            // сохраняет число символов, но не байтов (GAP — два байта в
            // UTF-8). Отдать их хосту как есть значит подсветить не тот
            // фрагмент (ревью задачи 9, Critical). Переводим тем же
            // механизмом, которым это делает `readiness.rs`.
            let offsets = crate::markdown::MaskedOffsets::new(text, &masked);
            remap_spans(&mut hard_ban_scan.hits, &offsets);
            remap_spans(&mut marker_scan.hits, &offsets);
            let analysis = Analysis {
                hard_bans: hard_ban_scan.hits,
                markers: marker_scan.hits,
                rhythm: stats,
                #[cfg(feature = "morphology")]
                morph: Some(morph_stats(&prose)),
                #[cfg(not(feature = "morphology"))]
                morph: None,
                structure: structure_stats(&prose),
                lexical: lexical_stats(&prose),
                repeats: repeat_stats(&prose),
            };

            // --- scan_report() ---------------------------------------------
            let score = cleanliness_score(&analysis, genre);
            let freq = effective_hard_bans(analysis.hard_bans.clone(), analysis.rhythm.words);
            let freq_total = freq.len();
            let marker_total = analysis.markers.len();
            let bans = mute_by_genre(freq, genre.as_str(), GENRE_MUTED_BANS);
            let soft = mute_by_genre(
                analysis.markers.clone(),
                genre.as_str(),
                GENRE_MUTED_CATEGORIES,
            );
            let readiness_scan = readiness(text);
            let cyrillic = cyrillic_share(text);

            // --- Границы измерения -----------------------------------------
            // Один механизм на оба источника усечения (markers.rs и
            // readiness.rs): флаг `truncated` обязан дойти и до `warning`, и
            // до `unmeasured`. Молчаливое усечение — анти-цель №1 этого
            // крейта (дважды Critical в задачах 3 и 7).
            let mut warnings: Vec<String> = Vec::new();
            let mut unmeasured: Vec<String> = Vec::new();
            if cyrillic < NON_RUSSIAN_SHARE {
                warnings.push(NON_RUSSIAN_WARNING.to_string());
            }
            let truncated: Vec<&str> = [
                ("hard_bans", hard_ban_scan.truncated),
                ("markers", marker_scan.truncated),
                ("readiness", readiness_scan.truncated),
            ]
            .into_iter()
            .filter_map(|(key, flag)| flag.then_some(key))
            .collect();
            if !truncated.is_empty() {
                warnings.push(format!("{TRUNCATED_WARNING}: {}", truncated.join(", ")));
                unmeasured.extend(truncated.into_iter().map(str::to_string));
            }
            #[cfg(not(feature = "morphology"))]
            unmeasured.push("nominality".to_string());

            Report {
                score: score.score,
                band: Band::from_score(score.score),
                penalties: score.penalties,
                notes: score.notes,
                genre,
                words: analysis.rhythm.words,
                muted_by_genre: (freq_total - bans.len(), marker_total - soft.len()),
                hard_bans: bans,
                markers: soft,
                readiness: readiness_scan.hits,
                rhythm: analysis.rhythm,
                morph: analysis.morph,
                structure: analysis.structure,
                lexical: analysis.lexical,
                repeats: analysis.repeats,
                cyrillic,
                warning: (!warnings.is_empty()).then(|| warnings.join("; ")),
                unmeasured,
            }
        }

        /// Факт-замок между двумя версиями текста — `facts::diff_facts`
        /// (задача 6 этапа 2). Отдельная точка входа, а не часть
        /// [`Scanner::scan`]: сравнение нужно хосту ТОЛЬКО когда есть
        /// вторая версия текста (правка модели), а не на каждом прогоне.
        /// Статики модулей `facts`/`review` прогреваются сами при первом
        /// обращении (как и везде в крейте) — [`Scanner::ru`] их не трогает.
        #[cfg(feature = "morphology")]
        pub fn diff_facts(&self, before: &str, after: &str) -> FactsDiff {
            crate::facts::diff_facts(before, after)
        }
    }

    /// Доля кириллицы среди букв прозы — `humanizer_metrics.cyrillic_share`.
    /// Код и цитаты в счёт не идут (`strip_foreign`).
    ///
    /// Python считает буквами `[^\W\d_]`, то есть всё, что `str.isalnum()`
    /// минус десятичные цифры (Nd) и подчёркивание: кроме букв (L*) сюда
    /// попадают числовые НЕ-десятичные знаки — «Ⅻ» (Nl), «²» и «½» (No).
    /// «²» встречается прямо в корпусе (`wiki_baikal.txt`), поэтому они
    /// учтены: `is_alphabetic() || (is_numeric() && !is_ascii_digit())`.
    ///
    /// Остаток расхождения: `std` не даёт проверки на категорию Nd, и
    /// НЕ-ASCII десятичные цифры (арабско-индийские ٠-٩, деванагари ०-९,
    /// полноширинные ０-９) посчитаются здесь буквой, а в Python цифрой.
    /// Задевает это только знаменатель доли, то есть только `warning` о
    /// языке — ни балла, ни полосы оно не касается. На корпусе и синтетике
    /// гейта `cyrillic` сверяется с Python точно, без допуска (см.
    /// `scripts/test_rust_parity.py`, модули `scan-*`).
    pub fn cyrillic_share(text: &str) -> f64 {
        let prose = strip_foreign(text);
        let letters: Vec<char> = prose
            .chars()
            .filter(|c| c.is_alphabetic() || (c.is_numeric() && !c.is_ascii_digit()))
            .collect();
        if letters.is_empty() {
            return 0.0;
        }
        let cyr = letters
            .iter()
            .filter(|c| {
                let lower = c.to_lowercase().next().unwrap_or(**c);
                ('а'..='я').contains(&lower) || lower == 'ё'
            })
            .count();
        cyr as f64 / letters.len() as f64
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::lang::ru::rules::GENRES;

        #[test]
        fn genres_match_generated_rules() {
            // Единственное место, где порядок и написание жанров зафиксированы
            // руками, — `Genre::as_str`. Этот тест привязывает его к
            // сгенерированным `GENRES`: переименование или перестановка в
            // генераторе падает здесь, а не подменяет жанр молча.
            let names: Vec<&str> = Genre::ALL.iter().map(|g| g.as_str()).collect();
            assert_eq!(names, GENRES.to_vec());
        }
    }
}

#[cfg(all(feature = "ru", not(feature = "morphology")))]
pub use scanner::MorphStats;
#[cfg(feature = "ru")]
pub use scanner::{cyrillic_share, Genre, Report, Scanner, TRUNCATED_WARNING};

#[cfg(feature = "ru")]
pub(crate) use scanner::Analysis;
