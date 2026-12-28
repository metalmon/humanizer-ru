//! Минимальный JSON-сериализатор без внешних зависимостей.
//!
//! Задача 10 запрещает новые зависимости («разбор аргументов — руками»,
//! то же ограничение из брифа распространяется и на вывод JSON: формат
//! простой и фиксированный, `serde_json` сюда не нужен). Это только запись
//! значений — парсер не нужен, CLI никогда не читает JSON обратно.
//!
//! Формат — компактный (без пробелов после `:`/`,`), как и `json.dumps`
//! Python без `indent`: `scripts/test_rust_parity.py --cli` (шаг 5 брифа)
//! сравнивает РАЗОБРАННЫЕ значения, не текст, поэтому расхождение в
//! форматировании (например, Python печатает `2.0`, Rust — `2` для того же
//! числа) не нарушает паритет.

use std::fmt::Write as _;

pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    UInt(usize),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
}

impl Json {
    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Json::UInt(n) => {
                let _ = write!(out, "{n}");
            }
            Json::Float(f) => {
                let _ = write!(out, "{f}");
            }
            Json::Str(s) => write_json_string(s, out),
            Json::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Obj(fields) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json_string(key, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
}

/// Экранирование строки как у `json.dumps(..., ensure_ascii=False)`: кавычка,
/// обратный слэш и управляющие символы (`< 0x20`) — через `\`, остальной
/// UTF-8 (кириллица в том числе) печатается как есть, без `\uXXXX`.
fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_control_characters_but_not_cyrillic() {
        let j = Json::str("стро\"ка\nс \\ переносом");
        assert_eq!(j.render(), "\"стро\\\"ка\\nс \\\\ переносом\"");
    }

    #[test]
    fn object_and_array_are_compact() {
        let j = Json::Obj(vec![
            ("a", Json::UInt(1)),
            (
                "b",
                Json::Arr(vec![Json::Bool(true), Json::Str("x".into())]),
            ),
        ]);
        assert_eq!(j.render(), "{\"a\":1,\"b\":[true,\"x\"]}");
    }
}
