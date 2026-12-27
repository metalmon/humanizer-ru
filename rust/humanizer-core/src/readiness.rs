//! Готовность текста к отправке: незаполненные поля, служебные реплики
//! черновика, редакторские пометки.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/editorial.py:readiness()`
//! — и ТОЛЬКО её: таблица `READINESS`, `LABELS`, `ACTIONS`, `_LINK_DEFINITION`
//! и `_after_operator`. `REVIEW_RULES`/`review_spans`/`describe_review` и весь
//! `context_review.py` вне области этой задачи (task-7-brief.md) — они
//! обслуживают Chrome-редактор, которого нет в v1, и `readiness()` их не
//! использует. Второй эталон — `docs/scan.js:586-600` (та же функция, портированная
//! в JS); оба источника сверены при портировании.
//!
//! Сами паттерны `READINESS`/`READINESS_LABELS`/`READINESS_ACTIONS` и
//! `READINESS_LINK_DEFINITION` не написаны здесь руками — все четыре
//! приходят из [`crate::lang::ru::rules`], куда их печатает
//! `scripts/export_web_rules.py --rust` (задача 2; `READINESS_LINK_DEFINITION`
//! добавлен ревью задачи 7, Important 4 — раньше это была ручная копия
//! регекса, теперь источник один — `editorial._LINK_DEFINITION.pattern`).
//! Здесь живёт только компиляция регексов, поиск совпадений, фильтр
//! ссылочных определений и пересчёт позиций в байты `text`.
//!
//! `_after_operator` портирован руками — это чистая логика, не калиброванное
//! значение.
//!
//! # Байтовые позиции
//!
//! `editorial.py:readiness()` матчит `READINESS`-паттерны на `masked =
//! mask_foreign(text)`, но кладёт в каждый хит `text[start:end]` — срез уже
//! ОРИГИНАЛЬНОГО текста — потому что `mask_foreign` сохраняет число символов
//! (см. doc-комментарий [`crate::markdown::mask_foreign`]): позиция символа
//! в `masked` всегда равна позиции того же символа в `text`. В Python это
//! само собой разумеется (обе строки индексируются кодовыми точками). В
//! Rust — нет: `fancy_regex` даёт БАЙТОВЫЕ офсеты СВОЕЙ строки (`masked`), а
//! `masked` и `text` совпадают по числу символов, но не по байтам (`·` — это
//! 2 байта в UTF-8, произвольный маскируемый ASCII-символ — 1 байт).
//! [`char_byte_offsets`] строит для каждой из двух строк таблицу «символ ->
//! байтовый офсет», и байтовая позиция совпадения в `masked` переводится в
//! байтовую позицию в `text` через общий кодоточечный индекс. Итоговые
//! [`ReadinessHit::span`] — байтовые диапазоны ОРИГИНАЛЬНОГО `text`, как и
//! требует интерфейс задачи; [`ReadinessHit::char_start`] — тот же старт в
//! кодовых точках, нужен только для человекочитаемого [`lines`] (Python
//! печатает в `readiness_lines` именно кодоточечную позицию — см. ревью,
//! Important 3).
//!
//! `_after_operator`, наоборот, работает целиком в координатах `masked` (как
//! и Python-эталон: `_after_operator(masked, m.start())`) — перевод в байты
//! `text` ему не нужен, это внутренняя проверка.
//!
//! # Предел возвратов и усечение
//!
//! Регексы собраны через `RegexBuilder` с тем же объявленным пределом
//! `crate::markers::MAX_BACKTRACKS`, что и `markers.rs` (review, Important
//! 2) — один стабильный порог на весь крейт, а не библиотечное умолчание,
//! которое может уехать с версией `fancy-regex` незаметно. При упоре в
//! предел поиск по ЭТОМУ паттерну останавливается на уже найденном (как
//! `markers.rs::find_all`), а [`ReadinessScan::truncated`] поднимается в
//! `true` — честный сигнал наружу вместо тихого недосчёта (review, Critical
//! 1): цена молчаливого `break` здесь выше, чем у маркеров — это
//! незамеченный `[Ваше имя]` или не вычищенная реплика «Хотите, я сделаю
//! короче?» в письме, которое реально уходит адресату.

use std::collections::HashSet;
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::lang::ru::rules::{
    READINESS, READINESS_ACTIONS, READINESS_LABELS, READINESS_LINK_DEFINITION,
};
use crate::markdown::mask_foreign;
use crate::markers::{Span, MAX_BACKTRACKS};

/// Одно место, не готовое к отправке (`editorial.py:readiness`, один
/// элемент возвращаемого списка словарей). `text`/`span` — срез и байтовый
/// диапазон ОРИГИНАЛЬНОГО текста хоста, не `masked`. `char_start` — тот же
/// старт в кодовых точках (для [`lines`], см. doc-комментарий модуля).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessHit {
    pub kind: String,
    pub span: Span,
    pub text: String,
    pub char_start: usize,
}

/// Результат одного прогона `readiness()`. `truncated` — честный сигнал
/// наружу: хотя бы один паттерн (включая `READINESS_LINK_DEFINITION`) упёрся
/// в [`MAX_BACKTRACKS`] и не досмотрел `masked` до конца — см.
/// doc-комментарий модуля. У Python `re` такого предела нет, поэтому хост
/// обязан трактовать `true` как «список хитов неполон», а не как находку
/// наравне с остальными.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessScan {
    pub hits: Vec<ReadinessHit>,
    pub truncated: bool,
}

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2, включая
    // READINESS_LINK_DEFINITION — задача 7 review) — ошибка компиляции
    // означает баг в генераторе, а не во входных данных хоста, поэтому
    // паника на старте процесса уместна (см. markers.rs). Предел возвратов
    // объявлен явно тем же числом, что и markers.rs — не умолчанием
    // зависимости (см. doc-комментарий модуля).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн READINESS не скомпилировался: {pattern:?}: {e}"))
}

struct CompiledReadiness {
    kind: &'static str,
    regex: Regex,
}

static READINESS_REGEXES: LazyLock<Vec<CompiledReadiness>> = LazyLock::new(|| {
    READINESS
        .iter()
        .map(|&(kind, pattern)| CompiledReadiness {
            kind,
            regex: compile(pattern),
        })
        .collect()
});

/// `editorial.py:_LINK_DEFINITION` — ссылочное определение markdown-ссылки
/// (`[Телефон]: +7-999-000-00-00`): поле, которое выглядит как
/// незаполненное, на самом деле уже заполнено ниже по тексту. Регистрозависим
/// (Python компилирует только с `re.M`, без `re.IGNORECASE`) — единственный
/// паттерн этого модуля без `i`; сам текст паттерна приходит из
/// `rules::READINESS_LINK_DEFINITION`, не переписан здесь руками (review,
/// Important 4).
static LINK_DEFINITION: LazyLock<Regex> = LazyLock::new(|| compile(READINESS_LINK_DEFINITION));

/// `editorial.py:_reference_label` — метка поля, приведённая к сравнимому
/// виду: нижний регистр, пробельные последовательности схлопнуты в один
/// пробел (`" ".join(label.lower().split())`).
fn reference_label(label: &str) -> String {
    label
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `editorial.py:_after_operator` — «Итого = [n] дней» это арифметика, не
/// поле для заполнения; «Срок [n] дней» — поле. Работает в байтовых
/// координатах `masked` (той же строки, что получает Python-эталон), не
/// `text` — см. doc-комментарий модуля.
fn after_operator(masked: &str, start: usize) -> bool {
    let mut pos = start;
    while let Some(c) = masked[..pos].chars().next_back() {
        if c == '\r' || c == '\n' {
            break;
        }
        if c == '(' || c.is_whitespace() {
            pos -= c.len_utf8();
        } else {
            break;
        }
    }
    if pos == 0 {
        return false;
    }
    let prev = masked[..pos]
        .chars()
        .next_back()
        .expect("pos > 0 после проверки выше");
    if !"=+*\u{d7}\u{f7}/\u{2212}-".contains(prev) {
        return false;
    }
    // Знак с отступом в начале строки может открывать пункт списка.
    if pos < start && !masked[pos..].starts_with('(') && "*+-".contains(prev) {
        pos -= prev.len_utf8();
        while let Some(c) = masked[..pos].chars().next_back() {
            if c == ' ' || c == '\t' {
                pos -= c.len_utf8();
            } else {
                break;
            }
        }
        if pos == 0 {
            return false;
        }
        let before = masked[..pos].chars().next_back();
        return before.is_some_and(|c| c != '\r' && c != '\n');
    }
    true
}

/// Байтовые смещения начала каждого символа `s` плюс завершающий сентинел
/// `s.len()` — длина n+1, n — число символов (тот же приём, что `byte_of` в
/// `segment.rs`, но используется в обратную сторону: там код идёт от
/// кодоточечного индекса к байтам, здесь — от байта (офсет fancy-regex) к
/// кодоточечному индексу через двоичный поиск, и дальше к байту ДРУГОЙ
/// строки с тем же числом символов).
fn char_byte_offsets(s: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    offsets.push(s.len());
    offsets
}

/// Находит все места текста, не готовые к отправке (`editorial.py:readiness`).
/// Порядок выдачи — по возрастанию байтовой позиции в `text` (в Python — по
/// возрастанию кодоточечной позиции; переводом кодоточка -> байт монотонен,
/// так что порядок совпадает). См. doc-комментарий модуля про `truncated`.
pub fn readiness(text: &str) -> ReadinessScan {
    let masked = mask_foreign(text);
    let masked_offsets = char_byte_offsets(&masked);
    let text_offsets = char_byte_offsets(text);
    // Совпадение regex всегда приходится на границу символа masked (сам
    // regex работает посимвольно над валидным UTF-8), поэтому двоичный
    // поиск точного байтового офсета в отсортированной таблице обязан
    // найтись — это не внешний вход, а внутренняя гарантия fancy-regex.
    // Возвращает (байтовый офсет в text, кодоточечный индекс) — второе
    // нужно только для ReadinessHit::char_start.
    let to_text = |masked_byte: usize| -> (usize, usize) {
        let idx = masked_offsets
            .binary_search(&masked_byte)
            .expect("офсет совпадения всегда на границе символа masked");
        (text_offsets[idx], idx)
    };

    let mut truncated = false;

    let mut references: HashSet<String> = HashSet::new();
    for found in LINK_DEFINITION.captures_iter(&masked) {
        match found {
            Ok(caps) => {
                if let Some(label) = caps.get(1) {
                    references.insert(reference_label(label.as_str()));
                }
            }
            // Упор в предел возвратов: дальше по masked этот паттерн не
            // досмотрен, значит набор references может быть неполон —
            // честно поднимаем флаг и останавливаемся, а не теряем сигнал
            // молча (review, Critical 1).
            Err(_) => {
                truncated = true;
                break;
            }
        }
    }

    let mut hits: Vec<ReadinessHit> = Vec::new();
    for item in READINESS_REGEXES.iter() {
        for found in item.regex.find_iter(&masked) {
            let m = match found {
                Ok(m) => m,
                Err(_) => {
                    truncated = true;
                    break;
                }
            };
            if item.kind == "placeholder" {
                let whole = m.as_str();
                // [1..len-1] срезает ровно «[» и «]» — оба ASCII, по байту
                // каждый, граница матча всегда начинается с «[» и кончается
                // на «]» (см. паттерн: `\[(?:...)\]`).
                let inner = &whole[1..whole.len() - 1];
                let label = reference_label(inner);
                if references.contains(&label)
                    || (label == "n" && after_operator(&masked, m.start()))
                {
                    continue;
                }
            }
            let (start, char_start) = to_text(m.start());
            let (end, _) = to_text(m.end());
            hits.push(ReadinessHit {
                kind: item.kind.to_string(),
                span: Span { start, end },
                text: text[start..end].to_string(),
                char_start,
            });
        }
    }
    hits.sort_by_key(|h| h.span.start);
    ReadinessScan { hits, truncated }
}

/// `editorial.py:readiness_lines` — сообщение для хоста по списку хитов.
/// Позиция в скобках печатается в кодовых точках ([`ReadinessHit::char_start`]),
/// как у Python (`editorial.py:86`: `h['start']`), а не в байтах
/// [`ReadinessHit::span`] — review, Important 3.
pub fn lines(hits: &[ReadinessHit]) -> Vec<String> {
    if hits.is_empty() {
        return Vec::new();
    }
    let mut out = vec![format!(
        "Перед отправкой (мест для проверки: {})",
        hits.len()
    )];
    for h in hits {
        let label = READINESS_LABELS
            .iter()
            .find(|&&(kind, _)| kind == h.kind)
            .map_or("", |&(_, label)| label);
        out.push(format!("  {label} [{}]: {}", h.char_start, h.text));
    }
    let mut seen_kinds: Vec<&str> = Vec::new();
    for h in hits {
        if !seen_kinds.contains(&h.kind.as_str()) {
            seen_kinds.push(&h.kind);
        }
    }
    for kind in seen_kinds {
        let action = READINESS_ACTIONS
            .iter()
            .find(|&&(k, _)| k == kind)
            .map_or("", |&(_, action)| action);
        out.push(format!("  {action}"));
    }
    out
}
