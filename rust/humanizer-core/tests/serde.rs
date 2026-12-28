//! Фича `serde` действительно сериализует отчёт, а не просто объявлена.
//!
//! До ревью ветки `serde = []` была пустой: хост, собравший крейт с
//! `features = ["serde"]` по плану, получал успешную сборку и ни одной
//! производной. Этот тест — гейт против повторения: он не проверяет ФОРМАТ
//! (его выбирает хост), он проверяет, что `Report` и всё, что в нём лежит,
//! `Serialize` реализуют.
//!
//! Нужны обе фичи: `serde` — сам предмет проверки, `ru` — без неё нет
//! `Scanner`, то есть и `Report` взять неоткуда.
#![cfg(all(feature = "serde", feature = "ru"))]

use humanizer_core::{Genre, Scanner};

const TEXT: &str = "Важно отметить, что в современном мире цифровая трансформация \
играет ключевую роль. Это позволяет компаниям эффективно решать задачи.\n\n\
- первый пункт\n- второй пункт\n";

#[test]
fn report_serializes_to_json() {
    let report = Scanner::ru().scan(TEXT, Genre::Marketing);
    let value: serde_json::Value =
        serde_json::to_value(&report).expect("Report обязан сериализоваться под фичей serde");
    let obj = value.as_object().expect("отчёт — объект");

    // Все поля ScanReport на месте: если производная отвалится на вложенном
    // типе, сборка упадёт, а если поле потеряется — упадёт здесь.
    for key in [
        "score",
        "band",
        "penalties",
        "notes",
        "genre",
        "words",
        "hard_bans",
        "markers",
        "muted_by_genre",
        "readiness",
        "rhythm",
        "morph",
        "structure",
        "lexical",
        "repeats",
        "cyrillic",
        "warning",
        "unmeasured",
    ] {
        assert!(
            obj.contains_key(key),
            "в сериализованном отчёте нет {key:?}"
        );
    }

    // Балл — то же число, что в самом отчёте (производная не перепутала поля).
    assert_eq!(obj["score"].as_u64(), Some(u64::from(report.score)));
    // Спаны — байтовые смещения исходного текста, как и в самом Report.
    let hits = obj["markers"].as_array().expect("markers — массив");
    assert!(!hits.is_empty(), "в тестовом тексте есть мягкие маркеры");
    let span = &hits[0]["spans"][0];
    let (start, end) = (
        span["start"].as_u64().expect("start") as usize,
        span["end"].as_u64().expect("end") as usize,
    );
    assert_eq!(
        &TEXT[start..end],
        report.markers[0]
            .spans
            .first()
            .map(|s| &TEXT[s.start..s.end])
            .expect("у первого маркера есть спан")
    );
}
