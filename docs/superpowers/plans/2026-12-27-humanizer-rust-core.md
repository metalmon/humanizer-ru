# Rust-ядро сканера (`humanizer-core`) — план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** встраиваемый Rust-крейт, который считает тот же отчёт сканера, что Python-версия, и не тащит с собой ни одного файла данных.

**Architecture:** правила выгружаются генератором из Python в сгенерированный Rust-исходник и компилируются внутрь крейта; модули портируются снизу вверх по зависимостям; каждый сверяется с Python через харнесс паритета на `eval/corpus`, устроенный как существующий `test_web_parity.py`.

**Tech Stack:** Rust (stable, edition 2021), `fancy-regex 0.22`, `rs-morphy4 0.1.3`; генератор и харнесс — Python 3 в существующем `scripts/`.

**Spec:** `docs/superpowers/specs/2026-12-27-humanizer-rust-core-design.md`

## Global Constraints

- Работа идёт в форке `metalmon/humanizer-ru`, наверх уходит PR. Поведение Python-части не меняется ни в одном сценарии.
- Весь Rust-код живёт в `rust/`, CI получает отдельную джобу.
- Крейт самодостаточен: ни файлов данных рядом, ни чтения с диска, ни путей в конфиге. Публикации в crates.io нет — подключение git-зависимостью по тегу.
- Ни одно число из Python не пишется в Rust руками. Всё, что печатает JS-экспорт, печатает и `--rust`.
- `rust/humanizer-core/src/lang/ru/rules.rs` — сгенерированный файл, правится только генератором; гейт `--check` в CI сравнивает его со свежим экспортом.
- Зависимости только те, что уже есть в дереве `src-tauri`: новых узлов ровно два — `fancy-regex` и `rs-morphy4`. Новых дублирующихся версий — ноль.
- Спаны наружу отдаются в байтах, с конвертерами в кодовые точки и UTF-16; текст от хоста не нормализуется.
- Фичи: `ru` (по умолчанию), `morphology` (по умолчанию), `serde` (выключена). Выключенная `morphology` объявляет `unmeasured`, а не отдаёт другой балл молча.
- Язык отчётов и сообщений — русский, как во всём репозитории.

## Review Focus

Проверки, которые спецификация подразумевает, но ни один модуль сам по себе не упражняет. Каждая закреплена за задачей-владельцем.

1. **Пустой текст и текст из одних пробелов** — деление на ноль в `cv_len`, `mattr`, `para_cv`, `noun_verb_ratio`. Ожидаемо: отчёт со `score` и нулевыми метриками, без паники. → задача 5, 6, 8, 9.
2. **Патологический вход** — письмо на мегабайты и строка без разделителей предложений. `fancy-regex` работает с возвратами, `[^.!?]{1,40}?` на таком входе может уйти в экспоненту. Ожидаемо: предсказуемое время или объявленный предел. → задача 3.
3. **CRLF от хоста** — Windows-клиент передаёт `\r\n`. Ожидаемо: баны и маркеры с переводом строки находятся, спаны указывают в исходную строку. → задача 3.
4. **Эмодзи и символы вне BMP** — спаны в байтах конвертируются в UTF-16 для фронта. Ожидаемо: конвертер не делит суррогатную пару и не режет посреди символа. → задача 9.
5. **Текст не на русском** — английское письмо в русском клиенте. Ожидаемо: `warning` про неприменимость метрик, отчёт считается, паники нет. → задача 9.

---

### Task 1: Воркспейс, харнесс паритета и границы чужого текста

**Files:**
- Create: `rust/Cargo.toml`, `rust/.gitignore`, `rust/README.md`
- Create: `rust/humanizer-core/Cargo.toml`, `rust/humanizer-core/src/lib.rs`, `rust/humanizer-core/src/markdown.rs`
- Create: `rust/humanizer-parity/Cargo.toml`, `rust/humanizer-parity/src/main.rs`
- Create: `scripts/test_rust_parity.py`
- Modify: `.github/workflows/ci.yml` (новая джоба `rust`)
- Test: `rust/humanizer-core/tests/markdown.rs`

**Interfaces:**
- Produces: `markdown::mask_foreign(text: &str) -> String`, `markdown::strip_foreign(text: &str) -> String`, константы `markdown::GAP: char`, `markdown::QUOTE_MAX_WORDS: usize`. Бинарь `humanizer-parity` принимает `--module <имя>` и список файлов, печатает в stdout по строке JSON на файл. `scripts/test_rust_parity.py --module <имя>` собирает его, прогоняет по `eval/corpus/{raw,human,humanized,literary,modern}/*.txt` и сравнивает с Python.

`humanizer-parity` — отдельный член воркспейса, а не бинарь внутри ядра: так `serde_json` остаётся вне зависимостей `humanizer-core`, который хост подключает к себе.

- [ ] **Шаг 1: Написать падающий тест**

```rust
// rust/humanizer-core/tests/markdown.rs
#[test]
fn fence_content_is_masked() {
    let text = "Текст\n```\nкод с словом является\n```\nЕщё текст";
    let masked = humanizer_core::markdown::mask_foreign(text);
    assert_eq!(masked.lines().count(), text.lines().count());
    assert_eq!(masked.len(), text.len());
    assert!(!masked.contains("является"));
}

#[test]
fn short_quote_is_masked_but_long_one_is_not() {
    assert!(!mask_foreign("Он сказал «это является важным».").contains("является"));
    assert!(mask_foreign(&format!("Он сказал «{}».", "слово ".repeat(13))).contains("слово"));
}

#[test]
fn strip_foreign_drops_code_and_keeps_quotes() {
    let text = "Абзац\n```\nкод\n```\nи «цитата из двух слов»";
    let prose = humanizer_core::markdown::strip_foreign(text);
    assert!(!prose.contains("код"));
    assert!(prose.contains("цитата"));
}
```

- [ ] **Шаг 2: Прогнать тест, убедиться, что падает**

Run: `cd rust && cargo test -p humanizer-core --test markdown`
Expected: FAIL — крейта и модуля ещё нет.

- [ ] **Шаг 3: Завести воркспейс и пустой крейт**

`rust/Cargo.toml` — воркспейс с членами `humanizer-core`, `humanizer-parity` и (пока без кода) `humanizer-cli`. `humanizer-core` объявляет фичи `ru` (default), `morphology` (default), `serde`. Зависимости задачи: `fancy-regex = "0.22"`. Версии не поднимать выше того, что в `src-tauri/Cargo.lock`.

- [ ] **Шаг 4: Портировать `markdown.rs`**

Правило в правило из `skills/humanizer-ru/scripts/humanizer_metrics/markdown.py`: один построчный разбор состояния по CommonMark, ограды, markdown-цитаты через `>`, короткие «ёлочки» до `QUOTE_MAX_WORDS` слов, inline-код. `mask_foreign` заменяет чужое на `GAP` посимвольно, сохраняя переводы строк и смещения; `strip_foreign` выбрасывает код и оставляет цитаты. `GAP` — `·`, как в Python.

- [ ] **Шаг 5: Прогнать тест, убедиться, что проходит**

Run: `cd rust && cargo test -p humanizer-core --test markdown`
Expected: PASS

- [ ] **Шаг 6: Написать падающий тест харнесса**

`scripts/test_rust_parity.py` с модулем `markdown`: для каждого файла корпуса сравнивает `mask_foreign` и `strip_foreign` Rust и Python посимвольно. Прогон до реализации `humanizer-parity` должен падать с внятным сообщением, а не молча проходить.

Run: `python scripts/test_rust_parity.py --module markdown`
Expected: FAIL

- [ ] **Шаг 7: Реализовать `humanizer-parity --module markdown`**

Печатает на каждый входной файл строку JSON `{"file": ..., "mask": ..., "strip": ...}`. Сборка `serde_json` живёт только здесь и в публичную поверхность ядра не попадает. Харнесс устроен как `scripts/test_web_parity.py`: находит тулчейн, собирает бинарь, гонит подпроцессом, печатает расхождения с тегом файла.

- [ ] **Шаг 8: Прогнать харнесс**

Run: `python scripts/test_rust_parity.py --module markdown`
Expected: PASS — 48 файлов без расхождений.

- [ ] **Шаг 9: Добавить джобу `rust` в CI**

`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, затем `python scripts/test_rust_parity.py --all`. Джоба отдельная, питоновские джобы не трогаются.

- [ ] **Шаг 10: Коммит**

```bash
git add rust scripts/test_rust_parity.py .github/workflows/ci.yml
git commit -m "feat(rust): воркспейс, харнесс паритета и границы чужого текста"
```

---

### Task 2: Генератор правил `--rust`

**Files:**
- Modify: `scripts/export_web_rules.py`
- Create: `rust/humanizer-core/src/lang/mod.rs`, `rust/humanizer-core/src/lang/ru/mod.rs`
- Create (генератором): `rust/humanizer-core/src/lang/ru/rules.rs`
- Modify: `scripts/lint_skill.py`
- Test: `scripts/test_export_rust.py`

**Interfaces:**
- Consumes: ничего из задачи 1, кроме воркспейса.
- Produces: модуль `lang::ru::rules` с `pub const` массивами. Имена и типы, на которые опираются задачи 3, 5, 6, 7, 9:
  `HARD_BANS: &[(&str, &str)]` (имя, паттерн), `MARKERS: &[(&str, &str, &str, MarkerKind)]` (категория, имя, паттерн, вид — `MarkerKind::Literal` для фраз, которые Python прогоняет через `re.escape`, `MarkerKind::Regex` для остальных). Три отдельные строки обязательны: у элементов-кортежей `SCANNER` имя и паттерн не совпадают (`markers.py:564-569`), `FREQ_BANS: &[(&str, usize)]`, `GENRE_MUTED_BANS: &[(&str, &[&str])]`, `GENRE_MUTED_CATEGORIES: &[(&str, &[&str])]`, `GENRES: &[&str]`, `FUNCTION_WORDS: &[&str]`, `READINESS: &[(&str, &str)]`, `READINESS_LABELS: &[(&str, &str)]`, `READINESS_ACTIONS: &[(&str, &str)]`, плюс модули констант `score`, `burstiness`, `structure`, `lexical`, `repeats`, `markdown`.

- [ ] **Шаг 1: Написать падающий тест**

```python
# scripts/test_export_rust.py
def test_rust_export_matches_source():
    """Гейт: файл в репозитории совпадает со свежим экспортом."""
    assert subprocess.run([sys.executable, "scripts/export_web_rules.py", "--rust", "--check"]).returncode == 0

def test_every_python_constant_is_exported():
    """Ни одного числа руками: все константы score/burstiness/structure/lexical/repeats
    из Python присутствуют в сгенерированном rules.rs."""
    # сравнение идёт по тем же спискам имён, что использует JS-экспорт
```

- [ ] **Шаг 2: Прогнать тест, убедиться, что падает**

Run: `python scripts/test_export_rust.py`
Expected: FAIL — флага `--rust` нет.

- [ ] **Шаг 3: Добавить `--rust` и `--rust --check` в `export_web_rules.py`**

Печатает `rust/humanizer-core/src/lang/ru/rules.rs`. Две и только две трансляции паттернов против Python-исходника: `(?i)` в начало каждого (Python компилирует всё с `re.IGNORECASE`) и `\n` → `\r?\n` там, где перевод строки значим. Разворачивать `\b` и `\w`, как для JS, **не нужно**: в `fancy-regex` они юникодные. Строки печатаются как `r"..."`, с подбором числа `#` под содержимое. Литералы `SCANNER` уходят неэкранированными с пометкой `MarkerKind::Literal`; экранирование делает Rust.

- [ ] **Шаг 4: Написать `lang/mod.rs` и `lang/ru/mod.rs`**

`lang/mod.rs` — структура `LanguagePack`, собирающая правила и пороги языка. `lang/ru/mod.rs` — склейка русского пакета поверх `rules.rs`; руками здесь только то, чего в Python нет вообще.

- [ ] **Шаг 5: Прогнать тесты**

Run: `python scripts/test_export_rust.py && cd rust && cargo build -p humanizer-core`
Expected: PASS, крейт собирается с подключённым `rules.rs`.

- [ ] **Шаг 6: Завести генератор в `lint_skill.py`**

Та же проверка согласованности, что уже есть для `SKILL.md`, `catalog.md` и `markers.py`: число пунктов не должно расходиться с `rules.rs`.

- [ ] **Шаг 7: Коммит**

```bash
git add scripts/export_web_rules.py scripts/test_export_rust.py scripts/lint_skill.py rust/humanizer-core/src/lang
git commit -m "feat(rust): генератор правил --rust и русский языковой пакет"
```

---

### Task 3: Баны и маркеры

**Files:**
- Create: `rust/humanizer-core/src/markers.rs`
- Modify: `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/markers.rs`

**Interfaces:**
- Consumes: `markdown::mask_foreign` (задача 1), `lang::ru::rules::{HARD_BANS, MARKERS, FREQ_BANS, GENRE_MUTED_BANS, GENRE_MUTED_CATEGORIES}` (задача 2).
- Produces: `struct MarkerHit { category: String, name: String, count: usize, spans: Vec<Span> }`, `struct Span { start: usize, end: usize }` (байты), `struct MarkerScan { hits: Vec<MarkerHit>, truncated: bool }`, `markers::scan_hard_bans(masked: &str) -> MarkerScan`, `markers::scan_markers(masked: &str) -> MarkerScan`, `markers::effective_hard_bans(hits: Vec<MarkerHit>, words: usize) -> Vec<MarkerHit>`, `markers::mute_by_genre(hits: Vec<MarkerHit>, genre: &str, table: &[(&str, &[&str])]) -> Vec<MarkerHit>`.

Поле `truncated` поднимается в задачу 9: `true` означает, что движок упёрся в объявленный предел возвратов и список попаданий неполон. Задача 9 обязана положить это в `warning` и в `unmeasured` — молчаливое усечение запрещено анти-целью спецификации. Жанр здесь строка, как в Python; перечисление `Genre` появляется в задаче 9 и отдаёт сюда `Genre::as_str()`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
// rust/humanizer-core/tests/markers.rs
#[test]
fn hard_bans_fire_with_positions() {
    let hits = scan_hard_bans("Стоит отметить, что данный подход является ключевым.");
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    assert!(names.contains(&"Стоит отметить, что"));
    assert!(names.contains(&"Данный/Данная/Данное"));
    assert!(names.contains(&"Является"));
    assert_eq!(hits[0].spans.len(), hits[0].count);
}

#[test]
fn range_idiom_is_not_a_false_range() {
    assert!(scan_hard_bans("прочитал от корки до корки").is_empty());
    assert!(!scan_hard_bans("от стратегии до реализации").is_empty());
}

#[test]
fn freq_ban_below_threshold_stays_soft() {
    // «Является» банится по плотности 1/500 слов, одиночное вхождение остаётся мягким
    let hits = scan_hard_bans("Это является примером.");
    assert!(effective_hard_bans(hits, 600).is_empty());
}

#[test]
fn genre_filter_mutes_legal_bans() {
    let hits = scan_hard_bans("Данный договор является заключённым.");
    assert!(mute_by_genre(hits, "legal", GENRE_MUTED_BANS).len() < 2);
}

// Review Focus 3: CRLF от хоста
#[test]
fn crlf_text_still_matches_newline_anchored_markers() {
    let text = "Первая строка\r\n**Жирный подзаголовок**\r\nДальше текст";
    let hits = scan_markers(&mask_foreign(text));
    assert!(hits.iter().any(|h| h.name.contains("жирный подзаголовок")));
    let span = &hits[0].spans[0];
    assert_eq!(&text[span.start..span.end], "\r\n**Жирный подзаголовок**");
}

// Review Focus 2: патологический вход
#[test]
fn pathological_input_finishes_in_time() {
    let text = "не просто ".repeat(20_000);
    let start = std::time::Instant::now();
    let _ = scan_hard_bans(&text);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test markers`
Expected: FAIL — модуля нет.

- [ ] **Шаг 3: Реализовать `markers.rs`**

Регексы компилируются лениво один раз на процесс (`LazyLock`). Литералы (`MarkerKind::Literal`) экранируются `fancy_regex::escape` — это даёт ту же семантику, что `re.escape` в Python. Порядок категорий и порядок паттернов внутри категории сохраняется: от него зависят позиции в отчёте. Частотные пороги и жанровые фильтры — порт `effective_hard_bans` и `mute_by_genre` из `markers.py`.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test markers`
Expected: PASS. Если тест на патологический вход не укладывается — выставить предел размера входа в публичном API и объявить его в `unmeasured`, а не поднимать порог теста.

- [ ] **Шаг 5: Добавить модуль `markers` в харнесс**

`humanizer-parity --module markers` печатает категории, имена, счётчики и позиции; харнесс сверяет их с `scan_hard_bans`/`scan_markers` из Python. Позиции Python в кодовых точках, Rust в байтах — конвертировать на стороне харнесса.

Run: `python scripts/test_rust_parity.py --module markers`
Expected: PASS — 193 паттерна, 48 файлов, расхождений нет.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/markers.rs rust/humanizer-core/tests/markers.rs rust/humanizer-parity scripts/test_rust_parity.py
git commit -m "feat(rust): хард-баны, маркеры, частотные пороги и жанровый фильтр"
```

---

### Task 4: Сегментация предложений и счёт слов

**Files:**
- Create: `rust/humanizer-core/src/segment.rs`
- Modify: `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/segment.rs`

**Interfaces:**
- Consumes: ничего, кроме воркспейса.
- Produces: `segment::sentences(text: &str) -> Vec<&str>`, `segment::count_words(sentence: &str) -> usize`.

- [ ] **Шаг 1: Написать падающий тест**

Случаи взяты из комментария в `docs/scan.js:134-141` — там перечислено ровно то, на чём ломался упрощённый делитель:

```rust
#[test]
fn abbreviation_is_not_a_sentence_end() {
    assert_eq!(sentences("Удержан НДФЛ. Остаток переведён.").len(), 2);
    assert_eq!(sentences("См. т. е. пояснение ниже.").len(), 1);
}

#[test]
fn list_item_number_is_not_a_sentence() {
    assert_eq!(sentences("2. Первый пункт\n3. Второй пункт").len(), 2);
    assert_eq!(sentences("8.1. Подпункт договора").len(), 1);
}

#[test]
fn dialog_dash_keeps_sentence_together() {
    // Измерено на razdel и на docs/scan.js: правило dash_right склеивает реплику,
    // получается ОДНО предложение. Упрощённый делитель резал здесь надвое — это и
    // есть та ошибка, против которой правило написано.
    assert_eq!(sentences("— Где князь? — спросила она.").len(), 1);
}

#[test]
fn word_count_follows_razdel_tokenize() {
    assert_eq!(count_words("рабочий/учебный"), 2);
    assert_eq!(count_words("IT-хаба"), 1);
    assert_eq!(count_words("Уважаемый(ая)"), 2); // измерено: скобки к буквам не приклеиваются
}

#[test]
fn newline_alone_is_not_a_boundary() {
    assert_eq!(sentences("первая строка\nвторая строка").len(), 1);
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test segment`
Expected: FAIL

- [ ] **Шаг 3: Портировать `segment.rs`**

Источник — `docs/scan.js`, строки 134–300: там `razdel 0.5` уже перенесён правило в правило. Переносить именно оттуда, не из Python-пакета `razdel`. Сохранить: окно в 10 символов слева и справа от разделителя, списки сокращений `RZ_HEAD_SOKRS`/`RZ_SOKRS`/`RZ_PAIR_SOKRS`/`RZ_INITIALS`, все 11 правил в исходном порядке (`empty_side`, `no_space_prefix`, `lower_right`, `delimiter_right`, `sokr_left`, `inside_pair_sokr`, `initials_left`, `list_item`, `close_quote`, `close_bracket`, `dash_right`), склейку атомов `tokenize.py` (дефис, подчёркивание, дроби, числа, смайлы, `yahoo!`). Резать по символам, как Python и JS, а спаны наружу отдавать в байтах.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test segment`
Expected: PASS

- [ ] **Шаг 5: Добавить модуль `segment` в харнесс**

`humanizer-parity --module segment` печатает границы предложений и счёт слов по каждому предложению.

Run: `python scripts/test_rust_parity.py --module segment`
Expected: PASS — границы и счёт слов совпадают точно.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/segment.rs rust/humanizer-core/tests/segment.rs rust/humanizer-parity scripts/test_rust_parity.py
git commit -m "feat(rust): сегментация предложений и счёт слов"
```

---

### Task 5: Ритм и структура документа

**Files:**
- Create: `rust/humanizer-core/src/burstiness.rs`, `rust/humanizer-core/src/structure.rs`
- Modify: `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/rhythm.rs`

**Interfaces:**
- Consumes: `segment::{sentences, count_words}` (задача 4), пороги из `lang::ru::rules` (задача 2).
- Produces: `struct RhythmStats { sentences: usize, words: usize, mean_len: f64, stdev_len: f64, cv_len: f64, min_len: usize, max_len: usize, short_share: f64, long_share: f64, em_dash: usize, ellipsis: usize, parentheses: usize, questions: usize, staccato_runs: usize, staccato_max: usize }`, `burstiness::rhythm(prose: &str) -> RhythmStats`, `burstiness::staccato_runs(text: &str) -> (usize, usize)`; `struct StructureStats { paragraphs: usize, para_mean_sent: f64, para_cv: f64, list_items: usize, listicle_share: f64, title_case_headings: usize, truncated_ending: bool }`, `structure::structure_stats(prose: &str) -> StructureStats`, `structure::is_truncated(text: &str) -> bool`.

Заголовки в Title Case требуют морфологии (`_is_common_noun_capitalized`). До задачи 8 `title_case_headings` считается по ветке без морфологии и сверяется в задаче 8.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn rhythm_counts_dispersion_not_mean() {
    let s = rhythm("Короткое. А это предложение заметно длиннее предыдущего, в нём много слов.");
    assert_eq!(s.sentences, 2);
    assert!(s.cv_len > 0.3);
}

// Review Focus 1: пустой текст
#[test]
fn empty_text_does_not_divide_by_zero() {
    for text in ["", "   ", "\n\n\t "] {
        let s = rhythm(text);
        assert_eq!(s.sentences, 0);
        assert_eq!(s.cv_len, 0.0);
        let st = structure_stats(text);
        assert_eq!(st.paragraphs, 0);
        assert_eq!(st.para_cv, 0.0);
    }
}

#[test]
fn listicle_share_counts_bullet_lines() {
    let text = "Вступление\n\n- раз\n- два\n- три\n- четыре\n- пять\n- шесть";
    assert_eq!(structure_stats(text).list_items, 6);
}

#[test]
fn truncated_ending_is_detected() {
    assert!(is_truncated("Предложение обрывается на полу"));
    assert!(!is_truncated("Предложение закончено."));
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test rhythm`
Expected: FAIL

- [ ] **Шаг 3: Портировать `burstiness.rs` и `structure.rs`**

Правило в правило из `burstiness.py` и `structure.py`. Стандартное отклонение — **популяционное**: обе функции зовут `statistics.pstdev` (делитель `n`), а не `statistics.stdev` (`burstiness.py:91`, `structure.py:112`). Выборочное разошлось бы на каждом файле, а `cv_len` — главный показатель счёта. При `n < 2` Python подставляет `0.0`, при нулевом среднем `cv` тоже `0.0` — повторить ровно это, а не придумывать своё. Длинное тире считается по заглушенному тексту, а ритм по прозе — это уже решено в `analyze()`, здесь только метрики.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test rhythm`
Expected: PASS

- [ ] **Шаг 5: Добавить модули в харнесс**

Run: `python scripts/test_rust_parity.py --module rhythm --module structure`
Expected: PASS. Числа с плавающей точкой сравниваются с допуском 1e-9, а не по равенству строк.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/burstiness.rs rust/humanizer-core/src/structure.rs rust/humanizer-core/tests/rhythm.rs rust/humanizer-parity scripts/test_rust_parity.py
git commit -m "feat(rust): ритм предложений и структура документа"
```

---

### Task 6: Лексическое разнообразие и повторы

**Files:**
- Create: `rust/humanizer-core/src/lexical.rs`, `rust/humanizer-core/src/repeats.rs`
- Modify: `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/lexical.rs`

**Interfaces:**
- Consumes: `lang::ru::rules::FUNCTION_WORDS` и константы `lexical`/`repeats` (задача 2).
- Produces: `struct LexicalStats { tokens: usize, mattr: f64 }`, `lexical::lexical_stats(prose: &str) -> LexicalStats`, `lexical::lexical_tokens(text: &str) -> Vec<String>`; `struct RepeatStats { tokens: usize, phrases: Vec<String> }`, `repeats::repeat_stats(prose: &str) -> RepeatStats`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn tokenizer_is_deliberately_primitive() {
    // нижний регистр, ё → е, кириллица с внутренними дефисами; латиница и цифры не в счёт
    assert_eq!(lexical_tokens("Кто-то, Ещё 42 times"), vec!["кто-то", "еще"]);
}

#[test]
fn mattr_is_zero_below_window() {
    assert_eq!(lexical_stats("два слова").mattr, 0.0);
}

#[test]
fn repeated_phrase_between_paragraphs_is_found() {
    let text = "Мы планируем открыть офис в мае этого года.\n\nИтак: мы планируем открыть офис в мае этого года.";
    assert_eq!(repeat_stats(text).phrases.len(), 1);
}

// Review Focus 1: пустой текст
#[test]
fn empty_text_yields_zero_mattr_without_panic() {
    assert_eq!(lexical_stats("").mattr, 0.0);
    assert!(repeat_stats("").phrases.is_empty());
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test lexical`
Expected: FAIL

- [ ] **Шаг 3: Портировать `lexical.rs` и `repeats.rs`**

Токенизация в `lexical.rs` нарочно примитивная и повторена в `docs/scan.js` байт в байт — сверяться с ней. MATTR не округляется. В `repeats.rs` — цепочка из `REPEAT_N` словоформ дословно в двух разных абзацах, не меньше `REPEAT_MIN_CONTENT` знаменательных слов, заголовки и цитаты не в счёт.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test lexical`
Expected: PASS

- [ ] **Шаг 5: Добавить модули в харнесс**

Run: `python scripts/test_rust_parity.py --module lexical --module repeats`
Expected: PASS — MATTR до бита, фразы дословно.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/lexical.rs rust/humanizer-core/src/repeats.rs rust/humanizer-core/tests/lexical.rs rust/humanizer-parity scripts/test_rust_parity.py
git commit -m "feat(rust): лексическое разнообразие и повторы между абзацами"
```

---

### Task 7: Готовность текста к отправке

**Files:**
- Create: `rust/humanizer-core/src/readiness.rs`
- Modify: `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/readiness.rs`

**Interfaces:**
- Consumes: `markdown::mask_foreign` (задача 1), `lang::ru::rules::{READINESS, READINESS_LABELS, READINESS_ACTIONS}` (задача 2).
- Produces: `struct ReadinessHit { kind: String, span: Span, text: String }`, `readiness::readiness(text: &str) -> Vec<ReadinessHit>`, `readiness::lines(hits: &[ReadinessHit]) -> Vec<String>`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn unfilled_placeholder_is_found() {
    let hits = readiness("Переносим встречу на [укажите новую дату].");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, "placeholder");
    assert_eq!(hits[0].text, "[укажите новую дату]");
}

#[test]
fn chat_wrapper_line_is_found() {
    let hits = readiness("Вот вариант письма:\n\nДобрый день.\n\nХотите, я сделаю короче?");
    let kinds: Vec<&str> = hits.iter().map(|h| h.kind.as_str()).collect();
    assert_eq!(kinds, vec!["wrapper", "wrapper"]);
}

#[test]
fn markdown_link_definition_is_not_a_placeholder() {
    // [Телефон]: +7… — ссылочное определение, поле уже заполнено ниже
    assert!(readiness("Звоните [Телефон].\n\n[Телефон]: +7 999 000-00-00").is_empty());
}

#[test]
fn n_after_operator_is_arithmetic_not_a_field() {
    assert!(readiness("Итого = [n] дней").is_empty());
    assert!(!readiness("Срок [n] дней").is_empty());
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test readiness`
Expected: FAIL

- [ ] **Шаг 3: Портировать `readiness.rs`**

Из `editorial.py` берётся только `readiness()` с её таблицами, `_LINK_DEFINITION` и `_after_operator`. `context_review` и `review_spans` не портируются. Порядок выдачи — по возрастанию позиции, как в Python.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test readiness`
Expected: PASS

- [ ] **Шаг 5: Добавить модуль в харнесс**

Run: `python scripts/test_rust_parity.py --module readiness`
Expected: PASS — состав, позиции и ярлыки совпадают.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/readiness.rs rust/humanizer-core/tests/readiness.rs rust/humanizer-parity scripts/test_rust_parity.py
git commit -m "feat(rust): проверка готовности текста к отправке"
```

---

### Task 8: Морфология и измерение расхождения

**Files:**
- Create: `rust/humanizer-core/src/morphology.rs`, `rust/PARITY.md`
- Modify: `rust/humanizer-core/Cargo.toml`, `rust/humanizer-core/src/structure.rs`, `rust/humanizer-parity/src/main.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/morphology.rs`

**Interfaces:**
- Consumes: `segment::sentences` и токенизацию из задачи 4.
- Produces: `struct MorphStats { nouns: usize, verbs: usize, noun_verb_ratio: f64, nominalizations: usize, tokens: usize }`, `morphology::morph_stats(prose: &str) -> MorphStats`, `morphology::is_known(word: &str) -> bool`, `morphology::normal_form(word: &str) -> String`, `morphology::pos(word: &str) -> String`. Всё за фичей `morphology`; без неё модуль не компилируется, а `Report::unmeasured` содержит `"nominality"`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn verbal_forms_count_as_verbs() {
    // глаголы, инфинитивы, деепричастия и причастия — всё глагольное
    let s = morph_stats("Подводя итог, отмечу: команда работает и планирует расширяться.");
    assert!(s.verbs >= 3);
}

#[test]
fn nominal_text_has_high_ratio() {
    let s = morph_stats("Осуществление оптимизации процессов организации производства.");
    assert!(s.noun_verb_ratio > 2.5);
    assert!(s.nominalizations >= 3);
}

// Review Focus 1: пустой текст
#[test]
fn empty_text_has_zero_ratio() {
    let s = morph_stats("");
    assert_eq!(s.tokens, 0);
    assert_eq!(s.noun_verb_ratio, 0.0);
}

#[test]
fn feature_off_declares_unmeasured() {
    // проверяется сборкой: cargo test --no-default-features --features ru
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test morphology`
Expected: FAIL

- [ ] **Шаг 3: Подключить `rs-morphy4` и реализовать `morphology.rs`**

`MorphAnalyzer::default()` — встроенный словарь, создаётся один раз и живёт в `Scanner`. Глагольными считаются теги `VERB`, `INFN`, `GRND`, `PRTF`, `PRTS`; существительными — `NOUN`; отглагольные существительные — по суффиксам из `morphology.py`. Доделать ветку `title_case_headings` в `structure.rs`, которая требует `is_known` и тегов имён собственных (`Name`, `Surn`, `Geox`, `Orgn`, `Patr`).

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core --test morphology && cargo test -p humanizer-core --no-default-features --features ru`
Expected: PASS в обеих сборках.

- [ ] **Шаг 5: Измерить расхождение и записать его**

`python scripts/test_rust_parity.py --module morphology --report rust/PARITY.md` печатает по корпусу: совпадение `pos` и `normal_form` пословно, расхождение `noun_verb_ratio`, расхождение `title_case_headings`, медиану и максимум разницы в штрафе за номинальность.

Run: `python scripts/test_rust_parity.py --module morphology --report rust/PARITY.md`
Expected: отчёт получен. Если медиана расхождения в штрафе больше 1 балла — остановиться и вернуться к обсуждению (запасной ход из спецификации: запечь снимок `pymorphy3-dicts-ru` через `build.rs`), а не расширять допуск.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-core/src/morphology.rs rust/humanizer-core/src/structure.rs rust/humanizer-core/tests/morphology.rs rust/humanizer-core/Cargo.toml rust/PARITY.md scripts/test_rust_parity.py
git commit -m "feat(rust): морфология на rs-morphy4 и измеренное расхождение"
```

---

### Task 9: Счёт, публичный API и полный гейт паритета

**Files:**
- Create: `rust/humanizer-core/src/score.rs`
- Modify: `rust/humanizer-core/src/lib.rs`, `scripts/test_rust_parity.py`
- Test: `rust/humanizer-core/tests/scan.rs`

**Interfaces:**
- Consumes: всё из задач 1 и 3–8.
- Produces: публичный API крейта — `Scanner::ru() -> Scanner`, `Scanner::scan(&self, text: &str, genre: Genre) -> Report`, `enum Genre { Marketing, Academic, Legal, Fiction, News }`, `enum Band { Clean, Edit, Rewrite }`, `struct Report { score: u8, band: Band, penalties: Vec<(String, i32)>, notes: Vec<String>, genre: Genre, words: usize, hard_bans: Vec<MarkerHit>, markers: Vec<MarkerHit>, muted_by_genre: (usize, usize), readiness: Vec<ReadinessHit>, rhythm: RhythmStats, morph: Option<MorphStats>, structure: StructureStats, lexical: LexicalStats, repeats: RepeatStats, cyrillic: f64, warning: Option<String>, unmeasured: Vec<String> }`, конвертеры `Span::to_chars(&self, text: &str)` и `Span::to_utf16(&self, text: &str)`.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn clean_text_lands_in_clean_band() {
    let r = Scanner::ru().scan("Мы планируем открыть офис в мае. Адрес пришлём отдельно.", Genre::Marketing);
    assert_eq!(r.band, Band::Clean);
}

#[test]
fn slop_text_lands_in_rewrite_band() {
    let r = Scanner::ru().scan(
        "В современном мире стоит отметить, что данный подход является не просто решением, а стратегией.",
        Genre::Marketing);
    assert_eq!(r.band, Band::Rewrite);
    assert!(r.penalties.iter().any(|(reason, _)| reason.contains("бан")));
}

// Review Focus 5: текст не на русском
#[test]
fn english_text_warns_instead_of_panicking() {
    let r = Scanner::ru().scan("This is an English letter about the meeting tomorrow.", Genre::Marketing);
    assert!(r.warning.is_some());
    assert!(r.cyrillic < 0.3);
}

// Review Focus 1: пустой текст
#[test]
fn empty_text_scans_without_panic() {
    for text in ["", "   ", "\n"] {
        let r = Scanner::ru().scan(text, Genre::Marketing);
        assert_eq!(r.words, 0);
    }
}

// Review Focus 4: эмодзи и символы вне BMP
#[test]
fn spans_convert_to_utf16_without_splitting_surrogates() {
    let text = "🎯 Стоит отметить, что план готов.";
    let r = Scanner::ru().scan(text, Genre::Marketing);
    let span = &r.hard_bans[0].spans[0];
    assert!(text.is_char_boundary(span.start) && text.is_char_boundary(span.end));
    let utf16 = span.to_utf16(text);
    assert_eq!(utf16.start, text[..span.start].encode_utf16().count());
}

#[test]
fn unknown_genre_is_rejected() {
    // Genre — перечисление, неизвестный жанр не представим; строковый разбор живёт в CLI
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-core --test scan`
Expected: FAIL

- [ ] **Шаг 3: Портировать `score.rs`**

Правило в правило из `score.py`: пороги полос 85 и 60, штрафы за баны и маркеры, отдельный счёт категорий «Почерк модели» и «Обвязка чата», стерильность, стаккато, лексическое разнообразие (приглушено в `news`, `academic`, `legal`), номинальность. Строки `penalties` и `notes` берутся из сгенерированных констант и сравниваются дословно.

- [ ] **Шаг 4: Собрать публичный API в `lib.rs`**

`Scanner` держит скомпилированные регексы и анализатор морфологии, создаётся один раз. `scan` повторяет конвейер `scan_report()` из `__init__.py`: заглушенный текст для банов, проза для метрик, частотные пороги, жанровый фильтр, доля кириллицы, `readiness`. Без фичи `morphology` поле `morph` равно `None`, а `unmeasured` содержит `"nominality"`.

- [ ] **Шаг 5: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-core`
Expected: PASS во всех тестах крейта.

- [ ] **Шаг 6: Добить харнесс до полного гейта**

`--all` прогоняет корпус во всех пяти жанрах плюс 11 синтетических случаев из `SYNTHETIC` в `scripts/test_web_parity.py` (`markdown`, `ranges`, `idioms`, `copy_paste`, `sterile`, `lexical`, `repeats`, `abbr_end`, `numbered`, `md_link`, `dialog_slash`). Балл сравнивается так же, как в `test_web_parity.py:147-151`: ожидаемый пересобирается из штрафов без причины «номинальность», полоса считается по нему. Любое несовпадение полосы — падение.

Run: `python scripts/test_rust_parity.py --all`
Expected: PASS — 48 файлов × 5 жанров и 11 синтетических случаев.

- [ ] **Шаг 7: Коммит**

```bash
git add rust/humanizer-core/src/score.rs rust/humanizer-core/src/lib.rs rust/humanizer-core/tests/scan.rs scripts/test_rust_parity.py
git commit -m "feat(rust): счёт чистоты, публичный API и полный гейт паритета"
```

---

### Task 10: CLI

**Files:**
- Create: `rust/humanizer-cli/Cargo.toml`, `rust/humanizer-cli/src/main.rs`
- Modify: `rust/Cargo.toml`
- Test: `rust/humanizer-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `humanizer_core::{Scanner, Genre, Report}` (задача 9).
- Produces: бинарь `humanizer` с аргументами `source` (файл или `-`), `--json`, `--strict`, `--genre <marketing|academic|legal|fiction|news>`. `--before` появляется вместе с `facts.rs` на этапе 2 и сейчас не реализуется.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn json_output_matches_python_field_set() {
    let out = run(&["--json", "--genre", "legal", "fixtures/letter.txt"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    for key in ["score", "band", "penalties", "notes", "genre", "readiness", "words",
                "hard_bans", "hard_ban_count", "markers", "marker_count",
                "muted_by_genre", "rhythm", "morph", "structure", "lexical", "repeats"] {
        assert!(v.get(key).is_some(), "нет поля {key}");
    }
}

#[test]
fn strict_mode_exits_nonzero_on_hard_bans() {
    assert_ne!(run_status(&["--strict", "fixtures/slop.txt"]), 0);
    assert_eq!(run_status(&["--strict", "fixtures/clean.txt"]), 0);
}

#[test]
fn unknown_genre_is_rejected_with_message() {
    let err = run_stderr(&["--genre", "поэзия", "fixtures/letter.txt"]);
    assert!(err.contains("неизвестный жанр"));
}

#[test]
fn stdin_source_works() {
    assert!(run_stdin("Стоит отметить, что план готов.").contains("Стоит отметить"));
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd rust && cargo test -p humanizer-cli`
Expected: FAIL

- [ ] **Шаг 3: Реализовать `main.rs`**

Разбор аргументов без новых зависимостей — набор флагов маленький и фиксированный. Текстовый отчёт повторяет `scan.py`, JSON — состав полей `ScanReport.as_dict`. `--strict` в `scan.py` существует только как модификатор `--before`: без него `ap.error("--strict требует --before")` (`scan.py:111-112`), а с ним возвращает 2 при статусе `review_required` факт-замка. К хард-банам он отношения не имеет — первая редакция плана это выдумала. Раз `--before` вне v1, `--strict` без него обязан отвергаться ровно как в Python; свой смысл он получит вместе с `facts.rs` на этапе 2.

- [ ] **Шаг 4: Прогнать тесты, убедиться, что проходят**

Run: `cd rust && cargo test -p humanizer-cli`
Expected: PASS

- [ ] **Шаг 5: Сверить JSON с питоновским на корпусе**

Run: `python scripts/test_rust_parity.py --cli`
Expected: PASS — состав полей и значения совпадают с `scan.py --json` по контракту паритета.

- [ ] **Шаг 6: Коммит**

```bash
git add rust/humanizer-cli rust/Cargo.toml
git commit -m "feat(rust): CLI с аргументами и JSON как у scan.py"
```

---

### Task 11: Встраивание в thunderbolt

**Files (репозиторий `c:/dev/thunderbolt`, ветка форка):**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/humanizer.rs`
- Test: `src-tauri/src/humanizer.rs` (модульные тесты)

**Interfaces:**
- Consumes: `humanizer_core::{Scanner, Genre, Report}` по git-зависимости на тег форка humanizer-ru.
- Produces: Tauri-команда `humanizer_scan(text: String, genre: String) -> Result<ReportDto, String>`; `Scanner` создаётся один раз в состоянии приложения.

- [ ] **Шаг 1: Написать падающий тест**

```rust
#[test]
fn command_returns_report_for_russian_draft() {
    let state = HumanizerState::new();
    let dto = humanizer_scan_inner(&state, "Стоит отметить, что письмо готово.", "marketing").unwrap();
    assert!(dto.hard_bans.iter().any(|h| h.name == "Стоит отметить, что"));
}

#[test]
fn unknown_genre_returns_error_not_panic() {
    assert!(humanizer_scan_inner(&HumanizerState::new(), "текст", "поэзия").is_err());
}
```

- [ ] **Шаг 2: Прогнать тесты, убедиться, что падают**

Run: `cd src-tauri && cargo test humanizer`
Expected: FAIL

- [ ] **Шаг 3: Подключить крейт и реализовать команду**

`humanizer-core = { git = "...", tag = "..." , features = ["serde"] }`. `Scanner` живёт в `tauri::State` и создаётся при старте: словарь морфологии разбирается один раз. `ReportDto` — сериализуемое отражение `Report` со спанами в UTF-16, чтобы фронт мог подсветить места прямо в поле ввода.

- [ ] **Шаг 4: Прогнать тесты и проверить дерево зависимостей**

Run: `cd src-tauri && cargo test humanizer && cargo tree --duplicates | grep -E "regex|serde|base64|bit-set"`
Expected: PASS, новых дублирующихся версий по этим крейтам не появилось.

- [ ] **Шаг 5: Коммит**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/humanizer.rs src-tauri/src/lib.rs
git commit -m "feat: проверка черновика письма через humanizer-core"
```

---

### Task 12: PR в апстрим

**Files:**
- Create: `rust/README.md` (если не дописан в задаче 1), запись в `CHANGELOG.md`
- Modify: `README.md` (раздел про сканер — упоминание Rust-ядра)

- [ ] **Шаг 1: Прогнать всё, что есть в репозитории**

Run: `python scripts/lint_skill.py && python -m pytest scripts/ && python scripts/test_rust_parity.py --all && cd rust && cargo fmt --check && cargo clippy -- -D warnings && cargo test`
Expected: всё зелёное.

- [ ] **Шаг 2: Проверить, что Python-часть не изменилась в поведении**

Run: `git diff upstream/main --stat -- skills/ docs/scan.js docs/scan-rules.js`
Expected: пусто или только добавленный флаг `--rust` в `export_web_rules.py`.

- [ ] **Шаг 3: Открыть PR**

Описание: зачем ядро, что сгенерировано и чем это охраняется, таблица паритета и ссылка на `rust/PARITY.md`, два новых узла в дереве зависимостей, отдельная джоба CI.

- [ ] **Шаг 4: Коммит и пуш**

```bash
git add CHANGELOG.md README.md rust/README.md
git commit -m "docs: Rust-ядро сканера в README и CHANGELOG"
git push fork HEAD
```
