//! Бинарь сверки Rust-порта с Python: `humanizer-parity --module <имя> <файл>...`.
//!
//! На каждый файл печатает в stdout одну строку JSON `{"file", ...поля модуля}`.
//! Сам по себе не часть ядра: `serde_json` нужен только для печати в харнесс
//! (`scripts/test_rust_parity.py`) и не должен попасть в зависимости
//! `humanizer-core`, который хост подключает к себе.
//!
//! Новый модуль добавляется одной веткой в `run_module`.

use std::env;
use std::fs;
use std::io::Write;
use std::process::ExitCode;

/// `MarkerScan` в сравнимый JSON: `hits` — те же поля, что у
/// `markers.py:MarkerHit` (category, marker/name, count, positions, только
/// позиции здесь это старт совпадения в БАЙТАХ, а не в кодовых точках, как у
/// Python; харнесс переводит позиции Python в байты перед сверкой, см.
/// `scripts/test_rust_parity.py`), плюс `truncated` — флаг, что хотя бы один
/// паттерн упёрся в лимит возвратов `fancy-regex` и не досчитал совпадения.
/// У Python `re` такого предела нет, поэтому харнесс всегда ждёт `false`:
/// любое `true` в ответе Rust на корпусе — находка, а не ожидаемое расхождение.
fn scan_json(scan: &humanizer_core::markers::MarkerScan) -> serde_json::Value {
    serde_json::json!({
        "hits": scan.hits.iter().map(|h| serde_json::json!({
            "category": h.category,
            "name": h.name,
            "count": h.count,
            "positions": h.spans.iter().map(|s| s.start).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "truncated": scan.truncated,
    })
}

fn run_module(module: &str, path: &str) -> Result<serde_json::Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("{path}: не удалось прочитать: {e}"))?;
    let value = match module {
        "markdown" => serde_json::json!({
            "file": path,
            "mask": humanizer_core::markdown::mask_foreign(&text),
            "strip": humanizer_core::markdown::strip_foreign(&text),
        }),
        "markers" => {
            let masked = humanizer_core::markdown::mask_foreign(&text);
            serde_json::json!({
                "file": path,
                "hard_bans": scan_json(&humanizer_core::markers::scan_hard_bans(&masked)),
                "markers": scan_json(&humanizer_core::markers::scan_markers(&masked)),
            })
        }
        // Сравнение идёт по ТЕКСТУ предложений и счёту слов, не по позициям:
        // в отличие от markers (где Python считает в кодовых точках, а Rust
        // в байтах и нужен перевод), здесь оба счёта срезают один и тот же
        // текст на подстроки, и подстроки сравнимы как строки напрямую.
        "segment" => {
            let sentences = humanizer_core::segment::sentences(&text);
            let word_counts: Vec<usize> = sentences
                .iter()
                .map(|s| humanizer_core::segment::count_words(s))
                .collect();
            serde_json::json!({
                "file": path,
                "sentences": sentences,
                "word_counts": word_counts,
            })
        }
        // Python: `prose = strip_foreign(text); rhythm(prose)` в `analyze()`
        // (humanizer_metrics/__init__.py) — решение о том, что ритм считается
        // по прозе, а не по тексту хоста как есть, принято там, не здесь.
        "rhythm" => {
            let prose = humanizer_core::markdown::strip_foreign(&text);
            let s = humanizer_core::burstiness::rhythm(&prose);
            serde_json::json!({
                "file": path,
                "sentences": s.sentences,
                "words": s.words,
                "mean_len": s.mean_len,
                "stdev_len": s.stdev_len,
                "cv_len": s.cv_len,
                "min_len": s.min_len,
                "max_len": s.max_len,
                "short_share": s.short_share,
                "long_share": s.long_share,
                "em_dash": s.em_dash,
                "ellipsis": s.ellipsis,
                "parentheses": s.parentheses,
                "questions": s.questions,
                "staccato_runs": s.staccato_runs,
                "staccato_max": s.staccato_max,
            })
        }
        // Как и "rhythm" — структура тоже считается по прозе (`analyze()`).
        "structure" => {
            let prose = humanizer_core::markdown::strip_foreign(&text);
            let s = humanizer_core::structure::structure_stats(&prose);
            serde_json::json!({
                "file": path,
                "paragraphs": s.paragraphs,
                "para_mean_sent": s.para_mean_sent,
                "para_cv": s.para_cv,
                "list_items": s.list_items,
                "listicle_share": s.listicle_share,
                "title_case_headings": s.title_case_headings,
                "truncated_ending": s.truncated_ending,
            })
        }
        // Python: `prose = strip_foreign(text); morph_stats(prose)` в
        // `analyze()` — тот же вход, что у structure/lexical/repeats.
        // `words` — не поле `MorphStats` (Python его не кладёт в as_dict()),
        // а дополнительный пословный срез для харнесса (решение 4 брифа
        // задачи 8: послойная сверка `pos`/`normal_form`/`is_known`, не
        // только агрегат). Генератор `scripts/test_rust_parity.py` сравнивает
        // только ключи, которые есть у Python-словаря, так что лишнее поле
        // здесь не ломает обычную сверку по `nouns`/`verbs`/...
        "morphology" => {
            let prose = humanizer_core::markdown::strip_foreign(&text);
            let s = humanizer_core::morphology::morph_stats(&prose);
            let words: Vec<serde_json::Value> = humanizer_core::morphology::cyrillic_tokens(&prose)
                .into_iter()
                .map(|w| {
                    serde_json::json!({
                        "text": w,
                        "pos": humanizer_core::morphology::pos(w),
                        "normal_form": humanizer_core::morphology::normal_form(w),
                        "is_known": humanizer_core::morphology::is_known(w),
                    })
                })
                .collect();
            serde_json::json!({
                "file": path,
                "nouns": s.nouns,
                "verbs": s.verbs,
                "noun_verb_ratio": s.noun_verb_ratio,
                "nominalizations": s.nominalizations,
                "tokens": s.tokens,
                "words": words,
            })
        }
        // Python: `prose = strip_foreign(text); lexical_stats(prose)` в
        // `analyze()` — тот же вход, что у rhythm/structure.
        "lexical" => {
            let prose = humanizer_core::markdown::strip_foreign(&text);
            let s = humanizer_core::lexical::lexical_stats(&prose);
            serde_json::json!({
                "file": path,
                "tokens": s.tokens,
                "mattr": s.mattr,
                // Контракт «до бита» (ревью Task 6, scripts/test_rust_parity.py
                // ModuleSpec.bitwise): `FLOAT_TOLERANCE` харнесса физически не
                // способен отличить совпадение от расхождения в последнем бите
                // (1e-9 на семь порядков шире одного ULP у типичных значений
                // MATTR). `to_bits()` — побитовое представление `f64` как u64
                // (`transmute`, не обмен байт), харнесс сверяет его напрямую с
                // `struct.pack('<d', ...)` на стороне Python.
                "mattr_bits": s.mattr.to_bits(),
            })
        }
        // Python: `prose = strip_foreign(text); repeat_stats(prose)` — тот же
        // вход, что у rhythm/structure/lexical.
        "repeats" => {
            let prose = humanizer_core::markdown::strip_foreign(&text);
            let s = humanizer_core::repeats::repeat_stats(&prose);
            serde_json::json!({
                "file": path,
                "tokens": s.tokens,
                "phrases": s.phrases,
            })
        }
        // Python: `readiness(text)` — на ТЕКСТЕ хоста как есть, не на прозе
        // (маскирование чужого текста readiness() делает сама внутри).
        // Позиции — байтовые смещения `text` (см. doc-комментарий
        // readiness.rs), харнесс переводит позиции Python в байты того же
        // `text` перед сверкой (scripts/test_rust_parity.py:_compute_readiness).
        // `lines` сверяется отдельно: readiness.rs печатает в скобках
        // кодоточечную позицию (`char_start`), как и `editorial.py:86`, —
        // ревью задачи 7, Important 3. `truncated` у Python всегда `false`
        // (у `re` такого предела нет), как и у markers — см. _compute_readiness.
        "readiness" => {
            let scan = humanizer_core::readiness::readiness(&text);
            serde_json::json!({
                "file": path,
                "hits": scan.hits.iter().map(|h| serde_json::json!({
                    "kind": h.kind,
                    "start": h.span.start,
                    "end": h.span.end,
                    "text": h.text,
                })).collect::<Vec<_>>(),
                "truncated": scan.truncated,
                "lines": humanizer_core::readiness::lines(&scan.hits),
            })
        }
        // Гейт паритета факт-замка на парах до/после (задача 7 этапа 2).
        // `text` — не текст хоста, а JSON-пара `{"before", "after"}`
        // (кодирует её `scripts/test_rust_parity.py::_facts_cases`): facts, в
        // отличие от остальных модулей, сравнивает ДВА текста на случай, а
        // не один, и закодировать пару в то же поле "один текст на случай"
        // дешевле, чем заводить для facts второй прогон мимо разделяемого
        // `run_module`/`ModuleSpec` харнесса.
        //
        // `review_spans` схлопнут до (kind, start, end, text) — ровно тех
        // полей, которые харнесс сверяет по контракту задачи (вид, позиции,
        // текст): `ReviewSpan::before`/`after` сюда намеренно не идут, как и
        // `side` (которого у `ReviewSpan` и нет, см. doc-комментарий
        // `review.rs`) — харнесс схлопывает Python-сторону до тех же четырёх
        // полей перед сверкой (`_compute_facts`), иначе строгое равенство
        // словарей упало бы на лишнем ключе, не на настоящем расхождении.
        "facts" => {
            let pair: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| format!("{path}: факт-замок ждёт JSON-пару {{before, after}}: {e}"))?;
            let before = pair
                .get("before")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{path}: нет текстового поля before"))?;
            let after = pair
                .get("after")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{path}: нет текстового поля after"))?;
            let diff = humanizer_core::facts::diff_facts(before, after);
            serde_json::json!({
                "file": path,
                "ok": diff.ok(),
                "lost": diff.lost,
                "added": diff.added,
                "kept": diff.kept,
                "soft_added": diff.soft_added,
                "claims_added": diff.claims_added,
                "emphasis_lost": diff.emphasis_lost,
                "swapped": diff.swapped,
                "review": diff.review(),
                "review_spans": diff.review_spans.iter().map(|s| serde_json::json!({
                    "kind": s.kind,
                    "start": s.span.start,
                    "end": s.span.end,
                    "text": s.text,
                })).collect::<Vec<_>>(),
                "requires_review": diff.requires_review(),
                // Флаг Rust-только: Python сверяет его с литеральным `False`
                // (`_compute_facts`). Сверка, не видящая усечения, способна
                // его ратифицировать — поэтому поле печатается, а не
                // опускается как «нечего сравнивать» (финальный разбор
                // этапа 2, мелочь 3/седьмой случай формы).
                "truncated": diff.truncated,
                "status": diff.status(),
                "facts_verdict": humanizer_core::facts::facts_verdict(&diff),
            })
        }
        // Полный отчёт сканера — `scan_report(text, genre)` в Python.
        // Жанр едет в имени модуля (`scan:academic`): перечисление `Genre`
        // неизвестного жанра не допускает, строковый разбор живёт тут, в CLI.
        //
        // Что печатается и почему именно так (гейт паритета, задача 9):
        // балл и полоса ЦЕЛИКОМ недостижимы одновременно с допуском на
        // морфологию — `score.py:244` считает штраф за номинальность от
        // `noun_verb_ratio`, а полосы это жёсткие отсечки, так что любое
        // расхождение в ранжировании разборов двигает и балл, и полосу.
        // Поэтому, ровно как в `scripts/test_web_parity.py:147-151`:
        // - `score_wo_nv` — балл, пересобранный из штрафов БЕЗ причины
        //   «номинальность», сверяется точно;
        // - `band` — полоса, посчитанная от `score_wo_nv` той же
        //   `Band::from_score`, что и настоящая полоса отчёта, сверяется точно;
        // - `nv_penalty`, `noun_verb_ratio` и сам `score` — в объявленном
        //   допуске (`rust/PARITY.md`).
        scan if scan.starts_with("scan:") => {
            let genre = match &scan["scan:".len()..] {
                "marketing" => humanizer_core::Genre::Marketing,
                "academic" => humanizer_core::Genre::Academic,
                "legal" => humanizer_core::Genre::Legal,
                "fiction" => humanizer_core::Genre::Fiction,
                "news" => humanizer_core::Genre::News,
                other => return Err(format!("неизвестный жанр: {other}")),
            };
            let report = scanner().scan(&text, genre);
            let nv_penalty: i32 = report
                .penalties
                .iter()
                .filter(|(reason, _)| reason.starts_with(NV_REASON_PREFIX))
                .map(|(_, points)| -points)
                .sum();
            let score_wo_nv = (100
                + report
                    .penalties
                    .iter()
                    .filter(|(reason, _)| !reason.starts_with(NV_REASON_PREFIX))
                    .map(|(_, points)| points)
                    .sum::<i32>())
            .clamp(0, 100);
            serde_json::json!({
                "file": path,
                "score": report.score,
                "score_wo_nv": score_wo_nv,
                "band": band_name(humanizer_core::Band::from_score(score_wo_nv as u8)),
                "nv_penalty": nv_penalty,
                "noun_verb_ratio": report.morph.map(|m| m.noun_verb_ratio),
                "penalties": report.penalties.iter()
                    .filter(|(reason, _)| !reason.starts_with(NV_REASON_PREFIX))
                    .map(|(reason, points)| serde_json::json!({"reason": reason, "points": points}))
                    .collect::<Vec<_>>(),
                "notes": report.notes,
                "genre": genre.as_str(),
                "words": report.words,
                "hard_bans": hits_json(&report.hard_bans),
                "markers": hits_json(&report.markers),
                "muted_by_genre": {
                    "hard_bans": report.muted_by_genre.0,
                    "markers": report.muted_by_genre.1,
                },
                "readiness": report.readiness.iter().map(|h| serde_json::json!({
                    "kind": h.kind,
                    "start": h.span.start,
                    "end": h.span.end,
                    "text": h.text,
                })).collect::<Vec<_>>(),
                "cyrillic": report.cyrillic,
                "warning": report.warning,
                "unmeasured": report.unmeasured,
            })
        }
        // Гейт порога молчания (задача 6): прогоняет слой согласования
        // (`humanizer_gram::check`, задачи 3-5) по файлу как есть (сам
        // `check` маскирует разметку и код) и отдаёт находки по видам —
        // `scripts/measure_grammar_silence.py` считает их на 1000 слов и
        // сравнивает с порогом из `rust/GRAMMAR-SILENCE.md`, а не здесь:
        // порог — числа харнесса, не этого бинаря.
        "grammar" => {
            let findings = humanizer_gram::check(&text);
            serde_json::json!({
                "file": path,
                "findings": findings.iter().map(|f| serde_json::json!({
                    "kind": finding_kind_name(f.kind),
                    "start": f.start,
                    "end": f.end,
                })).collect::<Vec<_>>(),
            })
        }
        other => return Err(format!("неизвестный модуль: {other}")),
    };
    Ok(value)
}

/// `FindingKind` в строковый ключ, которым `scripts/measure_grammar_silence.py`
/// считает находки по видам раздельно (см. doc-комментарий модуля "grammar").
fn finding_kind_name(kind: humanizer_gram::FindingKind) -> &'static str {
    match kind {
        humanizer_gram::FindingKind::NumeralAgreement => "numeral_agreement",
        humanizer_gram::FindingKind::CaseAgreement => "case_agreement",
        humanizer_gram::FindingKind::SpelledNumberMismatch => "spelled_number_mismatch",
        humanizer_gram::FindingKind::SpelledFormMismatch => "spelled_form_mismatch",
    }
}

/// Начало причины штрафа за номинальность — `score.py:247` строит её как
/// `f"номинальность (сущ./глаг.=...)"`, а `scripts/test_web_parity.py`
/// отбирает её тем же префиксом (`NV_REASON_PREFIX`).
const NV_REASON_PREFIX: &str = "номинальность";

/// Полоса в машинный ключ для сверки с `BAND_NAMES` харнесса
/// (`scripts/test_rust_parity.py`). Начиная с задачи 10 `Band::as_str()`
/// умеет отдавать и сами русские названия («чисто»/«правка»/«рерайт») из
/// `rules::score::BAND_*_NAME` — этот модуль их намеренно не использует:
/// `scan:<жанр>` сверяет `score_wo_nv`/`band` диагностически, по машинному
/// ключу, как делал до задачи 10, а не по тому же контракту, что настоящий
/// CLI (`humanizer-cli`), который печатает именно `Band::as_str()`.
fn band_name(band: humanizer_core::Band) -> &'static str {
    match band {
        humanizer_core::Band::Clean => "clean",
        humanizer_core::Band::Edit => "edit",
        humanizer_core::Band::Rewrite => "rewrite",
    }
}

fn hits_json(hits: &[humanizer_core::markers::MarkerHit]) -> Vec<serde_json::Value> {
    hits.iter()
        .map(|h| {
            serde_json::json!({
                "category": h.category,
                "name": h.name,
                "count": h.count,
                "positions": h.spans.iter().map(|s| s.start).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// Один `Scanner` на процесс: он прогревает скомпилированные регексы и
/// словарь морфологии, а харнесс зовёт бинарь со списком файлов сразу.
fn scanner() -> &'static humanizer_core::Scanner {
    static SCANNER: std::sync::OnceLock<humanizer_core::Scanner> = std::sync::OnceLock::new();
    SCANNER.get_or_init(humanizer_core::Scanner::ru)
}

fn main() -> ExitCode {
    let mut module = None;
    let mut files = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--module" {
            module = args.next();
        } else {
            files.push(arg);
        }
    }
    let Some(module) = module else {
        eprintln!("использование: humanizer-parity --module <имя> <файл>...");
        return ExitCode::FAILURE;
    };

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for path in &files {
        match run_module(&module, path) {
            Ok(value) => {
                if writeln!(out, "{value}").is_err() {
                    return ExitCode::FAILURE;
                }
            }
            Err(msg) => {
                eprintln!("{msg}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
