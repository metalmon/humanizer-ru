//! Цифра против прописи (задача 5): «5 000 (пять тысяч) рублей», «в
//! количестве 3 (трёх) штук».
//!
//! ## Форма шаблона
//!
//! Число (возможно, растянутое на несколько токенов через разделитель
//! группы разрядов — «5 000», та же склейка, что у [`crate::numeral`],
//! переиспользована через [`crate::numeral::numeral_group_last`], а не
//! продублирована: бриф прямо требует не заводить второго читателя чисел,
//! который разошёлся бы с первым молча), затем открывающая скобка,
//! кириллические слова до закрывающей скобки — сама пропись, и, возможно,
//! считаемое существительное сразу после скобки.
//!
//! ## Гейт «это вообще пропись количественного числа», не `parses_tagged`
//! по брифу, а причина — в отчёте
//!
//! Бриф называет потребителем `parses_grammemes`, но у неё нет части речи
//! вовсе (см. doc-комментарий `humanizer_core::morphology::parses_grammemes`)
//! — отличить количественное числительное («пять», «два») и масштабное
//! счётное существительное («тысяча», «миллион» — настоящие
//! существительные ж./м. рода, не числительные) от порядкового («пятый») и
//! от произвольного слова без части речи нельзя. [`crate::agreement`]
//! (задача 4) уже встретилась с тем же разрывом между брифом и словарём —
//! см. её doc-комментарий, «Фильтр по части речи — через `parses_tagged`,
//! не через проекцию» — и выбрала `parses_tagged`; здесь то же решение по
//! той же причине.
//!
//! Три части речи образуют пропись количественного числа:
//! - `NUMR` — «пять», «два», «трёх», «двадцать», «оба»/«обе» (тоже `NUMR`
//!   с родовой граммемой, проверено разбором);
//! - `NOUN` — масштабные счётные существительные «тысяча»/«миллион»/
//!   «миллиард» (словарь `rs-morphy4` размечает их настоящим
//!   существительным, не числительным);
//! - `ADJF` с граммемами И `Anum`, И `Apro` одновременно — «один»/«одна»/
//!   «одно»: словарь размечает их прилагательным-местоимением
//!   (числительное-местоимение, склоняется как «этот»), не `NUMR` (это не
//!   опечатка словаря — тот же разбор подтверждён и у `pymorphy`/OpenCorpora
//!   вообще). Порядковое числительное («пятый», «второй») — тоже `ADJF` с
//!   `Anum`, но БЕЗ `Apro` (проверено разбором: ни «пятом», ни «второй» не
//!   несут `Apro` ни в одном разборе) — именно это отличие, а не часть речи
//!   сама по себе, отделяет «один» от порядковых.
//!
//! Без разбора по `Apro` «в 2025 (две тысячи двадцать пятом) году» читалась
//! бы как число против прописи с «пятом» внутри — и либо ложно
//! срабатывала (сравнение по лемме взяло бы несуществующую лемму «пять» у
//! слова «пятый»), либо, при более мягком гейте «любой ADJF с Anum»,
//! молчала бы просто потому, что гейт слишком widen — тест брифа требует
//! именно того, чтобы конструкция НЕ читалась как пропись числа вовсе (нет
//! считаемого существительного у даты, есть порядковая запись года), и это
//! единственный способ отличить одно от другого без словаря дат.
//!
//! ## Число vs форма: два разных вопроса к прописи
//!
//! Сравнение числа ведётся по НОРМАЛЬНЫМ формам
//! ([`humanizer_core::morphology::normal_form`]), а не буквально — «трёх»
//! (род. числительного «три») и «три» (им.) несут одну и ту же лемму
//! «три», и пропись в падеже («в количестве 3 (трёх) штук») обязана
//! молчать. Буквальное сравнение вместо леммы завело бы ложную находку на
//! каждом падежном употреблении — ровно той ошибкой, которой бриф
//! посвящает отдельный абзац.
//!
//! Это, однако, не отличает «два» от «две»: `normal_form("две") == "два"`
//! (проверено разбором — у «два»/«две» и у «один»/«одна»/«одно» разные
//! словоформы одной леммы схлопываются в одну лемму независимо от рода, в
//! отличие от «три»/«четыре» и старше, у которых рода нет вовсе). Поэтому
//! число и форма проверяются раздельно, не одним сравнением:
//! - **Число** ([`FindingKind::SpelledNumberMismatch`]): сравнение
//!   ПОСЛЕДОВАТЕЛЬНОСТИ лемм прописи с леммами канона
//!   [`chislo::int_to_words_gender`] (род канона здесь не меняет исход:
//!   лемма стирает род у «два»/«две» точно так же, как у настоящей
//!   прописи — см. выше). Расхождение — настоящая ошибка числа, всегда.
//! - **Форма** ([`FindingKind::SpelledFormMismatch`]): только когда числа
//!   совпали. Раз лемма стирает именно ту информацию (род), которую нужно
//!   сравнить, форма проверяется НЕ через канон и НЕ через лемму, а прямым
//!   чтением родовой граммемы (`masc`/`femn`/`neut`) с разбора самого слова
//!   прописи: среди слов, у которых есть такая граммема (на практике —
//!   только «один»/«два» и их формы, см. [`cardinal_genders`]; масштабные
//!   существительные «тысяча»/«миллион» в эту проверку не попадают вовсе —
//!   их разбор `NOUN`, не входит в [`cardinal_genders`], и их собственный
//!   женский/мужской род — не повод требовать совпадения с родом
//!   считаемого: «пять тысяч рублей», не «пять тысячей»), ни одна не
//!   совпадает с родом считаемого существительного справа от скобки.
//!
//! ## Без считаемого существительного — молчание, а не угадывание рода
//!
//! Род берётся из разбора существительного сразу после скобки
//! ([`humanizer_core::morphology::parses_tagged`], первый разбор с частью
//! речи `NOUN` и родовой граммемой). Нет такого слова, оно не кириллическое
//! или не несёт рода — проверка формы молчит; проверка числа при этом не
//! выключается целиком (она не зависит от рода, см. выше).
//!
//! `ponytail: род существительного берётся из ПЕРВОГО разбора с частью речи
//! NOUN — для слов общего рода или с редким ранжированием разборов это
//! может взять не тот род, которым носитель языка пользуется в контексте;
//! тот же приближённый выбор первого разбора, что у
//! humanizer_core::morphology::normal_form (p.tag.POS в Python). Поднимать,
//! если на живом тексте это даст измеримую долю ложных срабатываний —
//! сейчас не измерено (не входит в объём задачи 5), страж не заведён.`

use chislo::{int_to_words_gender, Gender};
use humanizer_core::morphology::{normal_form, parses_tagged};

use crate::numeral::{is_numeral_token, numeral_group_last};
use crate::{Finding, FindingKind};

/// Хотя бы одна кириллическая буква — своя копия
/// [`crate::numeral::is_cyrillic_word`]/[`crate::agreement`] (третья копия
/// в крейте — тот же принятый остаток дублирования маленьких утилит, см.
/// doc-комментарий `agreement`).
fn is_cyrillic_word(word: &str) -> bool {
    word.chars()
        .any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
}

/// `word` несёт разбор, из которого складывается пропись количественного
/// числа — `NUMR`, масштабное счётное `NOUN`, либо «один»/«одна»/«одно»
/// (`ADJF` с `Anum`+`Apro` одновременно, без порядковых — см.
/// doc-комментарий модуля).
fn is_cardinal_component(word: &str) -> bool {
    parses_tagged(word).iter().any(|(pos, g)| {
        pos == "NUMR"
            || pos == "NOUN"
            || (pos == "ADJF" && g.contains("Anum") && g.contains("Apro"))
    })
}

/// Коды рода OpenCorpora — та же тройка, что `crate::agreement::GENDERS`
/// (своя копия: та константа не `pub(crate)`, а значение ровно то же
/// самое — менять её сигнатуру ради одной нужды здесь было бы поводом
/// тронуть принятый код без необходимости).
const GENDERS: [&str; 3] = ["masc", "femn", "neut"];

fn grammeme_to_gender(code: &str) -> Gender {
    match code {
        "masc" => Gender::Masculine,
        "femn" => Gender::Feminine,
        _ => Gender::Neuter,
    }
}

/// Род первого разбора `word` с частью речи `NOUN` — `None`, если такого
/// разбора нет (не существительное, неизвестное слово) или ни один его
/// разбор не несёт родовой граммемы.
fn noun_gender(word: &str) -> Option<Gender> {
    let (_, grammemes) = parses_tagged(word)
        .into_iter()
        .find(|(pos, _)| pos == "NOUN")?;
    GENDERS
        .iter()
        .find(|g| grammemes.contains(**g))
        .map(|g| grammeme_to_gender(g))
}

/// Роды, которые несёт хотя бы один разбор `word`, подходящий под
/// гендерно-чувствительную часть числительного — `NUMR` («два»/«две»,
/// «оба»/«обе») или «один»/«одна»/«одно» (`ADJF` с `Anum`+`Apro`, см.
/// doc-комментарий модуля). Пусто, если у слова нет ни одного такого
/// разбора — числительные без рода («три», «пять», «двадцать», порядковые,
/// масштабные существительные) не участвуют в проверке формы вовсе.
fn cardinal_genders(word: &str) -> Vec<Gender> {
    parses_tagged(word)
        .into_iter()
        .filter(|(pos, g)| {
            pos == "NUMR" || (pos == "ADJF" && g.contains("Anum") && g.contains("Apro"))
        })
        .flat_map(|(_, grammemes)| {
            GENDERS
                .iter()
                .filter(move |g| grammemes.contains(**g))
                .map(|g| grammeme_to_gender(g))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn gender_eq(a: Gender, b: Gender) -> bool {
    matches!(
        (a, b),
        (Gender::Masculine, Gender::Masculine)
            | (Gender::Feminine, Gender::Feminine)
            | (Gender::Neuter, Gender::Neuter)
    )
}

/// Проверяет совпадение цифры и прописи для каждого шаблона «число (пропись)
/// [существительное]» в `tokens`.
///
/// `masked`/`tokens` — тот же контракт координат, что у
/// [`crate::numeral::check_numerals`]/[`crate::agreement::check_agreement`]:
/// координаты `masked`, перевод в координаты хоста делает [`crate::check`]
/// уже после вызова.
pub(crate) fn check_spelled(masked: &str, tokens: &[(usize, &str)]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let (num_start, num_tok) = tokens[i];
        if !is_numeral_token(num_tok) {
            i += 1;
            continue;
        }
        let last = numeral_group_last(masked, tokens, i);
        let num_end = tokens[last].0 + tokens[last].1.len();

        // Шаблон требует открывающую скобку сразу следующим токеном —
        // иначе это просто число без прописи рядом, не наша конструкция.
        let Some(&(_, paren_tok)) = tokens.get(last + 1) else {
            i = last + 1;
            continue;
        };
        if paren_tok != "(" {
            i = last + 1;
            continue;
        }

        // Слова прописи — от токена после "(" до токена ")", не включая.
        let words_start = last + 2;
        let mut close = words_start;
        while close < tokens.len() && tokens[close].1 != ")" {
            close += 1;
        }
        if close >= tokens.len() || close == words_start {
            // Скобка не закрыта или пуста ("()") — не наша конструкция.
            i = last + 1;
            continue;
        }
        let spelled = &tokens[words_start..close];

        // Гейт: это пропись количественного числа, а не порядковая запись
        // даты и не случайный текст в скобках (см. doc-комментарий модуля).
        if !spelled
            .iter()
            .all(|&(_, w)| is_cyrillic_word(w) && is_cardinal_component(w))
        {
            i = close + 1;
            continue;
        }

        let finding_end = tokens[close].0 + tokens[close].1.len();
        let Some(num_text) = masked.get(num_start..num_end) else {
            i = close + 1;
            continue;
        };
        let value: Option<i64> = humanizer_core::facts::normalize_number(num_text)
            .parse()
            .ok();
        let Some(value) = value else {
            // Переполнение/мусор в числе — молчим, не угадываем (см.
            // `crate::numeral::genuine_u128_overflow_stays_silent` — тот же
            // принцип).
            i = close + 1;
            continue;
        };

        // Род считаемого существительного — нужен и для канона (ради
        // `int_to_words_gender`, см. doc-комментарий модуля), и отдельно
        // для проверки формы ниже; по умолчанию (существительного нет, или
        // род не определён) — мужской, как у `chislo::int_to_words`.
        let noun = tokens
            .get(close + 1)
            .map(|&(_, w)| w)
            .filter(|w| is_cyrillic_word(w));
        let expected_gender = noun.and_then(noun_gender);
        let canonical = int_to_words_gender(value, expected_gender.unwrap_or(Gender::Masculine));
        let canonical_lemmas: Vec<String> = canonical.split_whitespace().map(normal_form).collect();
        let spelled_lemmas: Vec<String> = spelled.iter().map(|&(_, w)| normal_form(w)).collect();
        if canonical_lemmas != spelled_lemmas {
            findings.push(Finding {
                kind: FindingKind::SpelledNumberMismatch,
                start: num_start,
                end: finding_end,
                parse_rank: None,
            });
            i = close + 1;
            continue;
        }

        // Числа совпали — остался вопрос рода (см. doc-комментарий
        // модуля). Без считаемого существительного (или без определимого
        // рода) проверка формы молчит.
        if let Some(expected_gender) = expected_gender {
            let form_mismatch = spelled.iter().any(|&(_, w)| {
                let genders = cardinal_genders(w);
                !genders.is_empty() && !genders.iter().any(|&g| gender_eq(g, expected_gender))
            });
            if form_mismatch {
                findings.push(Finding {
                    kind: FindingKind::SpelledFormMismatch,
                    start: num_start,
                    end: finding_end,
                    parse_rank: None,
                });
            }
        }
        i = close + 1;
    }
    findings
}

#[cfg(test)]
mod tests {
    use crate::{Finding, FindingKind};

    fn find(text: &str) -> Vec<Finding> {
        crate::check(text)
    }

    fn kinds(text: &str) -> Vec<FindingKind> {
        find(text).iter().map(|f| f.kind).collect()
    }

    #[test]
    fn digits_and_words_must_name_the_same_number() {
        assert_eq!(
            kinds("5 000 (три тысячи) рублей"),
            vec![FindingKind::SpelledNumberMismatch]
        );
        assert!(find("5 000 (пять тысяч) рублей").is_empty());
        assert!(find("в количестве 3 (трёх) штук").is_empty());
        assert!(find("20 (двадцать) процентов").is_empty());
    }

    #[test]
    fn gender_comes_from_the_counted_noun() {
        assert!(find("2 (две) штуки").is_empty());
        assert!(find("2 (два) экземпляра").is_empty());
        assert_eq!(
            kinds("2 (два) штуки"),
            vec![FindingKind::SpelledFormMismatch]
        );
    }

    #[test]
    fn spelling_without_a_counted_noun_is_left_alone() {
        assert!(find("в 2025 (две тысячи двадцать пятом) году").is_empty());
    }

    /// Обратная сторона гейта `Apro`: «один»/«одна» — тот же механизм рода,
    /// что и «два»/«две» (задача 4 брифа не называет этот случай явно, но
    /// предупреждает о том же классе ошибки — см. doc-комментарий модуля).
    #[test]
    fn gender_mismatch_on_one_is_caught_and_correct_form_is_silent() {
        assert_eq!(
            kinds("1 (один) книга"),
            vec![FindingKind::SpelledFormMismatch]
        );
        assert!(find("1 (одна) книга").is_empty());
    }

    /// Число без прописи рядом (просто цифра, без скобки) — не наша
    /// конструкция, молчит целиком. Число не следует сразу существительным
    /// в счётной форме («закона» — счётное/числовое согласование проверяет
    /// другой модуль, [`crate::numeral`]), чтобы страж проверял именно эту
    /// проверку, а не чужую.
    #[test]
    fn a_bare_number_without_a_parenthetical_stays_silent() {
        assert!(find("Всего получено 5.").is_empty());
    }

    /// Случайный кириллический текст в скобках после числа (не пропись
    /// числа) не читается как пропись — гейт `is_cardinal_component`
    /// отсекает её так же, как порядковую дату.
    #[test]
    fn unrelated_parenthetical_text_stays_silent() {
        assert!(find("5 (см. примечание) рублей").is_empty());
    }

    /// Переполнение в числе (ponytail-страж по аналогии с
    /// `crate::numeral::genuine_u128_overflow_stays_silent`): `i64` не
    /// вмещает 40 девяток, разбор молчит, а не падает — даже когда пропись
    /// сама по себе проходит гейт («девять» — настоящее числительное,
    /// иначе тест проверял бы не переполнение, а сам гейт).
    #[test]
    fn numeric_overflow_stays_silent() {
        let forty_nines = "9".repeat(40);
        assert!(find(&format!("{forty_nines} (девять) рублей")).is_empty());
    }
}
