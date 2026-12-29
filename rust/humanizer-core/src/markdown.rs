//! Границы чужого текста в Markdown: код, цитаты, короткие «ёлочки».
//!
//! Порт «правило в правило» из `skills/humanizer-ru/scripts/humanizer_metrics/markdown.py`.
//! Сканер измеряет слова автора. Листинг кода, markdown-цитата через «>» и
//! короткая цитата в ёлочках — это чужие слова, их баны и маркеры не в счёт.
//! Один построчный разбор состояния по правилам CommonMark, а не регулярка по
//! одному примеру: соседний вариант той же границы (ограда внутри строки кода,
//! закрытие оградой длиннее открывающей, продолжение цитаты без «>») иначе
//! остаётся дырой. Таблица вариантов — `scripts/test_markers.py`.
//!
//! Разбор целиком ручной, без регулярок: у всех границ (ограда, цитата,
//! заголовок/список/горизонтальная линия, инлайн-код) простая анкерная
//! структура без обратных ссылок и просмотра вперёд, а инлайн-коду для
//! парности прогонов обратных кавычек backreference и не нужен — линейная
//! раскладка на прогоны находит ту же пару за один проход. Это не стиль ради
//! стиля: `fancy-regex` на предыдущей версии модуля падал (`Result::unwrap()`
//! на `Err`) на вражеском и просто неудачном вводе — например, строке из
//! нескольких тысяч обратных кавычек, где бэктрекинг-движку не хватало лимита
//! возвратов. У Python `re` такого лимита нет, и он эти совпадения находит;
//! хост этот крейт встраивает и вход не нормализует, так что процесс хоста
//! ронять нельзя. Линейный разбор площадку для паники убирает целиком, а не
//! прячет её в `Result`.
//!
//! Две проекции одного текста:
//! - lexical (`mask_foreign`): чужое заменено заглушкой [`GAP`] посимвольно,
//!   переводы строк на месте. Номера строк и смещения в символах совпадают с
//!   исходником (в байтах — нет, `GAP` занимает 2 байта в UTF-8), фразовые
//!   регексы хоста не склеивают слова через заглушку (она не буква).
//! - prose (`strip_foreign`): чужое вырезано целиком. Для ритма, морфологии и
//!   структуры: заглушки ломали бы длину предложений и подсчёт абзацев.
//!
//! Правила:
//! - Ограда кода: 3+ обратных кавычек или тильд с отступом до 3 пробелов в
//!   начале строки. Закрывает ограда того же символа не короче открывающей.
//!   Кавычки внутри строки кода оградой не являются. Незакрытая ограда не
//!   маскируется вовсе: для сканера ложное срабатывание дешевле спрятанного
//!   абзаца.
//! - Цитата: строка с «>» в начале (отступ до 3 пробелов). Ленивое
//!   продолжение: следующие непустые строки без «>» остаются цитатой, пока не
//!   встретится пустая строка, заголовок, пункт списка или ограда.
//! - Инлайн-код: серия обратных кавычек закрывается серией той же длины в
//!   пределах строки.
//! - Короткая цитата в ёлочках (до [`QUOTE_MAX_WORDS`] слов) заглушается
//!   только в lexical: так цитируют слово или оборот. Длинная остаётся под
//!   сканером, это прямая речь или пересказ, её маркеры на совести автора. В
//!   prose ёлочки не трогаем, они внутри предложений автора.

use std::collections::HashSet;

/// Заглушка чужого текста в lexical-проекции.
pub const GAP: char = '·';
/// Порог длины цитаты в ёлочках в словах: до него цитата считается короткой.
pub const QUOTE_MAX_WORDS: usize = 12;

/// Каждый небуквенный символ строки (кроме перевода строки) заменяется на [`GAP`].
fn blank(s: &str) -> String {
    s.chars().map(|c| if c == '\n' { c } else { GAP }).collect()
}

/// Заменяет в `text` список непересекающихся байтовых диапазонов `spans`
/// (отсортированных по возрастанию, без пересечений) на `f(совпадение)`.
fn apply_spans(text: &str, spans: &[(usize, usize)], f: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for &(start, end) in spans {
        out.push_str(&text[last..start]);
        out.push_str(&f(&text[start..end]));
        last = end;
    }
    out.push_str(&text[last..]);
    out
}

/// Срезает до 3 ведущих пробелов (именно пробел, не любой `\s`, как в
/// ` {0,3}` оригинала) и возвращает остаток строки.
fn skip_up_to_3_spaces(line: &str) -> &str {
    let mut rest = line;
    for _ in 0..3 {
        match rest.strip_prefix(' ') {
            Some(r) => rest = r,
            None => break,
        }
    }
    rest
}

/// Если после отступа идёт 3+ одинаковых `` ` `` или `~`, возвращает символ
/// ограды, длину прогона и остаток строки после него (инфо-строка/хвост).
fn fence_run(line: &str) -> Option<(char, usize, &str)> {
    let rest = skip_up_to_3_spaces(line);
    let ch = rest.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let run = rest.chars().take_while(|&c| c == ch).count();
    if run < 3 {
        return None;
    }
    Some((ch, run, &rest[run..]))
}

/// Открывающая ограда: хвост строки (инфо-строка) не ограничен.
fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    fence_run(line)
}

/// Закрывающая ограда: после прогона — только пробельные символы до конца строки.
fn fence_close(line: &str) -> Option<(char, usize)> {
    let (ch, run, after) = fence_run(line)?;
    if after.chars().all(|c| c.is_whitespace()) {
        Some((ch, run))
    } else {
        None
    }
}

fn is_quote_line(line: &str) -> bool {
    skip_up_to_3_spaces(line).starts_with('>')
}

/// Строки, которые прерывают ленивое продолжение цитаты (CommonMark 5.1):
/// заголовок, пункт списка, горизонтальная линия, ограда.
fn is_block_start(line: &str) -> bool {
    let rest = skip_up_to_3_spaces(line);

    // Заголовок: 1-6 '#' и пробельный символ сразу после (не любая `#`-строка:
    // \d{1,6} внутри сплошного прогона '#' не бывает длиннее 6, иначе regex-
    // эквивалент не находит пробел на границе и не матчится — проверяем то же).
    let hashes = rest.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && rest.chars().nth(hashes).is_some_and(|c| c.is_whitespace()) {
        return true;
    }

    // Пункт маркированного списка: - * + и пробельный символ.
    let mut chars = rest.chars();
    if let Some(first) = chars.next() {
        if matches!(first, '-' | '*' | '+') && chars.next().is_some_and(|c| c.is_whitespace()) {
            return true;
        }
    }

    // Пункт нумерованного списка: 1-9 цифр, затем . или ), затем пробельный символ.
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let mut tail = rest.chars().skip(digits);
        if let Some(marker) = tail.next() {
            if (marker == '.' || marker == ')') && tail.next().is_some_and(|c| c.is_whitespace()) {
                return true;
            }
        }
    }

    // Горизонтальная линия: 3+ одинаковых -, * или _, дальше только пробелы до конца.
    if let Some(first) = rest.chars().next() {
        if matches!(first, '-' | '*' | '_') {
            let run = rest.chars().take_while(|&c| c == first).count();
            if run >= 3 && rest.chars().skip(run).all(|c| c.is_whitespace()) {
                return true;
            }
        }
    }

    // Ограда кода: 3+ подряд ` или ~, без требований к хвосту строки.
    if let Some(first) = rest.chars().next() {
        if (first == '`' || first == '~') && rest.chars().take_while(|&c| c == first).count() >= 3 {
            return true;
        }
    }

    false
}

/// Пары (первая, последняя) строк закрытых блоков кода, включая ограды.
fn fence_ranges(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((ch, need, info)) = fence_open(lines[i]) else {
            i += 1;
            continue;
        };
        // Инфо-строка ограды из кавычек не может содержать кавычки (CommonMark).
        if ch == '`' && info.contains('`') {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut close_at = None;
        while j < lines.len() {
            if let Some((cch, clen)) = fence_close(lines[j]) {
                if cch == ch && clen >= need {
                    close_at = Some(j);
                    break;
                }
            }
            j += 1;
        }
        match close_at {
            None => i += 1, // незакрытая ограда: обычная строка
            Some(j) => {
                ranges.push((i, j));
                i = j + 1;
            }
        }
    }
    ranges
}

fn quote_lines(lines: &[&str], in_code: &HashSet<usize>) -> HashSet<usize> {
    let mut quoted = HashSet::new();
    let mut inside = false;
    for (i, line) in lines.iter().enumerate() {
        if in_code.contains(&i) {
            inside = false;
            continue;
        }
        if is_quote_line(line) {
            inside = true;
            quoted.insert(i);
        } else if inside && !line.trim().is_empty() && !is_block_start(line) {
            quoted.insert(i); // ленивое продолжение абзаца цитаты
        } else {
            inside = false;
        }
    }
    quoted
}

fn classify(text: &str) -> (Vec<&str>, HashSet<usize>, HashSet<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut in_code = HashSet::new();
    for (a, b) in fence_ranges(&lines) {
        in_code.extend(a..=b);
    }
    let quoted = quote_lines(&lines, &in_code);
    (lines, in_code, quoted)
}

/// Байтовые диапазоны совпадений инлайн-кода в строке без `\n`.
///
/// Эквивалент regex `(`+)(?!`)([^`\n]+?)\1(?!`)`, но без backreference:
/// раскладываем строку на прогоны обратных кавычек `R_1, R_2, …` (между
/// соседними прогонами всегда есть хотя бы один небэктик-символ — иначе это
/// был бы один прогон). Жадный `(`+)` с последующим `(?!`)` всегда захватывает
/// ПОЛНЫЙ прогон (частичный захват внутри прогона никогда не проходит
/// негативный lookahead — следующий символ там снова обратная кавычка), а
/// ленивый `[^`\n]+?` между открывающим и закрывающим прогоном не может
/// перейти в прогон кавычек, значит неизбежно доедает текст до следующего
/// прогона целиком. Остаётся сравнить его длину с длиной следующего прогона:
/// - если следующий прогон не длиннее текущего, совпадение есть: открывающей
///   считается ХВОСТ текущего прогона той же длины, что и следующий (это и
///   есть эффект отступления regex-движка на одну позицию при неудаче на
///   полной длине), текущий прогон частично может остаться непотреблённым
///   литералом перед совпадением; затем оба прогона потреблены целиком;
/// - если следующий прогон длиннее, совпадения с текущим нет вовсе, он
///   целиком остаётся литералом, и следующий прогон становится новым
///   кандидатом открывающего.
fn inline_code_spans(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            runs.push((start, i - start));
        } else {
            i += 1;
        }
    }

    let mut spans = Vec::new();
    let mut idx = 0;
    while idx + 1 < runs.len() {
        let (start_cur, len_cur) = runs[idx];
        let (start_next, len_next) = runs[idx + 1];
        if len_next <= len_cur {
            let open_start = start_cur + (len_cur - len_next);
            let close_end = start_next + len_next;
            spans.push((open_start, close_end));
            idx += 2; // оба прогона потреблены
        } else {
            idx += 1; // текущий прогон остаётся литералом целиком
        }
    }
    spans
}

fn mask_inline_code(line: &str) -> String {
    apply_spans(line, &inline_code_spans(line), blank)
}

fn strip_inline_code(line: &str) -> String {
    apply_spans(line, &inline_code_spans(line), |_| String::new())
}

/// Байтовые диапазоны совпадений `«[^«»]*»` в произвольном тексте (может
/// содержать `\n` — вызывается на уже склеенном multi-line тексте). Поиск
/// следующей открывающей «: если до ближайшей следующей « или » встретилась
/// именно », это совпадение, скан продолжается после неё; если встретилась
/// другая « (или текст кончился раньше »), эта « совпадения не даёт и сама
/// остаётся литералом — скан просто продолжает со следующего символа, что
/// при следующей итерации само найдёт ту вторую « как нового кандидата.
fn quote_mark_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut from = 0usize;
    while let Some(open_rel) = text[from..].find('«') {
        let open = from + open_rel;
        let after_open = open + '«'.len_utf8();
        let tail = &text[after_open..];
        match tail.char_indices().find(|&(_, c)| c == '«' || c == '»') {
            Some((rel, '»')) => {
                let close = after_open + rel + '»'.len_utf8();
                spans.push((open, close));
                from = close;
            }
            _ => from = after_open,
        }
    }
    spans
}

/// Короткая цитата в ёлочках заглушается целиком, длинная остаётся как есть.
fn blank_short_quote(m: &str) -> String {
    let inner = {
        let mut chars = m.chars();
        chars.next();
        chars.next_back();
        chars.as_str()
    };
    if inner.split_whitespace().count() <= QUOTE_MAX_WORDS {
        blank(m)
    } else {
        m.to_string()
    }
}

fn mask_short_quotes(text: &str) -> String {
    apply_spans(text, &quote_mark_spans(text), blank_short_quote)
}

/// lexical: код, цитаты и короткие ёлочки заглушены, смещения сохранены.
pub fn mask_foreign(text: &str) -> String {
    let (lines, in_code, quoted) = classify(text);
    let out: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if in_code.contains(&i) || quoted.contains(&i) {
                blank(line)
            } else {
                mask_inline_code(line)
            }
        })
        .collect();
    mask_short_quotes(&out.join("\n"))
}

/// Перевод байтового смещения в `mask_foreign(text)` в байтовое смещение
/// ТОГО ЖЕ символа в исходном `text`.
///
/// Зачем это нужно вообще. `mask_foreign` сохраняет число СИМВОЛОВ, но не
/// число байтов: [`GAP`] занимает в UTF-8 два байта, а заглушаемый им символ
/// мог занимать один. В Python это незаметно — обе строки индексируются
/// кодовыми точками, и позиция в `masked` равна позиции в `text`. В Rust
/// `fancy_regex` отдаёт БАЙТОВЫЕ офсеты своей строки (`masked`), и отдать их
/// хосту как смещения `text` значит подсветить не тот фрагмент (или упасть на
/// середине символа).
///
/// Общий помощник, а не копия в каждом модуле: механизм построен задачей 7
/// для `readiness.rs`, и ревью задачи 9 потребовало им же переводить спаны
/// банов и маркеров, а не заводить третью реализацию. Живёт здесь, потому что
/// инвариант «число символов сохраняется» — свойство `mask_foreign`, то есть
/// этого модуля.
///
/// `pub`, не `pub(crate)`: задача 3 слоя `humanizer-gram` строит `Finding` из
/// смещений токенов над `mask_foreign(text)` — тот же класс задачи, что уже
/// решали `lib.rs`/`readiness.rs`/`review.rs` внутри этого крейта, и заводить
/// четвёртую копию перевода в соседнем крейте незачем. `to_text` при этом
/// остаётся внутренним ([`Self::to_text_checked`] — публичная,
/// непаникующая версия для чужого крейта, где контракт «офсет лежит на
/// границе символа» не гарантирован построением).
pub struct MaskedOffsets {
    masked: Vec<usize>,
    text: Vec<usize>,
}

/// Байтовые смещения начала каждого символа `s` плюс завершающий сентинел
/// `s.len()`: длина n+1, где n — число символов. Сентинел нужен, чтобы конец
/// совпадения, пришедшийся на конец строки, тоже переводился.
///
/// `pub(crate)`, не приватная: `review.rs` (задача 4) считает длину левого/
/// правого окна вокруг совпадения в СИМВОЛАХ (как Python-срез `body[a:b]`),
/// а `fancy_regex` отдаёт байтовые офсеты — нужна та же таблица байт↔символ,
/// что строит [`MaskedOffsets`], но без перевода в координаты хоста (окно
/// остаётся внутри одного и того же `masked`-текста). Вторая реализация той
/// же таблицы была бы копией этой функции.
pub(crate) fn char_byte_offsets(s: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    offsets.push(s.len());
    offsets
}

impl MaskedOffsets {
    /// `masked` обязан быть результатом [`mask_foreign`] от `text` — на этом
    /// держится равенство числа символов.
    pub fn new(text: &str, masked: &str) -> MaskedOffsets {
        debug_assert_eq!(
            text.chars().count(),
            masked.chars().count(),
            "mask_foreign обязана сохранять число символов"
        );
        MaskedOffsets {
            masked: char_byte_offsets(masked),
            text: char_byte_offsets(text),
        }
    }

    /// (байтовое смещение в `text`, кодоточечный индекс) по байтовому
    /// смещению в `masked`.
    ///
    /// Совпадение regex всегда приходится на границу символа `masked` (сам
    /// regex работает посимвольно над валидным UTF-8), поэтому двоичный
    /// поиск точного офсета в отсортированной таблице обязан найтись — это
    /// не внешний вход, а внутренняя гарантия `fancy-regex`. `pub(crate)`,
    /// не публичная: паникует на офсете не с границы символа, а это
    /// гарантируется только вызовами внутри крейта (regex поверх `masked`).
    /// Чужому крейту отдаём [`Self::to_text_checked`].
    pub(crate) fn to_text(&self, masked_byte: usize) -> (usize, usize) {
        let idx = self
            .masked
            .binary_search(&masked_byte)
            .expect("офсет совпадения всегда на границе символа masked");
        (self.text[idx], idx)
    }

    /// Та же проекция, что внутренний `to_text`, но без паники на офсете не
    /// с границы символа — `None` вместо `.expect(...)`.
    ///
    /// Публична ради `humanizer-gram` (соседний крейт): токены там приходят
    /// не из самого́ `fancy-regex`-совпадения над `masked`, а из
    /// `tokenize_spans`, и чужой код собирается с `panic = "abort"` —
    /// `to_text` с его `.expect(...)` отдавать наружу нельзя (это ровно та
    /// ошибка с публичной паникой, которую здесь уже один раз чинили сменой
    /// сигнатуры). `masked_byte` вне границы символа `masked` (в т.ч. за
    /// концом строки) возвращает `None`, а не падает.
    pub fn to_text_checked(&self, masked_byte: usize) -> Option<(usize, usize)> {
        let idx = self.masked.binary_search(&masked_byte).ok()?;
        self.text.get(idx).map(|&byte| (byte, idx))
    }
}

/// prose: код и цитаты вырезаны, инлайн-код удалён, ёлочки на месте.
pub fn strip_foreign(text: &str) -> String {
    let (lines, in_code, quoted) = classify(text);
    let kept: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !in_code.contains(i) && !quoted.contains(i))
        .map(|(_, line)| strip_inline_code(line))
        .collect();
    kept.join("\n")
}
