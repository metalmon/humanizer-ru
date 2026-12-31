//! Интеграционные тесты CLI `humanizer` (задача 10): гоняют СКОМПИЛИРОВАННЫЙ
//! бинарь подпроцессом (`CARGO_BIN_EXE_humanizer`) — так и положено для
//! бинарных крейтов, раз в `humanizer-cli` нет lib-таргета. Эталон
//! поведения — `skills/humanizer-ru/scripts/scan.py`; значения во
//! фикстурах `fixtures/*.txt` сняты реальным прогоном `scan.py --json`
//! (см. task-10-report.md), не придуманы.
//!
//! `top_level_keys` ниже — НЕ JSON-парсер: задача 10 запрещает новые
//! зависимости (`serde_json` в их числе), а тесту нужен только список
//! ключей верхнего уровня, не разбор значений. Для значений используется
//! `contains` по компактному (без пробелов) формату, который печатает
//! сам бинарь (см. `src/json.rs`), — он известен заранее, это не угадывание.

use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_humanizer")
}

fn run(args: &[&str]) -> String {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("не удалось запустить humanizer");
    String::from_utf8(out.stdout).expect("stdout не в UTF-8")
}

fn run_status(args: &[&str]) -> i32 {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("не удалось запустить humanizer");
    out.status
        .code()
        .expect("процесс завершился сигналом, не кодом")
}

fn run_stderr(args: &[&str]) -> String {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("не удалось запустить humanizer");
    String::from_utf8(out.stderr).expect("stderr не в UTF-8")
}

fn run_stdin(text: &str) -> String {
    let mut child = Command::new(bin())
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("не удалось запустить humanizer");
    child
        .stdin
        .take()
        .expect("нет stdin")
        .write_all(text.as_bytes())
        .expect("не удалось записать в stdin");
    let out = child.wait_with_output().expect("humanizer не завершился");
    String::from_utf8(out.stdout).expect("stdout не в UTF-8")
}

/// Ключи JSON-объекта НА ВЕРХНЕМ УРОВНЕ (глубина 1) — проход по строке, не
/// разбор значений (см. doc-комментарий файла). Вложенные одноимённые поля
/// (например, `rhythm.words` при проверке верхнеуровневого `words`) не
/// должны давать ложное совпадение — отсюда и отслеживание глубины, а не
/// простой `contains("\"words\":")`.
fn top_level_keys(json: &str) -> Vec<String> {
    let bytes = json.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    let mut in_string = false;
    let mut escape = false;
    let mut expecting_key = false;
    let mut keys = Vec::new();
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' if depth == 1 && expecting_key => {
                let start = i + 1;
                let mut j = start;
                let mut esc = false;
                while j < bytes.len() {
                    let cj = bytes[j] as char;
                    if esc {
                        esc = false;
                    } else if cj == '\\' {
                        esc = true;
                    } else if cj == '"' {
                        break;
                    }
                    j += 1;
                }
                keys.push(json[start..j].to_string());
                expecting_key = false;
                // `j` — индекс закрывающей кавычки ключа, она уже разобрана
                // целиком: `in_string` не трогаем (мы не внутри строки),
                // просто продолжаем сразу после неё.
                i = j + 1;
                continue;
            }
            '"' => in_string = true,
            '{' | '[' => {
                depth += 1;
                if depth == 1 {
                    expecting_key = c == '{';
                }
            }
            '}' | ']' => depth -= 1,
            ',' if depth == 1 => expecting_key = true,
            _ => {}
        }
        i += 1;
    }
    keys
}

#[test]
fn top_level_keys_ignores_nested_fields() {
    // Самопроверка самого хелпера: `words` вложен в `rhythm`, а на верхнем
    // уровне его нет вовсе — наивный `contains("\"words\":")` прошёл бы
    // тест по ошибке.
    let json = r#"{"a":1,"rhythm":{"words":5},"list":[{"words":9}]}"#;
    assert_eq!(top_level_keys(json), vec!["a", "rhythm", "list"]);
}

#[test]
fn json_output_matches_python_field_set() {
    let out = run(&["--json", "--genre", "legal", "fixtures/letter.txt"]);
    let keys = top_level_keys(&out);
    for key in [
        "score",
        "band",
        "penalties",
        "notes",
        "genre",
        "readiness",
        "words",
        "hard_bans",
        "hard_ban_count",
        "markers",
        "marker_count",
        "muted_by_genre",
        "rhythm",
        "morph",
        "structure",
        "lexical",
        "repeats",
    ] {
        assert!(keys.iter().any(|k| k == key), "нет поля {key} в {out}");
    }
}

#[test]
fn strict_without_before_is_still_rejected() {
    // `scan.py:111-112`: `--strict` — модификатор `--before`, с хард-банами
    // не связан вовсе; без `--before` это безусловная ошибка использования,
    // код 2 — как `ap.error` в Python (ревью задачи 10, Important 1: более
    // ранняя версия этого теста кодировала выдуманную, fail-open семантику
    // «--strict валит хард-баны»). Задача 8 этапа 2 даёт `--strict` питоновский
    // смысл модификатора `--before` (см. тесты ниже), но это условие
    // остаётся в силе буквально — проверяется ДО чтения файла и не зависит
    // от того, собран ли бинарь с фичей `morphology`.
    let err = run_stderr(&["--strict", "fixtures/clean.txt"]);
    assert!(err.contains("--strict требует --before"), "{err}");
    assert_eq!(run_status(&["--strict", "fixtures/clean.txt"]), 2);
    // Сообщение и код те же, даже если текст грязный — ошибка использования
    // возникает до любого сканирования, содержимое файла её не меняет.
    assert_eq!(run_status(&["--strict", "fixtures/slop.txt"]), 2);
}

// --- `--before`/`--strict`: факт-замок (задача 8 этапа 2) -----------------
//
// Пары текстов и ожидаемые значения — те же, что уже проверены на уровне
// `humanizer-core` (`tests/facts_diff.rs::new_fact_breaks_the_hard_line`/
// `lost_fact_does_not_break_the_hard_line`), не придуманы заново: этот
// слой (CLI) доказывает только то, что `--before`/`--strict` правильно
// довозят уже проверенное решение `FactsDiff` до кода возврата и до
// текста/JSON, а не то, что сам факт-замок верен (это чужая, уже сданная
// задача).
//
// Тесты этого блока осмыслены ТОЛЬКО со включённой фичей `morphology`
// (умолчание этого бинаря) — без неё `--before` отвергается сразу же, см.
// `before_without_morphology_feature_errors_clearly` ниже.

#[cfg(feature = "morphology")]
#[test]
fn before_adds_the_facts_block_to_json() {
    // `scan.py:134-135`: `out["before"] = {"source","score","band"}`,
    // `out["facts"] = fdiff.as_dict()`. Пара без обмена/новых фактов не
    // нужна — здесь важен только СОСТАВ полей, не конкретный вердикт.
    let out = run(&[
        "--json",
        "--before",
        "fixtures/facts_before_review.txt",
        "fixtures/facts_after_review.txt",
    ]);
    let keys = top_level_keys(&out);
    assert!(keys.iter().any(|k| k == "before"), "{out}");
    assert!(keys.iter().any(|k| k == "facts"), "{out}");
    assert!(
        out.contains("\"source\":\"fixtures/facts_before_review.txt\""),
        "{out}"
    );
    for field in [
        "\"ok\":",
        "\"lost\":",
        "\"added\":",
        "\"kept\":",
        "\"soft_added\":",
        "\"claims_added\":",
        "\"emphasis_lost\":",
        "\"swapped\":",
        "\"review\":",
        "\"review_spans\":",
        "\"status\":",
        "\"semantic_verified\":false",
        "\"scope\":",
    ] {
        assert!(out.contains(field), "нет {field} в {out}");
    }
    // `facts.py`-пара теряет «имя:стэнфорд» — `ok` остаётся истинным,
    // `status` — "review_required" (см. `tests/facts_diff.rs`).
    assert!(out.contains("\"ok\":true"), "{out}");
    assert!(out.contains("\"status\":\"review_required\""), "{out}");
}

#[cfg(feature = "morphology")]
#[test]
fn new_fact_exits_two_without_strict() {
    // `ok == false` → код 2 ДАЖЕ БЕЗ `--strict` (`scan.py:130`: `not fdiff.ok`
    // не завязан на `args.strict`).
    let status = run_status(&[
        "--before",
        "fixtures/facts_before_new.txt",
        "fixtures/facts_after_new.txt",
    ]);
    assert_eq!(status, 2);
    let out = run(&[
        "--json",
        "--before",
        "fixtures/facts_before_new.txt",
        "fixtures/facts_after_new.txt",
    ]);
    assert!(out.contains("\"ok\":false"), "{out}");
    assert!(out.contains("число:15:00"), "{out}");
}

#[cfg(feature = "morphology")]
#[test]
fn strict_exits_two_on_review_required() {
    // `ok == true` (потеря факта не ломает жёсткую грань), но
    // `requires_review == true` (потеря — одно из семи мягких условий):
    // без `--strict` код 0, с ним — 2 (`scan.py:130`:
    // `args.strict and fdiff.requires_review`).
    let before = ["--before", "fixtures/facts_before_review.txt"];
    let args_no_strict = [before[0], before[1], "fixtures/facts_after_review.txt"];
    assert_eq!(run_status(&args_no_strict), 0, "без --strict требуется 0");

    let args_strict = [
        before[0],
        before[1],
        "--strict",
        "fixtures/facts_after_review.txt",
    ];
    assert_eq!(run_status(&args_strict), 2, "со --strict требуется 2");
}

#[cfg(not(feature = "morphology"))]
#[test]
fn before_without_morphology_feature_errors_clearly() {
    // Review Focus 4 плана этапа 2: без фичи ядра `morphology`
    // `Scanner::diff_facts` не существует вовсе — `--before` обязан
    // ответить внятным сообщением и кодом 2, а НЕ ошибкой компиляции у
    // хоста. Гоняется отдельно: `cargo test -p humanizer-cli
    // --no-default-features` (см. rust/README.md), как и зеркальные тесты
    // `humanizer-core` для `morphology`/`ru`.
    let err = run_stderr(&[
        "--before",
        "fixtures/facts_before_new.txt",
        "fixtures/facts_after_new.txt",
    ]);
    assert!(err.contains("--before"), "{err}");
    assert!(err.contains("morphology"), "{err}");
    assert_eq!(
        run_status(&[
            "--before",
            "fixtures/facts_before_new.txt",
            "fixtures/facts_after_new.txt",
        ]),
        2
    );
}

#[cfg(not(feature = "morphology"))]
#[test]
fn json_without_before_is_unchanged_without_morphology_feature() {
    // Вторая половина Review Focus 4: состав JSON БЕЗ `--before` не
    // меняется от того, собран ли бинарь с фичей `morphology` — только
    // `morph` остаётся `null`, как и всегда без неё (задача 10, этап 1).
    let out = run(&["--json", "fixtures/letter.txt"]);
    let keys = top_level_keys(&out);
    assert!(!keys.iter().any(|k| k == "before"), "{out}");
    assert!(!keys.iter().any(|k| k == "facts"), "{out}");
    assert!(out.contains("\"morph\":null"), "{out}");
}

#[test]
fn unknown_genre_is_rejected_with_message() {
    let err = run_stderr(&["--genre", "поэзия", "fixtures/letter.txt"]);
    assert!(err.contains("неизвестный жанр"), "{err}");
}

#[test]
fn stdin_source_works() {
    assert!(run_stdin("Стоит отметить, что план готов.").contains("Стоит отметить"));
}

#[test]
fn json_values_match_known_python_scores() {
    // Числа сняты прогоном `scan.py --json` на тех же фикстурах
    // (task-10-report.md) и совпадают с уже проверенными в
    // rust/humanizer-core/tests/scan.rs (`clean_text_lands_in_clean_band`,
    // `slop_text_lands_in_rewrite_band`).
    let clean = run(&["--json", "fixtures/clean.txt"]);
    assert!(clean.contains("\"score\":100"), "{clean}");
    assert!(clean.contains("\"band\":\"чисто\""), "{clean}");
    assert!(clean.contains("\"hard_ban_count\":0"), "{clean}");

    let slop = run(&["--json", "fixtures/slop.txt"]);
    assert!(slop.contains("\"score\":39"), "{slop}");
    assert!(slop.contains("\"band\":\"рерайт\""), "{slop}");
    assert!(slop.contains("\"hard_ban_count\":4"), "{slop}");
}

#[test]
fn missing_file_exits_with_usage_error_code() {
    assert_eq!(run_status(&["fixtures/does-not-exist.txt"]), 2);
}

#[test]
fn text_report_exits_zero_for_clean_text() {
    assert_eq!(run_status(&["fixtures/clean.txt"]), 0);
    assert_ne!(run_status(&["fixtures/slop.txt"]), 0);
}

// --- Справка и версия (добавление контроллера к волне правок ветки) --------
//
// Главное здесь — не только текст, но и ПОТОК с КОДОМ: справка в stderr с
// кодом 2 — это не справка, а сообщение об ошибке. Поэтому каждый тест
// проверяет stdout, пустоту stderr и код возврата.

#[test]
fn help_goes_to_stdout_with_zero() {
    for flag in ["--help", "-h"] {
        let out = run(&[flag]);
        assert!(out.contains("Использование:"), "{flag}: {out}");
        assert!(out.contains("--genre"), "{flag}: {out}");
        assert!(out.contains("marketing"), "{flag}: {out}");
        assert!(out.contains("--strict"), "{flag}: {out}");
        assert!(out.contains("--before"), "{flag}: {out}");
        assert!(out.contains("--grammar"), "{flag}: {out}");
        assert!(out.contains("rust/README.md"), "{flag}: {out}");
        assert_eq!(run_stderr(&[flag]), "", "справка не должна идти в stderr");
        assert_eq!(run_status(&[flag]), 0, "{flag}: справка — успех, не ошибка");
    }
}

#[test]
fn version_goes_to_stdout_with_zero() {
    let out = run(&["--version"]);
    assert_eq!(
        out.trim(),
        format!("humanizer {}", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(run_stderr(&["--version"]), "");
    assert_eq!(run_status(&["--version"]), 0);
}

#[test]
fn bare_run_is_a_usage_error_like_scan_py() {
    // scan.py без аргументов: argparse валится на обязательном `source`,
    // usage в stderr, код 2. Явная `-h`/`--help`/`--version` остаётся
    // успехом (см. тесты выше) — усечённого до "и так сойдёт" 0 здесь нет.
    assert_eq!(run(&[]), "", "голый запуск не должен писать в stdout");
    let err = run_stderr(&[]);
    assert!(err.contains("Использование:"), "{err}");
    assert_eq!(run_status(&[]), 2);
}

#[test]
fn single_dash_flag_is_not_taken_for_a_file_name() {
    // До правки `-x` проваливался в позиционный аргумент и давал
    // «файл не найден: -x».
    let err = run_stderr(&["-x"]);
    assert!(err.contains("неизвестный аргумент: -x"), "{err}");
    assert_eq!(run_status(&["-x"]), 2);
    assert_eq!(run(&["-x"]), "", "ошибка не печатается в stdout");
    // А ровно `-` по-прежнему stdin, а не флаг.
    assert!(run_stdin("Стоит отметить, что план готов.").contains("Стоит отметить"));
}

#[test]
fn error_messages_point_at_help() {
    // Финальный разбор этапа 2, мелочь 4: голый запуск справку печатает, но
    // после ошибки следующий шаг никто не угадывает. Проверяется на обеих
    // ветках ошибок — разборе аргументов и отсутствующем файле.
    assert!(
        run_stderr(&["--diff"]).contains("humanizer --help"),
        "{}",
        run_stderr(&["--diff"])
    );
    assert!(
        run_stderr(&["fixtures/does-not-exist.txt"]).contains("humanizer --help"),
        "{}",
        run_stderr(&["fixtures/does-not-exist.txt"])
    );
}

#[cfg(feature = "morphology")]
#[test]
fn truncated_fact_lock_exits_two_and_says_so() {
    // Финальный разбор этапа 2, мелочь 4 триажа: цепочка
    // `truncated → fail_facts → код 2 → строка ⚠` держалась только на
    // чтении кода. Триггер — измеренный, не подогнанный: `HEDGE_RE` на
    // ~270 КБ повторов «слово от слово » упирается в настоящий
    // `MAX_BACKTRACKS` (`humanizer-core/tests/facts_extract.rs`,
    // `hedge_re_backtrack_limit_is_signaled_not_swallowed`).
    //
    // Файл такого размера в фикстурах не лежит — он строится прогоном во
    // временный каталог. Патологический текст стоит на стороне `--before`:
    // полный разбор сканера идёт по стороне правки, и держать её мелкой
    // дешевле, а флаг усечения складывается с ОБЕИХ сторон.
    //
    // Правка — префикс исходника, поэтому новых жёстких фактов в ней нет:
    // `ok` остаётся истинным, и код 2 берётся ИМЕННО из усечения, а не из
    // жёсткой грани. Это и делает тест доказательством сигнала.
    let dir = std::env::temp_dir().join("humanizer-cli-truncated");
    std::fs::create_dir_all(&dir).expect("не удалось завести временный каталог");
    let before_path = dir.join("before.txt");
    let after_path = dir.join("after.txt");
    let mut before = String::from("Стэнфорд объявил: ");
    for _ in 0..10_000 {
        before.push_str("слово от слово ");
    }
    std::fs::write(&before_path, &before).expect("не удалось записать before");
    std::fs::write(&after_path, "Стэнфорд объявил: слово от слово").expect("не записан after");

    let before_arg = before_path.to_str().expect("путь не в UTF-8");
    let after_arg = after_path.to_str().expect("путь не в UTF-8");

    let out = run(&["--json", "--before", before_arg, after_arg]);
    assert!(out.contains("\"ok\":true"), "{out}");
    assert!(out.contains("\"unmeasured\":[\"facts\"]"), "{out}");
    assert!(out.contains("предел возвратов"), "{out}");

    let text = run(&["--before", before_arg, after_arg]);
    assert!(
        text.contains("⚠ факт-замок упёрся в предел возвратов"),
        "{text}"
    );

    // Без `--strict`: код 2 здесь — только от усечения.
    assert_eq!(run_status(&["--before", before_arg, after_arg]), 2);
}

#[cfg(feature = "morphology")]
#[test]
fn review_spans_in_json_match_python_field_for_field() {
    // Финальный разбор этапа 2, Important 1 и 2: `--json` обязан печатать
    // все семь полей каждого спана в порядке `as_dict()`, с честными
    // `side`/`before`/`after` — без `side` позиции нечитаемы (здесь `59`
    // одного спана считается по исходнику, `59` другого — по правке).
    //
    // Пара подобрана так, чтобы один прогон накрыл всё сразу: два спана
    // КОНТЕКСТНОГО вида «статус» (их `before`/`after` раньше были нулями и
    // их порядок зависел от хэша), плюс «длительность» с ОБЕИХ сторон.
    // Ожидаемая строка снята живым `diff_facts(...).as_dict()` на этих же
    // фикстурах и совпала с выводом бинаря байт в байт.
    let out = run(&[
        "--json",
        "--before",
        "fixtures/facts_before_spans.txt",
        "fixtures/facts_after_spans.txt",
    ]);
    let expected = concat!(
        r#""review_spans":[{"kind":"статус","side":"before","start":0,"end":17,"#,
        r#""text":"❌ заказ отправлен","before":1,"after":0},"#,
        r#"{"kind":"статус","side":"before","start":18,"end":34,"#,
        r#""text":"❌ платёж оплачен","before":1,"after":0},"#,
        r#"{"kind":"длительность","side":"before","start":59,"end":73,"#,
        r#""text":"5 рабочих дней","before":1,"after":0},"#,
        r#"{"kind":"длительность","side":"after","start":59,"end":72,"#,
        r#""text":"3 рабочих дня","before":0,"after":1}]"#,
    );
    assert!(out.contains(expected), "ожидалось {expected}\nв {out}");
}

// --- `--grammar` (задача 7 этапа 3): слой проверки согласования -----------
//
// `humanizer-gram` сам целиком стоит на фиче ядра `morphology`, поэтому
// `--grammar` осмыслен только под ней (умолчание этого бинаря); без неё флаг
// обязан отвечать понятной ошибкой и кодом 2, а не собираться молча без
// реализации или игнорировать флаг без предупреждения (см. тест
// `grammar_without_morphology_feature_errors_clearly` ниже и зеркальный
// тест для `--before`).
//
// `fixtures/numeral.txt` — тот же текст, что в
// `humanizer-gram/tests/check.rs::findings_spans_point_into_the_host_text`
// (не придуман заново для этого слоя): «5 экземпляр» без согласования в
// числе, ровно одна находка.

#[cfg(feature = "morphology")]
#[test]
fn grammar_flag_reports_findings_in_codepoints() {
    // Позиции CLI — КОДОВЫЕ ТОЧКИ, как у `scan.py --json`; спаны крейта —
    // байтовые (доккомент `humanizer-gram`). Текст фикстуры — ASCII-цифра
    // плюс кириллица: байтовое и кодовое смещение «5 экземпляр» расходятся
    // (кириллица — по 2 байта на символ), так что совпадение по НЕВЕРНЫМ
    // байтовым координатам тест бы не прошло — только перевод через
    // `Span::to_chars` даёт `start:9,end:20`.
    let out = run(&["--grammar", "--json", "fixtures/numeral.txt"]);
    let keys = top_level_keys(&out);
    assert!(keys.iter().any(|k| k == "grammar"), "{out}");
    assert!(
        out.contains(r#""grammar":[{"kind":"numeral_agreement","start":9,"end":20,"parse_rank":"#),
        "{out}"
    );
}

#[cfg(feature = "morphology")]
#[test]
fn grammar_flag_adds_section_to_text_report() {
    // Текстовый режим: раздел с фрагментом, который не сошёлся, и видом
    // находки — без флага такого раздела нет вовсе (см. тест ниже).
    let out = run(&["--grammar", "fixtures/numeral.txt"]);
    assert!(out.contains("Грамматика"), "{out}");
    assert!(out.contains("numeral_agreement"), "{out}");
    assert!(out.contains("5 экземпляр"), "{out}");
}

#[cfg(feature = "morphology")]
#[test]
fn grammar_findings_do_not_change_exit_code() {
    // Решение брифа: слой согласования не назначает строгость, решает
    // хост — находки `--grammar` не входят ни в `fail_facts`, ни в
    // `has_hard_bans`. `numeral.txt` без хард-банов и без `--before`
    // обязан остаться кодом 0, даже когда находка есть.
    assert_eq!(run_status(&["--grammar", "fixtures/numeral.txt"]), 0);
    assert_eq!(run_status(&["fixtures/numeral.txt"]), 0);
}

#[cfg(feature = "morphology")]
#[test]
fn grammar_flag_finds_nothing_in_clean_text() {
    let out = run(&["--grammar", "--json", "fixtures/clean.txt"]);
    assert!(out.contains(r#""grammar":[]"#), "{out}");
    let text = run(&["--grammar", "fixtures/clean.txt"]);
    assert!(text.contains("Грамматика"), "{text}");
    assert!(text.contains("✓ чисто"), "{text}");
}

#[cfg(not(feature = "morphology"))]
#[test]
fn grammar_without_morphology_feature_errors_clearly() {
    // Та же форма, что `before_without_morphology_feature_errors_clearly`:
    // внятное сообщение и код 2, НЕ ошибка компиляции хоста и НЕ молчаливый
    // no-op (этот класс отказа чинился шесть раз за прошлый этап —
    // проверка не состоялась, а программа отрапортовала успех).
    let err = run_stderr(&["--grammar", "fixtures/clean.txt"]);
    assert!(err.contains("--grammar"), "{err}");
    assert!(err.contains("morphology"), "{err}");
    assert_eq!(run_status(&["--grammar", "fixtures/clean.txt"]), 2);
}

// --- Без `--grammar` вывод не меняется ни на байт --------------------------
//
// Эталоны `fixtures/golden_no_grammar.{json,txt}` сняты ДО этой правки
// (отчёт задачи 7) живым прогоном бинаря на тех же аргументах и фикстурах,
// что и ниже — не придуманы. Сравнение побайтовое (`==` всей строки, не
// `contains`): решение брифа — без флага состав и порядок полей, разделов и
// пробелов обязаны остаться теми же, что были.

// Эталоны сняты на умолчательной сборке (фича `morphology` включена) — без
// неё `morph` в `--json` и раздел «Морфология:» в тексте расходятся с ними
// по другой, уже известной причине (задача 8 этапа 2), так что сравнение
// гоняется только здесь, как и у `--before` (`json_without_before_is_unchanged_without_morphology_feature`
// проверяет тот же инвариант для СВОЕЙ сборки отдельно).
#[cfg(feature = "morphology")]
#[test]
fn json_output_without_grammar_flag_is_byte_identical_to_before() {
    let out = run(&["--json", "--genre", "legal", "fixtures/letter.txt"]);
    assert_eq!(out, include_str!("../fixtures/golden_no_grammar.json"));
}

#[cfg(feature = "morphology")]
#[test]
fn text_output_without_grammar_flag_is_byte_identical_to_before() {
    let out = run(&["fixtures/clean.txt"]);
    assert_eq!(out, include_str!("../fixtures/golden_no_grammar.txt"));
}
