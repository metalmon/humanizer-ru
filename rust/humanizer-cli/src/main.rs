//! CLI `humanizer` — тонкая обёртка над `humanizer-core`, без Python.
//!
//! Аргументы и exit-коды повторяют `skills/humanizer-ru/scripts/scan.py`:
//! `source` (файл или `-` для stdin), `--json`, `--strict`, `--before ФАЙЛ`,
//! `--genre <marketing|academic|legal|fiction|news>`, плюс `-h`/`--help` и
//! `--version` — то, что `scan.py` получает от argparse бесплатно, а здесь
//! пришлось написать руками (см. [`HELP`]). `--grammar` — исключение из
//! «повторяет scan.py»: у Python-слоя его нет вовсе, это расширение
//! Rust-порта (слой проверки согласования `humanizer-gram`, задача 7 этапа
//! 3, см. ниже).
//!
//! Разбор аргументов и JSON — руками: зависимостей задача 10 не добавляет,
//! а набор флагов маленький и фиксированный.
//!
//! # `--grammar` (задача 7 этапа 3)
//!
//! Флаг добавляет блок `grammar` в `--json` и дополнительный раздел в
//! текстовый отчёт — находки `humanizer_gram::check` (числовое
//! согласование, падежное по именной группе, цифра-против-прописи; без
//! интра-doc-ссылки: без фичи `morphology` зависимость `humanizer-gram`
//! не подключена вовсе — `dep:humanizer-gram` в `Cargo.toml` — и имени
//! `humanizer_gram` в крейте нет, `cargo doc --no-default-features` иначе
//! падал бы на висячей ссылке). Без флага вывод не меняется ни на байт —
//! построение находок целиком стоит за `args.grammar.then(...)` в
//! [`run`], и блок дописывается в уже собранные поля/строки, а не
//! переписывает их.
//!
//! Позиции находок в `--json` — КОДОВЫЕ ТОЧКИ, как и весь остальной вывод
//! CLI (см. доккомент [`report_json`]): спаны `humanizer_gram::Finding` —
//! байтовые (доккомент крейта), перевод — тем же путём, что у любого
//! другого спана CLI, `humanizer_core::markers::Span::to_chars` (см.
//! `compute_grammar_view`, без интра-doc-ссылки: без фичи `morphology`
//! этой функции в крейте нет вовсе, `cargo doc --no-default-features`
//! иначе падал бы на висячей ссылке, как и у `compute_before_view` ниже).
//! Это главное место отказов проекта (см. README) — здесь эталон координат
//! один: текст хоста в кодовых точках, байтовый спан крейта приводится к
//! нему, а не наоборот.
//!
//! Слой `humanizer-gram` целиком стоит на фиче ядра `morphology` (как и
//! `--before`, см. ниже) — без неё `--grammar` отвечает понятной ошибкой и
//! кодом 2 ([`reject_grammar_without_morphology`]), а не молча
//! игнорируется и не роняет сборку.
//!
//! Находки `--grammar` НЕ входят в код возврата: слой проверки согласования
//! по спеке не назначает строгость, он сообщает вид находки, а решает хост
//! — этот CLI здесь такой же хост, как любой другой. `fail_facts`/
//! `has_hard_bans` в [`run`] не видят `grammar_view` вовсе.
//!
//! # `--before` и `--strict` (задача 8 этапа 2)
//!
//! `--strict` в `scan.py:111-112` существует ТОЛЬКО как модификатор
//! `--before` (`if args.strict and not args.before: ap.error("--strict
//! требует --before")`) — с хард-банами он не связан вовсе, это было
//! неверно описано в более ранней версии этого файла (ревью задачи 10,
//! Important 1: прежняя версия завязывала exit-код на хард-баны под видом
//! `--strict`, что разошлось с авторитетом и само по себе было
//! fail-open — усечённый на пределе возвратов регекса прогон рапортовал бы
//! «чисто»). `--strict` без `--before` ВСЕГДА ошибка использования, как и в
//! Python — см. [`parse_args`]; это условие не зависит от фичи `morphology`.
//!
//! `--before` стоит на `Scanner::diff_facts`, закрытом фичей ядра
//! `morphology` (как и у `humanizer-core` — см. его doc-комментарий,
//! задача 6 этапа 2: у Python деградированного пути нет, придумывать свой
//! было бы расхождением). Без этой фичи `--before` отвечает внятной
//! ошибкой и кодом 2 ([`reject_before_without_morphology`]), а состав
//! JSON/текста БЕЗ `--before` не меняется вовсе — это Review Focus 4 плана
//! этапа 2 (`humanizer-cli/Cargo.toml` форвардит свою фичу `morphology` в
//! `humanizer-core/morphology`, см. doc-комментарий там).
//!
//! Коды возврата у `scan.py:130`: `fail_facts = fdiff is not None and
//! (not fdiff.ok or (args.strict and fdiff.requires_review))` — код 2 при
//! появлении нового факта (`not ok`) НЕЗАВИСИМО от `--strict`, и
//! дополнительно код 2 при `--strict` и мягком `requires_review`.
//! `FactsDiff::truncated` сюда добавлен третьим условием ОДНИМ `||` — не
//! Python-понятие (у `re` нет предела возвратов), а решение, принятое для
//! этого крейта: усечённый факт-замок не "прошёл", даже когда `ok == true`
//! и добавленных фактов нет — см. `compute_before_view` (без фичи
//! `morphology` этой функции в крейте нет вовсе, поэтому без ссылки:
//! `cargo doc --no-default-features` иначе падал бы на висячей ссылке).

mod json;

use std::env;
use std::fs;
use std::io::{self, Read};
use std::process::ExitCode;

use humanizer_core::lang::ru::rules::lexical::LEX_MIN_TOKENS;
use humanizer_core::{Genre, Report, Scanner};

use json::Json;

struct Args {
    source: String,
    json: bool,
    genre: Genre,
    before: Option<String>,
    strict: bool,
    grammar: bool,
}

fn genre_from_str(s: &str) -> Result<Genre, String> {
    Genre::ALL
        .iter()
        .copied()
        .find(|g| g.as_str() == s)
        .ok_or_else(|| {
            let allowed = Genre::ALL
                .iter()
                .map(|g| g.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("неизвестный жанр {s:?}, допустимы: {allowed}")
        })
}

/// Справка `-h`/`--help`. Формулировки взяты из `ap.add_argument(...)` в
/// `scan.py:96-108` по смыслу, но написаны здесь руками, а не экспортированы
/// генератором: тексты argparse живут в слое CLI (`scan.py`), а генератор
/// печатает только то, что лежит в пакете `humanizer_metrics` — то же
/// решение, что принято по длинной фразе о нерусском тексте (см.
/// `rust/README.md`).
const HELP: &str = "\
Детерминированный сканер AI-маркеров (humanizer-ru).

Использование:
  humanizer <source> [--json] [--genre ЖАНР] [--before ФАЙЛ [--strict]] [--grammar]
  humanizer --help | --version

Аргументы:
  <source>          файл с текстом или '-' для stdin

Параметры:
  --json            вывод в JSON (состав полей — как у scan.py --json)
  --genre ЖАНР      жанр текста: снимает маркеры, законные для регистра
                    (academic, legal, fiction, news). Допустимы: marketing,
                    academic, legal, fiction, news. По умолчанию marketing —
                    строгий режим, под него откалиброваны пороги
  --before ФАЙЛ     исходник до правки: добавит «было/стало» по чистоте и
                    проверит факт-замок (числа, даты, имена, ссылки, код).
                    Новый факт, которого не было в исходнике, даёт код 2.
                    facts.ok=true означает только отсутствие новых жёстких
                    элементов, при этом возможен facts.status=review_required.
                    Требует сборку с фичей ядра `morphology` (включена по
                    умолчанию) — без неё команда отвечает ошибкой и кодом 2
  --strict          модификатор --before: вернуть код 2 при любом статусе
                    review_required, даже когда новых фактов нет. Без
                    --before — всегда ошибка использования (код 2)
  --grammar         проверка согласования (humanizer-gram): числовое
                    согласование, падежное по именной группе, цифра
                    против прописи. Добавляет блок grammar в --json и
                    раздел в текстовый отчёт; без флага вывод не меняется.
                    Находки НЕ влияют на код возврата — решение о
                    строгости принимает вызывающий, не эта команда.
                    Требует сборку с фичей ядра `morphology` (включена по
                    умолчанию) — без неё команда отвечает ошибкой и кодом 2
  -h, --help        показать эту справку и выйти
  --version         показать версию и выйти

Коды возврата:
  0  хард-банов нет (или пустой текст); явные -h/--help/--version — тоже 0
  1  найдены хард-баны
  2  ошибка использования или чтения файла, в т.ч. запуск совсем без
     аргументов (как scan.py без обязательного source); с --before — также
     появление нового факта, срабатывание --strict на review_required или
     усечённый факт-замок (предел возвратов регекса, неполный ответ).
     --grammar на код возврата не влияет никогда — см. выше

Текстовый отчёт (без --json) беднее питоновского: в нём нет четырёх готовых
прозаических вердиктов scan.py (ритм, маркеры, номинальность, структура) —
это функции представления Python, в переносимый интерфейс они не входят.
Все числа, по которым эти вердикты считаются, отдаёт --json. Подробности:
rust/README.md.
";

/// Усечение факт-замка (предел возвратов регекса, неполный ответ) — не
/// Python-понятие, решение этого крейта (см. doc-комментарий модуля,
/// «truncated»). Та же форма, что `scanner::TRUNCATED_WARNING` этапа 1
/// (предупреждение для глаз + имя в `unmeasured`/списке строк), но другой
/// текст: там — предел на `hard_bans`/`markers`/`readiness` внутри одного
/// скана, здесь — предел внутри `diff_facts` между ДВУМЯ текстами.
const FACTS_TRUNCATED_WARNING: &str =
    "факт-замок упёрся в предел возвратов регекса, сравнение «было/стало» неполно";

/// `--before` без фичи ядра `morphology`: `Scanner::diff_facts` не
/// существует вовсе (Review Focus 4 плана этапа 2). Под фичей — всегда
/// `Ok`, проверка уходит в [`compute_before_view`].
#[cfg(feature = "morphology")]
fn reject_before_without_morphology(_before: &Option<String>) -> Result<(), String> {
    Ok(())
}

#[cfg(not(feature = "morphology"))]
fn reject_before_without_morphology(before: &Option<String>) -> Result<(), String> {
    if before.is_some() {
        Err(
            "--before недоступен: бинарь собран без фичи ядра morphology \
             (факт-замок требует морфологический разбор)"
                .to_string(),
        )
    } else {
        Ok(())
    }
}

/// `--grammar` без фичи ядра `morphology`: `humanizer_gram::check` не
/// существует вовсе (сам `humanizer-gram` целиком стоит на `morphology`,
/// см. его `Cargo.toml`) — та же форма, что у [`reject_before_without_morphology`]
/// чуть выше, и то же решение брифа (задача 7 этапа 3): молча игнорировать
/// флаг нельзя, слой проверки не состоялся бы, а программа отрапортовала
/// бы успех.
#[cfg(feature = "morphology")]
fn reject_grammar_without_morphology(_grammar: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(not(feature = "morphology"))]
fn reject_grammar_without_morphology(grammar: bool) -> Result<(), String> {
    if grammar {
        Err(
            "--grammar недоступен: бинарь собран без фичи ядра morphology \
             (проверка согласования требует морфологический разбор)"
                .to_string(),
        )
    } else {
        Ok(())
    }
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut json = false;
    let mut genre = Genre::Marketing;
    let mut source: Option<String> = None;
    let mut before: Option<String> = None;
    let mut strict = false;
    let mut grammar = false;
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        match arg {
            "--json" => json = true,
            // Сам флаг разбирается безусловно — проверка «`--strict` требует
            // `--before`» (`scan.py:111-112`) сделана ПОСЛЕ разбора, в
            // `run()`, ровно как `ap.error` у Python вызывается после
            // `ap.parse_args()`, а не во время разбора одного токена.
            "--strict" => strict = true,
            // Та же форма: сам флаг разбирается безусловно, а проверка «без
            // фичи ядра `morphology` это понятная ошибка, не молчаливый
            // no-op» (задача 7 этапа 3) — тоже ПОСЛЕ разбора, в `run()`, как
            // и аналогичная проверка для `--before` (`reject_before_without_morphology`).
            "--grammar" => grammar = true,
            "--before" => {
                i += 1;
                let val = argv
                    .get(i)
                    .ok_or_else(|| "--before требует значение".to_string())?;
                before = Some(val.clone());
            }
            _ if arg.starts_with("--before=") => {
                before = Some(arg["--before=".len()..].to_string());
            }
            "--genre" => {
                i += 1;
                let val = argv
                    .get(i)
                    .ok_or_else(|| "--genre требует значение".to_string())?;
                genre = genre_from_str(val)?;
            }
            _ if arg.starts_with("--genre=") => {
                genre = genre_from_str(&arg["--genre=".len()..])?;
            }
            // Любой аргумент с ведущим дефисом, кроме ровно `-` (stdin), —
            // флаг, а не имя файла. До правки односимвольные флаги (`-h`,
            // `-x`) проваливались в позиционный аргумент и выдавали «файл не
            // найден: -h» (ревью задачи 10, Minor; добавление контроллера к
            // волне правок ветки).
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("неизвестный аргумент: {arg}"));
            }
            _ if source.is_none() => source = Some(arg.to_string()),
            other => return Err(format!("лишний аргумент: {other}")),
        }
        i += 1;
    }
    let source = source.ok_or_else(|| "не указан source (файл или -)".to_string())?;
    Ok(Args {
        source,
        json,
        genre,
        before,
        strict,
        grammar,
    })
}

/// Текст из файла или stdin. BOM в начале снимается (как `scan.py:_read` —
/// `utf-8-sig`/`lstrip("﻿")`), иначе U+FEFF считается невидимым
/// символом и роняет балл чистого текста.
fn read_source(source: &str) -> Result<String, String> {
    let raw = if source == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|_| "stdin не в кодировке UTF-8, передайте текст в UTF-8".to_string())?;
        buf
    } else {
        let bytes = fs::read(source).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                format!("файл не найден: {source}")
            } else {
                format!("не могу прочитать {source}: {e}")
            }
        })?;
        String::from_utf8(bytes)
            .map_err(|_| format!("{source} не в кодировке UTF-8, сохраните файл в UTF-8"))?
    };
    Ok(raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string())
}

/// `scan.py:_line_numbers` — номера строк первых вхождений («стр. 3, 7»),
/// чтобы находку можно было найти в тексте глазами. `positions` — байтовые
/// смещения В ТЕКСТЕ ХОСТА (`MarkerHit::spans`/`ReadinessHit::span` уже
/// переведены в эти координаты, см. doc-комментарий `humanizer_core::Report`).
fn line_numbers(text: &str, positions: &[usize], limit: usize) -> String {
    let mut lines: Vec<usize> = positions
        .iter()
        .map(|&p| text[..p].matches('\n').count() + 1)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let shown: Vec<String> = lines.iter().take(limit).map(usize::to_string).collect();
    let mut out = format!("стр. {}", shown.join(", "));
    if lines.len() > limit {
        out.push_str(&format!(", +{}", lines.len() - limit));
    }
    out
}

fn hits_json(hits: &[humanizer_core::markers::MarkerHit], text: &str) -> Json {
    Json::Arr(
        hits.iter()
            .map(|h| {
                Json::Obj(vec![
                    ("category", Json::str(h.category.clone())),
                    ("name", Json::str(h.name.clone())),
                    ("count", Json::UInt(h.count)),
                    (
                        "positions",
                        Json::Arr(
                            h.spans
                                .iter()
                                .map(|s| Json::UInt(s.to_chars(text).start))
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect(),
    )
}

fn readiness_json(hits: &[humanizer_core::readiness::ReadinessHit]) -> Json {
    Json::Arr(
        hits.iter()
            .map(|h| {
                let end = h.char_start + h.text.chars().count();
                Json::Obj(vec![
                    ("kind", Json::str(h.kind.clone())),
                    ("start", Json::UInt(h.char_start)),
                    ("end", Json::UInt(end)),
                    ("text", Json::str(h.text.clone())),
                ])
            })
            .collect(),
    )
}

fn rhythm_json(r: &humanizer_core::burstiness::RhythmStats) -> Json {
    Json::Obj(vec![
        ("sentences", Json::UInt(r.sentences)),
        ("words", Json::UInt(r.words)),
        ("mean_len", Json::Float(r.mean_len)),
        ("stdev_len", Json::Float(r.stdev_len)),
        ("cv_len", Json::Float(r.cv_len)),
        ("min_len", Json::UInt(r.min_len)),
        ("max_len", Json::UInt(r.max_len)),
        ("short_share", Json::Float(r.short_share)),
        ("long_share", Json::Float(r.long_share)),
        ("em_dash", Json::UInt(r.em_dash)),
        ("ellipsis", Json::UInt(r.ellipsis)),
        ("parentheses", Json::UInt(r.parentheses)),
        ("questions", Json::UInt(r.questions)),
        ("staccato_runs", Json::UInt(r.staccato_runs)),
        ("staccato_max", Json::UInt(r.staccato_max)),
    ])
}

// Без фичи `morphology` (не умолчание этого бинаря, но реальная сборка —
// задача 8 этапа 2 сделала `--no-default-features` этого пакета НАСТОЯЩИМ,
// см. `Cargo.toml`) `humanizer_core::morphology::MorphStats` не существует
// как тип вовсе, а `Report::morph` — заглушка-пустышка с тем же именем, но
// без полей (`humanizer_core::MorphStats`, см. doc-комментарий
// `humanizer-core/src/lib.rs`): она всегда `None` и до полей никогда не
// доходит, но ОБРАЩАТЬСЯ к несуществующим `m.nouns` и т.п. нельзя даже в
// недостижимой ветке — это не пройдёт сборку. Поэтому у функции два тела,
// а не одно с `#[cfg]` внутри; `None => Json::Null` в морфологической
// версии честно отражает «не измерено», а не подставляет нули, которые
// выглядели бы как настоящий (нулевой) замер — Python такого случая не
// знает вовсе (морфология у него есть всегда).
#[cfg(feature = "morphology")]
fn morph_json(m: Option<&humanizer_core::morphology::MorphStats>) -> Json {
    match m {
        Some(m) => Json::Obj(vec![
            ("nouns", Json::UInt(m.nouns)),
            ("verbs", Json::UInt(m.verbs)),
            ("noun_verb_ratio", Json::Float(m.noun_verb_ratio)),
            ("nominalizations", Json::UInt(m.nominalizations)),
            ("tokens", Json::UInt(m.tokens)),
        ]),
        None => Json::Null,
    }
}

#[cfg(not(feature = "morphology"))]
fn morph_json(_m: Option<&humanizer_core::MorphStats>) -> Json {
    Json::Null
}

fn structure_json(s: &humanizer_core::structure::StructureStats) -> Json {
    Json::Obj(vec![
        ("paragraphs", Json::UInt(s.paragraphs)),
        ("para_mean_sent", Json::Float(s.para_mean_sent)),
        ("para_cv", Json::Float(s.para_cv)),
        ("list_items", Json::UInt(s.list_items)),
        ("listicle_share", Json::Float(s.listicle_share)),
        ("title_case_headings", Json::UInt(s.title_case_headings)),
        ("truncated_ending", Json::Bool(s.truncated_ending)),
    ])
}

fn lexical_json(l: &humanizer_core::lexical::LexicalStats) -> Json {
    Json::Obj(vec![
        ("tokens", Json::UInt(l.tokens)),
        ("mattr", Json::Float(l.mattr)),
    ])
}

fn repeats_json(r: &humanizer_core::repeats::RepeatStats) -> Json {
    Json::Obj(vec![
        ("tokens", Json::UInt(r.tokens)),
        (
            "phrases",
            Json::Arr(r.phrases.iter().map(|p| Json::str(p.clone())).collect()),
        ),
    ])
}

/// `ScanReport.as_dict()` — состав полей дословно тот же (см. task-10-brief.md
/// и `humanizer_metrics/__init__.py`). Позиции — в КОДОВЫХ ТОЧКАХ, как у
/// Python (`str` индексируется кодовыми точками), не в байтах: `Span` крейка
/// — байтовый, перевод через `Span::to_chars`/`char_start` ниже.
///
/// Возвращает поля, а НЕ готовый `Json::Obj`: вызывающий (`run()`) с
/// `--before` дописывает поля `before`/`facts` (`scan.py:134-135`) и, при
/// усечённом факт-замке, дополняет это же `warning`/`unmeasured` —
/// обёртка в объект нужна только один раз, в самом конце.
fn report_json(report: &Report, text: &str) -> Vec<(&'static str, Json)> {
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("score", Json::UInt(report.score as usize)),
        ("band", Json::str(report.band.as_str())),
        (
            "penalties",
            Json::Arr(
                report
                    .penalties
                    .iter()
                    .map(|(reason, points)| {
                        Json::Obj(vec![
                            ("reason", Json::str(reason.clone())),
                            ("points", Json::Int(i64::from(*points))),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "notes",
            Json::Arr(report.notes.iter().map(|n| Json::str(n.clone())).collect()),
        ),
        ("genre", Json::str(report.genre.as_str())),
        ("readiness", readiness_json(&report.readiness)),
        ("words", Json::UInt(report.words)),
        ("hard_bans", hits_json(&report.hard_bans, text)),
        (
            "hard_ban_count",
            Json::UInt(report.hard_bans.iter().map(|h| h.count).sum()),
        ),
        ("markers", hits_json(&report.markers, text)),
        (
            "marker_count",
            Json::UInt(report.markers.iter().map(|h| h.count).sum()),
        ),
        (
            "muted_by_genre",
            Json::Obj(vec![
                ("hard_bans", Json::UInt(report.muted_by_genre.0)),
                ("markers", Json::UInt(report.muted_by_genre.1)),
            ]),
        ),
        ("rhythm", rhythm_json(&report.rhythm)),
        ("morph", morph_json(report.morph.as_ref())),
        ("structure", structure_json(&report.structure)),
        ("lexical", lexical_json(&report.lexical)),
        ("repeats", repeats_json(&report.repeats)),
    ];
    if let Some(warning) = &report.warning {
        fields.push(("warning", Json::str(warning.clone())));
    }
    // `unmeasured` поля в `ScanReport.as_dict()` нет и быть не может: у `re`
    // нет предела возвратов, а морфология в Python есть всегда. Но CLI —
    // единственный интерфейс агента-скилла, и дизайн требует, чтобы ЛЮБОЕ
    // расхождение доходило до него либо через CI, либо через `unmeasured`
    // (ревью ветки, Minor 2). Печатается по тому же правилу, что и
    // `warning` — только непустым: на корпусе и сборке по умолчанию список
    // пуст, поэтому проверка «лишних ключей» в
    // `scripts/test_rust_parity.py:_compare_cli` остаётся зелёной.
    if !report.unmeasured.is_empty() {
        fields.push((
            "unmeasured",
            Json::Arr(
                report
                    .unmeasured
                    .iter()
                    .map(|u| Json::str(u.clone()))
                    .collect(),
            ),
        ));
    }
    fields
}

/// Объявляет усечение факт-замка в уже собранных полях `--json` — та же
/// ФОРМА, которой этап 1 уже объявляет усечение `hard_bans`/`markers`/
/// `readiness` (`warning` — строка для глаз, `unmeasured` — список имён для
/// кода): дописывает в существующие поля, если они уже есть (например,
/// `report.warning` про нерусский текст), иначе заводит их. Не трогает
/// `ok`/`status`/`facts_verdict` внутри `facts{...}` — паритет с Python
/// там запрещено ломать (см. doc-комментарий модуля); усечение объявляется
/// РЯДОМ, не переписывая жёсткую грань.
fn announce_truncation(
    fields: &mut Vec<(&'static str, Json)>,
    message: &str,
    unmeasured_item: &'static str,
) {
    match fields.iter_mut().find(|(k, _)| *k == "warning") {
        Some((_, Json::Str(existing))) => {
            existing.push_str("; ");
            existing.push_str(message);
        }
        _ => fields.push(("warning", Json::str(message))),
    }
    match fields.iter_mut().find(|(k, _)| *k == "unmeasured") {
        Some((_, Json::Arr(items))) => items.push(Json::str(unmeasured_item)),
        _ => fields.push(("unmeasured", Json::Arr(vec![Json::str(unmeasured_item)]))),
    }
}

/// Результат обработки `--before` — ОДНА сводка для обеих веток вывода
/// (`--json`/текст), сама не завязанная на фичу `morphology`: поля —
/// простые типы и уже готовый [`Json`]/строки. Это нарочно — тип не может
/// зависеть от фичи, иначе `run()` не собрался бы без `morphology`, а
/// `args.before` там гарантированно `None` (см. [`reject_before_without_morphology`]),
/// то есть значение этого типа просто никогда не станет `Some`. Конструирует
/// его только `compute_before_view` (без интра-doc-ссылки: без фичи
/// `morphology` этой функции в крейте нет вовсе, `cargo doc
/// --no-default-features` иначе падал бы на висячей ссылке) — закрытый
/// фичей целиком, внутри него можно свободно звать `Scanner::diff_facts`.
struct BeforeView {
    source: String,
    before_score: u8,
    before_band: &'static str,
    /// Блок факт-замка (`scan.py:220-238`) построчно, БЕЗ ведущей пустой
    /// строки — её печатает вызывающий между этим блоком и остальным
    /// отчётом, как и `scan.py:220-221` (`print(); print(f"Факт-замок...")`).
    facts_lines: Vec<String>,
    /// `facts{...}` (`scan.py:134-135`, `FactsDiff.as_dict()`), уже собранный.
    facts_json: Json,
    /// `fail_facts` у `scan.py:130` плюс `FactsDiff::truncated` (см.
    /// doc-комментарий модуля) — решение, принимается здесь целиком.
    fail_facts: bool,
    truncated: bool,
}

/// Результат `--grammar` — ОДНА сводка для обеих веток вывода
/// (`--json`/текст), сама не завязанная на фичу `morphology`: та же причина,
/// что у [`BeforeView`] чуть выше, — `humanizer_gram::Finding` живёт только
/// под фичей, а `args.grammar` без неё уже отвергнут
/// ([`reject_grammar_without_morphology`]), так что значение этого типа
/// просто никогда не станет `Some` в сборке без морфологии. Конструирует
/// его только `compute_grammar_view` (без интра-doc-ссылки: без фичи
/// `morphology` этой функции в крейте нет вовсе, та же причина, что у
/// `compute_before_view`).
struct GrammarView {
    /// `grammar` в `--json` — уже готовый массив находок, позиции в КОДОВЫХ
    /// ТОЧКАХ (тем же путём, что и остальные спаны CLI, см. [`report_json`]).
    json: Json,
    /// Строки текстового отчёта (без обёртки `println!` — её делает вызывающий,
    /// как и у [`BeforeView::facts_lines`]).
    lines: Vec<String>,
}

/// `FindingKind` → имя для JSON/текста. Snake_case от имён вариантов —
/// решение этого CLI (крейт `humanizer-gram` строкового представления не
/// экспортирует вовсе, см. его `lib.rs`).
#[cfg(feature = "morphology")]
fn grammar_kind_str(kind: humanizer_gram::FindingKind) -> &'static str {
    use humanizer_gram::FindingKind::*;
    match kind {
        NumeralAgreement => "numeral_agreement",
        CaseAgreement => "case_agreement",
        SpelledNumberMismatch => "spelled_number_mismatch",
        SpelledFormMismatch => "spelled_form_mismatch",
    }
}

/// Строит [`GrammarView`] целиком: гоняет `humanizer_gram::check` и переводит
/// спаны находок в координаты хоста для `--json`. Спаны `Finding` —
/// БАЙТОВЫЕ (доккомент крейта, `humanizer-gram/src/lib.rs`), а сквозной
/// контракт этого CLI — кодовые точки, как у `scan.py --json`
/// (см. доккомент [`report_json`]): перевод — ТЕМ ЖЕ путём, что у остальных
/// спанов CLI, `humanizer_core::markers::Span::to_chars` (см.
/// `hits_json`/`readiness_json` выше) — отдельного перевода координат этот
/// слой не придумывает.
///
/// Решение по коду возврата — не здесь: находки `--grammar` не входят ни в
/// `fail_facts`, ни в `has_hard_bans` (см. `run()`) — слой согласования
/// сообщает вид находки, решает хост, а не сам CLI.
#[cfg(feature = "morphology")]
fn compute_grammar_view(text: &str) -> GrammarView {
    let findings = humanizer_gram::check(text);
    let json = Json::Arr(
        findings
            .iter()
            .map(|f| {
                let chars = humanizer_core::markers::Span {
                    start: f.start,
                    end: f.end,
                }
                .to_chars(text);
                Json::Obj(vec![
                    ("kind", Json::str(grammar_kind_str(f.kind))),
                    ("start", Json::UInt(chars.start)),
                    ("end", Json::UInt(chars.end)),
                    (
                        "parse_rank",
                        match f.parse_rank {
                            Some(r) => Json::UInt(r),
                            None => Json::Null,
                        },
                    ),
                ])
            })
            .collect(),
    );
    let mut lines = vec![format!("Грамматика (согласование): {}", findings.len())];
    if findings.is_empty() {
        lines.push("  ✓ чисто".to_string());
    } else {
        for f in &findings {
            // Фрагмент — байтовый срез `text`, граница гарантирована
            // доккомментом `humanizer_gram::check` (спаны всегда переведены
            // в текст хоста и лежат на границе символа).
            let fragment = &text[f.start..f.end];
            lines.push(format!(
                "  • [{}] «{fragment}» ({})",
                grammar_kind_str(f.kind),
                line_numbers(text, &[f.start], 1)
            ));
        }
    }
    GrammarView { json, lines }
}

#[cfg(feature = "morphology")]
fn facts_json(
    diff: &humanizer_core::facts::FactsDiff,
    before_text: &str,
    after_text: &str,
) -> Json {
    Json::Obj(vec![
        ("ok", Json::Bool(diff.ok())),
        (
            "lost",
            Json::Arr(diff.lost.iter().map(|s| Json::str(s.clone())).collect()),
        ),
        (
            "added",
            Json::Arr(diff.added.iter().map(|s| Json::str(s.clone())).collect()),
        ),
        ("kept", Json::UInt(diff.kept)),
        (
            "soft_added",
            Json::Arr(
                diff.soft_added
                    .iter()
                    .map(|s| Json::str(s.clone()))
                    .collect(),
            ),
        ),
        (
            "claims_added",
            Json::Arr(
                diff.claims_added
                    .iter()
                    .map(|s| Json::str(s.clone()))
                    .collect(),
            ),
        ),
        (
            "emphasis_lost",
            Json::Arr(
                diff.emphasis_lost
                    .iter()
                    .map(|s| Json::str(s.clone()))
                    .collect(),
            ),
        ),
        (
            "swapped",
            Json::Arr(diff.swapped.iter().map(|s| Json::str(s.clone())).collect()),
        ),
        (
            "review",
            Json::Arr(diff.review().into_iter().map(Json::str).collect()),
        ),
        (
            "review_spans",
            review_spans_json(&diff.review_spans, before_text, after_text),
        ),
        ("status", Json::str(diff.status())),
        // `semantic_verified`/`scope` — буквально `facts.py:205-206`
        // (`FactsDiff.as_dict`): постоянные значения, не вычисляются.
        ("semantic_verified", Json::Bool(false)),
        (
            "scope",
            Json::str(
                "Сопоставление извлечённых элементов; смысл и связь чисел \
                 с утверждениями не проверены.",
            ),
        ),
    ])
}

/// `review_spans` в кодовых точках (как и остальной `--json`, см.
/// doc-комментарий `report_json`), со ВСЕМИ семью полями `as_dict()` и в
/// том же порядке: `kind, side, start, end, text, before, after`
/// (`editorial.py:144-147`, `context_review.py:110-112`) — без `side`
/// позиции спана нечитаемы, они считаются по РАЗНЫМ строкам (финальный
/// разбор этапа 2, Important 2).
///
/// Сторона — и для перевода байт→кодовые точки, и для самого поля `side` —
/// выводится сравнением счётчиков: `after > before` ⇔ срез из правки. Это
/// тождество, а не догадка (`review.rs::describe_review` решает ту же
/// задачу тем же сравнением): вид с равными счётчиками до спана не
/// доходит (`editorial.py:138`), а контекстные виды и «длительность» несут
/// признак стороны `1/0` либо `0/1` (`review.rs`, `facts.py:393-397`), —
/// значит `before != after` у любого спана всех семнадцати видов.
#[cfg(feature = "morphology")]
fn review_spans_json(
    spans: &[humanizer_core::review::ReviewSpan],
    before: &str,
    after: &str,
) -> Json {
    Json::Arr(
        spans
            .iter()
            .map(|s| {
                let from_after = s.after > s.before;
                let chars = s.span.to_chars(if from_after { after } else { before });
                Json::Obj(vec![
                    ("kind", Json::str(s.kind.clone())),
                    (
                        "side",
                        Json::str(if from_after { "after" } else { "before" }),
                    ),
                    ("start", Json::UInt(chars.start)),
                    ("end", Json::UInt(chars.end)),
                    ("text", Json::str(s.text.clone())),
                    ("before", Json::UInt(s.before)),
                    ("after", Json::UInt(s.after)),
                ])
            })
            .collect(),
    )
}

#[cfg(all(test, feature = "morphology"))]
mod review_spans_json_tests {
    use super::*;
    use humanizer_core::markers::Span;
    use humanizer_core::review::ReviewSpan;

    /// Ревью задачи 8 (Important): столкновение, построенное ревьюером —
    /// подстановка ASCII↔кириллица, сохраняющая БАЙТОВУЮ длину префикса
    /// перед спаном, но не число кодовых точек. Старая эвристика (искать,
    /// на какой стороне байтовый срез совпадает с `item.text` по
    /// содержимому) совпала бы на ОБЕИХ сторонах — префиксы разной длины в
    /// кодовых точках, но спан "WORD" стоит на одном и том же байтовом
    /// смещении и совпадает текстом в обеих строках — и выбрала бы
    /// `before` первой веткой `if`, хотя счётчики (`before=0, after=1`)
    /// однозначно говорят «после» (тождество `review.rs::describe_review`,
    /// строка 336: `after > before` ⇒ `after`). Без правки этот тест падал
    /// бы на `start:11,end:15` вместо верных `start:6,end:10`.
    #[test]
    fn uses_counts_not_content_match_when_sides_differ() {
        let before = "AAAAAAAAAA WORD"; // 10 ASCII + пробел = 11 байт/кодовых точек
        let after = "ммммм WORD"; // 5×2-байтовая кириллица + пробел = 11 байт, 6 кодовых точек
        assert_eq!(
            &before[11..15],
            "WORD",
            "sanity: спан в «before» тоже «WORD»"
        );
        assert_eq!(&after[11..15], "WORD", "sanity: спан в «after» тоже «WORD»");

        let span = ReviewSpan {
            kind: "условие".to_string(),
            text: "WORD".to_string(),
            span: Span { start: 11, end: 15 },
            before: 0,
            after: 1,
        };
        let json = review_spans_json(std::slice::from_ref(&span), before, after).render();
        assert!(json.contains("\"start\":6"), "{json}");
        assert!(json.contains("\"end\":10"), "{json}");
        // Состав и порядок полей — дословно `as_dict()` (Important 2
        // финального разбора): сверено живым `scan.py --json`.
        assert_eq!(
            json,
            "[{\"kind\":\"условие\",\"side\":\"after\",\"start\":6,\"end\":10,\
             \"text\":\"WORD\",\"before\":0,\"after\":1}]",
            "{json}"
        );
    }

    /// Контрольная пара: счётчики перевёрнуты (`before=1, after=0`) —
    /// спан обязан переводиться по `before`, даже при той же коллизии
    /// содержимого.
    #[test]
    fn uses_before_when_before_count_is_larger() {
        let before = "AAAAAAAAAA WORD";
        let after = "ммммм WORD";
        let span = ReviewSpan {
            kind: "условие".to_string(),
            text: "WORD".to_string(),
            span: Span { start: 11, end: 15 },
            before: 1,
            after: 0,
        };
        let json = review_spans_json(std::slice::from_ref(&span), before, after).render();
        assert!(json.contains("\"start\":11"), "{json}");
        assert!(json.contains("\"end\":15"), "{json}");
        assert!(json.contains("\"side\":\"before\""), "{json}");
    }
}

/// Строит [`BeforeView`] целиком: читает `--before`, считает «было/стало» по
/// чистоте и факт-замок. Единственное место, которому разрешено звать
/// `Scanner::diff_facts` (см. doc-комментарий модуля и [`BeforeView`]).
#[cfg(feature = "morphology")]
fn compute_before_view(
    scanner: &Scanner,
    genre: Genre,
    strict: bool,
    before_path: &str,
    text: &str,
) -> Result<BeforeView, String> {
    let before_text = read_source(before_path)?;
    let before_report = scanner.scan(&before_text, genre);
    let fdiff = scanner.diff_facts(&before_text, text);

    // `scan.py:220-238`: заголовок, вердикт, затем added/swapped/lost/
    // claims_added/emphasis_lost/soft_added/review — в этом порядке.
    let mut facts_lines = vec![
        format!("Факт-замок (против {before_path}):"),
        format!("  {}", humanizer_core::facts::facts_verdict(&fdiff)),
    ];
    for x in &fdiff.added {
        facts_lines.push(format!("  ✗ новое: {x}"));
    }
    for x in &fdiff.swapped {
        facts_lines.push(format!("  ⚠ числа могли поменяться местами: {x}"));
    }
    for x in humanizer_core::facts::visible_losses(&fdiff) {
        facts_lines.push(format!("  ⚠ потеряно: {x}"));
    }
    for x in &fdiff.claims_added {
        facts_lines.push(format!("  ⚠ утверждение появилось: {x}"));
    }
    for x in &fdiff.emphasis_lost {
        facts_lines.push(format!(
            "  ℹ снято {x} (шаблонный жирный снимают нарочно, смысловой проверьте)"
        ));
    }
    if !fdiff.soft_added.is_empty() {
        facts_lines.push(format!(
            "  ℹ мелкие количества появились: {} (идиомы и пересказ чисел не считаются, \
             проверьте глазами)",
            fdiff.soft_added.join(", ")
        ));
    }
    for message in fdiff.review() {
        facts_lines.push(format!("  ⚠ {message}"));
    }

    // `scan.py:130`, плюс `truncated` третьим условием (см. doc-комментарий
    // модуля): усечение роняет прогон НЕЗАВИСИМО от `--strict` и от `ok`.
    let fail_facts = !fdiff.ok() || (strict && fdiff.requires_review()) || fdiff.truncated;
    let truncated = fdiff.truncated;
    let facts_json_value = facts_json(&fdiff, &before_text, text);

    Ok(BeforeView {
        source: before_path.to_string(),
        before_score: before_report.score,
        before_band: before_report.band.as_str(),
        facts_lines,
        facts_json: facts_json_value,
        fail_facts,
        truncated,
    })
}

/// Текстовый отчёт повторяет РАСКЛАДКУ `scan.py` (заголовки, секции, порядок)
/// данными из публичного API (`Scanner`/`Genre`/`Report`, интерфейс задачи
/// 10). Чего здесь сознательно НЕТ: вердиктов-однострочников вроде
/// `rhythm_verdict`/`marker_verdict`/`morph_verdict`/`structure_verdict` —
/// это функции представления Python, не часть интерфейса задачи 9
/// (`Scanner`/`Genre`/`Report`), и портировать их сюда значило бы тихо
/// расширить интерфейс крейта мимо брифа. Сырые числа отчёта те же, так что
/// решение пользователя (править/не править) эти строки не меняют. См.
/// самопроверку в task-10-report.md.
///
/// `before_score`/`facts_truncated` — единственные параметры, завязанные на
/// `--before` (задача 8 этапа 2): сам блок факт-замка (`scan.py:220-238`)
/// печатает вызывающий `run()` отдельно, ПОСЛЕ этой функции, — он держит
/// `FactsDiff`, закрытый фичей `morphology`, а эта функция обязана
/// собираться и без неё.
fn print_text_report(
    report: &Report,
    text: &str,
    source: &str,
    before_score: Option<u8>,
    facts_truncated: bool,
) {
    println!("=== humanizer-ru scan: {source} ===");
    if report.genre != Genre::Marketing {
        println!(
            "жанр: {} (снято маркеров по жанру: {} банов, {} мягких)",
            report.genre.as_str(),
            report.muted_by_genre.0,
            report.muted_by_genre.1
        );
    }
    println!();

    if let Some(warning) = &report.warning {
        println!("⚠ {warning}\n");
    }
    // Не Python-понятие (у `re` нет предела возвратов) — то же место и та
    // же форма, что у `report.warning` выше: усечение объявлено, а не
    // спрятано внутри блока факт-замка в конце отчёта (см. doc-комментарий
    // модуля, «truncated»).
    if facts_truncated {
        println!("⚠ {FACTS_TRUNCATED_WARNING}\n");
    }

    for line in humanizer_core::readiness::lines(&report.readiness) {
        println!("{line}");
    }

    // `scan.py:154-155`: «было X, стало Y» с `--before`, иначе — просто балл.
    match before_score {
        Some(before_score) => println!(
            "ЧИСТОТА: было {before_score}, стало {}/100  [{}]",
            report.score,
            report.band.as_str()
        ),
        None => println!("ЧИСТОТА: {}/100  [{}]", report.score, report.band.as_str()),
    }
    println!("  (≥85 чисто · 60-84 точечная правка · <60 рерайт)");
    if report.penalties.is_empty() {
        println!("  без штрафов");
    } else {
        for (reason, points) in &report.penalties {
            println!("  {points:+}  {reason}");
        }
    }
    for note in &report.notes {
        println!("  ℹ  {note}");
    }
    println!();

    println!("HARD BANS:");
    if report.hard_bans.is_empty() {
        println!("  ✓ чисто");
    } else {
        for h in &report.hard_bans {
            let positions: Vec<usize> = h.spans.iter().map(|s| s.start).collect();
            println!(
                "  ⛔ {} ×{} ({})",
                h.name,
                h.count,
                line_numbers(text, &positions, 3)
            );
        }
    }
    println!();

    let marker_count: usize = report.markers.iter().map(|h| h.count).sum();
    println!("Маркеры (быстрый сканер): {marker_count}");
    let mut sorted_markers: Vec<&humanizer_core::markers::MarkerHit> =
        report.markers.iter().collect();
    sorted_markers.sort_by_key(|h| std::cmp::Reverse(h.count));
    for h in sorted_markers.iter().take(12) {
        let positions: Vec<usize> = h.spans.iter().map(|s| s.start).collect();
        println!(
            "  • [{}] «{}» ×{} ({})",
            h.category,
            h.name,
            h.count,
            line_numbers(text, &positions, 3)
        );
    }
    if sorted_markers.len() > 12 {
        println!("  … и ещё {}", sorted_markers.len() - 12);
    }
    println!();

    let r = &report.rhythm;
    println!("Ритм / типографика:");
    println!(
        "  предложений: {}, средняя длина: {:.1} (min {} / max {}), CV: {}",
        r.sentences, r.mean_len, r.min_len, r.max_len, r.cv_len
    );
    println!(
        "  тире: {}, многоточий: {}, скобок: {}, вопросов: {}",
        r.em_dash, r.ellipsis, r.parentheses, r.questions
    );
    if r.staccato_runs > 0 {
        println!(
            "  рваная медитативность: {} цепочек (самая длинная {})",
            r.staccato_runs, r.staccato_max
        );
    }
    let lex = &report.lexical;
    if lex.tokens >= LEX_MIN_TOKENS {
        println!(
            "  лексическое разнообразие: MATTR {:.3} (словоформ {})",
            lex.mattr, lex.tokens
        );
    } else {
        println!(
            "  лексическое разнообразие: не считается, словоформ {} (нужно от {LEX_MIN_TOKENS})",
            lex.tokens
        );
    }
    println!();

    // Без фичи `morphology` поля заглушки `MorphStats` не существует (см.
    // doc-комментарий `morph_json`) — весь блок исчезает при сборке, а не
    // только пропускается в рантайме: `report.morph` там всё равно всегда
    // `None`, печатать нечего.
    #[cfg(feature = "morphology")]
    if let Some(m) = &report.morph {
        println!("Морфология:");
        println!(
            "  сущ.: {}, глаг.форм: {}, номинализаций: {}, сущ./глаг.={:.2}",
            m.nouns, m.verbs, m.nominalizations, m.noun_verb_ratio
        );
        println!();
    }

    let st = &report.structure;
    println!("Структура (уровень документа):");
    println!(
        "  абзацев: {}, средняя длина (предл.): {:.1}, CV: {}",
        st.paragraphs, st.para_mean_sent, st.para_cv
    );
    if st.list_items > 0 {
        println!(
            "  пунктов списка: {}, доля листикла: {:.0}%",
            st.list_items,
            st.listicle_share * 100.0
        );
    }
    let phrases = &report.repeats.phrases;
    if phrases.is_empty() {
        println!("  повторов фраз между абзацами нет");
    } else {
        println!("  повтор фраз между абзацами: {}", phrases.len());
        for p in phrases.iter().take(5) {
            println!("    «{p}»");
        }
        if phrases.len() > 5 {
            println!("    … и ещё {}", phrases.len() - 5);
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let argv: Vec<String> = env::args().skip(1).collect();
    // Пустой запуск — это НЕ справка: `scan.py` без аргументов валится через
    // argparse на обязательном `source` (usage в stderr, код 2), и здесь тот
    // же конвенциональный разрыв: явная `-h`/`--help`/`--version` — успех
    // (stdout, 0), а голый запуск без единого аргумента — ошибка
    // использования (stderr, 2). Контроллер изначально просил справку-на-
    // пустом-запуске и считал 0 приемлемым — по размышлении это неверно
    // делит разницу пополам; код 2 совпадает со `scan.py`.
    if argv.is_empty() {
        eprint!("{HELP}");
        return Ok(ExitCode::from(2));
    }
    // Справка и версия — успешный сценарий: stdout и код 0, как у argparse
    // (справка в stderr с кодом 2 — это не справка). Проверяются до разбора
    // остальных аргументов и в любой позиции, тоже как у argparse.
    if argv.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    if argv.iter().any(|a| a == "--version") {
        println!("humanizer {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    let args = parse_args(&argv)?;
    // `scan.py:111-112`: `--strict` без `--before` — ошибка использования,
    // безусловно (`ap.error`, код 2), не зависит от фичи `morphology`.
    if args.strict && args.before.is_none() {
        return Err("--strict требует --before".to_string());
    }
    // Review Focus 4 плана этапа 2: без фичи `morphology` у `--before` нет
    // реализации вовсе (`Scanner::diff_facts` не существует) — внятная
    // ошибка и код 2 ДО чтения файлов, а не ошибка компиляции у хоста.
    reject_before_without_morphology(&args.before)?;
    reject_grammar_without_morphology(args.grammar)?;
    let text = read_source(&args.source)?;

    // `scan.py`: `if not text.strip() and not args.before: ...; return 0`.
    if text.trim().is_empty() && args.before.is_none() {
        if args.json {
            println!("{{\"empty\":true}}");
        } else {
            println!("Текст пуст, сканировать нечего.");
        }
        return Ok(ExitCode::SUCCESS);
    }

    let scanner = Scanner::ru();
    let report = scanner.scan(&text, args.genre);
    let has_hard_bans = !report.hard_bans.is_empty();

    #[cfg(feature = "morphology")]
    let before_view: Option<BeforeView> = match &args.before {
        Some(before_path) => Some(compute_before_view(
            &scanner,
            args.genre,
            args.strict,
            before_path,
            &text,
        )?),
        None => None,
    };
    // `args.before` здесь гарантированно `None` (см. `reject_before_without_morphology`
    // выше) — ветка существует только затем, чтобы `before_view` был
    // объявлен одним и тем же типом в обеих сборках (см. doc-комментарий
    // `BeforeView`).
    #[cfg(not(feature = "morphology"))]
    let before_view: Option<BeforeView> = None;

    // Та же форма, что у `before_view` чуть выше: `args.grammar` без фичи
    // `morphology` уже отвергнут `reject_grammar_without_morphology`, так
    // что во второй ветке `None` гарантирован, а не угадан.
    #[cfg(feature = "morphology")]
    let grammar_view: Option<GrammarView> = args.grammar.then(|| compute_grammar_view(&text));
    #[cfg(not(feature = "morphology"))]
    let grammar_view: Option<GrammarView> = None;

    let fail_facts = before_view.as_ref().is_some_and(|bv| bv.fail_facts);

    if args.json {
        let mut fields = report_json(&report, &text);
        if let Some(gv) = grammar_view {
            fields.push(("grammar", gv.json));
        }
        if let Some(bv) = before_view {
            if bv.truncated {
                announce_truncation(&mut fields, FACTS_TRUNCATED_WARNING, "facts");
            }
            // `scan.py:134-135`: `out["before"] = {...}; out["facts"] = fdiff.as_dict()`.
            fields.push((
                "before",
                Json::Obj(vec![
                    ("source", Json::str(bv.source)),
                    ("score", Json::UInt(bv.before_score as usize)),
                    ("band", Json::str(bv.before_band)),
                ]),
            ));
            fields.push(("facts", bv.facts_json));
        }
        println!("{}", Json::Obj(fields).render());
    } else {
        let before_score = before_view.as_ref().map(|bv| bv.before_score);
        let facts_truncated = before_view.as_ref().is_some_and(|bv| bv.truncated);
        print_text_report(&report, &text, &args.source, before_score, facts_truncated);
        // `scan.py:220-238`: блок факт-замка печатается ПОСЛЕ остального
        // отчёта, с пустой строкой перед ним (`scan.py:220-221`).
        if let Some(bv) = &before_view {
            println!();
            for line in &bv.facts_lines {
                println!("{line}");
            }
        }
        // `--grammar` (задача 7 этапа 3): блок печатается ПОСЛЕ факт-замка,
        // тоже с пустой строкой перед ним — та же форма, что у блока
        // факт-замка чуть выше, и, как и там, без флага этого блока нет
        // вовсе (вывод не меняется ни на байт).
        if let Some(gv) = &grammar_view {
            println!();
            for line in &gv.lines {
                println!("{line}");
            }
        }
    }

    // `scan.py:130` + `fail_facts`, объявленный раньше в этой функции
    // (`not fdiff.ok or (args.strict and fdiff.requires_review)`, плюс
    // `FactsDiff::truncated` — решение этого крейта, см. doc-комментарий
    // модуля): код 2 проверяется ПЕРВЫМ и перекрывает хард-баны, ровно как
    // ранний `return 2` в Python перекрывает его собственный финальный
    // `return 1 if bans else 0`.
    Ok(if fail_facts {
        ExitCode::from(2)
    } else if has_hard_bans {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(msg) => {
            // Следующий шаг называется прямо: запуск без аргументов печатает
            // справку, но после ошибки её никто не угадывает (финальный
            // разбор этапа 2, мелочь 4 — класс этапа 1 «нет справки»).
            eprintln!("[ошибка] {msg}\nПодсказка: humanizer --help");
            ExitCode::from(2)
        }
    }
}
