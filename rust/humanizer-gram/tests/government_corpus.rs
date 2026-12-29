//! Фиксирует в репозитории корпус измерения шума Critical-1 (ревью
//! задачи 4, раунд 1) — "4 из 51" из отчёта задачи. Раньше корпус жил
//! только во временных пробниках исполнителя; оба ревьюера (раунд 1 и
//! раунд 2) отметили, что не смогли подтвердить число независимо, раз
//! сам список фраз не закоммичен. Теперь список — `fixtures/
//! government_corpus_51.txt`, а этот тест прогоняет его через публичный
//! `humanizer_gram::check` и сверяет остаток явно, по именам фраз, а не
//! только по числу — если остаток сдвинется (новая фраза ложно
//! сработает или одна из четырёх перестанет), тест упадёт с именем
//! конкретной фразы, не только с другим числом.

fn corpus_phrases() -> Vec<&'static str> {
    include_str!("fixtures/government_corpus_51.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

#[test]
fn fixture_has_fifty_one_phrases() {
    assert_eq!(corpus_phrases().len(), 51);
}

/// Остаток на корпусе управления — 4 из 51 (отчёт задачи, разделы
/// "Ревью, раунд 1" и последующие перемеры раундов 2–3). Три известных
/// объявленных слепых зоны (`possessive_surname_apposition_...`,
/// `substantivized_adjective_...`, `frozen_adverbial_phrase_...` в
/// `agreement.rs`) плюс четвёртая фраза из того же разбора — остаток
/// задачи 6 (бюджет шума на корпусе молчания), не этой задачи.
#[test]
fn noun_noun_government_corpus_residual_is_tracked() {
    let mut misfires: Vec<&str> = corpus_phrases()
        .into_iter()
        .filter(|s| !humanizer_gram::check(s).is_empty())
        .collect();
    misfires.sort_unstable();
    let expected = [
        "врач Иванова",
        "директор Петрова",
        "заместитель главного",
        "целом работа",
    ];
    assert_eq!(
        misfires, expected,
        "остаток ложных срабатываний на корпусе управления изменился — \
         сверить с task-4-report.md"
    );
}
