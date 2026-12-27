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

fn run_module(module: &str, path: &str) -> Result<serde_json::Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("{path}: не удалось прочитать: {e}"))?;
    let value = match module {
        "markdown" => serde_json::json!({
            "file": path,
            "mask": humanizer_core::markdown::mask_foreign(&text),
            "strip": humanizer_core::markdown::strip_foreign(&text),
        }),
        other => return Err(format!("неизвестный модуль: {other}")),
    };
    Ok(value)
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
