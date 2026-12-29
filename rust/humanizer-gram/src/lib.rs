//! Проверка согласования в русском тексте поверх морфологии `humanizer-core`.
//!
//! Соседний крейт сканера `humanizer-ru`: сам он правил не несёт (числовое
//! согласование, падежное и цифра-против-прописи приезжают отдельными
//! задачами), а задаёт только тип находки и вход [`check`]. [`check`]
//! маскирует чужую разметку и код через
//! [`humanizer_core::markdown::mask_foreign`], токенизирует маскированный
//! текст через [`humanizer_core::segment::tokenize_spans`] и прогоняет
//! токены через правила проверки: числовое согласование (задача 3,
//! модуль `numeral`), падежное согласование (задача 4, модуль
//! `agreement`) и цифра-против-прописи (задача 5, модуль `spelled`).
//!
//! Крейт собирается только с фичей ядра `morphology`: без неё граммемы не
//! существуют, а находки согласования строить не из чего.

mod agreement;
mod numeral;
mod prepositions;
mod spelled;

use humanizer_core::markdown::{mask_foreign, MaskedOffsets};
use humanizer_core::segment::tokenize_spans;

/// Вид находки: какую проверку согласования она описывает.
///
/// Варианты соответствуют задачам 3–5 плана: сами проверки появятся позже,
/// перечисление заводится заранее, чтобы тип [`Finding`] был полным уже
/// сейчас.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingKind {
    /// Рассогласование числительного с существительным в числе.
    NumeralAgreement,
    /// Рассогласование падежа между связанными словами.
    CaseAgreement,
    /// Цифра в тексте расходится со значением, выписанным прописью.
    SpelledNumberMismatch,
    /// Форма слова, выписанного прописью, не согласована с контекстом.
    SpelledFormMismatch,
}

/// Находка проверки согласования.
///
/// `start`/`end` — байтовые смещения в текст хоста (сквозной контракт
/// проекта: тот же текст, что был передан в [`check`]), не смещения в
/// промежуточных масках или токенах. `parse_rank` — номер разбора слова в
/// [`humanizer_core::morphology::parses_grammemes`], на который опирается
/// находка, если он есть.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Какую проверку описывает находка.
    pub kind: FindingKind,
    /// Байтовое смещение начала находки в текст хоста.
    pub start: usize,
    /// Байтовое смещение конца находки в текст хоста (исключая).
    pub end: usize,
    /// Номер разбора слова, на который опирается находка, если применимо.
    pub parse_rank: Option<usize>,
}

/// Проверяет согласование в тексте и возвращает находки.
///
/// Маскирует чужую разметку и код (цитаты, инлайн-код — см.
/// [`mask_foreign`]), токенизирует результат и прогоняет токены через
/// правила проверки — они все работают в координатах `masked`, не
/// `text` (`mask_foreign` сохраняет число символов, но не байтов).
/// Перед возвратом каждая находка переводится обратно в байтовые
/// смещения `text` через [`MaskedOffsets`] — тем же механизмом, которым
/// `humanizer-core` переводит спаны банов и маркеров
/// ([`humanizer_core::markers`]). Находка, чьё смещение не лежит на
/// границе символа `masked` (не должно случаться при корректных
/// правилах, но не паникуем на этом — хост собирается с
/// `panic = "abort"`), тихо отбрасывается, а не подсвечивает чужой
/// фрагмент.
pub fn check(text: &str) -> Vec<Finding> {
    let masked = mask_foreign(text);
    let tokens = tokenize_spans(&masked);
    let mut findings = numeral::check_numerals(&masked, &tokens);
    findings.extend(agreement::check_agreement(&masked, &tokens));
    findings.extend(spelled::check_spelled(&masked, &tokens));
    let offsets = MaskedOffsets::new(text, &masked);
    findings
        .into_iter()
        .filter_map(|f| {
            let start = offsets.to_text_checked(f.start)?.0;
            let end = offsets.to_text_checked(f.end)?.0;
            Some(Finding { start, end, ..f })
        })
        .collect()
}
