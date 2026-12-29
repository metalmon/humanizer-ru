//! Тесты входа `check` задачи 2: пустой текст, не-русский текст и то, что
//! спаны находок указывают в исходный текст хоста.
//!
//! `findings_spans_point_into_the_host_text` на этом шаге проходит вхолостую:
//! `check` возвращает пустой вектор, пока правил нет (задачи 3-5).

use humanizer_gram::check;

#[test]
fn empty_and_non_russian_text_yield_nothing() {
    assert!(check("").is_empty());
    assert!(check("   \n  ").is_empty());
    assert!(check("Good afternoon, 5 files are attached.").is_empty());
}

#[test]
fn findings_spans_point_into_the_host_text() {
    let text = "Передано 5 экземпляр заказчику";
    for f in check(text) {
        assert!(text.get(f.start..f.end).is_some(), "{f:?} вне текста");
    }
}
