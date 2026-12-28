//! Спаны правок: разошедшиеся ограничители (отрицание, условие, хедж,
//! причинная связь, …) плюс изменившиеся условия сделки.
//!
//! Порт `skills/humanizer-ru/scripts/humanizer_metrics/editorial.py:101-154`
//! (`REVIEW_RULES`, `review_spans`, `describe_review`). Второй эталон —
//! `docs/facts.js` (`REVIEW_RULES`/`reviewSpans`/`describeReview`); при
//! расхождении выигрывает Python.
//!
//! Сами паттерны (`REVIEW_RULES`) и формулировки контекстных видов
//! (`CONTEXT_MESSAGES`) не написаны здесь руками — обе приходят из
//! [`crate::lang::ru::rules`], куда их печатает генератор (задача 2). Здесь
//! живёт только компиляция регексов, подсчёт и выбор вхождений и перевод
//! позиций в байты исходного текста.
//!
//! # `ReviewSpan` несёт два поля сверх брифа
//!
//! Бриф задачи описывает `ReviewSpan` как `{ kind, text, span }`. Этого
//! достаточно для семи контекстных видов (`CONTEXT_MESSAGES` в `rules.rs`) —
//! `describe_review` для них отдаёт готовую формулировку по `kind`/`text`.
//! Но для остальных десяти видов (`REVIEW_RULES`) `describe_review`
//! формирует сообщение из Python дословно:
//!
//! ```text
//! f"Сверьте фрагмент ({side}) «{text}». Изменился маркер «{kind}» ({before} → {after})."
//! ```
//!
//! — и `side`/`before`/`after` без этих данных не собрать. Находка, а не
//! тихая подстановка: структура из брифа не покрывает собственный же
//! контракт `describe_review`. `side` отдельным полем не заведён — для
//! каждого реально произведённого [`ReviewSpan`] он однозначно следует из
//! `before`/`after` (`review_spans` создаёт запись только когда количества
//! вхождений РАЗЛИЧАЮТСЯ, см. ниже), а для контекстных видов эта ветка
//! `describe_review` не достигается вовсе (`kind` всегда есть в
//! `CONTEXT_MESSAGES`) — поэтому у них `before`/`after` оставлены `0` как
//! незначащие.
//!
//! # Маскированные координаты важны для подавления
//!
//! `context_changes` (задача 3) возвращает `equivalent` — позиции НАЧАЛА
//! совпадений «не» в ЗАГЛУШЕННОМ (`mask_foreign`) тексте «после». Здесь это
//! множество используется ТОЛЬКО для подавления вида «отрицание» на стороне
//! «после», и сравнение идёт С ПОЗИЦИЕЙ СОВПАДЕНИЯ REVIEW_RULES В ТОМ ЖЕ
//! ЗАГЛУШЕННОМ ТЕКСТЕ (`m.start()`, байтовый офсет `fancy_regex` над тем же
//! `masked`-телом, по которому искал и `context_changes`) — ДО перевода в
//! координаты хоста. Перевод в байты текста хоста происходит только при
//! сборке исходящего [`ReviewSpan`]. Если сравнивать уже переведённые
//! позиции, подавление тихо перестаёт работать (две системы координат почти
//! всегда расходятся побайтно даже при совпадающем числе символов — GAP
//! занимает не тот же байтовый размер, что заглушаемый им текст), и ни один
//! тест при этом не падает сам собой — только явная проверка на сдвиг байт
//! (`tests/review.rs::masked_space_suppression_survives_byte_shift`) ловит
//! регресс. `pub(crate)` у `crate::markdown::MaskedOffsets` и
//! `crate::markdown::char_byte_offsets` использован как есть, вторая
//! реализация перевода байт↔символ не заводилась.
//!
//! # Окно вокруг совпадения — в символах, не в байтах
//!
//! Python режет `body[max(0, m.start()-38):m.start()]` и
//! `body[m.end():m.end()+46]` — срезы по КОДОВЫМ ТОЧКАМ. `fancy_regex`
//! отдаёт байтовые офсеты, поэтому окно здесь считается в символах через
//! таблицу байт↔символ `crate::markdown::char_byte_offsets` того же
//! `masked`-тела, а не напрямую в байтах: иначе окно охватило бы вдвое
//! меньше текста на чисто кириллическом вводе (кириллица — 2 байта на
//! символ в UTF-8).
//!
//! # Предел возвратов и флаг усечения
//!
//! Регексы собраны через `RegexBuilder` с тем же пределом
//! `crate::markers::MAX_BACKTRACKS`. В отличие от 13 из 14 паттернов
//! `context_review.rs`, ШЕСТЬ из десяти паттернов `REVIEW_RULES` несут
//! lookaround (`(?!…)`/`(?<!…)` — «отрицание», «ограничение»,
//! «возможность» и все три границы по числу: «верхняя граница», «нижняя
//! граница», «после указанного срока»), поэтому `fancy-regex` не может
//! делегировать их линейному движку `regex`: `.expect()` здесь означал бы
//! ложное утверждение структурной невозможности `Err`, а не проверенный
//! факт (как это сделано для 13 паттернов `context_review.rs`). Сам риск
//! исчерпания при этом низкий: весь lookaround здесь — фиксированной
//! короткой длины, без вложенных квантификаторов (та форма, что даёт
//! экспоненциальный бэктрекинг у `(a+)+`), но не ДОКАЗАННО невозможный, как
//! для `price` в `context_review.rs` (там входная длина ограничена 400
//! кодовыми точками).
//!
//! Поэтому при `Err` поиск по ЭТОМУ паттерну на ЭТОЙ стороне честно
//! останавливается на уже найденном — как `markers::find_all` и
//! `readiness::readiness`, а не как дважды признанный дефектом на этапе 1
//! `let Ok(x) = found else { break }` без единого следа. Третий источник
//! того же сигнала в крейте: [`ReviewScan::truncated`] складывается (`|=`,
//! а не присваивание — усечение на одном правиле или одной стороне не
//! должно затираться следующим чистым) по всем десяти правилам и обеим
//! сторонам, по образцу `markers::MarkerScan`/`readiness::ReadinessScan`;
//! задача 9 сводит все три флага в общую таблицу (`Report::warning`/
//! `unmeasured`). Срабатывание не воспроизведено ни на одном тесте этого
//! модуля — намеренно: все lookaround здесь простые, и подогнанный тест на
//! срабатывание был бы хуже его отсутствия. Полагаться на отсутствие флага
//! как на доказательство нельзя — только на то, что он СУЩЕСТВУЕТ,
//! складывается и доходит до вызывающего.

use std::collections::HashSet;
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::context_review::context_changes;
use crate::lang::ru::rules::{CONTEXT_MESSAGES, REVIEW_RULES};
use crate::markdown::{char_byte_offsets, mask_foreign, MaskedOffsets};
use crate::markers::{Span, MAX_BACKTRACKS};

/// Один спан для подсказки редактору — объединяет находки `REVIEW_RULES`
/// (десять ограничителей: отрицание, условие, хедж, причинная связь, …) и
/// `context_changes` (семь видов из `CONTEXT_MESSAGES`: условия оплаты,
/// статус, …). `before`/`after` — счётчики вхождений вида на каждой
/// стороне для `REVIEW_RULES`-находок (см. doc-комментарий модуля) и
/// признак стороны (`1`/`0` или `0`/`1`) для контекстных видов и
/// «длительности» — РОВНО как в Python (`editorial.py:144-147`,
/// `context_review.py:110-112`, `facts.py:393-397`).
///
/// Из них однозначно следует `side` эталона, поэтому отдельного поля
/// `side` нет: `after > before` ⇔ фрагмент срезан из правки. Вид с
/// равными счётчиками до спана не доходит (`editorial.py:138`), а
/// контекстные виды и «длительность» всегда несут `1/0` либо `0/1`, —
/// значит `before != after` у любого спана, дошедшего до потребителя.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ReviewSpan {
    pub kind: String,
    pub text: String,
    pub span: Span,
    pub before: usize,
    pub after: usize,
}

/// Результат [`review_spans`] — по образцу `markers::MarkerScan`/
/// `readiness::ReadinessScan`: `truncated` сигнализирует, что хотя бы одно
/// правило на хотя бы одной стороне упёрлось в `MAX_BACKTRACKS` и не
/// досмотрело `masked`-тело до конца (см. doc-комментарий модуля,
/// «Предел возвратов и флаг усечения») — тогда количества вхождений
/// `ReviewSpan::before`/`ReviewSpan::after`, а значит и сам набор `spans`,
/// могут быть НЕДОСЧИТАНЫ относительно Python. Названная структура, а не
/// кортеж `(Vec<ReviewSpan>, bool)` — по той же причине, что и у двух
/// предшественников: `.1` на стыке с будущим потребителем (задача 6,
/// `FactsDiff`) — источник молчаливо забытых флагов.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ReviewScan {
    pub spans: Vec<ReviewSpan>,
    pub truncated: bool,
}

fn compile(pattern: &str) -> Regex {
    // Паттерны приходят из сгенерированного rules.rs (задача 2) — ошибка
    // компиляции здесь баг в генераторе, а не во входных данных хоста,
    // поэтому паника на старте процесса уместна (см. markers.rs/
    // context_review.rs).
    fancy_regex::RegexBuilder::new(pattern)
        .backtrack_limit(MAX_BACKTRACKS)
        .build()
        .unwrap_or_else(|e| panic!("паттерн REVIEW_RULES не скомпилировался: {pattern:?}: {e}"))
}

struct CompiledRule {
    kind: &'static str,
    regex: Regex,
}

static RULES: LazyLock<Vec<CompiledRule>> = LazyLock::new(|| {
    REVIEW_RULES
        .iter()
        .map(|&(kind, pattern)| CompiledRule {
            kind,
            regex: compile(pattern),
        })
        .collect()
});

/// Одно вхождение паттерна после расширения окном в 38/46 символов до
/// ближайшей границы предложения — `(start, end, excerpt)`, байтовые
/// смещения внутри `body` (`masked`-тела ОДНОЙ стороны).
type Occurrence = (usize, usize, String);

/// Все непересекающиеся вхождения `regex` в `body`, с окном-расширением до
/// границы предложения (см. doc-комментарий модуля) и, для вида
/// «отрицание» на стороне «после», подавлением позиций из `equivalent`
/// (масочные байтовые координаты — см. doc-комментарий модуля).
///
/// На `Err` (упор в [`MAX_BACKTRACKS`]) поиск по ЭТОМУ паттерну
/// останавливается на уже найденном, и вторым элементом возвращается `true`
/// — честно переданный сигнал (см. [`ReviewScan::truncated`] и
/// doc-комментарий модуля), а не проглоченная ошибка.
fn occurrences(
    regex: &Regex,
    body: &str,
    table: &[usize],
    suppress: Option<&HashSet<usize>>,
) -> (Vec<Occurrence>, bool) {
    let total_chars = table.len() - 1;
    let byte_to_char = |byte: usize| -> usize {
        table
            .binary_search(&byte)
            .expect("совпадение REVIEW_RULES обязано приходиться на границу символа masked")
    };

    let mut out = Vec::new();
    for found in regex.find_iter(body) {
        let m = match found {
            Ok(m) => m,
            Err(_) => return (out, true),
        };
        if suppress.is_some_and(|set| set.contains(&m.start())) {
            continue;
        }

        let start_char = byte_to_char(m.start());
        let end_char = byte_to_char(m.end());

        // Левое окно: до 38 символов перед совпадением, обрезанное по
        // последней границе предложения (`.`, `!`, `?`, `\n`) и очищенное от
        // ведущих пробелов — как `re.split(r"[.!?\n]", left)[-1].lstrip()`.
        let left_from_char = start_char.saturating_sub(38);
        let left = &body[table[left_from_char]..m.start()];
        let left_tail = left
            .split(['.', '!', '?', '\n'])
            .next_back()
            .unwrap_or("")
            .trim_start();
        let new_start_char = start_char - left_tail.chars().count();

        // Правое окно: до 46 символов после совпадения, обрезанное по
        // первой границе предложения и очищенное от хвостовых пробелов —
        // как `re.split(r"[.!?\n]", right)[0].rstrip()`.
        let right_to_char = (end_char + 46).min(total_chars);
        let right = &body[m.end()..table[right_to_char]];
        let right_head = right
            .split(['.', '!', '?', '\n'])
            .next()
            .unwrap_or("")
            .trim_end();
        let new_end_char = end_char + right_head.chars().count();

        let start = table[new_start_char];
        let end = table[new_end_char];
        out.push((start, end, body[start..end].to_string()));
    }
    (out, false)
}

/// Спаны правок между `before` и `after` — `editorial.review_spans`.
///
/// Склеивает находки `REVIEW_RULES` (сравнение числа вхождений каждого вида
/// на обеих сторонах; при равенстве вид не репортится) и находки
/// `context_changes` (задача 3), в этом же порядке — как Python
/// `changed + contextual`.
///
/// Доккоммент Python: «Prefer unmatched context when the same cue occurs
/// several times» — когда вхождений несколько, выбирается то, которого НЕТ
/// среди вхождений другой стороны (по тексту извлечённого фрагмента), а не
/// первое попавшееся. Тест
/// `tests/review.rs::repeated_cue_prefers_the_unmatched_one` держит именно
/// это: первое по порядку вхождение совпало бы с единственным вхождением
/// другой стороны и прошло бы незамеченным при наивной реализации.
///
/// `ReviewScan::truncated` складывается по всем правилам и обеим сторонам
/// (`|=`, см. doc-комментарий модуля) — усечение на одном правиле не
/// затирается следующим чистым.
pub fn review_spans(before: &str, after: &str) -> ReviewScan {
    let texts = (before, after);
    let masked_before = mask_foreign(before);
    let masked_after = mask_foreign(after);
    let masked = (masked_before.as_str(), masked_after.as_str());
    let (contextual, equivalent) = context_changes(texts, masked);

    let bodies = [masked.0, masked.1];
    let tables = [char_byte_offsets(bodies[0]), char_byte_offsets(bodies[1])];
    let host_offsets = [
        MaskedOffsets::new(texts.0, bodies[0]),
        MaskedOffsets::new(texts.1, bodies[1]),
    ];

    let mut truncated = false;
    let mut changed: Vec<ReviewSpan> = Vec::new();
    for rule in RULES.iter() {
        let mut groups: [Vec<Occurrence>; 2] = [Vec::new(), Vec::new()];
        for (side, group) in groups.iter_mut().enumerate() {
            let suppress = (rule.kind == "отрицание" && side == 1).then_some(&equivalent);
            let (occ, trunc) = occurrences(&rule.regex, bodies[side], &tables[side], suppress);
            truncated |= trunc;
            *group = occ;
        }
        if groups[0].len() == groups[1].len() {
            continue;
        }
        let side = usize::from(groups[1].len() > groups[0].len());
        let other: HashSet<&str> = groups[1 - side]
            .iter()
            .map(|(_, _, excerpt)| excerpt.as_str())
            .collect();
        let (start, end, _) = groups[side]
            .iter()
            .find(|(_, _, excerpt)| !other.contains(excerpt.as_str()))
            .unwrap_or(&groups[side][0]);

        let (host_start, _) = host_offsets[side].to_text(*start);
        let (host_end, _) = host_offsets[side].to_text(*end);
        let side_text = if side == 0 { texts.0 } else { texts.1 };
        changed.push(ReviewSpan {
            kind: rule.kind.to_string(),
            text: side_text[host_start..host_end].to_string(),
            span: Span {
                start: host_start,
                end: host_end,
            },
            before: groups[0].len(),
            after: groups[1].len(),
        });
    }

    // `before`/`after` у контекстных видов — ровно питоновские
    // `1 - side`/`side` (`context_review.py:110-112`), а не нули: поля
    // публичные, и обнулённые они (а) расходились бы с эталоном молча,
    // (б) лишали бы потребителя единственного способа узнать сторону
    // спана (финальный разбор этапа 2, Important 1). Счётчики здесь не
    // «число вхождений», а признак стороны — как и в Python.
    changed.extend(contextual.into_iter().map(|c| ReviewSpan {
        kind: c.kind,
        text: c.text,
        span: c.span,
        before: 1 - c.side,
        after: c.side,
    }));
    ReviewScan {
        spans: changed,
        truncated,
    }
}

/// Подсказка редактору для одного спана — `editorial.describe_review`.
///
/// Контекстные виды (`CONTEXT_MESSAGES` — семь ключей из `context_changes`)
/// отдают готовую формулировку с подставленным `text`. Остальные виды
/// (`REVIEW_RULES`, включая любой неизвестный вызывающему каталогу вид вроде
/// «длительность» — см. doc-комментарий модуля) идут через общую ветку с
/// числом вхождений до/после; её `side` («исходник»/«правка») однозначно
/// следует из того, какая сторона приросла (`after > before`).
pub fn describe_review(item: &ReviewSpan) -> String {
    if let Some(&(_, template)) = CONTEXT_MESSAGES
        .iter()
        .find(|&&(kind, _)| kind == item.kind)
    {
        return template.replace("{text}", &item.text);
    }
    let side = if item.after > item.before {
        "правка"
    } else {
        "исходник"
    };
    format!(
        "Сверьте фрагмент ({side}) «{text}». Изменился маркер «{kind}» ({before} → {after}).",
        side = side,
        text = item.text,
        kind = item.kind,
        before = item.before,
        after = item.after,
    )
}
