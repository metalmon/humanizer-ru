//! Числовое согласование числительного с существительным (задача 3).
//!
//! Счётная форма существительного зависит от последних двух цифр числа:
//! 11–14 ⇒ род. мн.; иначе по последней цифре 1 ⇒ им. ед., 2–4 ⇒ род. ед.,
//! 5–9 и 0 ⇒ род. мн. При дробной части (запятая/точка в числе) счётная
//! форма всегда род. ед. — у дробного числа нет «последней цифры» в смысле
//! этого правила.
//!
//! Спека прямо требует: правило действует только когда счётная группа стоит
//! в именительном или винительном падеже — в любом другом (дательном,
//! творительном, предложном, родительном при предлоге) существительное
//! согласуется с ПАДЕЖОМ числительного, а не со счётной формой («к 3
//! экземплярАМ», «на 5 этажЕ» — предл., не им./вин.). Падеж самой группы
//! этот модуль не разбирает (это контекст шире одного токена после числа —
//! отдельная задача), поэтому вместо этого молчит на любой группе, перед
//! которой непосредственно стоит предлог ([`PREPOSITIONS`] — закрытый
//! класс): предлог почти всегда и значит «группа в косвенном падеже». Это
//! ревью задачи 3 (раунд 1) заменило более раннюю попытку перечислить сами
//! косвенные формы существительного (`OBLIQUE_FORMS`) — та допускала только
//! косвенные формы МНОЖЕСТВЕННОГО числа и ложно ругалась на корректные «во 2
//! квартале», «к 21 экземпляру», «из 3 человек» (косвенная парадигма
//! единственного числа и род. мн. при числах 2–4 в списке не значились).
//!
//! Отдельная поблажка — одушевлённый винительный множественного при числах
//! 2–4 («принял двух/трёх/четырёх сотрудников»): винительный одушевлённых
//! совпадает с родительным множественного, а обычная счётная форма для 2–4
//! ждёт им. ед./род. ед. Разбор существительного с граммемой `anim` и формой
//! «мн. род.» засчитывается отдельно от основной счётной формы.
//!
//! Находка ставится только если НИ ОДИН разбор существительного не подходит
//! ни под счётную форму, ни под одушевлённую поблажку. Слова без разборов и
//! слова с граммемой `Pltm` (pluralia tantum — у них нет форм числа,
//! сравнивать не с чем) пропускаются молча.

use std::collections::BTreeSet;

use humanizer_core::facts::normalize_number;
use humanizer_core::morphology::parses_grammemes;

use crate::{Finding, FindingKind};

/// Разделители групп разрядов внутри числа — то же множество, что снимает
/// [`normalize_number`] (обычный пробел, неразрывный, узкий неразрывный).
const GROUP_SEPARATORS: [char; 3] = [' ', '\u{a0}', '\u{202f}'];

/// Закрытый класс предлогов русского языка. Слово из этого списка
/// непосредственно перед числительным — сигнал, что вся числительно-именная
/// группа в косвенном падеже (см. doc-комментарий модуля); проверка в этом
/// случае молчит, а не пытается угадать падеж по одному слову справа от
/// числа. Простые предлоги плюс производные с «беглым о»
/// (во/со/ко/изо/ото/подо/передо/надо) и составные через дефис.
const PREPOSITIONS: &[&str] = &[
    "без",
    "в",
    "во",
    "вместо",
    "вне",
    "для",
    "до",
    "за",
    "из",
    "изо",
    "из-за",
    "из-под",
    "к",
    "ко",
    "кроме",
    "между",
    "меж",
    "на",
    "над",
    "надо",
    "о",
    "об",
    "обо",
    "около",
    "от",
    "ото",
    "перед",
    "передо",
    "по",
    "под",
    "подо",
    "при",
    "про",
    "ради",
    "с",
    "со",
    "сквозь",
    "среди",
    "у",
    "через",
];

/// `word` — предлог из закрытого класса [`PREPOSITIONS`], без учёта
/// регистра (предлог может начинать предложение: «Около 22 экземпляров»).
fn is_preposition(word: &str) -> bool {
    let lower = word.to_lowercase();
    PREPOSITIONS.contains(&lower.as_str())
}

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

/// Разбор существительного совместим с числом: подходит под счётную форму,
/// либо — одушевлённая поблажка (см. doc-комментарий модуля) — у
/// существительного есть разбор «одушевлённое, мн. род.».
fn noun_is_compatible(noun_parses: &[BTreeSet<String>], required: &[&str; 2]) -> bool {
    noun_parses.iter().any(|grammemes| {
        has_all(grammemes, required)
            || (grammemes.contains("anim") && has_all(grammemes, &["plur", "gent"]))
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
        // Падеж самой группы здесь не разбирается (см. doc-комментарий
        // модуля) — вместо этого молчим, если группе предшествует предлог:
        // почти всегда означает косвенный падеж, которого счётная форма не
        // описывает («к 3 экземплярам», «на 5 этаже»).
        let preceded_by_preposition = match i.checked_sub(1).and_then(|prev| tokens.get(prev)) {
            Some(&(_, prev_tok)) => is_preposition(prev_tok),
            None => false,
        };
        if !preceded_by_preposition {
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

    /// Ревью задачи 3 (раунд 1), Critical 1: десять фраз с ПРАВИЛЬНЫМ
    /// русским, на которых ранняя версия (`OBLIQUE_FORMS` — только
    /// множественные косвенные формы) ложно ругалась — косвенная парадигма
    /// единственного числа («во 2 квартале», «к 21 экземпляру», «с 1
    /// рублём») и род. мн. при числах 2-4 в косвенном контексте («из 3
    /// человек», «около 22 экземпляров», «от 2 рублей», «до 4 месяцев») не
    /// были перечислены вовсе. Предложный страж (`PREPOSITIONS`) молчит на
    /// всех десяти, не разбирая падеж группы.
    #[test]
    fn preposition_before_the_numeral_silences_oblique_groups() {
        for text in [
            "Работы приняты во 2 квартале.",
            "Офис расположен на 5 этаже.",
            "Сведения приведены в 3 разделе.",
            "Передано к 21 экземпляру.",
            "Оплачено с 1 рублём.",
            "Запись о 31 листе.",
            "Комиссия из 3 человек.",
            "Около 22 экземпляров передано.",
            "Получено от 2 рублей.",
            "Срок до 4 месяцев.",
        ] {
            assert!(find(text).is_empty(), "{text:?}: {:?}", find(text));
        }
    }

    /// Ревью задачи 3 (раунд 1), Important 2: одушевлённый винительный
    /// множественного при числе 2-4 совпадает по форме слова с род. мн., а
    /// не с род. ед., которого обычная счётная форма для 2-4 ждёт.
    #[test]
    fn animate_accusative_at_two_to_four_is_not_a_false_positive() {
        assert!(find("Принял 2 сотрудников.").is_empty());
    }

    /// Ревью задачи 3 (раунд 1), Important 3: обратная сторона списка форм
    /// — без предлога перед числом эти группы в именительном, и ни одна из
    /// перечисленных форм существительного (счётная, ни одушевлённая
    /// поблажка) им не соответствует: настоящие ошибки, находка обязана
    /// сработать на каждой.
    #[test]
    fn mismatched_oblique_forms_without_a_preposition_are_real_errors() {
        for text in [
            "Передано 5 экземплярам",
            "Передано 22 экземплярам",
            "Передано 5 экземплярами",
            "Передано 21 экземплярах",
        ] {
            assert_eq!(find(text).len(), 1, "{text:?}");
        }
    }

    /// Ревью задачи 3 (раунд 1), Important 4: `markup_and_overflow_stay_silent`
    /// берёт 20 девяток, которые в `u128` ВЛЕЗАЮТ (`u128::MAX` — 39-значное
    /// число) — тест проходил бы и без `.parse().ok()?`. 40 девяток
    /// (здесь) `u128` уже не вмещает: единственная проверка, которая
    /// реально упирается в путь переполнения.
    #[test]
    fn genuine_u128_overflow_stays_silent() {
        let forty_nines = "9".repeat(40);
        assert!(find(&format!("{forty_nines} рублей")).is_empty());
    }
}
