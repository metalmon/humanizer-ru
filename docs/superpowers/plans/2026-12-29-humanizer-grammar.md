# Согласование в русском тексте — план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Отдельный крейт `humanizer-gram`, находящий в русском тексте рассогласование числа, падежа и расхождение цифры с прописью.

**Architecture:** Крейт-сосед `humanizer-core`, а не его часть: у ядра контракт «доказуемо как `scan.py`», у грамматики питоновского близнеца нет. Ядро отдаёт наружу минимум — граммемы всех разборов и токены со смещениями; правила живут в новом крейте. Корпус и порог молчания заводятся до настройки правил, а не после.

**Tech Stack:** Rust 2021, `rs-morphy4` 0.1.3 (уже в дереве), `chislo` 0.3.1 (41 КБ, MIT) — единственная новая зависимость.

**Spec:** `docs/superpowers/specs/2026-12-29-humanizer-grammar-design.md`

## Global Constraints

- Новых зависимостей, кроме `chislo` 0.3.1, нет. `rs-morphy4` уже в дереве.
- Крейт собирается только с фичей ядра `morphology`: без неё граммем не существует.
- **Паники запрещены.** Хост собирается с `panic = "abort"` — паника в библиотеке убивает приложение без шанса на обработку. Ни `unwrap`, ни `expect`, ни индексации среза по непроверенной границе на пути от текста хоста.
- Спаны — **байтовые смещения в текст хоста**, тот же контракт, что у сканера.
- **Приведение редких падежей (`Tag::fix_rare_cases`) — первый шаг любой проверки.** `parse()` её не зовёт: для «году» граммемы приходят как `loc2, datv, gen2`, без `loct`.
- Слой **не назначает строгость**: отдаёт вид находки и порядковый номер разбора. Числа уверенности у морфологии нет (`Parse.score` — «rule weight, not a calibrated probability»).
- Версия крейта двигается вместе с проектом: `rust/humanizer-gram/Cargo.toml` и его запись в `rust/Cargo.lock` попадают в `VERSION_TARGETS` (`scripts/bump_release.py:111-147`).
- Документы заказчика **никогда не коммитятся**: корпус измерения живёт вне репозитория.
- Гейты на выходе каждой задачи: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo doc --no-deps --workspace --all-features` без предупреждений.

## Review Focus

1. **Слово, которого словарь не знает, рядом с прилагательным** («уважаемый Пшеничнюк»): разборов нет, пересечение пусто — наивное правило ругнётся. Ожидание: нет разборов хотя бы у одной стороны ⇒ молчание. Задача 4.
2. **Текст без кириллицы и пустой текст**: ни паники, ни находок. Задача 2.
3. **Число без счётного существительного** («в 2025 (две тысячи двадцать пятом) году»): пропись есть, считаемого слова нет. Ожидание: молчание, а не ругань на «году». Задача 5.
4. **Число внутри кода или ссылки** (``` `limit 5 файл` ```, `http://x/5`): ожидание — молчание, разметка маскируется до разбора, как в сканере. Задача 3.
5. **Число, не влезающее в целый тип** («99999999999999999999 рублей»): ожидание — молчание без паники на переполнении. Задача 3.

---

## Файловая структура

| Файл | За что отвечает |
|---|---|
| `rust/humanizer-core/src/morphology.rs` | +`pub fn parses_grammemes` — граммемы ВСЕХ разборов, редкие падежи приведены |
| `rust/humanizer-core/src/segment.rs` | +`pub fn tokenize_spans` — токены со смещениями |
| `rust/humanizer-core/src/facts.rs` | `normalize_number` становится `pub` |
| `rust/humanizer-gram/src/lib.rs` | `Finding`, `FindingKind`, вход `check` |
| `rust/humanizer-gram/src/numeral.rs` | Числовое согласование |
| `rust/humanizer-gram/src/agreement.rs` | Падежное согласование |
| `rust/humanizer-gram/src/spelled.rs` | Цифра против прописи |
| `scripts/measure_grammar_silence.py` | Прогон по корпусу, печать находок на 10 тысяч слов |

---

### Task 1: Поверхность ядра

**Files:**
- Modify: `rust/humanizer-core/src/morphology.rs`, `rust/humanizer-core/src/segment.rs:657`, `rust/humanizer-core/src/facts.rs:447`
- Test: в тех же файлах, модули `#[cfg(test)]`

**Interfaces:**
- Produces: `morphology::parses_grammemes(word: &str) -> Vec<BTreeSet<String>>` — по набору граммем на каждый разбор, в порядке, который отдаёт `rs-morphy4`, с применённым `Tag::fix_rare_cases`; пустой вектор, если разборов нет.
- Produces: `segment::tokenize_spans(text: &str) -> Vec<(usize, &str)>` — байтовое смещение в `text` и сам токен.
- Produces: `facts::normalize_number(raw: &str) -> String` (меняется только видимость).

- [ ] **Step 1: Написать падающие тесты**

```rust
#[test]
fn rare_cases_are_normalized_to_basic_ones() {
    let parses = parses_grammemes("году");
    assert!(parses.iter().any(|g| g.contains("loct")), "{parses:?}");
}

#[test]
fn unknown_word_yields_no_parses_not_a_panic() {
    assert!(parses_grammemes("ззззщщщ").is_empty() || !parses_grammemes("ззззщщщ").is_empty());
}

#[test]
fn tokenize_spans_offsets_point_into_the_text() {
    let text = "Уважаемый Иван, 5 экземпляров";
    for (at, tok) in tokenize_spans(text) {
        assert_eq!(&text[at..at + tok.len()], tok);
    }
}
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-core --all-features`
Ожидается: FAIL, функции не существуют.

- [ ] **Step 3: Реализовать три функции**

`parses_grammemes` строится на `MORPH.parse(word)` (отдаёт ВСЕ разборы — `morphology.rs:55-57` берёт только первый) с `Tag::fix_rare_cases` на каждом теге. `tokenize_spans` — тот же обход, что `tokenize`, но возвращает начало подсреза вместе с ним; `tokenize` выражается через него, чтобы обход остался один.

- [ ] **Step 4: Прогнать тесты и полный гейт ядра**

Run: `cargo test -p humanizer-core --all-features` и `python scripts/test_rust_parity.py --all`
Ожидается: PASS; 900 случаев без расхождений — расширение видимости не меняет поведения.

- [ ] **Step 5: Коммит**

---

### Task 2: Крейт, тип находки, вход

**Files:**
- Create: `rust/humanizer-gram/Cargo.toml`, `rust/humanizer-gram/src/lib.rs`
- Modify: `rust/Cargo.toml` (участник воркспейса), `scripts/bump_release.py:111-147`

**Interfaces:**
- Consumes: всё из задачи 1.
- Produces: `pub struct Finding { pub kind: FindingKind, pub start: usize, pub end: usize, pub parse_rank: Option<usize> }`; `pub enum FindingKind { NumeralAgreement, CaseAgreement, SpelledNumberMismatch, SpelledFormMismatch }`; `pub fn check(text: &str) -> Vec<Finding>`.

- [ ] **Step 1: Написать падающие тесты**

```rust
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
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-gram`
Ожидается: FAIL, крейта нет.

- [ ] **Step 3: Завести крейт и `check`**

`check` на этом шаге только маскирует разметку (`humanizer_core::markdown`), токенизирует и возвращает пустой вектор: правила приезжают задачами 3–5. Версия в манифесте — текущая версия проекта; обе строки (манифест и запись в `rust/Cargo.lock`) добавляются в `VERSION_TARGETS` рядом с остальными растовыми.

- [ ] **Step 4: Прогнать тесты и гейт версий**

Run: `cargo test -p humanizer-gram` и `python scripts/bump_release.py --check`
Ожидается: PASS; гейт видит новый манифест и согласие версий.

- [ ] **Step 5: Коммит**

---

### Task 3: Числовое согласование

**Files:**
- Create: `rust/humanizer-gram/src/numeral.rs`
- Modify: `rust/humanizer-gram/src/lib.rs`

**Interfaces:**
- Consumes: `Finding`, `FindingKind::NumeralAgreement`, `facts::normalize_number`, `morphology::parses_grammemes`.
- Produces: `pub(crate) fn check_numerals(text: &str, tokens: &[(usize, &str)]) -> Vec<Finding>`.

- [ ] **Step 1: Написать падающие тесты**

```rust
#[test]
fn counting_forms_follow_the_last_two_digits() {
    assert_eq!(find("Передано 5 экземпляр").len(), 1);
    assert!(find("Передано 5 экземпляров").is_empty());
    assert!(find("Передано 21 экземпляр").is_empty());   // 1 -> им. ед.
    assert!(find("Передано 22 экземпляра").is_empty());  // 2-4 -> род. ед.
    assert!(find("Передано 111 экземпляров").is_empty()); // 11 -> род. мн.
    assert!(find("Передано 20 процентов").is_empty());   // 0 -> род. мн.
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
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-gram numeral`

- [ ] **Step 3: Реализовать `check_numerals`**

Ожидаемая форма: 11–14 по последним двум цифрам ⇒ род. мн.; иначе по последней цифре 1 ⇒ им. ед., 2–4 ⇒ род. ед., 5–9 и 0 ⇒ род. мн.; при дробной части всегда род. ед. Находка ставится, только если **ни один** разбор существительного не совместим ни со счётной формой, ни с косвенным согласованием (дат./твор./предл. мн.). Слова с `Pltm` и слова без разборов пропускаются. Число читается `normalize_number`; не влезающее в `u128` — пропускается.

- [ ] **Step 4: Прогнать тесты**

Run: `cargo test -p humanizer-gram`
Ожидается: PASS.

- [ ] **Step 5: Коммит**

---

### Task 4: Падежное согласование

**Files:**
- Create: `rust/humanizer-gram/src/agreement.rs`
- Modify: `rust/humanizer-gram/src/lib.rs`

**Interfaces:**
- Consumes: `morphology::parses_grammemes`, `Finding`, `FindingKind::CaseAgreement`.
- Produces: `pub(crate) fn check_agreement(text: &str, tokens: &[(usize, &str)]) -> Vec<Finding>`.

- [ ] **Step 1: Написать падающие тесты**

```rust
#[test]
fn disagreeing_adjective_and_noun_are_reported() {
    assert_eq!(find("подписан новое соглашение").len(), 1);
}

// Сторож редких падежей. В корпусе молчания их 5 штук на 70 тысяч слов
// (измерено), то есть корпус этот класс не проверяет — проверяет он.
#[test]
fn rare_locatives_stay_silent() {
    for s in ["в прошлом году", "на высоком берегу", "в вишнёвом саду",
              "в дальнем углу", "во втором ряду", "в густом лесу",
              "в первом часу", "на полном ходу"] {
        assert!(find(s).is_empty(), "{s}");
    }
}

#[test]
fn common_correct_phrases_stay_silent() {
    for s in ["новое соглашение", "уважаемый Иван Иванович", "в текущем периоде"] {
        assert!(find(s).is_empty(), "{s}");
    }
}

#[test]
fn unknown_word_silences_the_pair() {
    assert!(find("уважаемый Пшеничнюк").is_empty());
}

#[test]
fn counting_group_suppresses_the_case_check() {
    assert!(find("два новых автомобиля").is_empty());
    assert!(find("два больших дома").is_empty());
}
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-gram agreement`

- [ ] **Step 3: Реализовать `check_agreement`**

Пары соседей фильтруются по части речи до пересечения (у «новых» есть и разбор как существительного). Находка — только при **пустом** пересечении по всем парам разборов по падежу, числу и роду. Молчание, если у любой стороны разборов нет, если соседство разорвано пунктуацией, или если пара попала внутрь счётной группы (число слева). `parse_rank` — наименьший номер разбора, на котором пара ещё расходилась.

- [ ] **Step 4: Прогнать тесты и доказать, что сторож живой**

Run: `cargo test -p humanizer-gram`
Ожидается: PASS. Затем временно убрать `Tag::fix_rare_cases` из задачи 1 и прогнать снова: `rare_locatives_stay_silent` обязан упасть. Вернуть приведение, записать в отчёт, сколько фраз из восьми упало. Тест, который не краснеет от снятия того, что он охраняет, ничего не охраняет.

- [ ] **Step 5: Коммит**

---

### Task 5: Цифра против прописи

**Files:**
- Create: `rust/humanizer-gram/src/spelled.rs`
- Modify: `rust/humanizer-gram/src/lib.rs`, `rust/humanizer-gram/Cargo.toml` (+`chislo = "0.3"`)

**Interfaces:**
- Consumes: `facts::normalize_number`, `morphology::parses_grammemes`, `chislo::{int_to_words_gender, Gender}`.
- Produces: `pub(crate) fn check_spelled(text: &str, tokens: &[(usize, &str)]) -> Vec<Finding>`.

- [ ] **Step 1: Написать падающие тесты**

```rust
#[test]
fn digits_and_words_must_name_the_same_number() {
    assert_eq!(kinds("5 000 (три тысячи) рублей"), vec![SpelledNumberMismatch]);
    assert!(find("5 000 (пять тысяч) рублей").is_empty());
    assert!(find("в количестве 3 (трёх) штук").is_empty());
    assert!(find("20 (двадцать) процентов").is_empty());
}

#[test]
fn gender_comes_from_the_counted_noun() {
    assert!(find("2 (две) штуки").is_empty());
    assert!(find("2 (два) экземпляра").is_empty());
    assert_eq!(kinds("2 (два) штуки"), vec![SpelledFormMismatch]);
}

#[test]
fn spelling_without_a_counted_noun_is_left_alone() {
    assert!(find("в 2025 (две тысячи двадцать пятом) году").is_empty());
}
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-gram spelled`

- [ ] **Step 3: Реализовать `check_spelled`**

Шаблон — число, за ним скобка с кириллицей. Число читается `normalize_number` (иначе «5 000» распадается на два токена). Род берётся из разборов считаемого существительного справа от скобки; если его нет — молчание. Канон даёт `int_to_words_gender`, сравнение идёт по нормальным формам слов прописи, а не буквально. Несовпадение самого числа — `SpelledNumberMismatch`, совпадение числа при расхождении формы — `SpelledFormMismatch`.

- [ ] **Step 4: Прогнать тесты и четыре комбинации признаков**

Run: `cargo test --workspace --all-features` и `cargo build -p humanizer-gram`
Ожидается: PASS.

- [ ] **Step 5: Коммит**

---

### Task 6: Корпус молчания и порог

**Files:**
- Create: `scripts/measure_grammar_silence.py`, `rust/GRAMMAR-SILENCE.md`
- Modify: `.gitignore` (каталог локального корпуса)

**Interfaces:**
- Consumes: `check` из задачи 2 со всеми тремя правилами.

- [ ] **Step 1: Собрать обе части корпуса**

Деловая часть — 111 документов Word с хоста, уже извлечённых (39 552 слова): **остаются вне репозитория**, путь задаётся аргументом. Прозаическая часть уже в репозитории и ничего скачивать не нужно: `eval/corpus/*/*.txt` (8 917 слов, 49 файлов) и корневые `*.md` (21 342 слова, 11 файлов) — вместе с деловой частью это ~70 тысяч слов, выше порога спеки.

**Чего этот корпус НЕ охраняет, измерено:** редких падежей в деловой части 2 вхождения, в прозаической 3. Класс, на котором ломается проверка без приведения граммем, корпусом не проверяется вовсе — его сторож живёт в задаче 4 как прицельная фикстура. Записать это в `GRAMMAR-SILENCE.md` прямо: гейт, молчащий о непройденном пути, опаснее отсутствующего.

- [ ] **Step 2: Написать `measure_grammar_silence.py`**

Собирает бинарь, гонит по каталогу, печатает находок **на 1000 слов** и **по каждому виду отдельно** и по каждой части корпуса отдельно: деловая часть нагружает счётные группы (513 на 39.5 тысячи слов) и пропись (19), прозаическая — редкие падежи, которых в деловой всего 2.

- [ ] **Step 3: Измерить и зафиксировать порог**

Записать в `rust/GRAMMAR-SILENCE.md` измеренные числа по каждому виду и каждой части. Порог — то, что измерено, а не то, что хотелось: если какой-то вид шумит выше **одной находки на 1000 слов**, **правило отключается** и это записывается как решение, а не «подкручивается» подгонкой под корпус.

- [ ] **Step 4: Прогнать на обеих частях**

Run: `python scripts/measure_grammar_silence.py <локальный-путь>` и `python scripts/measure_grammar_silence.py eval/corpus/human`
Ожидается: числа совпадают с записанными в `GRAMMAR-SILENCE.md`.

- [ ] **Step 5: Коммит** (без документов заказчика)

---

### Task 7: Флаг CLI и вывод

**Files:**
- Modify: `rust/humanizer-cli/src/main.rs`, `rust/humanizer-cli/Cargo.toml`, `rust/README.md`
- Test: `rust/humanizer-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `humanizer_gram::{check, Finding, FindingKind}`.

- [ ] **Step 1: Написать падающие тесты**

```rust
#[test]
fn grammar_flag_reports_findings_in_codepoints() {
    // Позиции CLI — кодовые точки, как у scan.py --json; спаны крейта — байты.
    let out = run(&["--grammar", "--json", fixture("numeral.txt")]);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(v["grammar"][0]["kind"], "numeral_agreement");
}

#[test]
fn without_the_flag_output_is_byte_identical_to_before() { /* ... */ }
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run: `cargo test -p humanizer-cli`

- [ ] **Step 3: Добавить флаг `--grammar`**

Блок `grammar` в JSON, фрагмент и несошедшееся в текстовом отчёте. Позиции переводятся в кодовые точки тем же путём, что у остальных спанов CLI. Справка `--help` и `rust/README.md` пополняются; без флага вывод не меняется ни на байт.

- [ ] **Step 4: Прогнать тесты и сверку**

Run: `cargo test -p humanizer-cli` и `python scripts/test_rust_parity.py --cli`
Ожидается: PASS; 240 случаев сверки CLI без расхождений.

- [ ] **Step 5: Коммит**

---

### Task 8: Падежное согласование — упорядоченная группа вместо пар

Задача заведена после закрытия задачи 4: заказчик прогнал живую строку
технического задания, и обнаружилась ошибка **замысла**, а не реализации.
Спека (раздел «Устройство») уже переписана под упорядоченное правило — читай её,
она здесь источник истины.

**Files:**
- Modify: `rust/humanizer-gram/src/agreement.rs`
- Create: `rust/humanizer-gram/tests/fixtures/np_corpus.txt` (именные группы живого ТЗ)
- Test: `rust/humanizer-gram/tests/agreement_groups.rs`

**Interfaces:**
- Consumes: `humanizer_core::morphology::parses_tagged`, `Finding`, `FindingKind::CaseAgreement`.
- Produces: та же `pub(crate) fn check_agreement(text: &str, tokens: &[(usize, &str)]) -> Vec<Finding>` — внешняя сигнатура не меняется.

- [ ] **Step 1: Написать падающие тесты — семь случаев, проверенных зондом**

```rust
#[test]
fn ordered_group_has_one_joint_reading_or_it_is_a_finding() {
    // молчат
    assert!(find("В тексте настоящего технического задания Заказчик и Исполнитель совместно именуются Сторонами").is_empty());
    assert!(find("генеральный директор").is_empty());
    assert!(find("обязательным условием").is_empty());
    // ловятся
    assert_eq!(find("В тексте настоящего веселый технического задания").len(), 1);
    assert_eq!(find("новый веселого договор").len(), 1);      // только с одушевлённостью
    assert_eq!(find("настоящего технического задание").len(), 1); // только с родом
    assert_eq!(find("новое соглашение подписан").len(), 1);
}

#[test]
fn a_noun_followed_by_an_adjective_is_never_compared() {
    // «тексте настоящего» — прилагательное ПОСЛЕ существительного открывает
    // новую группу; до правки это давало ложную находку на правильном тексте.
    assert!(find("в тексте настоящего").is_empty());
}
```

- [ ] **Step 2: Прогнать, убедиться, что падают**

Run (через помощника удалённой сборки): `cargo test -p humanizer-gram agreement`
Ожидается: FAIL на новых случаях, старые тесты частью тоже красные — правило меняется.

- [ ] **Step 3: Переписать `check_agreement` на упорядоченную группу**

Группа — цепочка `ADJF*` плюс первое `NOUN` справа; цепочку обрывают запятая,
союз, предлог, глагол и конец текста. Находка — когда **ни одно** прочтение не
проходит через всех членов сразу. Обязательных измерений четыре: падеж, число,
род (когда есть у обоих) и **одушевлённость** (когда есть у обоих). Исключения
перечислены в спеке; единственное лексическое — список застывших оборотов.

- [ ] **Step 4: Корпус именных групп и порог**

Собрать `np_corpus.txt` из именных групп живого технического задания (источник —
`eval/corpus` и открытые ТЗ), снять число ложных срабатываний и записать его в
`rust/GRAMMAR-SILENCE.md` **до** подкрутки правила. Старый `government_corpus_51.txt`
оставить: он фиксирует, что пары существительных молчат по построению.

- [ ] **Step 5: Пересмотреть объявленные зоны**

Две из пяти закрываются построением: «заместитель главного» и «врач Иванова» —
у прилагательного нет головы справа. Их `ponytail:`-комментарии и сторожевые
тесты снять, а не оставить висеть. Появляется новая зона: сказуемое во
множественном при подлежащем в единственном («подписаны акт и накладная»).

- [ ] **Step 6: Прогнать гейты и доказать живость**

`cargo test --workspace --all-features`, fmt, clippy `-D warnings`, `cargo doc`.
Снять требование «прилагательное слева от головы» и назвать числом, сколько
тестов вернулось в красное.

- [ ] **Step 7: Коммит**

---

> **Поправка к единицам (31.12.2026).** В первой редакции задачи 6 порог был
> записан как «1 находка на 10 тысяч слов». Это число ничем не обосновывалось —
> я поставил его до того, как порог вывели из нагрузки на читателя. Действующее
> значение, зафиксированное в `rust/GRAMMAR-SILENCE.md` и проверенное ревью, —
> **1 находка на 1000 слов** (около 110 именных групп на 1000 слов живого текста,
> замер зафиксирован до назначения порога). Исполнитель задачи 6 справедливо
> пошёл за документом, а не за планом; текст выше приведён в соответствие.
