//! Сопоставление коротких условий между исходником и правкой: платёж,
//! бесплатная услуга, статус, право выбора, частота.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/context_review.py`
//! (`_price_key`, `_sentences`, `_statuses`, `_fee_negations`,
//! `context_changes`). Второй эталон — `docs/facts.js:contextChanges` (тот
//! же первый абзац Python прямо называет его общим источником паттернов и
//! словарей); при расхождении выигрывает Python.
//!
//! `MESSAGES` из Python (текст для редактора) сюда не переносится: внутри
//! `context_changes` он не используется (и в самом Python-эталоне тоже —
//! это подтверждено чтением файла), его читает только `describe_review`
//! из `editorial.py`, которая вне области этой задачи (как и
//! `review_spans`, см. `readiness.rs`). `CONTEXT_MESSAGES` уже `pub` в
//! `lang::ru::rules` и ждёт там будущего порта `editorial.describe_review`.
//!
//! Сами паттерны/таблицы (`CONTEXT_PATTERNS`, `CONTEXT_COMMANDS`) не
//! написаны здесь руками — обе приходят из [`crate::lang::ru::rules`],
//! куда их печатает генератор (задача 2). Здесь живёт только компиляция
//! регексов, сопоставление и перевод позиций в байты исходного текста.
//!
//! # Повелительные формы — только из таблицы
//!
//! `CONTEXT_COMMANDS` задаёт обе формы повелительного наклонения
//! (единственное и множественное число/«вы») явными парами для 14
//! глаголов. Глагол, которого нет в этой таблице, не распознаётся —
//! умышленно: Python-комментарий рядом с `COMMANDS` прямо говорит «явные
//! пары вместо угадывания наклонения по окончаниям» (в браузере нет
//! морфологии). `rs-morphy4` в этом крейте есть и умеет спрягать любой
//! глагол, но подменять таблицу его спряжением значило бы совпадать с
//! ЛУЧШЕЙ версией Python, а не с самим Python — и дало бы ложные
//! срабатывания на глаголах вне таблицы. Тест
//! `imperative_pair_is_taken_from_the_table_not_inflected`
//! (`tests/context_review.rs`) держит это: в нём участвует глагол не из
//! таблицы с грамматически верной повелительной формой в правке, и для
//! него change не репортится.
//!
//! # Байтовые позиции и две системы координат
//!
//! Сопоставление целиком идёт по `masked` (результат [`crate::markdown::mask_foreign`]):
//! так же, как Python ищет по `masked`, но срезает текст из ОРИГИНАЛА
//! (`texts[side][start:end]`) — потому что `mask_foreign` сохраняет число
//! символов (см. doc-комментарий [`crate::markdown::mask_foreign`] и
//! `readiness.rs`). В Python это совпадает само собой (обе строки
//! индексируются кодовыми точками); в Rust `fancy_regex` отдаёт БАЙТОВЫЕ
//! офсеты `masked`, а `masked` и `text` совпадают по числу символов, но не
//! по байтам. Поэтому каждый репортируемый [`ContextChange::span`] и
//! [`ContextChange::text`] переведены через `crate::markdown::MaskedOffsets`
//! в байтовые координаты ОРИГИНАЛЬНОГО `text` той стороны (before/after),
//! которой он принадлежит — тем же способом, каким `Scanner::scan`
//! переводит спаны банов и маркеров.
//!
//! Второй элемент результата, `equivalent: HashSet<usize>`, координаты
//! НЕ меняет: это позиции внутри ЗАГЛУШЕННОГО `after` (как в Python —
//! `_fee_negations` ищет только по `masked`, не по `text`), потому что
//! единственный потребитель этого множества (`editorial.review_spans`,
//! вне области этой задачи) сам сканирует `masked`-тексты и сравнивает
//! позиции своих совпадений с этим множеством напрямую — без него эти два
//! набора байтовых координат просто не совпали бы.
//!
//! # Предел возвратов
//!
//! Регексы собраны через `RegexBuilder` с тем же объявленным пределом
//! `crate::markers::MAX_BACKTRACKS`, что и остальной крейт — не умолчанием
//! `fancy-regex` (см. doc-комментарий `markers.rs`).
//!
//! Из 14 паттернов `CONTEXT_PATTERNS` только у `price` есть lookbehind
//! (`(?<!\w)`), то есть только для него `Err` в принципе достижим;
//! остальные 13 без lookaround и обратных ссылок, поэтому `fancy-regex`
//! делегирует их линейному движку `regex`, у которого `Err` при поиске не
//! бывает вовсе — ошибка там означала бы нарушенный инвариант модуля, а не
//! усечение по входу хоста, и это утверждается `.expect(LINEAR_ENGINE_ONLY)`,
//! а не молчаливым `unwrap_or`. `price` же вызывается только из
//! `price_key`, и только на теле не длиннее 400 кодовых точек (ранний
//! возврат внутри — то же ограничение, что в Python) — для такого
//! короткого входа и простого паттерна без вложенных квантификаторов
//! исчерпание предела `MAX_BACKTRACKS` (откалиброван на ~200 КБ
//! патологического текста, см. `markers.rs`) practически недостижимо, но
//! не доказано структурой паттерна. Поэтому ошибка здесь не замалчивается
//! `unwrap_or`, а падает паникой с сообщением, называющим фактическое
//! ограничение (длину входа), а не ложно утверждающим структурную
//! невозможность.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};

use crate::lang::ru::rules::{CONTEXT_COMMANDS, CONTEXT_PATTERNS};
use crate::markdown::MaskedOffsets;
use crate::markers::{Span, MAX_BACKTRACKS};

/// Одно расхождение условия между версиями текста — `context_review.py`
/// возвращает для него словарь (`kind`/`side`/`start`/`end`/`text`/
/// `before`/`after`).
///
/// `side` здесь — та же сторона, что у Python (`0` — исходник, `1` —
/// правка): `add()` в `context_changes` получает её явно у каждого вызова,
/// и [`crate::review::review_spans`] раскрывает её в питоновские
/// `before: 1 - side`, `after: side` (`context_review.py:110-112`).
/// Производные `before`/`after` тут не хранятся: одно поле вместо двух,
/// выводимых из него арифметикой.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ContextChange {
    pub kind: String,
    pub text: String,
    pub span: Span,
    /// `0` — фрагмент срезан из исходника, `1` — из правки.
    pub side: usize,
}

/// Паника для паттернов без lookaround/обратных ссылок (все, кроме
/// `price`) — `Err` здесь нарушенный инвариант модуля, а не усечение
/// по входу хоста (см. doc-комментарий модуля).
const LINEAR_ENGINE_ONLY: &str = "паттерн обязан быть без lookaround/обратных ссылок: ошибка \
     поиска здесь — нарушенный инвариант модуля context_review, а не усечение \
     (markers::MAX_BACKTRACKS не исчерпан)";

const PRICE_KINDS: [&str; 3] = ["условия оплаты", "состав цены", "бесплатная услуга"];

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2) — ошибка
    // компиляции здесь баг в генераторе, а не во входных данных хоста,
    // поэтому паника на старте процесса уместна (см. markers.rs/readiness.rs).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн CONTEXT_PATTERNS не скомпилировался: {pattern:?}: {e}"))
}

static PATTERNS: LazyLock<HashMap<&'static str, Regex>> = LazyLock::new(|| {
    CONTEXT_PATTERNS
        .iter()
        .map(|&(name, pattern)| (name, compile(pattern)))
        .collect()
});

fn rx(name: &str) -> &'static Regex {
    PATTERNS
        .get(name)
        .unwrap_or_else(|| panic!("CONTEXT_PATTERNS не содержит ключ {name:?}"))
}

/// Все непересекающиеся совпадения паттерна `name` в `text`, в порядке
/// возрастания позиции — как `re.finditer`. `name` обязан быть одним из
/// 13 паттернов без lookaround/обратных ссылок (все, кроме `price`).
fn captures_all<'t>(name: &str, text: &'t str) -> Vec<Captures<'t, str>> {
    rx(name)
        .captures_iter(text)
        .map(|r| r.expect(LINEAR_ENGINE_ONLY))
        .collect()
}

/// Первое совпадение паттерна `name` в `text` — как `re.search`. Та же
/// оговорка по `name`, что у [`captures_all`].
fn search<'t>(name: &str, text: &'t str) -> Option<Captures<'t, str>> {
    rx(name).captures(text).expect(LINEAR_ENGINE_ONLY)
}

/// Единственное совпадение паттерна `price` — вызывается только из
/// [`price_key`], на теле не длиннее 400 кодовых точек (см. doc-комментарий
/// модуля про исчерпание предела для этого паттерна).
fn price_captures(body: &str) -> Option<Captures<'_, str>> {
    rx("price").captures(body).unwrap_or_else(|e| {
        panic!(
            "паттерн price упёрся в предел возвратов на входе длиной {} кодовых точек: {e}",
            body.chars().count()
        )
    })
}

/// Группа 1, если участвовала в совпадении, иначе группа 2 — как
/// Python-идиома `m[1] or m[2]`, которой разом покрыты и паттерны с одной
/// группой (`группа 2` там структурно не существует и не достигается), и
/// паттерны с двумя (альтернатива определяет, какая из них участвовала).
///
/// `or` в Python ложен и на ПУСТОЙ захваченной строке, не только на
/// `None` — отсюда `filter`: без него группа 1, совпавшая с пустой
/// строкой, увела бы ответ от группы 2 (финальный разбор этапа 2, мелочь
/// 1; сегодняшние 14 паттернов такого совпадения не допускают, поэтому
/// теста на это нет — он проверял бы несуществующий вход).
fn group1_or_2<'t>(caps: &Captures<'t, str>) -> &'t str {
    caps.get(1)
        .filter(|m| !m.as_str().is_empty())
        .or_else(|| caps.get(2))
        .map(|m| m.as_str())
        .unwrap_or("")
}

/// Первые 5 кодовых точек строки в нижнем регистре — как Python-срез
/// `.lower()[:5]`.
fn stem5(s: &str) -> String {
    s.to_lowercase().chars().take(5).collect()
}

/// Слова из кириллических букв, «ё» и дефиса — как Python-паттерн
/// `[а-яё-]+` внутри `_price_key`. Чистая логика, не калиброванное
/// значение (как `cyrillic_share` в `lib.rs`), поэтому не ищется в
/// `rules.rs`: в `CONTEXT_PATTERNS` такого ключа нет.
fn ru_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if matches!(c, 'а'..='я' | 'ё' | '-') {
            current.push(c);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Слова строки (уже нормализованной, в один пробел), отсортированные —
/// как Python `tuple(sorted(s.split()))`. `Vec<String>` вместо кортежа:
/// нужны `Hash`/`Eq` для множества `actions`, которые у `Vec` есть.
fn sorted_words(s: &str) -> Vec<String> {
    let mut words: Vec<String> = s.split_whitespace().map(str::to_string).collect();
    words.sort();
    words
}

/// Замена всех совпадений паттерна `name` в `text` на один пробел — как
/// Python `_RX[name].sub(" ", text)`. `name` без lookaround/обратных ссылок.
fn replace_all(name: &str, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in rx(name).find_iter(text) {
        let m = m.expect(LINEAR_ENGINE_ONLY);
        out.push_str(&text[last..m.start()]);
        out.push(' ');
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// Удаление ПЕРВОГО совпадения паттерна `name` в `text` — как Python
/// `_RX[name].sub("", text, count=1)`. `name` без lookaround/обратных ссылок.
fn remove_first(name: &str, text: &str) -> String {
    match rx(name).find(text).expect(LINEAR_ENGINE_ONLY) {
        Some(m) => {
            let mut out = String::with_capacity(text.len());
            out.push_str(&text[..m.start()]);
            out.push_str(&text[m.end()..]);
            out
        }
        None => text.to_string(),
    }
}

/// Байтовое смещение «не», начиная поиск с байта `from` — та часть
/// совпадения `noCharge`, что лежит за пределами захваченной группы платежа
/// (`_CHARGE` в Python/`_FEE`). Регистронезависимый посимвольный поиск, а не
/// `text.to_lowercase().find(...)`: нижний регистр не гарантированно
/// сохраняет байтовые границы для ЛЮБОГО Unicode-символа в общем случае, а
/// здесь важна точная граница внутри уже найденного совпадения.
fn find_ne(text: &str, from: usize) -> usize {
    let rest: Vec<(usize, char)> = text[from..].char_indices().collect();
    for pair in rest.windows(2) {
        let (i0, c0) = pair[0];
        let (_, c1) = pair[1];
        if lower_char(c0) == 'н' && lower_char(c1) == 'е' {
            return from + i0;
        }
    }
    panic!("noCharge: совпадение обязано содержать «не» после фразы платежа (инвариант паттерна)")
}

fn lower_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Один короткий оффер с одной суммой — `context_review._price_key`.
/// Сверяем и остальной текст (за вычетом трёх ценовых паттернов), чтобы
/// перефразированную услугу («за наш счёт») не принять за удалённую.
fn price_key(body: &str) -> Option<(String, Vec<String>)> {
    if body.chars().count() > 400 {
        return None;
    }
    let price = price_captures(body)?;
    let whole = price
        .get(0)
        .expect("price: группа 0 — весь матч, всегда присутствует");
    let digits_group = price
        .get(1)
        .expect("price: группа 1 обязательна (не optional в паттерне)");

    let mut rest = String::with_capacity(body.len());
    rest.push_str(&body[..whole.start()]);
    rest.push(' ');
    rest.push_str(&body[whole.end()..]);
    if rest.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    for &kind in PRICE_KINDS.iter() {
        rest = replace_all(kind, &rest);
    }

    let digits: String = digits_group
        .as_str()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut words: Vec<String> = ru_words(&rest.to_lowercase())
        .into_iter()
        .filter(|w| !matches!(w.as_str(), "цена" | "стоимость" | "стоит"))
        .map(|w| w.chars().take(5).collect())
        .collect();
    words.sort();
    Some((digits, words))
}

/// Предложения тела (без конечной пунктуации), нормализованные для
/// сравнения — `context_review._sentences`. Возвращает (нормализованный
/// текст, байтовое начало, байтовый конец) триплеты в `masked`-координатах
/// тела; начало/конец — границы ОБРЕЗАННОГО (без краевых пробелов)
/// фрагмента, как и в Python (`start`/`start + len(value)` после `.strip()`).
fn sentences(body: &str) -> Vec<(String, usize, usize)> {
    let mut result = Vec::new();
    for caps in captures_all("sentence", body) {
        let whole = caps.get(0).expect("sentence: группа 0 — весь матч");
        let text = whole.as_str();
        if text.chars().count() > 180 {
            continue;
        }
        if body[whole.end()..].starts_with('?') {
            continue;
        }
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let leading = text.len() - text.trim_start().len();
        let start = whole.start() + leading;
        let end = start + trimmed.len();
        let normalized = trimmed
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        result.push((normalized, start, end));
    }
    result
}

/// Одно совпадение паттерна `status` — только то, что нужно
/// [`context_changes`] (группы 1/3 и их начала, конец группы 4).
struct StatusMatch {
    emoji: Option<String>,
    emoji_start: usize,
    negation: Option<String>,
    negation_start: usize,
    status_end: usize,
}

/// Строки статусов тела, по (предмет, статус-слово) — `context_review._statuses`.
/// `None` на дублирующийся ключ — не связываем одинаковые строки из разных
/// заказов, как и Python.
fn statuses(body: &str) -> HashMap<(String, String), Option<StatusMatch>> {
    let mut rows: HashMap<(String, String), Option<StatusMatch>> = HashMap::new();
    for caps in captures_all("status", body) {
        let subject = caps
            .get(2)
            .expect("status: группа 2 обязательна")
            .as_str()
            .to_lowercase();
        let verb = caps
            .get(4)
            .expect("status: группа 4 обязательна")
            .as_str()
            .to_lowercase();
        let key = (subject, verb);
        let value = StatusMatch {
            emoji: caps.get(1).map(|m| m.as_str().to_string()),
            emoji_start: caps.get(1).map(|m| m.start()).unwrap_or(0),
            negation: caps.get(3).map(|m| m.as_str().to_string()),
            negation_start: caps.get(3).map(|m| m.start()).unwrap_or(0),
            status_end: caps.get(4).expect("status: группа 4 обязательна").end(),
        };
        match rows.entry(key) {
            std::collections::hash_map::Entry::Occupied(mut e) => {
                e.insert(None);
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(Some(value));
            }
        }
    }
    rows
}

/// Позиции «не», заменившего равнозначное «без» при той же плате —
/// `context_review._fee_negations`. Координаты — байтовые смещения в
/// ЗАГЛУШЕННОМ `after` (см. doc-комментарий модуля).
fn fee_negations(before: &str, after: &str) -> HashSet<usize> {
    let key = |caps: &Captures<'_, str>| -> String { stem5(group1_or_2(caps)) };

    let mut replaced: HashSet<String> = captures_all("условия оплаты", before)
        .iter()
        .map(key)
        .collect();
    if replaced.is_empty() {
        return HashSet::new();
    }
    for caps in captures_all("условия оплаты", after) {
        replaced.remove(&key(&caps));
    }
    for caps in captures_all("noCharge", before) {
        replaced.remove(&key(&caps));
    }

    let mut offsets = HashSet::new();
    for caps in captures_all("noCharge", after) {
        let k = key(&caps);
        if replaced.contains(&k) {
            let whole = caps.get(0).expect("noCharge: группа 0 — весь матч");
            let skip = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0);
            let ne_at = find_ne(whole.as_str(), skip);
            offsets.insert(whole.start() + ne_at);
            replaced.remove(&k);
        }
    }
    offsets
}

/// Добавляет одно расхождение, переводя `masked`-байтовый диапазон
/// `[start, end)` стороны `side` (0 — before, 1 — after) в байтовые
/// координаты ОРИГИНАЛЬНОГО `texts` той же стороны (см. doc-комментарий
/// модуля про две системы координат).
#[allow(clippy::too_many_arguments)]
fn push_change(
    changes: &mut Vec<ContextChange>,
    texts: (&str, &str),
    offsets: &[MaskedOffsets; 2],
    kind: &str,
    side: usize,
    start: usize,
    end: usize,
) {
    let (text_start, _) = offsets[side].to_text(start);
    let (text_end, _) = offsets[side].to_text(end);
    let side_text = if side == 0 { texts.0 } else { texts.1 };
    changes.push(ContextChange {
        kind: kind.to_string(),
        text: side_text[text_start..text_end].to_string(),
        span: Span {
            start: text_start,
            end: text_end,
        },
        side,
    });
}

/// Точные фрагменты расхождений и позиции «не», заменивших равнозначный
/// знак или оборот — `context_review.context_changes`.
///
/// `texts` — исходный текст и правка; `masked` — их проекции через
/// [`crate::markdown::mask_foreign`] (сопоставление ищет по ним, срезает из
/// `texts`, см. doc-комментарий модуля).
pub fn context_changes(
    texts: (&str, &str),
    masked: (&str, &str),
) -> (Vec<ContextChange>, HashSet<usize>) {
    let (before, after) = masked;
    let mut changes = Vec::new();
    let mut equivalent = fee_negations(before, after);
    let offsets = [
        MaskedOffsets::new(texts.0, before),
        MaskedOffsets::new(texts.1, after),
    ];

    if let Some(price_before) = price_key(before) {
        if Some(price_before) == price_key(after) {
            let included_after = search("included", after).is_some();
            for &kind in PRICE_KINDS.iter() {
                if kind != "условия оплаты" && included_after {
                    continue;
                }
                for caps in captures_all(kind, before) {
                    let stem = stem5(group1_or_2(&caps));
                    if !after.to_lowercase().contains(&stem) {
                        let whole = caps.get(0).expect("price-kind: группа 0 — весь матч");
                        push_change(
                            &mut changes,
                            texts,
                            &offsets,
                            kind,
                            0,
                            whole.start(),
                            whole.end(),
                        );
                    }
                }
            }
        }
    }

    if before.contains('❌') && before.contains('✅') {
        let targets = statuses(after);
        // Порядок — позиционный, как у Python (`_statuses` наполняется из
        // `finditer`, и `dict` отдаёт ключи в порядке вставки). Итерация
        // по `HashMap` давала бы разный порядок спанов «статус» от запуска
        // к запуску при двух и более строках статуса (финальный разбор
        // этапа 2, Critical 1); `targets` остаётся картой — он только для
        // поиска по ключу.
        let mut rows: Vec<((String, String), StatusMatch)> = statuses(before)
            .into_iter()
            .filter_map(|(key, m)| m.map(|m| (key, m)))
            .collect();
        rows.sort_by_key(|(_, m)| m.emoji_start);
        for (key, m) in rows {
            if m.emoji.as_deref() != Some("❌") || m.negation.is_some() {
                continue;
            }
            let Some(Some(target)) = targets.get(&key) else {
                continue;
            };
            if target.negation.is_some() {
                equivalent.insert(target.negation_start);
            } else if target.emoji.as_deref() != Some("❌") {
                push_change(
                    &mut changes,
                    texts,
                    &offsets,
                    "статус",
                    0,
                    m.emoji_start,
                    m.status_end,
                );
            }
        }
    }

    // Состояние сопоставляем по предмету и свойству. Для действия и
    // частоты допускаем перестановку слов, но требуем сохранения всех
    // остальных слов.
    let old = sentences(before);
    let new = sentences(after);
    let original: HashSet<&str> = old.iter().map(|(s, _, _)| s.as_str()).collect();
    let revised: HashSet<&str> = new.iter().map(|(s, _, _)| s.as_str()).collect();
    let history = search("history", before).is_some();
    let trend = search("trend", after).is_some();

    let mut transitions: HashMap<(String, String), (usize, usize)> = HashMap::new();
    for (s, start, end) in &new {
        if original.contains(s.as_str()) {
            continue;
        }
        if let Some(caps) = search("became", s) {
            if !history {
                let subject = caps
                    .get(1)
                    .expect("became: группа 1 обязательна")
                    .as_str()
                    .to_string();
                let state = caps
                    .get(2)
                    .expect("became: группа 2 обязательна")
                    .as_str()
                    .to_string();
                transitions.insert((subject, state), (*start, *end));
            }
        }
    }
    let actions: HashSet<Vec<String>> = new
        .iter()
        .filter(|(s, _, _)| !original.contains(s.as_str()))
        .map(|(s, _, _)| sorted_words(s))
        .collect();

    for (s, start, end) in &old {
        if revised.contains(s.as_str()) {
            continue;
        }
        if let Some(caps) = search("state", s) {
            let subject = caps
                .get(1)
                .expect("state: группа 1 обязательна")
                .as_str()
                .to_string();
            let property = caps
                .get(2)
                .expect("state: группа 2 обязательна")
                .as_str()
                .to_string();
            if let Some((t_start, t_end)) = transitions.remove(&(subject, property)) {
                push_change(
                    &mut changes,
                    texts,
                    &offsets,
                    "изменение состояния",
                    1,
                    t_start,
                    t_end,
                );
            }
        }
        if let Some(caps) = search("right", s) {
            let verb = caps.get(1).expect("right: группа 1 обязательна").as_str();
            let rest = caps.get(2).expect("right: группа 2 обязательна").as_str();
            if let Some(&(_, forms)) = CONTEXT_COMMANDS.iter().find(|&&(v, _)| v == verb) {
                let matched = forms.iter().any(|form| {
                    let mut candidate: Vec<String> =
                        rest.split_whitespace().map(str::to_string).collect();
                    candidate.push((*form).to_string());
                    candidate.sort();
                    actions.contains(&candidate)
                });
                if matched {
                    push_change(
                        &mut changes,
                        texts,
                        &offsets,
                        "право выбора",
                        0,
                        *start,
                        *end,
                    );
                }
            }
        }
        if !trend && search("frequency", s).is_some() {
            let removed = remove_first("frequency", s);
            let rest: Vec<String> = removed.split_whitespace().map(str::to_string).collect();
            if rest.len() >= 2 {
                let mut sorted_rest = rest.clone();
                sorted_rest.sort();
                if actions.contains(&sorted_rest) {
                    push_change(&mut changes, texts, &offsets, "частота", 0, *start, *end);
                }
            }
        }
    }

    (changes, equivalent)
}
