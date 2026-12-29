//! Числовое согласование числительного с существительным (задача 3).
//!
//! Счётная форма существительного зависит от последних двух цифр числа:
//! 11–14 ⇒ род. мн.; иначе по последней цифре 1 ⇒ им. ед., 2–4 ⇒ род. ед.,
//! 5–9 и 0 ⇒ род. мн. При дробной части (запятая/точка в числе) счётная
//! форма всегда род. ед. — у дробного числа нет «последней цифры» в смысле
//! этого правила.
//!
//! Отдельно от счётной формы существительное согласуется с числительным по
//! падежу, когда вся группа стоит в косвенном падеже («к 3 экземплярам» —
//! дат.): проверяется не падеж самого числительного (контекст шире, чем
//! следующее слово), а то, что у существительного вообще есть совместимый
//! разбор — мн. дат./твор./предл. Род. мн. сюда не входит отдельно: он уже
//! накрыт счётной формой «5–9 и 0».
//!
//! Находка ставится только если НИ ОДИН разбор существительного не подходит
//! ни под счётную форму, ни под одну из трёх косвенных. Слова без разборов
//! и слова с граммемой `Pltm` (pluralia tantum — у них нет форм числа,
//! сравнивать не с чем) пропускаются молча.

use std::collections::BTreeSet;

use humanizer_core::facts::normalize_number;
use humanizer_core::morphology::parses_grammemes;

use crate::{Finding, FindingKind};

/// Разделители групп разрядов внутри числа — то же множество, что снимает
/// [`normalize_number`] (обычный пробел, неразрывный, узкий неразрывный).
const GROUP_SEPARATORS: [char; 3] = [' ', '\u{a0}', '\u{202f}'];

/// Три совместимых косвенных падежа мн. числа — согласование по падежу
/// числительного, а не по счётной форме.
const OBLIQUE_FORMS: [[&str; 2]; 3] = [["plur", "datv"], ["plur", "ablt"], ["plur", "loct"]];

/// Строка — подряд цифры ASCII и ничего больше.
fn is_plain_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Ровно три цифры подряд — кандидат на группу разряда тысяч при склейке
/// «5 000».
fn is_three_digit_group(s: &str) -> bool {
    s.len() == 3 && is_plain_digits(s)
}

/// Токен выглядит как число: цифры ASCII, не более одного разделителя
/// дробной части (`,`/`.`) внутри, не по краям. Соответствует формам,
/// которые реально даёт [`tokenize_spans`](humanizer_core::segment::tokenize_spans)
/// (склейка `rule2112`/`both_int` для `,`/`.`) — произвольные строки сюда не
/// подаются.
fn is_numeral_token(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut separators = 0u8;
    for (idx, &b) in bytes.iter().enumerate() {
        if b.is_ascii_digit() {
            continue;
        }
        if (b == b',' || b == b'.') && idx != 0 && idx != bytes.len() - 1 {
            separators += 1;
            if separators > 1 {
                return false;
            }
            continue;
        }
        return false;
    }
    true
}

/// Ровно один символ-разделитель группы разрядов — и ничего больше.
fn is_single_group_gap(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(c), None) if GROUP_SEPARATORS.contains(&c)
    )
}

/// Счётная форма для целого `value` (не дробного) — по последним двум
/// цифрам. Копия правила `rs-morphy4::analysis::inflection::agreement`
/// (`["sing","nomn"]`/`["sing","gent"]`/`["plur","gent"]`), выражена через
/// `u128`, потому что хозяин не гарантирует число в пределах `i64`.
fn counting_form(value: u128) -> [&'static str; 2] {
    let last_two = value % 100;
    let last = value % 10;
    if (11..=14).contains(&last_two) {
        ["plur", "gent"]
    } else if last == 1 {
        ["sing", "nomn"]
    } else if (2..=4).contains(&last) {
        ["sing", "gent"]
    } else {
        ["plur", "gent"]
    }
}

/// Ожидаемая форма для числа `num_text` (сырой срез текста, ещё не
/// нормализованный). `None`, если число не читается (дробь с нечисловым
/// хвостом) или целая часть не влезает в `u128` — тогда проверка молчит.
fn expected_form(num_text: &str) -> Option<[&'static str; 2]> {
    let normalized = normalize_number(num_text);
    if normalized.contains('.') {
        // Дробная часть: счётная форма всегда род. ед., цифры дальше не
        // нужны — умышленно не парсим "1.5" как u128 (оно и не влезет).
        return Some(["sing", "gent"]);
    }
    let digits = normalized.strip_prefix('-').unwrap_or(&normalized);
    let value: u128 = digits.parse().ok()?;
    Some(counting_form(value))
}

/// Хотя бы одна кириллическая буква — отсекает латиницу/цифры/пунктуацию
/// до обращения к [`parses_grammemes`]. Без этой проверки словарь
/// `rs-morphy4` всё равно что-то разбирает в нерусских токенах (по
/// суффиксным догадкам), и находка числового согласования могла бы
/// сработать на английском тексте («5 files») — правило имеет смысл
/// только для русского существительного после числительного.
fn is_cyrillic_word(word: &str) -> bool {
    word.chars()
        .any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
}

fn has_all(grammemes: &BTreeSet<String>, required: &[&str; 2]) -> bool {
    required.iter().all(|r| grammemes.contains(*r))
}

/// Разбор существительного совместим с числом: либо счётная форма, либо
/// одна из трёх косвенных.
fn noun_is_compatible(noun_parses: &[BTreeSet<String>], required: &[&str; 2]) -> bool {
    noun_parses.iter().any(|grammemes| {
        has_all(grammemes, required) || OBLIQUE_FORMS.iter().any(|f| has_all(grammemes, f))
    })
}

/// Byte-смещение конца токена `tok` в тексте, из которого взяты смещения
/// `tokens` — используется только для пограничного значения конца группы
/// разрядов, не для индексации чужого текста.
fn token_end((start, tok): &(usize, &str)) -> usize {
    start + tok.len()
}

/// Проверяет числовое согласование каждого числительного в `tokens` с
/// непосредственно следующим токеном.
///
/// `masked` и `tokens` — результат `mask_foreign`/`tokenize_spans` (см.
/// [`crate::check`]): `tokens` — срезы `masked`, их байтовые смещения
/// считаются В ТЕХ ЖЕ координатах, что и `masked`, а НЕ координатах
/// текста хоста (`mask_foreign` сохраняет число символов, но не байтов —
/// `GAP` занимает в UTF-8 два байта, маскируемый символ мог занимать
/// один). Поэтому здесь `masked` режется только смещениями из `tokens` —
/// это внутренне согласованная пара координат; перевод в координаты
/// хоста делает вызывающая сторона ([`crate::check`]) ПОСЛЕ этого вызова,
/// через `humanizer_core::markdown::MaskedOffsets`.
///
/// `masked` нужен (помимо самих токенов) для `normalize_number`:
/// токенизатор рвёт «5 000» на два токена «5» и «000», а группа разрядов
/// нужна целиком. Числительное может быть растянуто на несколько токенов
/// через разделитель группы разрядов — склеивается здесь же, по байтовому
/// зазору между токенами.
pub(crate) fn check_numerals(masked: &str, tokens: &[(usize, &str)]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let (num_start, num_tok) = tokens[i];
        if !is_numeral_token(num_tok) {
            i += 1;
            continue;
        }
        let mut last = i;
        while is_plain_digits(tokens[last].1) {
            let Some(&(next_start, next_tok)) = tokens.get(last + 1) else {
                break;
            };
            if !is_three_digit_group(next_tok) {
                break;
            }
            let gap_start = token_end(&tokens[last]);
            let Some(gap) = masked.get(gap_start..next_start) else {
                break;
            };
            if !is_single_group_gap(gap) {
                break;
            }
            last += 1;
        }
        let num_end = token_end(&tokens[last]);
        if let (Some(num_text), Some(&(noun_start, noun_tok))) =
            (masked.get(num_start..num_end), tokens.get(last + 1))
        {
            if is_cyrillic_word(noun_tok) {
                if let Some(required) = expected_form(num_text) {
                    let noun_parses = parses_grammemes(noun_tok);
                    let pluralia_tantum = noun_parses.iter().any(|g| g.contains("Pltm"));
                    if !noun_parses.is_empty()
                        && !pluralia_tantum
                        && !noun_is_compatible(&noun_parses, &required)
                    {
                        findings.push(Finding {
                            kind: FindingKind::NumeralAgreement,
                            start: num_start,
                            end: noun_start + noun_tok.len(),
                            parse_rank: None,
                        });
                    }
                }
            }
        }
        i = last + 1;
    }
    findings
}

#[cfg(test)]
mod tests {
    use crate::Finding;

    fn find(text: &str) -> Vec<Finding> {
        crate::check(text)
    }

    #[test]
    fn counting_forms_follow_the_last_two_digits() {
        assert_eq!(find("Передано 5 экземпляр").len(), 1);
        assert!(find("Передано 5 экземпляров").is_empty());
        assert!(find("Передано 21 экземпляр").is_empty()); // 1 -> им. ед.
        assert!(find("Передано 22 экземпляра").is_empty()); // 2-4 -> род. ед.
        assert!(find("Передано 111 экземпляров").is_empty()); // 11 -> род. мн.
        assert!(find("Передано 20 процентов").is_empty()); // 0 -> род. мн.
    }

    #[test]
    fn oblique_groups_agree_with_the_numeral_not_with_counting() {
        assert!(find("к 3 экземплярам").is_empty());
        assert!(find("с 5 рублями").is_empty());
    }

    #[test]
    fn fractions_take_genitive_singular() {
        assert!(find("1,5 часа").is_empty());
    }

    #[test]
    fn pluralia_tantum_are_left_alone() {
        assert!(find("2 суток").is_empty());
    }

    #[test]
    fn markup_and_overflow_stay_silent() {
        assert!(find("`limit 5 файл`").is_empty());
        assert!(find("99999999999999999999 рублей").is_empty());
    }
}
