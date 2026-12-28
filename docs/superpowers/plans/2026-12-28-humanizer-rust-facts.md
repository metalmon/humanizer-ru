# Факт-замок в Rust-ядре (этап 2) — план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `humanizer-core` умеет сказать, что из фактов исходника дожило до правки и чего в исходнике не было, совпадая с Python вплоть до кода возврата `--strict`.

**Architecture:** три новых модуля ядра (`facts`, `review`, `context_review`) портируются правило в правило из своих Python-двойников; все их значения и паттерны печатает генератор; сверка идёт на парах «до/после», которые уже лежат в корпусе.

**Tech Stack:** Rust (stable, edition 2021), `fancy-regex 0.22`, `rs-morphy4 0.1.3` — всё уже в дереве; новых зависимостей нет.

**Spec:** `docs/superpowers/specs/2026-12-28-humanizer-rust-facts-design.md`

## Global Constraints

- Комментарии, сообщения и документация — на русском. Код и имена — по-английски.
- Rust-код только в `rust/`. Поведение Python-части не меняется: генератор получает новые выходы, сами модули `humanizer_metrics` не трогаются.
- Крейт самодостаточен: ни файлов данных рядом, ни чтения с диска.
- Ни одно значение из Python не пишется в Rust руками — включая словари, списки слов, паттерны и пользовательские строки `MESSAGES`.
- Флаги регексов живут в самом паттерне (`(?i)`, `(?im)`, `(?ms)`), как это заведено в v1.
- Спаны наружу — байтовые смещения текста хоста; позиции в JSON командной строки — в кодовых точках, как в `as_dict`.
- Новых зависимостей нет.
- `diff_facts` закрыт `#[cfg(feature = "morphology")]`: у Python нет деградированного пути, придумывать свой — расхождение.
- Жёсткая грань ровно одна: `ok = not added`. Потери, обмены и условия в неё не входят.
- Повелительные формы глаголов в `context_review` берутся явными парами из Python. Склонять их морфологией запрещено, даже притом что морфология есть.
- Гейты, остающиеся зелёными: `--all` (755), `--cli` (240), `test_export_rust.py`, `cargo doc -D warnings`, четыре комбинации фич.

## Review Focus

1. **Пустой текст с любой стороны** — `diff_facts("", text)` и `diff_facts(text, "")`. Ожидаемо: отчёт считается, паники нет; при пустом «до» всё содержимое «после» становится `added`. → задача 6.
2. **Совпадающие тексты** — `diff_facts(t, t)`. Ожидаемо: `lost` и `added` пусты, `ok` истинно, `kept` равно числу жёстких фактов. Самый вероятный источник ложных потерь при неверной нормализации ключей. → задача 6.
3. **CRLF в одном тексте и LF в другом** — хост вставил «до» из Word, а «после» получил от модели. Ожидаемо: разделители строк не создают ни потерь, ни появлений. → задача 6.
4. **Сборка без фичи `morphology`** — `diff_facts` отсутствует, `--before` отвечает внятной ошибкой и кодом 2, состав JSON не меняется. → задача 8.
5. **Длинная пара** — предел возвратов на паттерне с DOTALL (ограды кода). Ожидаемо: объявленный `MAX_BACKTRACKS` и громкая ошибка, а не тихо неверный ответ. → задача 5.

---

### Task 1: Измерить расхождение морфологии на парах

Первая задача, потому что от её результата зависит, можно ли обещать точный паритет. Ничего из продуктового кода она не пишет.

**Files:**
- Create: `scripts/measure_facts_morph.py`
- Create: `rust/PARITY-FACTS.md`

**Interfaces:**
- Consumes: `morphology::{normal_form, is_known, pos}` и `PROPER_TAGS` (задача 8 этапа 1).
- Produces: `rust/PARITY-FACTS.md` с послойным измерением; числа из него становятся базовой линией в задаче 7.

- [ ] **Шаг 1: Собрать источник пар**

Пары берутся из `eval/corpus/raw/*.txt` ↔ `eval/corpus/humanized/*.txt` по совпадающим именам (семь пар) плюс встроенные случаи `scripts/test_editorial.py` и `scripts/test_facts_numbers.py` — **импортом, не копией**. Скрипт печатает число найденных пар и падает, если их меньше семи.

- [ ] **Шаг 2: Измерить послойно**

Для каждого слова обоих текстов каждой пары сравнить: `_norm` против `morphology::normal_form`, `_is_proper` против ветки `is_known` + `PROPER_TAGS`, и отдельно — сколько ключей вида `имя:…` и `число словами:…` разошлось бы. Печатать совпадение пословно в процентах и список разошедшихся слов.

- [ ] **Шаг 3: Оценить риск для `ok`**

Посчитать, на скольких парах расхождение опознания имени собственного затрагивает слово, которое есть в «после» и отсутствует в «до» — то есть способно создать ложный `added` и перевернуть `ok`.

Run: `python scripts/measure_facts_morph.py --report rust/PARITY-FACTS.md`
Expected: отчёт записан, число пар ≥ 7.

- [ ] **Шаг 4: Проверить стоп-условие**

Если шаг 3 даёт ненулевое число — **остановиться и доложить**: расхождение `ok` хотя бы на одной паре означает, что жёсткая грань не выдерживает, и решение о запасном ходе (свой снимок словаря через `build.rs`) принимает заказчик.

- [ ] **Шаг 5: Коммит**

```bash
git add scripts/measure_facts_morph.py rust/PARITY-FACTS.md
git commit -m "measure(rust): расхождение морфологии на парах до/после"
```

---

### Task 2: Генератор печатает значения факт-замка

**Files:**
- Modify: `scripts/export_web_rules.py`
- Modify (генератором): `rust/humanizer-core/src/lang/ru/rules.rs`
- Modify: `scripts/test_export_rust.py`

**Interfaces:**
- Produces: константы `lang::ru::rules` для задач 3–6. Имена: `REVIEW_RULES: &[(&str, &str)]`, `CONTEXT_PATTERNS: &[(&str, &str)]`, `CONTEXT_COMMANDS: &[(&str, &[&str])]`, `CONTEXT_MESSAGES: &[(&str, &str)]`, `TIME_PATTERN: &str`, `TIME_UNITS: &[(&str, &str)]`, `DAY_KIND: &[(&str, &str)]`, `SOFT_QUANTITIES: &[&str]`, `HARD_NUMERALS: &[&str]`, `CLAIM_WORDS: &[&str]`, `ALIASES: &[(&str, &str)]`, `UNIT_LEMMAS: &[(&str, &str)]`, `PROPER_TAGS: &[&str]`, плюс по константе на каждый именованный паттерн `facts.py` (`MONTH_RE`, `URL_RE`, `NUMBER_RE`, `UNIT_RE`, `HEDGE_RE`, `QUOTE_RE`, `STRUCTURE_RE`, `EMPHASIS_RE`, `FENCE_RE`, `LINE_LEAD_RE`, `PART_RE`, `TOKEN_RE`, `PROBABILITY`).

- [ ] **Шаг 1: Написать падающий тест**

```python
def test_facts_groups_are_exported():
    """Все значения facts/editorial/context_review ушли в rules.rs."""
    # сравнение по именам, как в check_rust_export_matches_source

def test_facts_patterns_carry_their_flags():
    """У каждого паттерна в rules.rs тот же набор флагов, что у его re.Pattern."""
    # i / im / ms — счётчик из спайка: 17 / 14 / 1, плюс 5 без флагов и 2 с m
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `python scripts/test_export_rust.py`
Expected: FAIL — групп в `rules.rs` нет.

- [ ] **Шаг 3: Расширить `build_rust()`**

Печатать перечисленные в Interfaces константы. Флаги каждого паттерна берутся из его `re.Pattern.flags` и уходят префиксом в сам паттерн. Снятое решение R6 этапа 1 (пропускать `review`, `context_review`, `time_*`, `day_kind`) отменяется: оно обслуживало невошедшее.

- [ ] **Шаг 4: Прогнать тесты и сборку**

Run: `python scripts/test_export_rust.py && cd rust && cargo build -p humanizer-core`
Expected: PASS; сгенерированный файл — валидный Rust.

- [ ] **Шаг 5: Коммит**

```bash
git add scripts/export_web_rules.py scripts/test_export_rust.py rust/humanizer-core/src/lang/ru/rules.rs
git commit -m "feat(rust): генератор печатает значения факт-замка"
```

---

### Task 3: Сопоставление условий (`context_review`)

**Files:**
- Create: `rust/humanizer-core/src/context_review.rs`
- Modify: `rust/humanizer-core/src/lib.rs`
- Test: `rust/humanizer-core/tests/context_review.rs`

**Interfaces:**
- Consumes: `lang::ru::rules::{CONTEXT_PATTERNS, CONTEXT_COMMANDS, CONTEXT_MESSAGES}` (задача 2), `markdown::mask_foreign`.
- Produces: `struct ContextChange { kind: String, text: String, span: Span }`, `context_review::context_changes(texts: (&str, &str), masked: (&str, &str)) -> (Vec<ContextChange>, HashSet<usize>)`.

Авторитет — `skills/humanizer-ru/scripts/humanizer_metrics/context_review.py`, второй эталон — `docs/facts.js`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn free_service_removed_is_reported() {
    // «доставку не берём» в исходнике, в правке исчезло
}

#[test]
fn imperative_pair_is_taken_from_the_table_not_inflected() {
    // «перенести» ↔ «перенеси»/«перенесите» — из CONTEXT_COMMANDS,
    // а не из морфологии: формы, которых нет в таблице, не распознаются
}

#[test]
fn equivalent_rewording_is_not_a_change() {
    // второй элемент пары (set<usize>) — предложения, признанные равнозначными
}
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-core --test context_review`
Expected: FAIL

- [ ] **Шаг 3: Портировать `context_review.rs`**

Правило в правило: `_price_key`, `_sentences`, `_statuses`, `_fee_negations`, `context_changes`. Повелительные формы — только из `CONTEXT_COMMANDS`.

- [ ] **Шаг 4: Прогнать тесты**

Run: `cd rust && cargo test -p humanizer-core --test context_review`
Expected: PASS

- [ ] **Шаг 5: Коммит**

```bash
git add rust/humanizer-core/src/context_review.rs rust/humanizer-core/src/lib.rs rust/humanizer-core/tests/context_review.rs
git commit -m "feat(rust): сопоставление условий между версиями"
```

---

### Task 4: Спаны правок (`review`)

**Files:**
- Create: `rust/humanizer-core/src/review.rs`
- Modify: `rust/humanizer-core/src/lib.rs`
- Test: `rust/humanizer-core/tests/review.rs`

**Interfaces:**
- Consumes: `context_review::context_changes` (задача 3), `lang::ru::rules::REVIEW_RULES`.
- Produces: `struct ReviewSpan { kind: String, text: String, span: Span }`, `review::review_spans(before: &str, after: &str) -> ReviewScan`, где `struct ReviewScan { spans: Vec<ReviewSpan>, truncated: bool }` — по образцу `MarkerScan` и `ReadinessScan` этапа 1, `review::describe_review(item: &ReviewSpan) -> String`.

Авторитет — `editorial.py:101-154` (`REVIEW_RULES`, `review_spans`, `describe_review`).

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn removed_hedge_is_a_review_span() {
    // «обычно помогает» → «помогает»: вид «возможность»
}

#[test]
fn repeated_cue_prefers_the_unmatched_one() {
    // доккоммент Python: «Prefer unmatched context when the same cue occurs several times»
}

#[test]
fn duration_kind_is_described_separately() {
    // describe_review не описывает вид «длительность» — он уже виден в lost/added
}
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-core --test review`
Expected: FAIL

- [ ] **Шаг 3: Портировать `review.rs`**

- [ ] **Шаг 4: Прогнать тесты**

Run: `cd rust && cargo test -p humanizer-core --test review`
Expected: PASS

- [ ] **Шаг 5: Коммит**

```bash
git add rust/humanizer-core/src/review.rs rust/humanizer-core/src/lib.rs rust/humanizer-core/tests/review.rs
git commit -m "feat(rust): спаны изменившихся условий и связей"
```

---

### Task 5: Извлечение фактов

**Files:**
- Create: `rust/humanizer-core/src/facts.rs`
- Modify: `rust/humanizer-core/src/lib.rs`
- Test: `rust/humanizer-core/tests/facts_extract.rs`

**Interfaces:**
- Consumes: `markdown::mask_foreign`, `morphology::{normal_form, is_known, pos}`, константы задачи 2.
- Produces: `struct Facts { hard: HashSet<String>, soft: HashSet<String>, words: HashSet<String>, claims: HashSet<String>, hedges: HashSet<String>, durations: HashMap<String, (usize, usize)> }`, `facts::extract_facts(text: &str) -> Facts`, `facts::numeric_facts(text: &str, durations: Option<&HashMap<String, (usize, usize)>>) -> HashMap<String, String>`, `facts::markup_counts(text: &str) -> (HashMap<String, usize>, HashMap<String, usize>)`. Всё под `#[cfg(feature = "morphology")]`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn number_keeps_sign_separator_and_range() {
    // классы фактов из доккоммента facts.py: число, величина, число словами,
    // месяц, ссылка, код, имя
}

#[test]
fn capitalized_common_noun_is_not_a_name() {
    // имя в начале предложения опознаётся по тегам и по is_known,
    // а не по одной заглавной букве
}

#[test]
fn soft_quantity_is_collected_but_not_hard() {
    // «два», «половина», «вдвое» попадают в soft, не в hard
}

// Review Focus 5: длинная пара
#[test]
fn long_text_with_many_fences_finishes_loudly_or_in_time() {
    // предел возвратов объявлен; тихо неверного ответа быть не должно
}
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-core --test facts_extract`
Expected: FAIL

- [ ] **Шаг 3: Портировать извлечение**

`_norm`, `_sentence_starts`, `_is_proper`, `extract_facts`, `numeric_facts`, `markup_counts`, `_quotes`. Регексы компилируются через `RegexBuilder` с общим `MAX_BACKTRACKS`, как в `markers.rs` и `readiness.rs`; ошибку движка не глотать.

- [ ] **Шаг 4: Прогнать тесты**

Run: `cd rust && cargo test -p humanizer-core --test facts_extract`
Expected: PASS

- [ ] **Шаг 5: Коммит**

```bash
git add rust/humanizer-core/src/facts.rs rust/humanizer-core/src/lib.rs rust/humanizer-core/tests/facts_extract.rs
git commit -m "feat(rust): извлечение фактов из текста"
```

---

### Task 6: Сравнение версий

**Files:**
- Modify: `rust/humanizer-core/src/facts.rs`
- Modify: `rust/humanizer-core/src/lib.rs`
- Test: `rust/humanizer-core/tests/facts_diff.rs`

**Interfaces:**
- Consumes: `facts::extract_facts` (задача 5), `review::review_spans` (задача 4), возвращающий `ReviewScan { spans, truncated }` — флаг обязан дойти до `warning` и `unmeasured` тем же общим механизмом, что флаги маркеров и готовности.
- Produces: `struct FactsDiff { lost: Vec<String>, added: Vec<String>, kept: usize, soft_added: Vec<String>, claims_added: Vec<String>, emphasis_lost: Vec<String>, swapped: Vec<String>, review_spans: Vec<ReviewSpan>, truncated: bool }`. Поле `truncated` складывает ШЕСТЬ флагов усечения, пришедших снизу (`FactsScan`, `NumericFactsScan`, `MarkupCountsScan`, `ReviewScan` и, через них, `MarkerScan`/`ReadinessScan`), одним `|=` — чтобы задача 8 объявила неполноту проверки, а не выдала её за пройденную с методами `ok() -> bool` (ровно `added.is_empty()`), `requires_review() -> bool`, `status() -> &'static str`, `review() -> Vec<String>`; `facts::diff_facts(before: &str, after: &str) -> FactsDiff`, `facts::number_swaps(before: &str, after: &str) -> Vec<String>`, `facts::visible_losses(lost: &[String], spans: &[ReviewSpan]) -> Vec<String>`, `facts::facts_verdict(d: &FactsDiff) -> String`. Публично: `Scanner::diff_facts(&self, before: &str, after: &str) -> FactsDiff`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn new_fact_breaks_the_hard_line() {
    // в «после» появилось число, которого не было: ok == false
}

#[test]
fn lost_fact_does_not_break_the_hard_line() {
    // потеря — сигнал «посмотри», но ok остаётся true
    assert!(diff.ok());
    assert!(diff.requires_review());
}

#[test]
fn numbers_swapping_anchors_is_reported() {
    // «Анна 30, Борис 50» → «Анна 50, Борис 30»
}

// Review Focus 2: совпадающие тексты
#[test]
fn identical_texts_report_nothing_lost_or_added() {
    let d = diff_facts(TEXT, TEXT);
    assert!(d.lost.is_empty() && d.added.is_empty() && d.ok());
}

// Review Focus 1: пустой текст с любой стороны
#[test]
fn empty_side_does_not_panic() {
    // пустое «до»: всё содержимое «после» становится added
}

// Review Focus 3: разные разделители строк
#[test]
fn crlf_before_and_lf_after_is_not_a_difference() {
    // хост вставил «до» из Word, «после» пришло от модели
}
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-core --test facts_diff`
Expected: FAIL

- [ ] **Шаг 3: Портировать сравнение**

`_alias_covered`, `_anchors`, `_number_anchors`, `number_swaps`, `diff_facts`, `visible_losses`, `facts_verdict`. `ok` — ровно `added.is_empty()`; `requires_review` — любое из `lost`, `added`, `claims_added`, `swapped`, `soft_added`, `emphasis_lost`, `review_spans`.

- [ ] **Шаг 4: Прогнать тесты**

Run: `cd rust && cargo test -p humanizer-core --test facts_diff`
Expected: PASS

- [ ] **Шаг 5: Коммит**

```bash
git add rust/humanizer-core/src/facts.rs rust/humanizer-core/src/lib.rs rust/humanizer-core/tests/facts_diff.rs
git commit -m "feat(rust): сравнение версий и жёсткая грань факт-замка"
```

---

### Task 7: Гейт паритета на парах

**Files:**
- Modify: `scripts/test_rust_parity.py`
- Modify: `rust/humanizer-parity/src/main.rs`
- Modify: `rust/PARITY-FACTS.md`

**Interfaces:**
- Consumes: всё из задач 3–6.
- Produces: модуль `facts` в `MODULES`; `--all` прогоняет его наравне с остальными. Отдельного модуля для `review` не нужно: `review_spans` входит в `FactsDiff` и сверяется вместе с ним.

- [ ] **Шаг 1: Завести источник пар в харнессе**

Тот же, что в задаче 1: `raw/` ↔ `humanized/` по именам плюс встроенные случаи тестов импортом. Источник должен громко падать при нуле пар — механизм уже есть.

- [ ] **Шаг 2: Прогнать и убедиться, что падает**

Run: `python scripts/test_rust_parity.py --module facts`
Expected: FAIL — модуля нет.

- [ ] **Шаг 3: Реализовать дамп и сравнение**

`humanizer-parity --module facts` печатает полный `FactsDiff` вместе с `ok`, `requires_review`, `status`, `review` и `facts_verdict`; харнесс сравнивает с `diff_facts(...).as_dict()`. Позиции Python в кодовых точках переводятся в байты на стороне харнесса — тем же способом, что для `markers`.

- [ ] **Шаг 4: Прогнать гейт**

Run: `python scripts/test_rust_parity.py --all`
Expected: PASS, код 0. Расхождения морфологии, если они остались после задачи 1, объявляются в `tolerant` с базовой линией из `rust/PARITY-FACTS.md` — и **только те поля**, что названы в измерении. `ok`, `requires_review` и `status` в допуск не входят.

- [ ] **Шаг 5: Коммит**

```bash
git add scripts/test_rust_parity.py rust/humanizer-parity/src/main.rs rust/PARITY-FACTS.md
git commit -m "feat(rust): гейт паритета факт-замка на парах до/после"
```

---

### Task 8: `--before` и `--strict` в CLI

**Files:**
- Modify: `rust/humanizer-cli/src/main.rs`
- Modify: `rust/README.md`
- Test: `rust/humanizer-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `Scanner::diff_facts` (задача 6), `facts_verdict`, `visible_losses`.
- Produces: аргумент `--before ФАЙЛ`; `--strict` обретает питоновский смысл.

Коды возврата берутся из `scan.py:130`: `fail_facts = fdiff is not None and (not fdiff.ok or (args.strict and fdiff.requires_review))` — то есть **2 при `not ok` независимо от `--strict`**, и дополнительно 2 при `--strict` и `requires_review`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn before_adds_the_facts_block_to_json() {
    // поля before{source,score,band} и facts{...} как в scan.py:134-135
}

#[test]
fn new_fact_exits_two_without_strict() {
    // ok == false → код 2 даже без --strict
}

#[test]
fn strict_exits_two_on_review_required() {
    // ok == true, requires_review == true: без --strict код 0, с ним 2
}

#[test]
fn strict_without_before_is_still_rejected() {
    // поведение остаётся как в scan.py:111-112
}

// Review Focus 4: сборка без морфологии
#[test]
fn before_without_morphology_feature_errors_clearly() {
    // внятное сообщение и код 2, состав JSON без --before не меняется
}
```

- [ ] **Шаг 2: Прогнать, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-cli`
Expected: FAIL

- [ ] **Шаг 3: Реализовать `--before`**

Текстовый отчёт повторяет раскладку `scan.py:154-155` (строка «ЧИСТОТА: было X, стало Y») и `scan.py:220-228` (блок факт-замка). Справка пополняется описанием `--before` из `scan.py:101-104` и перестаёт говорить, что `--strict` всегда ошибка.

- [ ] **Шаг 4: Прогнать тесты и оба гейта**

Run: `cd rust && cargo test -p humanizer-cli && cd .. && python scripts/test_rust_parity.py --cli && python scripts/test_rust_parity.py --all`
Expected: PASS, оба гейта возвращают 0.

- [ ] **Шаг 5: Записать изменения в README**

Перечень расхождений текстового режима пополняется: что теперь совпадает, что по-прежнему нет.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-cli rust/README.md
git commit -m "feat(rust): --before и питоновский смысл --strict"
```
