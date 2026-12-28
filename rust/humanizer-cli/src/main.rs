//! CLI `humanizer` — тонкая обёртка над `humanizer-core`, без Python.
//!
//! Аргументы и exit-коды повторяют `skills/humanizer-ru/scripts/scan.py`:
//! `source` (файл или `-` для stdin), `--json`, `--strict`,
//! `--genre <marketing|academic|legal|fiction|news>`, плюс `-h`/`--help` и
//! `--version` — то, что `scan.py` получает от argparse бесплатно, а здесь
//! пришлось написать руками (см. [`HELP`]). `--before` НЕ
//! реализован в этой задаче — он приходит вместе с `facts.rs` на этапе 2
//! (задача 10, глобальные ограничения брифа); если он когда-нибудь
//! понадобится здесь раньше, добавлять его в этот файл нельзя без ревью
//! вместе с `facts.rs`.
//!
//! Разбор аргументов и JSON — руками: зависимостей задача 10 не добавляет,
//! а набор флагов маленький и фиксированный.
//!
//! `--strict` в `scan.py:111-112` существует ТОЛЬКО как модификатор
//! `--before` (`if args.strict and not args.before: ap.error("--strict
//! требует --before")`) — с хард-банами он не связан вовсе, это было
//! неверно описано в более ранней версии этого файла (ревью задачи 10,
//! Important 1: прежняя версия завязывала exit-код на хард-баны под видом
//! `--strict`, что разошлось с авторитетом и само по себе было
//! fail-open — усечённый на пределе возвратов регекса прогон рапортовал бы
//! «чисто»). Раз `--before` здесь не реализован, `--strict` без него ВСЕГДА
//! ошибка использования, как и в Python — см. [`parse_args`].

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
  humanizer <source> [--json] [--genre ЖАНР]
  humanizer --help | --version

Аргументы:
  <source>          файл с текстом или '-' для stdin

Параметры:
  --json            вывод в JSON (состав полей — как у scan.py --json)
  --genre ЖАНР      жанр текста: снимает маркеры, законные для регистра
                    (academic, legal, fiction, news). Допустимы: marketing,
                    academic, legal, fiction, news. По умолчанию marketing —
                    строгий режим, под него откалиброваны пороги
  --strict          в scan.py это модификатор --before: «вернуть 2 при любом
                    статусе review_required». --before в этой версии НЕ
                    реализован, поэтому --strict здесь всегда ошибка
                    использования (код 2), как и в Python без --before
  -h, --help        показать эту справку и выйти
  --version         показать версию и выйти

Коды возврата:
  0  хард-банов нет (или пустой текст); явные -h/--help/--version — тоже 0
  1  найдены хард-баны
  2  ошибка использования или чтения файла, в т.ч. запуск совсем без
     аргументов (как scan.py без обязательного source)

Текстовый отчёт (без --json) беднее питоновского: в нём нет четырёх готовых
прозаических вердиктов scan.py (ритм, маркеры, номинальность, структура) —
это функции представления Python, в переносимый интерфейс они не входят.
Все числа, по которым эти вердикты считаются, отдаёт --json. Подробности:
rust/README.md.
";

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut json = false;
    let mut genre = Genre::Marketing;
    let mut source: Option<String> = None;
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        match arg {
            "--json" => json = true,
            // `scan.py:111-112`: `--strict` без `--before` — ошибка
            // использования, безусловно (`ap.error`, код 2). `--before` в
            // этой задаче не реализован (этап 2, `facts.rs`), поэтому
            // `--strict` здесь ВСЕГДА ошибка — см. doc-комментарий модуля.
            "--strict" => return Err("--strict требует --before".to_string()),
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

fn morph_json(m: Option<&humanizer_core::morphology::MorphStats>) -> Json {
    match m {
        Some(m) => Json::Obj(vec![
            ("nouns", Json::UInt(m.nouns)),
            ("verbs", Json::UInt(m.verbs)),
            ("noun_verb_ratio", Json::Float(m.noun_verb_ratio)),
            ("nominalizations", Json::UInt(m.nominalizations)),
            ("tokens", Json::UInt(m.tokens)),
        ]),
        // Без фичи morphology (не умолчание этого бинаря, см. Cargo.toml)
        // `Report::morph` был бы `None`; Python такого случая не знает вовсе
        // (морфология у него есть всегда) — `null` здесь честно отражает
        // «не измерено», а не подставляет нули, которые выглядели бы как
        // настоящий (нулевой) замер.
        None => Json::Null,
    }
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
fn report_json(report: &Report, text: &str) -> Json {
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
    Json::Obj(fields)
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
fn print_text_report(report: &Report, text: &str, source: &str) {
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

    for line in humanizer_core::readiness::lines(&report.readiness) {
        println!("{line}");
    }

    println!("ЧИСТОТА: {}/100  [{}]", report.score, report.band.as_str());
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
    let text = read_source(&args.source)?;

    // `scan.py`: `if not text.strip() and not args.before: ...; return 0`.
    // `--before` здесь нет, поэтому условие — просто пустой текст.
    if text.trim().is_empty() {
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

    if args.json {
        println!("{}", report_json(&report, &text).render());
    } else {
        print_text_report(&report, &text, &args.source);
    }

    // `scan.py:main()`, последняя строка: `return 1 if bans else 0` — тот же
    // код и в тексте, и в JSON-ветке, безусловно и без участия `--strict`
    // (которого в этой точке уже не бывает: `parse_args` возвращает ошибку
    // раньше, см. doc-комментарий модуля).
    Ok(if has_hard_bans {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("[ошибка] {msg}");
            ExitCode::from(2)
        }
    }
}
