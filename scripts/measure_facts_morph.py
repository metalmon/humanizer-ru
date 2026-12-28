#!/usr/bin/env python3
"""Задача 1 этапа 2 (факт-замок): мерит расхождение морфологии на парах
до/после, прежде чем обещать точный паритет `added`/`lost`/`kept`/`ok`
между Python (`humanizer_metrics.facts`) и будущим Rust-портом.

Зачем. `facts.py` строит ключи фактов из `parse(low)[0]`: `normal_form`
(`_norm`), `is_known` и граммемы имени собственного (`_is_proper`,
`PROPER_TAGS`). Этап 1 измерил эти примитивы на корпусе (pos 98.3%,
normal_form 99.4%, is_known 100%) и записал в контракт *допуск* — потому
что `rs-morphy4` и `pymorphy3` ранжируют разборы независимо. Факт-замок
стадии 2 обещает `added`/`lost`/`kept`/`ok` ТОЧНО, без допуска. Этот скрипт
не пишет ни строчки продуктового кода — только меряет, выдержит ли это
обещание, на тех же данных, какими реально пользуются тесты.

Источник пар (решение задачи, не этого скрипта):
- `eval/corpus/raw/*.txt` ↔ `eval/corpus/humanized/*.txt` по совпадающим
  именам (семь пар, проверено заказчиком);
- встроенные случаи `scripts/test_editorial.py` и
  `scripts/test_facts_numbers.py` — импортом, не копией: эти файлы
  исполняются по-настоящему (`exec_module` + реальный запуск их
  `test_*`), а `diff_facts` на время прогона подменён обёрткой, которая
  только записывает пары `(before, after)` и возвращает настоящий
  результат — поведение тестов не меняется, читается лишь то, какими
  парами они реально пользуются. Итог теста (прошёл/упал) не проверяется:
  нужны пары, а не повторная проверка уже проверенного.

Что измеряется (послойно, см. `--report`):
1. `pos`/`normal_form`/`is_known` пословно на текстах пар — тот же цикл
   сравнения, что `scripts/test_rust_parity.py:generate_morphology_report`
   (вынесен в `_word_layer_counts`, чтобы не заводить второй измеритель
   того же самого, R2 `progress.md`), только источник случаев — пары, а
   не корпус.
2. Опознание имени собственного (`_is_proper`) пословно. Rust не отдаёт
   граммемы слова через `humanizer-parity` (это продуктовый код, которого
   эта задача не пишет), поэтому сравнение идёт на единственном
   измеримом рычаге ветки — `is_known`: Python-ветка `_is_proper`
   прогоняется дважды, один раз с `is_known` от `pymorphy3` (настоящее
   значение), другой раз с `is_known` от `rs-morphy4` (через
   `humanizer-parity --module morphology`), при равных `PROPER_TAGS`
   (ветка тегов слова не меняется — Rust её не предоставляет) и равном
   `at_start` (позиция в предложении, не морфология). Сама константа
   `PROPER_TAGS` сверена дословно с `structure.rs::PROPER_TAGS` (ревью
   задачи 2 этапа 2, R1 `progress.md`) — это НЕ куда генерируется, уже
   написана руками в обоих языках.
3. Сколько ключей `имя:…` и `число словами:…` разошлось бы, если бы Facts
   строился на Rust-примитивах (та же подстановка `is_known`/
   `normal_form`, тот же `_is_proper`/`_norm`, те же PROBABILITY/членство
   в `HARD_NUMERALS`).
4. Условие остановки (шаг 3 брифа): на скольких парах расхождение
   опознания имени собственного задевает слово, которого не было в
   «до» и которое появилось в «после» — единственный канал, которым
   расхождение морфологии может перевернуть `ok` (решение 1 дизайна).

Run: `python scripts/measure_facts_morph.py --report rust/PARITY-FACTS.md`
"""

from __future__ import annotations

import argparse
import importlib.util
import shutil
import sys
import types
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

import humanizer_metrics  # noqa: E402
from humanizer_metrics import facts as hm_facts  # noqa: E402
from humanizer_metrics import structure as hm_structure  # noqa: E402
from humanizer_metrics.facts import PROPER_TAGS, TOKEN_RE, _is_proper, _norm, _sentence_starts, extract_facts  # noqa: E402
from humanizer_metrics.markdown import strip_foreign  # noqa: E402
from humanizer_metrics.morphology import _is_cyrillic_word, get_morph  # noqa: E402
from razdel import tokenize as razdel_tokenize  # noqa: E402
from ru_plural import plural as ru_plural  # noqa: E402


def _load_module(path: Path, name: str) -> types.ModuleType:
    """Импорт файла как модуля (`exec_module`), а не копия его содержимого —
    то же самое правило и приём, что `test_rust_parity.py::_markdown_boundary_cases`
    применяет к `test_markers.py`."""
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    # `dataclass` ищет свой модуль через `sys.modules[cls.__module__]` — без
    # регистрации тут `test_rust_parity.py` падает на собственных
    # `@dataclass` (ModuleSpec и соседи) ещё на этапе exec_module.
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


TRP = _load_module(ROOT / "scripts" / "test_rust_parity.py", "_trp_for_facts_morph")


# --- Шаг 1: источник пар -----------------------------------------------


def _corpus_pairs() -> list[tuple[str, str, str]]:
    raw_dir, hum_dir = ROOT / "eval" / "corpus" / "raw", ROOT / "eval" / "corpus" / "humanized"
    raw_files = {p.name: p for p in raw_dir.glob("*.txt")}
    hum_files = {p.name: p for p in hum_dir.glob("*.txt")}
    common = sorted(set(raw_files) & set(hum_files))
    return [
        (f"corpus:{name}", raw_files[name].read_text(encoding="utf-8"), hum_files[name].read_text(encoding="utf-8"))
        for name in common
    ]


def _collect_embedded_pairs() -> list[tuple[str, str, str]]:
    """Пары `(before, after)`, которыми реально пользуются
    `scripts/test_editorial.py` и `scripts/test_facts_numbers.py`: подмена
    `diff_facts` перед исполнением этих файлов, затем настоящий прогон их
    `test_*`. Обёртка вызывает настоящий `diff_facts` и возвращает его
    результат — тесты видят то же поведение, исход (assert прошёл/упал)
    этот скрипт не проверяет и глушит: нужны только пары."""
    collected: list[tuple[str, str]] = []
    real_diff_facts = hm_facts.diff_facts

    def recorder(before, after, *a, **kw):
        collected.append((before, after))
        return real_diff_facts(before, after, *a, **kw)

    hm_facts.diff_facts = recorder
    humanizer_metrics.diff_facts = recorder
    try:
        for rel in ("test_editorial.py", "test_facts_numbers.py"):
            module = _load_module(ROOT / "scripts" / rel, f"_pairs_from_{rel}")
            for obj in vars(module).values():
                if isinstance(obj, type) and issubclass(obj, unittest.TestCase):
                    for name in dir(obj):
                        if name.startswith("test_"):
                            try:
                                getattr(obj(name), name)()
                            except Exception:
                                pass  # исход теста не нужен, нужны пары, которыми он пользовался
    finally:
        hm_facts.diff_facts = real_diff_facts
        humanizer_metrics.diff_facts = real_diff_facts

    unique_pairs = list(dict.fromkeys(collected))  # дедуп с сохранением порядка
    return [(f"embedded:{i:03d}", b, a) for i, (b, a) in enumerate(unique_pairs)]


def gather_pairs() -> list[tuple[str, str, str]]:
    corpus = _corpus_pairs()
    if len(corpus) < 7:
        raise SystemExit(f"[measure-facts] ✗ пар корпуса меньше семи: {len(corpus)}")
    pairs = corpus + _collect_embedded_pairs()
    if len(pairs) < 7:
        raise SystemExit(f"[measure-facts] ✗ пар меньше семи: {len(pairs)}")
    return pairs


# --- Токенизация facts.py, обнажённая для измерения ---------------------


def _fact_tokens(text: str) -> list[tuple[str, bool]]:
    """`(токен, at_start)` той же подготовкой текста, что `extract_facts`
    (код и URL вычищены бланками теми же `CODE_RE`/`URL_RE`), тем же
    `TOKEN_RE`/`_sentence_starts` — не копия классификации (`_is_proper`/
    `_norm` ниже вызываются готовыми из `facts.py`), только разбор на
    токены, который `extract_facts` не отдаёт наружу отдельным списком."""

    def blank(m):
        return "·" * len(m.group())

    body = hm_facts.CODE_RE.sub(blank, text)
    body = hm_facts.URL_RE.sub(blank, body)
    starts = {s + d for s in _sentence_starts(body) for d in (-1, 0, 1)}
    return [(m.group(0), m.start() in starts) for m in TOKEN_RE.finditer(body) if not m.group(0)[0].isdigit()]


# --- Запрос к Rust: is_known/normal_form/pos по конкретным строкам ------


def _rust_word_info(binary: Path, tmp_root: Path, words: set[str]) -> dict[str, dict]:
    """Один временный файл на слово (не документ целиком): нужна точная
    карта «строка → разбор Rust», а не поток токенов документа, который
    можно случайно рассогласовать с токенизацией `facts.py` (`TOKEN_RE` —
    не `razdel.tokenize`). Батчами по 250, чтобы не упереться в предел
    длины командной строки Windows (~32К символов)."""
    info: dict[str, dict] = {}
    words_list = sorted(words)
    sub = tmp_root / "facts-morph-words"
    sub.mkdir(parents=True, exist_ok=True)
    chunk = 250
    idx = 0
    for start in range(0, len(words_list), chunk):
        batch = words_list[start : start + chunk]
        paths = []
        for w in batch:
            p = sub / f"w_{idx}.txt"
            p.write_text(w, encoding="utf-8", newline="\n")
            paths.append(p)
            idx += 1
        by_file = TRP._run_binary(binary, "morphology", paths)
        for w, p in zip(batch, paths):
            entry = by_file.get(str(p))
            words_out = entry.get("words", []) if entry else []
            if len(words_out) != 1:
                raise SystemExit(
                    f"[measure-facts] ✗ слово {w!r}: ожидался один токен от humanizer-parity, "
                    f"получено {len(words_out)} — карта слово→разбор не определена однозначно"
                )
            info[w] = words_out[0]
    return info


def _needed_words(tokens: list[tuple[str, bool]]) -> set[str]:
    needed = set()
    for tok, _ in tokens:
        if tok[:1].isupper() and not tok.isascii():
            needed.add(tok.lower())
        needed.add(tok.lower().replace("ё", "е").strip("-"))
    return {w for w in needed if w and _is_cyrillic_word(w)}


# --- Rust-эквиваленты _is_proper/_norm: подстановка is_known/normal_form ----


def _reaches_rust_branch(tok: str) -> bool:
    """Истина ровно тогда, когда `_is_proper`/`_is_proper_rust` в принципе
    доходят до строки, которая читает `is_known` (из `pymorphy3` или
    `rs-morphy4` соответственно) — те же три отсечки, что в начале обеих
    функций, вынесенные отдельно, чтобы не гадать задним числом, какая
    доля заявленного знаменателя слоя 2/4 реально нагружает Rust-подстановку
    (ревью задачи 1, Important 1): токен со строчной буквы или латиница
    решают классификацию без обращения к морфологии вовсе, а граммемно
    опознанное имя собственное решает её одним и тем же питоновским
    разбором на обеих сторонах — `is_known` там попросту не читается."""
    if not tok[:1].isupper():
        return False
    if tok.isascii():
        return False
    p = get_morph().parse(tok.lower())[0]
    return not (PROPER_TAGS & set(p.tag.grammemes))


def _is_proper_rust(tok: str, at_start: bool, rust_info: dict[str, dict]) -> bool:
    """`_is_proper` (facts.py), но с `is_known` от `rs-morphy4` вместо
    `pymorphy3` — единственная подстановка, которую можно сделать БЕЗ
    продуктового кода (Rust не отдаёт граммемы слова через
    `humanizer-parity`, веткой `PROPER_TAGS & grammemes` пользуемся с
    разбора `pymorphy3` на обеих прогонках — см. doc-комментарий модуля,
    пункт 2)."""
    if not tok[:1].isupper():
        return False
    if tok.isascii():
        return True
    low = tok.lower()
    p = get_morph().parse(low)[0]
    if PROPER_TAGS & set(p.tag.grammemes):
        return True
    entry = rust_info.get(low)
    # `_needed_words` (и денаминатор `_rust_word_info`) включает ЛЮБОЙ
    # токен с заглавной буквы, не латиницу, независимо от граммем — он
    # обязан был уже запросить Rust про `low` раньше, чем мы сюда дошли.
    # Тихая подмена на `p.is_known` здесь превратила бы измерение в
    # сравнение Python с Python, если это условие когда-нибудь разойдётся
    # с `_needed_words` (ревью задачи 1, Minor): падать громко, не тихо.
    assert entry is not None, f"не запрошен Rust-разбор для {low!r} — денаминатор _needed_words разошёлся с веткой"
    if not entry["is_known"]:
        return True
    return not at_start


def _norm_rust(tok: str, rust_info: dict[str, dict]) -> str:
    """`_norm` (facts.py), но с `normal_form` от `rs-morphy4`. Для строк,
    которые Rust не распознал бы кириллическими (`is_cyrillic_word`
    отверг бы их и у `humanizer-parity`, запрашивать их — упасть на
    собственной проверке `_rust_word_info`), используется настоящая
    Python-лемма — латиница не несёт риска для `_is_proper` (её ветка
    `word.isascii()` решает классификацию без обращения к морфологии
    вообще), поэтому отсутствие Rust-сверки написания здесь не создаёт
    риска для `ok`, только для точного написания ключа (слой 3 ниже)."""
    low = tok.lower().replace("ё", "е").strip("-")
    entry = rust_info.get(low)
    if entry is None:
        return _norm(tok)
    return entry["normal_form"].replace("ё", "е")


def _reconstructed_hard_keys(tokens: list[tuple[str, bool]], rust_info: dict[str, dict]) -> set[str]:
    """`имя:…`/`число словами:…`, которые построил бы `extract_facts`,
    будь `_norm`/`_is_proper` на Rust-примитивах — та же ветка
    soft/claim/hard-numeral/proper, что в `extract_facts` (facts.py:272-285),
    применённая к подставленным значениям. Остальные классы фактов
    (число, величина, месяц, ссылка, код, оговорка, утверждение) эта
    задача не меряет: они не построены на `parse(low)[0]`."""
    keys: set[str] = set()
    for tok, at_start in tokens:
        norm = _norm_rust(tok, rust_info)
        if norm in hm_facts.SOFT_QUANTITIES or norm in hm_facts.CLAIM_WORDS:
            continue
        if norm in hm_facts.HARD_NUMERALS:
            keys.add("число словами:" + norm)
        elif _is_proper_rust(tok, at_start, rust_info):
            keys.add("имя:" + norm)
    return keys


def _real_hard_keys(text: str) -> set[str]:
    f = extract_facts(text)
    return {k for k in f.hard if k.startswith("имя:") or k.startswith("число словами:")}


# --- Измерение -------------------------------------------------------------


def measure(pairs: list[tuple[str, str, str]], binary: Path, tmp_root: Path) -> dict:
    morph = get_morph()

    # Слой 1: pos/normal_form/is_known пословно на текстах пар — то же
    # сравнение, что generate_morphology_report, расширенное с корпуса на
    # пары (R2 progress.md), без второго измерителя.
    texts: list[tuple[str, str]] = []  # (label, text) — обе стороны каждой пары
    for label, before, after in pairs:
        texts.append((f"{label}:до", before))
        texts.append((f"{label}:после", after))
    temp_paths = TRP._write_temp_cases(texts, tmp_root, "facts-morph-docs")
    morph_by_file = TRP._run_binary(binary, "morphology", temp_paths)

    pos_match = pos_total = lemma_match = lemma_total = known_match = known_total = 0
    length_mismatches: list[str] = []
    for (label, text), tf in zip(texts, temp_paths):
        rust_morph = morph_by_file.get(str(tf))
        if rust_morph is None:
            length_mismatches.append(f"{label}: нет ответа от humanizer-parity")
            continue
        # `strip_foreign` — то же, что `generate_morphology_report` и сам
        # Rust внутри ветки "morphology" (`main.rs`): без него разметка/эмодзи
        # дают разное число токенов на двух сторонах не из-за морфологии, а
        # из-за того, что одна сторона её не срезала.
        py_words = [t.text for t in razdel_tokenize(strip_foreign(text)) if _is_cyrillic_word(t.text)]
        rust_words = rust_morph.get("words", [])
        if len(py_words) != len(rust_words):
            length_mismatches.append(
                f"{label}: число кириллических токенов разошлось (py={len(py_words)}, rust={len(rust_words)})"
            )
            continue
        pm, pt, lm, lt, km, kt = TRP._word_layer_counts(py_words, rust_words, morph)
        pos_match += pm; pos_total += pt
        lemma_match += lm; lemma_total += lt
        known_match += km; known_total += kt

    # Слова, нужные Rust-стороне для слоёв 2-4 (is_proper/_norm подстановки).
    all_tokens: dict[str, list[tuple[str, bool]]] = {}  # label -> tokens
    needed: set[str] = set()
    for label, before, after in pairs:
        bt, at = _fact_tokens(before), _fact_tokens(after)
        all_tokens[label + ":до"] = bt
        all_tokens[label + ":после"] = at
        needed |= _needed_words(bt) | _needed_words(at)
    rust_info = _rust_word_info(binary, tmp_root, needed)

    # Слой 2: опознание имени собственного пословно, на ЦЕЛЕВЫХ токенах
    # (заглавная буква, не латиница — только там ветка `_is_proper` вообще
    # обращается к морфологии; остальные токены совпали бы тривиально и
    # раздули бы знаменатель без информации).
    proper_total = proper_match = proper_effective = proper_effective_match = 0
    proper_mismatches: list[tuple[str, str]] = []
    for label, tokens in all_tokens.items():
        for tok, at_start in tokens:
            if not (tok[:1].isupper() and not tok.isascii()):
                continue
            proper_total += 1
            effective = _reaches_rust_branch(tok)
            proper_effective += effective
            py_val = _is_proper(tok, at_start)
            rust_val = _is_proper_rust(tok, at_start, rust_info)
            if py_val == rust_val:
                proper_match += 1
                proper_effective_match += effective
            else:
                proper_mismatches.append((label, tok))

    # Слой 3: сколько ключей `имя:…`/`число словами:…` разошлось бы.
    key_total_by_prefix = {"имя:": 0, "число словами:": 0}
    key_diff_by_prefix = {"имя:": 0, "число словами:": 0}
    key_diff_examples: list[str] = []
    for label, before, after in pairs:
        for side, text in (("до", before), ("после", after)):
            py_keys = _real_hard_keys(text)
            rust_keys = _reconstructed_hard_keys(_fact_tokens(text), rust_info)
            for prefix in key_total_by_prefix:
                py_side = {k for k in py_keys if k.startswith(prefix)}
                rust_side = {k for k in rust_keys if k.startswith(prefix)}
                key_total_by_prefix[prefix] += len(py_side)
                diff = py_side ^ rust_side
                key_diff_by_prefix[prefix] += len(diff)
                for k in sorted(diff):
                    key_diff_examples.append(f"{label}:{side} [{k}]")

    # Слой 4 (условие остановки, шаг 3 брифа): среди слов «после», которых
    # не было в «до», расходится ли опознание имени собственного.
    # `new_word_total` считает КАЖДЫЙ такой токен (бриф спрашивает про
    # "слово в после, отсутствующее в до" без дополнительных условий), но
    # для подавляющего большинства из них (строчные, латиница, граммемно
    # опознанные) ответ не зависит от Rust вовсе — `new_word_effective`
    # считает только те, что реально доходят до ветки `is_known` (ревью
    # задачи 1, Important 1): это и есть настоящая проверенная популяция
    # стоп-условия, а не заявленный знаменатель.
    new_word_total = new_word_effective = 0
    risky: list[tuple[str, str]] = []
    for label, before, after in pairs:
        before_surface = {tok.lower() for tok, _ in _fact_tokens(before)}
        for tok, at_start in _fact_tokens(after):
            low = tok.lower()
            if low in before_surface:
                continue
            new_word_total += 1
            if _reaches_rust_branch(tok):
                new_word_effective += 1
            py_val = _is_proper(tok, at_start)
            rust_val = _is_proper_rust(tok, at_start, rust_info)
            if py_val != rust_val:
                risky.append((label, tok))

    proper_tags_match = PROPER_TAGS == hm_structure._PROPER_TAGS

    return {
        "n_pairs": len(pairs),
        "n_corpus_pairs": sum(1 for p in pairs if p[0].startswith("corpus:")),
        "n_embedded_pairs": sum(1 for p in pairs if p[0].startswith("embedded:")),
        "pos": (pos_match, pos_total),
        "lemma": (lemma_match, lemma_total),
        "known": (known_match, known_total),
        "length_mismatches": length_mismatches,
        "proper": (proper_match, proper_total),
        "proper_effective": (proper_effective_match, proper_effective),
        "proper_mismatches": proper_mismatches,
        "key_total_by_prefix": key_total_by_prefix,
        "key_diff_by_prefix": key_diff_by_prefix,
        "key_diff_examples": key_diff_examples,
        "new_word_total": new_word_total,
        "new_word_effective": new_word_effective,
        "risky": risky,
        "risky_pairs": len({label for label, _ in risky}),
        "proper_tags_match": proper_tags_match,
    }


def render_report(stats: dict) -> str:
    def pct(match: int, total: int) -> str:
        return f"{match}/{total} ({match / total * 100:.1f}%)" if total else "0/0 (н/д)"

    pm, pt = stats["pos"]
    lm, lt = stats["lemma"]
    km, kt = stats["known"]
    prm, prt = stats["proper"]
    prem, pret = stats["proper_effective"]

    lines = [
        "# Паритет Rust/Python: морфология фактов на парах (задача 1, этап 2)",
        "",
        f"Пар всего: **{stats['n_pairs']}** (корпус `eval/corpus/raw↔humanized`: "
        f"{stats['n_corpus_pairs']}; встроенные случаи `test_editorial.py`+"
        f"`test_facts_numbers.py`, импортом: {stats['n_embedded_pairs']}).",
        "Словарь: `rs-morphy4 0.1.3` (pymorphy 2.4, OpenCorpora) — тот же, что в "
        "`rust/PARITY.md` (задача 8, этап 1). Эталон: `pymorphy3` через "
        "`humanizer_metrics.facts`/`.morphology` — поведение Python не менялось.",
        "",
        "## Слой 1: примитивы разбора пословно (на текстах пар, не корпуса)",
        "",
        "| Слой | Результат | Знаменатель |",
        "|---|---|---|",
        f"| `pos` | {pct(pm, pt)} | кириллические токены (`razdel`) всех текстов пар (до+после) |",
        f"| `normal_form` | {pct(lm, lt)} | то же |",
        f"| `is_known` | {pct(km, kt)} | то же |",
        "",
    ]
    if stats["length_mismatches"]:
        lines += ["### Токенизация: тексты, где число токенов разошлось", ""]
        lines += [f"- {m}" for m in stats["length_mismatches"]]
        lines.append("")

    lines += [
        "## Слой 2: опознание имени собственного (`_is_proper`) пословно",
        "",
        f"`PROPER_TAGS` (`facts.py`) и `_PROPER_TAGS` (`structure.rs`) дословно совпадают: "
        f"**{'да' if stats['proper_tags_match'] else 'НЕТ'}** (ревью задачи 2 этапа 2, R1 `progress.md`).",
        "",
        "Методика (решение 1 дизайна: Rust не отдаёт граммемы слова через "
        "`humanizer-parity` — это продуктовый код, которого эта задача не пишет). "
        "`_is_proper` прогнан дважды на одном и том же токене: с `is_known` от "
        "`pymorphy3` (настоящее значение Python) и с `is_known` от `rs-morphy4` "
        "(запрос к `humanizer-parity --module morphology` на точную строку "
        "`word.lower()`), при равной ветке `PROPER_TAGS & grammemes` (берётся с "
        "разбора `pymorphy3` на ОБЕИХ прогонках — у Rust эта ветка не измерена "
        "независимо, см. «Что не измерено» ниже) и равном `at_start` (позиция в "
        "предложении, не морфология).",
        "",
        "**Оговорка про само поле `is_known` (перекрёстная ссылка на "
        "`rust/PARITY.md:110`, задача 8 этапа 1).** Слои 2 и 4 этого отчёта "
        "целиком опираются на то, что значение `is_known`, которое отдаёт "
        "`humanizer-parity`, — это `MorphAnalyzer::word_is_known()` "
        "(точное словарное совпадение), а НЕ `first_parse().is_known` "
        "отдельного разбора. На корпусе этапа 1 оба дали одинаковые 100%, но "
        "тождественность установлена эмпирически, а не доказана — "
        "расхождение между ними возможно (см. doc-комментарий "
        "`morphology.rs::is_known`).",
        "",
        "**Важно про знаменатель (ревью задачи 1, Important 1).** `_is_proper` и "
        "`_is_proper_rust` замыкаются ОДИНАКОВО до чтения `is_known`, если токен "
        "со строчной буквы (обе сразу `False`) или граммемно опознан как имя "
        "собственное (обе `True` через один и тот же питоновский разбор) — "
        "подстановка Rust в этих случаях ничего не проверяет, что бы ни вернул "
        "`rs-morphy4`. Действующий знаменатель — только токены, которые реально "
        "доходят до строки, читающей `is_known`.",
        "",
        f"| Слой | Результат (заявленный знаменатель) | Результат (действующий знаменатель) |",
        "|---|---|---|",
        f"| `_is_proper` (ветка `is_known`) | {pct(prm, prt)} — все токены с заглавной "
        f"буквы, не латиница | {pct(prem, pret)} — реально дошли до чтения `is_known` "
        "(заглавная + не латиница + граммемы `pymorphy3` НЕ дали `PROPER_TAGS`) |",
        "",
    ]
    if stats["proper_mismatches"]:
        lines += ["### Слова, где опознание разошлось", ""]
        lines += [f"- {label}: «{word}»" for label, word in stats["proper_mismatches"]]
        lines.append("")

    kt_, kd_ = stats["key_total_by_prefix"], stats["key_diff_by_prefix"]
    lines += [
        "## Слой 3: сколько ключей фактов разошлось бы",
        "",
        "Ключи `extract_facts` пересобраны с Rust-примитивами (`_norm`/`_is_proper` "
        "с подставленными `normal_form`/`is_known`) и сверены с настоящими "
        "ключами Python по каждому тексту (до и после всех пар по отдельности). "
        "Знаменатель — сумма по всем текстам (не число уникальных лемм: одна и "
        "та же лемма, встретившаяся в N текстах, считается N раз).",
        "",
        "| Префикс ключа | Разошлось | Ключей Python (знаменатель) |",
        "|---|---|---|",
        f"| `имя:` | {kd_['имя:']} | {kt_['имя:']} |",
        f"| `число словами:` | {kd_['число словами:']} | {kt_['число словами:']} |",
        "",
        f"Знаменатель `имя:` мал и честно беден настоящими именами: в сырых "
        "файлах `eval/corpus/raw` таких ключей нет вовсе (маркетинговые "
        "тексты без названий и имён), в `eval/corpus/humanized` — 2; "
        "остальные приходят из встроенных случаев (`Анна`, `Борис` и т.п.). "
        "Это не подогнанный, а реальный состав корпуса — на нём и мерено. "
        f"Главный сигнал о риске для `ok` — слой 2 ({pret} "
        f"{ru_plural(pret, 'токен', 'токена', 'токенов')}, реально нагрузивших "
        f"Rust-подстановку, из {prt} заявленных) и слой 4 ниже, а не этот "
        "маленький знаменатель сам по себе.",
        "",
    ]
    if stats["key_diff_examples"]:
        lines += ["### Разошедшиеся ключи", ""]
        lines += [f"- {ex}" for ex in stats["key_diff_examples"]]
        lines.append("")

    lines += [
        "## Слой 4 (условие остановки, шаг 3 брифа): риск для `ok`",
        "",
        "`ok` может перевернуться только там, где расходится опознание слова "
        "как имени собственного И это слово появилось в «после», которого не "
        f"было в «до» (решение 1 дизайна). Проверено **{stats['new_word_total']}** "
        f"{ru_plural(stats['new_word_total'], 'слово', 'слова', 'слов')} «после», "
        "отсутствующих в «до» (по совпадению написания, без учёта регистра) — "
        "это заявленный знаменатель брифа.",
        "",
        "**Действующий знаменатель (ревью задачи 1, Important 1).** Как и в "
        "слое 2, большинство из них (строчные, латиница, граммемно опознанные) "
        "не читают `is_known` вовсе — обе стороны решают их одинаковой "
        f"питоновской веткой до какого-либо обращения к Rust. Из "
        f"{stats['new_word_total']} реально дошли до ветки, зависящей от "
        f"`is_known` из Rust: **{stats['new_word_effective']}**.",
        "",
    ]
    if stats["risky"]:
        lines += [
            f"**НЕНУЛЕВОЕ число расхождений: {len(stats['risky'])} слов на "
            f"{stats['risky_pairs']} парах из {stats['n_pairs']}.** Остановка по "
            "брифу (шаг 4, вопрос «на скольких парах») — решение о запасном "
            "ходе (снимок словаря через `build.rs`) принимает заказчик.",
            "",
            "Пары и слова:",
            "",
        ]
        lines += [f"- {label}: «{word}»" for label, word in stats["risky"]]
        lines.append("")
    else:
        # После предлога «из» — родительный падеж управляется предлогом, а не
        # числительным: «из 64 слов» верно при любом счётчике (см.
        # `ru_plural.py`, doc-комментарий модуля), форма не согласуется по
        # one/few/many.
        lines += [
            f"Расхождений: **0** из {stats['new_word_total']} слов, из которых до "
            f"зависящей от Rust ветки дошли {stats['new_word_effective']}. "
            "Условие остановки не сработало (0 пар с расхождением).",
            "",
        ]

    lines += [
        "## Что не измерено этой задачей",
        "",
        "- Ветка `PROPER_TAGS & set(p.tag.grammemes)` сравнивается не "
        "независимо: Rust-сторона `_is_proper` в этом измерении берёт "
        "граммемы с разбора `pymorphy3`, не с `rs-morphy4` — "
        "`humanizer-parity` не отдаёт граммемы слова наружу (это уже был бы "
        "продуктовый код, задача 1 его не пишет). Единственный "
        "подтверждённый факт о ней — сам список тегов (`Name/Surn/Geox/"
        "Orgn/Patr`) дословно совпадает между `facts.py` и `structure.rs` "
        "(см. слой 2 выше).",
        "- Для токенов латиницы (`tok.isascii()`) `_is_proper` решает "
        "классификацию без обращения к морфологии вовсе — Rust-запрос для "
        "них не нужен и не делался; точное написание леммы такого токена "
        "(слой 3) при отсутствии Rust-ответа взято из Python (см. "
        "`_norm_rust`), риска для `ok` это не создаёт ровно по той же причине.",
        "- Другие классы фактов (число, величина, месяц, ссылка, код, "
        "оговорка, утверждение, цитата, разметка, перестановка чисел) не "
        "построены на `parse(low)[0]` и этой задачей не меряются.",
        "",
    ]
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path, required=True, help="куда писать послойный отчёт")
    args = parser.parse_args()

    cargo = shutil.which("cargo")
    if not cargo:
        print("[measure-facts] ✗ cargo не найден — измерение требует humanizer-parity")
        return 1

    pairs = gather_pairs()
    print(f"[measure-facts] пар найдено: {len(pairs)} "
          f"(корпус: {sum(1 for p in pairs if p[0].startswith('corpus:'))}, "
          f"встроенные: {sum(1 for p in pairs if p[0].startswith('embedded:'))})")

    binary = TRP.build_binary(cargo)
    tmp_root = ROOT / "eval" / "out" / "facts_morph"
    stats = measure(pairs, binary, tmp_root)

    report = render_report(stats)
    # Раздел задачи 7 (гейт паритета на парах) ведётся руками и живёт в том
    # же файле ВЫШЕ этого заголовка — перегенерация обязана его сохранить,
    # иначе повторный прогон молча стёр бы раздел задачи 7 вместе с тем,
    # что в нём записано (та же защита, что `generate_morphology_report`
    # уже делает для `rust/PARITY.md` — гигиена, найденная при работе над
    # задачей 8 этапа 2, почему это не в коммите задачи 8: ортогонально её
    # содержательной правке, чинится отдельно, чтобы ревью отличало одно
    # от другого).
    head = ""
    if args.report.exists():
        existing = args.report.read_text(encoding="utf-8")
        marker = report.split("\n", 1)[0]
        if marker not in existing:
            # Молчаливая подстановка пустого head стёрла бы раздел задачи 7
            # вместе с его содержимым — тот самый класс тихой потери,
            # который этот проект ловит везде. Лучше упасть.
            raise SystemExit(
                f"[measure-facts] ✗ в {args.report} не найден заголовок {marker!r}: "
                "перегенерация стёрла бы разделы, которые ведутся руками"
            )
        head = existing[: existing.index(marker)]
    args.report.write_text(head + report, encoding="utf-8")
    print(f"[measure-facts] отчёт записан: {args.report}")

    if stats["risky"]:
        print(f"[measure-facts] ⛔ условие остановки сработало: {len(stats['risky'])} расхождений, см. отчёт")
        return 1
    print("[measure-facts] OK — условие остановки не сработало")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
