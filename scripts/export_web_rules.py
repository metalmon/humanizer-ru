#!/usr/bin/env python3
"""Экспорт правил сканера для браузерной версии: docs/scan-rules.js.

Онлайн-аудит на сайте считает те же баны, маркеры и штрафы, что scan.py, но
на JavaScript. Чтобы веб не стал вторым расходящимся сканером, правила не
переписываются руками: этот скрипт читает markers.py, score.py, burstiness.py,
structure.py, lexical.py и repeats.py и печатает их в один JS-файл. В CI стоит `--check`:
если файл в репозитории отличается от свежего экспорта, сборка падает.

Что переводится из Python-регулярок в JavaScript (флаги `iu`):
- `\\b` в Python знает кириллицу, в JS только ASCII. Заменяется на явную
  границу через lookaround по `\\p{L}\\p{N}_`, в любой позиции паттерна.
- `\\w` в Python это буквы/цифры/подчёркивание любого алфавита, в JS ASCII.
  Заменяется на класс `[\\p{L}\\p{N}_]`; внутри `[...]` не встречается, скрипт
  это проверяет.
- Локальных флагов `(?-i:...)` нет в части браузеров. Паттерн с ними уходит
  с флагами `gu` (регистрозависимо): группа `(?-i:X)` становится `(?:X)`, а
  буквы вне таких групп раскрываются в пары `[аА]`. Классы `[...]` вне
  `(?-i:...)` в таком паттерне скрипт не переводит и падает. Паритет
  проверяет scripts/test_web_parity.py на корпусе.
Литеральные фразы уходят как есть, экранирует их уже JS.

Второй выход, `--rust`, печатает rust/humanizer-core/src/lang/ru/rules.rs —
тот же принцип, но правок над Python-регулярками ровно две (fancy-regex
юникодный по \\b/\\w, как и Python re, в отличие от JS): `(?i)` в начало
каждого паттерна (Python компилирует всё под re.IGNORECASE) и `\\n` -> `\\r?\\n`
вне символьных классов (текст хоста может прийти с CRLF, спаны считаются по
исходной строке). Литералы SCANNER уходят неэкранированными, экранирует Rust.

Использование:
  python scripts/export_web_rules.py            # перезаписать docs/scan-rules.js
  python scripts/export_web_rules.py --check    # гейт: файл актуален?
  python scripts/export_web_rules.py --rust            # перезаписать rules.rs
  python scripts/export_web_rules.py --rust --check    # гейт: rules.rs актуален?
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

# Консоль Windows (cp1252, cp1251) не печатает кириллицу и ✓/✗: скрипт пишет UTF-8.
for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

from humanizer_metrics import (burstiness, context_review, editorial, facts, lexical, markdown, markers,  # noqa: E402
                                morphology, repeats, score, structure)
from humanizer_metrics import NON_RUSSIAN_SHARE, NON_RUSSIAN_WARNING  # noqa: E402

OUT = ROOT / "docs" / "scan-rules.js"
OUT_RUST = ROOT / "rust" / "humanizer-core" / "src" / "lang" / "ru" / "rules.rs"

# Граница слова, одинаковая для начала и конца: слева буква и справа нет,
# либо слева нет и справа буква.
JS_BOUNDARY = r"(?:(?<=[\p{L}\p{N}_])(?![\p{L}\p{N}_])|(?<![\p{L}\p{N}_])(?=[\p{L}\p{N}_]))"
JS_WORD = r"[\p{L}\p{N}_]"


def js_rule(pattern: str) -> dict:
    """{"re": ..., "flags": ...} для одной Python-регулярки."""
    if "(?-i:" in pattern:
        return {"re": py_to_js(case_sensitive_js(pattern)), "flags": "gu"}
    return {"re": py_to_js(pattern)}


def case_sensitive_js(pattern: str) -> str:
    """Python-регулярка с локальными `(?-i:...)` под флагом IGNORECASE как
    регистрозависимая JS-регулярка: внутри групп `(?-i:...)` всё как есть, вне
    их каждая буква раскрыта в `[аА]`. Нумерация захватов не меняется."""
    out: list[str] = []
    i, strict = 0, []  # strict: глубины скобок, на которых открыта (?-i:
    depth = 0
    while i < len(pattern):
        c = pattern[i]
        if c == "\\":
            out.append(pattern[i:i + 2])
            i += 2
            continue
        if pattern.startswith("(?-i:", i):
            depth += 1
            strict.append(depth)
            out.append("(?:")
            i += 5
            continue
        if c == "[":
            end = i + 1
            while pattern[end] != "]":
                end += 2 if pattern[end] == "\\" else 1
            if not strict:
                raise SystemExit(f"[export] класс [...] вне (?-i:...): {pattern!r}")
            out.append(pattern[i:end + 1])
            i = end + 1
            continue
        if c == "(":
            depth += 1
        elif c == ")":
            if strict and strict[-1] == depth:
                strict.pop()
            depth -= 1
        if not strict and c.lower() != c.upper():
            out.append(f"[{c.lower()}{c.upper()}]")
        else:
            out.append(c)
        i += 1
    return "".join(out)


def py_to_js(pattern: str) -> str:
    if "(?-i" in pattern or "(?i" in pattern:
        raise SystemExit(f"[export] локальные флаги без перевода: {pattern!r}")
    # \w внутри класса символов менять нельзя (получится вложенный класс).
    depth = 0
    i = 0
    while i < len(pattern):
        c = pattern[i]
        if c == "\\":
            if pattern[i + 1] in "wb" and depth > 0:
                raise SystemExit(f"[export] \\{pattern[i + 1]} внутри [...]: {pattern!r}")
            i += 2
            continue
        if c == "[":
            depth += 1
        elif c == "]" and depth:
            depth -= 1
        i += 1
    out = pattern.replace(r"\b", JS_BOUNDARY).replace(r"\w", JS_WORD)
    return out


def scanner_rules() -> dict[str, list[dict]]:
    cats: dict[str, list[dict]] = {}
    for cat, phrases in markers.SCANNER.items():
        rows = []
        for phrase in phrases:
            if isinstance(phrase, tuple):
                rows.append({"label": phrase[0], **js_rule(phrase[1])})
            elif phrase.startswith("re:"):
                rows.append({"label": phrase[3:], **js_rule(phrase[3:])})
            else:
                rows.append({"label": phrase, "lit": phrase})
        cats[cat] = rows
    return cats


def build() -> dict:
    return {
        "generated_by": "scripts/export_web_rules.py",
        "hard_bans": [{"name": n, **js_rule(p)} for n, p in markers.HARD_BANS],
        "freq_bans": markers.FREQ_BANS,
        "scanner": scanner_rules(),
        "review": {k: py_to_js(v) for k, v in editorial.REVIEW_RULES.items()},
        "context_review": {
            "patterns": {k: py_to_js(v) for k, v in context_review.PATTERNS.items()},
            "commands": context_review.COMMANDS,
            "messages": context_review.MESSAGES,
        },
        "time_pattern": py_to_js(facts.TIME_RE.pattern),
        "time_units": facts.TIME_UNITS,
        "day_kind": facts.DAY_KIND,
        "readiness": {k: py_to_js(v) for k, v in editorial.READINESS.items()},
        "genre_muted_bans": {g: sorted(v) for g, v in markers.GENRE_MUTED_BANS.items()},
        "genre_muted_categories": {g: sorted(v) for g, v in markers.GENRE_MUTED_CATEGORIES.items()},
        "genres": list(markers.GENRES),
        "score": {
            "em_dash_name": score.EM_DASH_NAME,
            "copy_paste_category": score.COPY_PASTE_CATEGORY,
            "signature_category": score.SIGNATURE_CATEGORY,
            "signature_first": score.SIGNATURE_FIRST,
            "signature_next": score.SIGNATURE_NEXT,
            "signature_max": score.SIGNATURE_MAX,
            "chat_wrap_category": score.CHAT_WRAP_CATEGORY,
            "chat_wrap_each": score.CHAT_WRAP_EACH,
            "chat_wrap_max": score.CHAT_WRAP_MAX,
            "band_clean": score.BAND_CLEAN,
            "band_edit": score.BAND_EDIT,
            "cv_human_target": burstiness.CV_HUMAN_TARGET,
            "density_min_words": score.DENSITY_MIN_WORDS,
            "para_cv_ai": structure.PARA_CV_AI,
            "para_min_count": structure.PARA_MIN_COUNT,
            "listicle_share_ai": structure.LISTICLE_SHARE_AI,
            "listicle_min_items": structure.LISTICLE_MIN_ITEMS,
            "human_zero_share": list(score.HUMAN_ZERO_SHARE),
            "sterile_min_words": score.STERILE_MIN_WORDS,
            "staccato_max_words": burstiness.STACCATO_MAX_WORDS,
            "staccato_min_run": burstiness.STACCATO_MIN_RUN,
            "staccato_penalty": score.STACCATO_PENALTY,
            "staccato_penalty_max": score.STACCATO_PENALTY_MAX,
            "nv_target": morphology.NV_TARGET,
            "nv_max_penalty": score.NV_PENALTY_MAX,
            "lex_window": lexical.LEX_WINDOW,
            "lex_max_tokens": lexical.LEX_MAX_TOKENS,
            "lex_min_tokens": lexical.LEX_MIN_TOKENS,
            "lex_threshold": score.LEX_THRESHOLD,
            "lex_slope": score.LEX_SLOPE,
            "lex_penalty_max": score.LEX_PENALTY_MAX,
            "lex_muted_genres": sorted(score.LEX_MUTED_GENRES),
        },
        "markdown": {"quote_max_words": markdown.QUOTE_MAX_WORDS, "gap": markdown.GAP},
        "repeats": {
            "n": repeats.REPEAT_N,
            "max_tokens": repeats.REPEAT_MAX_TOKENS,
            "min_content": repeats.REPEAT_MIN_CONTENT,
            "min_phrases": repeats.REPEAT_MIN_PHRASES,
            "show": score.REPEAT_SHOW,
            "function_words": sorted(repeats.FUNCTION_WORDS),
        },
    }


# --- Экспорт для Rust: rust/humanizer-core/src/lang/ru/rules.rs -----------
# Та же цель, что у JS-экспорта (один источник правды), но перевод проще: в
# fancy-regex/regex \b и \w юникодные, как в Python re, разворачивать их не
# нужно. Решения задачи 2 (.superpowers/sdd/2026-12-27-humanizer-rust-core/
# task-2-brief.md): ровно ДВЕ правки паттерна, литералы SCANNER печатаются
# неэкранированными с пометкой MarkerKind::Literal (экранирует Rust в задаче 3).
def pattern_flags(p: re.Pattern) -> str:
    """Флаги скомпилированного Python-паттерна в порядке i/m/s — том же
    порядке, что rust_pattern печатает их в префиксе (?...). ASCII/UNICODE
    не печатаются: fancy-regex юникодный по \\b/\\w без отдельного флага,
    как и Python re (см. docstring модуля)."""
    f = p.flags
    out = ""
    if f & re.IGNORECASE:
        out += "i"
    if f & re.MULTILINE:
        out += "m"
    if f & re.DOTALL:
        out += "s"
    return out


# Каждый вызов rust_pattern() добавляет сюда свой результат — ровно те
# строки, что реально печатаются в rules.rs как регекс (а не как фраза или
# фрагмент). build_rust() очищает список в начале и забирает копию в конце
# своего литерала (решение ревью задачи 2: постоянный Rust-тест обходит
# результат через сгенерированную константу ALL_PATTERNS, а не через
# хардкоженный в тесте список имён — тогда новый вызов rust_pattern() в
# любом будущем расширении генератора сам попадает под компиляционную
# проверку, вместо списка, который забудут пополнить).
ALL_RUST_PATTERNS: list[str] = []


def rust_pattern(pattern: str, flags: str = "i") -> str:
    """(?flags) в начало и \\n -> \\r?\\n вне символьных классов [...] — только
    для РЕГЕКСОВ. Литеральные фразы (MarkerKind::Literal) через эту функцию
    не проходят, их печатает rust_str() как есть.

    `flags` повторяет НАБОР флагов места вызова в Python, не добавку к
    умолчанию: по умолчанию "i" — ровно то, что несут HARD_BANS/MARKERS
    (их реальный вызывающий, `markers.py:_find_all`, зовёт только с
    `re.IGNORECASE`). У READINESS другой вызывающий (`editorial.py:79`:
    `re.IGNORECASE | re.MULTILINE`) — паттерны `wrapper`/`note` заякорены
    `^...$` и без (?m) совпадут только на границах всего текста, поэтому
    READINESS печатается с flags="im". `_LINK_DEFINITION`
    (`editorial.py:17-20`, `re.M` БЕЗ `re.IGNORECASE`) печатается с
    flags="m" — единственный регистрозависимый паттерн этого модуля.

    flags="" (пустая строка, R5 ревью задачи 2) — паттерн без единого
    флага Python (`TOKEN_RE`/`NUMBER_RE`/`QUOTE_RE` из facts.py: ни
    `re.IGNORECASE`, ни `re.MULTILINE`, ни `re.DOTALL`). Префикс `(?...)`
    в этом случае не печатается вовсе: `(?)` — невалидный синтаксис и для
    Python re, и для fancy-regex, а голый паттерн без флагов уже значит
    то же самое в обоих — регистрозависимо, `.` не берёт `\\n`, `^`/`$`
    только по границам всей строки.

    `_LINK_DEFINITION` — единственный источник, где Python САМ уже пишет
    `\\r?\\n`/`\\r?$` руками (остальные паттерны — только голый `\\n`/`$`,
    это Python может себе позволить: `Path.read_text()` сам схлопывает
    CRLF в LF, см. doc-комментарий `test_rust_parity.py`). Без проверки
    `out[-2:] == ["\\r", "?"]` слепая подстановка задвоила бы готовое
    `\\r?` перед таким `\\n` в `\\r?\\r?\\n` — не баг семантики (оба `\\r?`
    необязательны, с одним `\\r` в исходном тексте матч не меняется), но
    напечатанный паттерн перестал бы быть узнаваемо тем же текстом, что
    `_LINK_DEFINITION.pattern` в Python."""
    out: list[str] = []
    depth = 0
    i = 0
    while i < len(pattern):
        c = pattern[i]
        if c == "\\":
            nxt = pattern[i + 1] if i + 1 < len(pattern) else ""
            if nxt == "n" and depth == 0:
                out.append(r"\n" if out[-2:] == ["\\r", "?"] else r"\r?\n")
            else:
                out.append(pattern[i:i + 2])
            i += 2
            continue
        if c == "[":
            depth += 1
        elif c == "]" and depth:
            depth -= 1
        out.append(c)
        i += 1
    prefix = f"(?{flags})" if flags else ""
    result = prefix + "".join(out)
    ALL_RUST_PATTERNS.append(result)
    return result


# rustc отказывается компилировать литерал (в том числе raw-строку — там
# вообще нет экранирования) с кодпоинтом Bidi_Control без \u{...}
# (text_direction_codepoint_in_literal), а clippy -D warnings банит в литерале
# и прочие невидимые (clippy::invisible_characters: ZERO WIDTH, BOM, word
# joiner, Mongolian vowel separator...). Один паттерн markers.py ("невидимые
# символы") как раз их перечисляет — экранируем точечно, остальной текст нет.
# Категория Cf (Format) покрывает весь этот список разом; добавляем отдельно
# только NNBSP (U+202F) — он Zs, но тоже невидимый по сути (тонкий пробел).
def _needs_escape(c: str) -> bool:
    return unicodedata.category(c) == "Cf" or ord(c) == 0x202F


def rust_str(s: str) -> str:
    """Rust-строка для содержимого s. Почти всегда raw r"..."/r#"..."#/... с
    минимальным числом #, которого хватает содержимому (кавычки, решётки,
    юникод берутся как есть). Если встретился невидимый/bidi-символ — raw тут
    не годится (экранировать нечем), печатается обычная строка с \\u{...}."""
    if any(_needs_escape(c) for c in s):
        out = []
        for c in s:
            if c == "\\":
                out.append("\\\\")
            elif c == '"':
                out.append('\\"')
            elif _needs_escape(c):
                out.append(f"\\u{{{ord(c):x}}}")
            else:
                out.append(c)
        return '"' + "".join(out) + '"'
    n = 0
    while ("\"" + "#" * n) in s:
        n += 1
    h = "#" * n
    return f'r{h}"{s}"{h}'


def rust_markers() -> list[tuple[str, str, str, str]]:
    """(категория, имя, паттерн-или-фраза, MarkerKind) — те же три ветки, что
    markers.py:scan_markers (строки 555-573): кортеж и "re:"-строка — регекс,
    остальное — литеральная фраза (в Python экранируется re.escape, здесь нет)."""
    rows: list[tuple[str, str, str, str]] = []
    for cat, phrases in markers.SCANNER.items():
        for phrase in phrases:
            if isinstance(phrase, tuple):
                label, pat = phrase
                rows.append((cat, label, rust_pattern(pat), "Regex"))
            elif phrase.startswith("re:"):
                pat = phrase[3:]
                rows.append((cat, pat, rust_pattern(pat), "Regex"))
            else:
                rows.append((cat, phrase, phrase, "Literal"))
    return rows


def build_rust() -> dict:
    """Дерево для rules.rs. Группы из решения 1 брифа задачи 2 этапа 1
    (hard_bans, markers, freq_bans, genre_muted_bans, genre_muted_categories,
    genres, readiness + function_words), плюс модули констант score/
    burstiness/structure/lexical/repeats/markdown (решение 1) и morphology +
    non_russian_* (решение 2 — значения, которые docs/scan.js и hints.js
    прописывают руками).

    Задача 2 этапа 2 (факт-замок, .superpowers/sdd/2026-12-28-
    humanizer-rust-facts/task-2-brief.md) отменяет снятое решение: review
    (REVIEW_RULES + PROBABILITY), context_review (PATTERNS/COMMANDS/
    MESSAGES) и time_*/day_kind из facts.py теперь экспортируются — ими
    пользуются задачи 3-6 того же этапа. PROPER_TAGS не печатается: пять тегов
    OpenCorpora уже объявлены руками в structure.rs (словарная зависимость,
    не калибровка проекта), а не второй копией того же текста."""
    # Очищаем перед сборкой: build_rust() может быть вызван несколько раз за
    # один процесс (test_export_rust.py зовёт его из разных проверок), и без
    # очистки ALL_RUST_PATTERNS накапливал бы дубликаты между вызовами.
    ALL_RUST_PATTERNS.clear()
    return {
        "hard_bans": [(n, rust_pattern(p)) for n, p in markers.HARD_BANS],
        "markers": rust_markers(),
        "freq_bans": sorted(markers.FREQ_BANS.items()),
        "genre_muted_bans": [(g, sorted(v)) for g, v in sorted(markers.GENRE_MUTED_BANS.items())],
        "genre_muted_categories": [(g, sorted(v)) for g, v in sorted(markers.GENRE_MUTED_CATEGORIES.items())],
        "genres": list(markers.GENRES),
        "function_words": sorted(repeats.FUNCTION_WORDS),
        # editorial.py:79 зовёт re.finditer(pattern, masked, re.IGNORECASE | re.MULTILINE) —
        # "im" повторяет это здесь же, а не приписывается в rules.rs руками.
        "readiness": [(k, rust_pattern(v, "im")) for k, v in editorial.READINESS.items()],
        "readiness_labels": list(editorial.LABELS.items()),
        "readiness_actions": list(editorial.ACTIONS.items()),
        # editorial.py:17-20 компилирует _LINK_DEFINITION только с re.M (без
        # re.IGNORECASE) — регистрозависимый паттерн среди readiness-группы.
        # Не копия регекса руками: `.pattern` — это ИСХОДНАЯ строка живого
        # скомпилированного объекта Python, тот же один источник правды, что
        # и у READINESS/LABELS/ACTIONS выше (task-7 review, Important 4).
        "readiness_link_definition": rust_pattern(editorial._LINK_DEFINITION.pattern, "m"),
        # --- Факт-замок (задача 2 этапа 2) -------------------------------
        # editorial.py:128 зовёт re.finditer(pattern, body, re.I) в
        # review_spans — только re.I, без re.MULTILINE (в отличие от READINESS
        # чуть выше).
        "review_rules": [(k, rust_pattern(v, "i")) for k, v in editorial.REVIEW_RULES.items()],
        # Фрагмент (editorial.py:99-100), подставляемый в REVIEW_RULES
        # ["возможность"] и в facts.HEDGE_RE на месте использования — сам по
        # себе не компилируется и флагов не несёт (R4 ревью задачи 2).
        "probability": editorial.PROBABILITY,
        # context_review.py:48 компилирует весь PATTERNS только через
        # `re.compile(p, re.I | re.M)` — без исключений по ключу.
        "context_patterns": [(k, rust_pattern(v, "im")) for k, v in context_review.PATTERNS.items()],
        "context_commands": list(context_review.COMMANDS.items()),
        "context_messages": list(context_review.MESSAGES.items()),
        "time_pattern": rust_pattern(facts.TIME_RE.pattern, pattern_flags(facts.TIME_RE)),
        # TIME_UNITS/DAY_KIND — фрагменты, собранные в TIME_RE (facts.py:75-77),
        # сами по себе не скомпилированы и флагов не несут.
        "time_units": list(facts.TIME_UNITS.items()),
        "day_kind": list(facts.DAY_KIND.items()),
        "soft_quantities": sorted(facts.SOFT_QUANTITIES),
        "hard_numerals": sorted(facts.HARD_NUMERALS),
        "claim_words": sorted(facts.CLAIM_WORDS),
        # CLAIM_PHRASE_RE — именованная константа модуля (facts.py:138), как
        # MONTH_RE и соседи ниже: структурных препятствий к экспорту нет,
        # поэтому не переносится в Rust руками (ревью задачи 5 этапа 2,
        # Critical/Important — в отличие от анонимного литерала внутри
        # facts.py:_sentence_starts, у которого имени нет вовсе).
        "claim_phrase_re": rust_pattern(facts.CLAIM_PHRASE_RE.pattern, pattern_flags(facts.CLAIM_PHRASE_RE)),
        # ALIASES — dict[str, tuple[str, ...]]: несколько алиасов на одно
        # каноническое имя (R4 ревью задачи 2) — не сводится к (&str, &str)
        # без потери всех алиасов, кроме первого.
        "aliases": [(k, list(v)) for k, v in facts.ALIASES.items()],
        # UNIT_LEMMAS — set, не словарь (R4 ревью задачи 2): sorted() и для
        # детерминированного порядка, и по аналогии с GENRE_MUTED_* этапа 1.
        "unit_lemmas": sorted(facts.UNIT_LEMMAS),
        "month_re": rust_pattern(facts.MONTH_RE.pattern, pattern_flags(facts.MONTH_RE)),
        "url_re": rust_pattern(facts.URL_RE.pattern, pattern_flags(facts.URL_RE)),
        # CODE_RE — именованная константа модуля (facts.py:61), как MONTH_RE
        # рядом: тот же разбор, что у CLAIM_PHRASE_RE выше (ревью задачи 5
        # этапа 2).
        "code_re": rust_pattern(facts.CODE_RE.pattern, pattern_flags(facts.CODE_RE)),
        "number_re": rust_pattern(facts.NUMBER_RE.pattern, pattern_flags(facts.NUMBER_RE)),
        "unit_re": rust_pattern(facts.UNIT_RE.pattern, pattern_flags(facts.UNIT_RE)),
        "hedge_re": rust_pattern(facts.HEDGE_RE.pattern, pattern_flags(facts.HEDGE_RE)),
        "quote_re": rust_pattern(facts.QUOTE_RE.pattern, pattern_flags(facts.QUOTE_RE)),
        # QUOTE_MIN_WORDS — int, не регекс (facts.py:316): тот же принцип
        # «ни одного значения руками» — скаляр, а не только паттерны (ревью
        # задачи 5 этапа 2).
        "quote_min_words": facts.QUOTE_MIN_WORDS,
        "structure_re": [(k, rust_pattern(v.pattern, pattern_flags(v))) for k, v in facts.STRUCTURE_RE.items()],
        "emphasis_re": [(k, rust_pattern(v.pattern, pattern_flags(v))) for k, v in facts.EMPHASIS_RE.items()],
        "fence_re": rust_pattern(facts.FENCE_RE.pattern, pattern_flags(facts.FENCE_RE)),
        "line_lead_re": rust_pattern(facts.LINE_LEAD_RE.pattern, pattern_flags(facts.LINE_LEAD_RE)),
        "part_re": rust_pattern(facts.PART_RE.pattern, pattern_flags(facts.PART_RE)),
        "token_re": rust_pattern(facts.TOKEN_RE.pattern, pattern_flags(facts.TOKEN_RE)),
        "non_russian_share": NON_RUSSIAN_SHARE,
        "non_russian_warning": NON_RUSSIAN_WARNING,
        "modules": {
            "score": {
                "EM_DASH_NAME": score.EM_DASH_NAME,
                "COPY_PASTE_CATEGORY": score.COPY_PASTE_CATEGORY,
                "SIGNATURE_CATEGORY": score.SIGNATURE_CATEGORY,
                "SIGNATURE_FIRST": score.SIGNATURE_FIRST,
                "SIGNATURE_NEXT": score.SIGNATURE_NEXT,
                "SIGNATURE_MAX": score.SIGNATURE_MAX,
                "CHAT_WRAP_CATEGORY": score.CHAT_WRAP_CATEGORY,
                "CHAT_WRAP_EACH": score.CHAT_WRAP_EACH,
                "CHAT_WRAP_MAX": score.CHAT_WRAP_MAX,
                "BAND_CLEAN": score.BAND_CLEAN,
                "BAND_EDIT": score.BAND_EDIT,
                # Русские названия полос вердикта («чисто»/«правка»/«рерайт»,
                # score.py:_band). CLI Rust (задача 10) печатает полосу текстом
                # и в отчёте, и в JSON — строку нельзя переписывать руками
                # (голос `score.py` модуля выше), поэтому она снята вызовом
                # самого `_band()` на представительных баллах, той же техникой,
                # что `scripts/test_rust_parity.py:260` уже строит BAND_NAMES.
                "BAND_CLEAN_NAME": score._band(100),
                "BAND_EDIT_NAME": score._band(score.BAND_CLEAN - 1),
                "BAND_REWRITE_NAME": score._band(0),
                "HUMAN_ZERO_SHARE": list(score.HUMAN_ZERO_SHARE),
                "STERILE_MIN_WORDS": score.STERILE_MIN_WORDS,
                "STACCATO_PENALTY": score.STACCATO_PENALTY,
                "STACCATO_PENALTY_MAX": score.STACCATO_PENALTY_MAX,
                "LEX_THRESHOLD": score.LEX_THRESHOLD,
                "LEX_SLOPE": score.LEX_SLOPE,
                "LEX_PENALTY_MAX": score.LEX_PENALTY_MAX,
                "LEX_MUTED_GENRES": sorted(score.LEX_MUTED_GENRES),
                "DENSITY_MIN_WORDS": score.DENSITY_MIN_WORDS,
                "NV_PENALTY_MAX": score.NV_PENALTY_MAX,
                "REPEAT_SHOW": score.REPEAT_SHOW,
            },
            "burstiness": {
                "CV_HUMAN_TARGET": burstiness.CV_HUMAN_TARGET,
                "STACCATO_MAX_WORDS": burstiness.STACCATO_MAX_WORDS,
                "STACCATO_MIN_RUN": burstiness.STACCATO_MIN_RUN,
            },
            "structure": {
                "PARA_CV_AI": structure.PARA_CV_AI,
                "PARA_MIN_COUNT": structure.PARA_MIN_COUNT,
                "LISTICLE_SHARE_AI": structure.LISTICLE_SHARE_AI,
                "LISTICLE_MIN_ITEMS": structure.LISTICLE_MIN_ITEMS,
            },
            "lexical": {
                "LEX_WINDOW": lexical.LEX_WINDOW,
                "LEX_MAX_TOKENS": lexical.LEX_MAX_TOKENS,
                "LEX_MIN_TOKENS": lexical.LEX_MIN_TOKENS,
            },
            "repeats": {
                "REPEAT_N": repeats.REPEAT_N,
                "REPEAT_MAX_TOKENS": repeats.REPEAT_MAX_TOKENS,
                "REPEAT_MIN_CONTENT": repeats.REPEAT_MIN_CONTENT,
                "REPEAT_MIN_PHRASES": repeats.REPEAT_MIN_PHRASES,
            },
            "markdown": {
                "QUOTE_MAX_WORDS": markdown.QUOTE_MAX_WORDS,
                "GAP": markdown.GAP,
            },
            "morphology": {
                "NV_TARGET": morphology.NV_TARGET,
                "NOMINAL_SUFFIXES": list(morphology._NOMINAL_SUFFIXES),
                "VERBAL": sorted(morphology._VERBAL),
                "NOUN": sorted(morphology._NOUN),
            },
        },
        # Снимок ALL_RUST_PATTERNS ПОСЛЕ всех вызовов rust_pattern() выше в
        # этом же литерале (ключ печатается последним, словарь Python
        # вычисляет значения строго по порядку написания) — решение ревью
        # задачи 2: постоянный Rust-тест (rules_patterns_compile.rs)
        # компилирует через fancy-regex именно этот список, а не
        # хардкоженный в тесте перечень имён констант.
        "all_patterns": list(ALL_RUST_PATTERNS),
    }


def fmt_const(name: str, value) -> str:
    """Одна строка `pub const NAME: Type = значение;` — тип выводится по
    форме Python-значения. Единственные формы, которые реально встречаются в
    модулях build_rust(): скаляр, список строк, список пар (int, float)."""
    if isinstance(value, float):
        return f"pub const {name}: f64 = {value!r};\n"
    if isinstance(value, int):
        return f"pub const {name}: usize = {value};\n"
    if isinstance(value, str):
        return f"pub const {name}: &str = {rust_str(value)};\n"
    if isinstance(value, (list, tuple)) and value:
        if all(isinstance(x, str) for x in value):
            items = ", ".join(rust_str(x) for x in value)
            return f"pub const {name}: &[&str] = &[{items}];\n"
        if all(isinstance(x, tuple) and len(x) == 2
               and isinstance(x[0], int) and isinstance(x[1], float) for x in value):
            items = ", ".join(f"({a}, {b!r})" for a, b in value)
            return f"pub const {name}: &[(usize, f64)] = &[{items}];\n"
    raise SystemExit(f"[export] не знаю, как напечатать {name} = {value!r}")


def render_rust() -> str:
    data = build_rust()
    lines: list[str] = [
        "// Сгенерировано scripts/export_web_rules.py --rust из humanizer_metrics.\n",
        "// Не редактировать руками: гейт `export_web_rules.py --rust --check` в CI сравнит с источником.\n",
        "\n",
        "use crate::lang::MarkerKind;\n",
        "\n",
    ]

    def pairs_str_str(name: str, items: list[tuple[str, str]]) -> None:
        lines.append(f"pub const {name}: &[(&str, &str)] = &[\n")
        for a, b in items:
            lines.append(f"    ({rust_str(a)}, {rust_str(b)}),\n")
        lines.append("];\n\n")

    pairs_str_str("HARD_BANS", data["hard_bans"])

    # Тип — (категория, имя, паттерн, MarkerKind): markers.py:scan_markers
    # (строки 555-573) не сводит label и pat к одной строке — для элементов-
    # кортежей label (человекочитаемая метка отчёта) и pat (регекс) РАЗНЫЕ
    # значения, второй &str в типе из брифа задачи 2 их не умещает без потерь.
    lines.append("pub const MARKERS: &[(&str, &str, &str, MarkerKind)] = &[\n")
    for cat, label, pat, kind in data["markers"]:
        lines.append(f"    ({rust_str(cat)}, {rust_str(label)}, {rust_str(pat)}, MarkerKind::{kind}),\n")
    lines.append("];\n\n")

    lines.append("pub const FREQ_BANS: &[(&str, usize)] = &[\n")
    for name, per in data["freq_bans"]:
        lines.append(f"    ({rust_str(name)}, {per}),\n")
    lines.append("];\n\n")

    def genre_table(name: str, items: list[tuple[str, list[str]]]) -> None:
        lines.append(f"pub const {name}: &[(&str, &[&str])] = &[\n")
        for genre, vals in items:
            vals_src = ", ".join(rust_str(v) for v in vals)
            lines.append(f"    ({rust_str(genre)}, &[{vals_src}]),\n")
        lines.append("];\n\n")

    genre_table("GENRE_MUTED_BANS", data["genre_muted_bans"])
    genre_table("GENRE_MUTED_CATEGORIES", data["genre_muted_categories"])

    genres_src = ", ".join(rust_str(g) for g in data["genres"])
    lines.append(f"pub const GENRES: &[&str] = &[{genres_src}];\n\n")

    words_src = ", ".join(rust_str(w) for w in data["function_words"])
    lines.append(f"pub const FUNCTION_WORDS: &[&str] = &[{words_src}];\n\n")

    pairs_str_str("READINESS", data["readiness"])
    pairs_str_str("READINESS_LABELS", data["readiness_labels"])
    pairs_str_str("READINESS_ACTIONS", data["readiness_actions"])

    lines.append(
        f"pub const READINESS_LINK_DEFINITION: &str = {rust_str(data['readiness_link_definition'])};\n\n"
    )

    # --- Факт-замок (задача 2 этапа 2) -----------------------------------
    def str_list(name: str, items: list[str]) -> None:
        items_src = ", ".join(rust_str(x) for x in items)
        lines.append(f"pub const {name}: &[&str] = &[{items_src}];\n\n")

    pairs_str_str("REVIEW_RULES", data["review_rules"])
    lines.append(f"pub const PROBABILITY: &str = {rust_str(data['probability'])};\n\n")
    pairs_str_str("CONTEXT_PATTERNS", data["context_patterns"])
    genre_table("CONTEXT_COMMANDS", data["context_commands"])
    pairs_str_str("CONTEXT_MESSAGES", data["context_messages"])
    lines.append(f"pub const TIME_PATTERN: &str = {rust_str(data['time_pattern'])};\n\n")
    pairs_str_str("TIME_UNITS", data["time_units"])
    pairs_str_str("DAY_KIND", data["day_kind"])
    str_list("SOFT_QUANTITIES", data["soft_quantities"])
    str_list("HARD_NUMERALS", data["hard_numerals"])
    str_list("CLAIM_WORDS", data["claim_words"])
    genre_table("ALIASES", data["aliases"])
    str_list("UNIT_LEMMAS", data["unit_lemmas"])
    lines.append(f"pub const CLAIM_PHRASE_RE: &str = {rust_str(data['claim_phrase_re'])};\n\n")
    for name in ("month_re", "url_re", "code_re", "number_re", "unit_re", "hedge_re", "quote_re",
                 "fence_re", "line_lead_re", "part_re", "token_re"):
        lines.append(f"pub const {name.upper()}: &str = {rust_str(data[name])};\n\n")
    lines.append(f"pub const QUOTE_MIN_WORDS: usize = {data['quote_min_words']};\n\n")
    pairs_str_str("STRUCTURE_RE", data["structure_re"])
    pairs_str_str("EMPHASIS_RE", data["emphasis_re"])

    lines.append(f"pub const NON_RUSSIAN_SHARE: f64 = {data['non_russian_share']!r};\n")
    lines.append(f"pub const NON_RUSSIAN_WARNING: &str = {rust_str(data['non_russian_warning'])};\n\n")

    # Каждый регекс, напечатанный выше (старые группы этапа 1 и факт-замок
    # задачи 2) — ровно как он попал в rules.rs, флаги уже внутри строки.
    # Постоянный тест rust/humanizer-core/tests/rules_patterns_compile.rs
    # обходит эту константу и компилирует каждую строку в fancy-regex: новый
    # вызов rust_pattern() в будущей правке генератора сам окажется здесь,
    # без отдельного списка имён, который забудут пополнить.
    lines.append(
        "/// Каждый паттерн, напечатанный этим генератором (строка уже несёт свои\n"
        "/// флаги) — для rust/humanizer-core/tests/rules_patterns_compile.rs.\n"
    )
    str_list("ALL_PATTERNS", data["all_patterns"])

    for mod_name, consts in data["modules"].items():
        lines.append(f"pub mod {mod_name} {{\n")
        for const_name, value in consts.items():
            lines.append("    " + fmt_const(const_name, value))
        lines.append("}\n\n")

    return "".join(lines)


def rustfmt(text: str) -> str:
    """Прогоняет текст через `rustfmt` (edition 2021, как у humanizer-core).

    Строковые литералы печатаются по одной записи на строку и этим легко
    перехлёстывают предел rustfmt в 100 символов — без форматирования коммит
    не пройдёт `cargo fmt --check` в CI. `ignore` в rustfmt.toml для этого не
    годится (нестабильная фича, только nightly), поэтому форматируем сам
    вывод генератора и сравниваем/пишем уже его."""
    exe = shutil.which("rustfmt")
    if not exe:
        raise SystemExit("[export] rustfmt не найден в PATH — нужен для `--rust` "
                          "(rustup component add rustfmt)")
    res = subprocess.run([exe, "--edition", "2021"], input=text, capture_output=True,
                          text=True, encoding="utf-8", check=False)
    if res.returncode != 0:
        raise SystemExit(f"[export] rustfmt упал на сгенерированном rules.rs:\n{res.stderr}")
    return res.stdout


def render() -> str:
    body = json.dumps(build(), ensure_ascii=False, indent=1)
    return (
        "// Сгенерировано scripts/export_web_rules.py из humanizer_metrics.\n"
        "// Не править руками: гейт `export_web_rules.py --check` в CI сравнит с источником.\n"
        f"globalThis.HUMANIZER_RULES = {body};\n"
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--check", action="store_true", help="не писать, только сравнить с docs/scan-rules.js")
    ap.add_argument("--rust", action="store_true",
                     help="экспорт в rust/humanizer-core/src/lang/ru/rules.rs вместо docs/scan-rules.js")
    args = ap.parse_args()

    if args.rust:
        n = len(markers.HARD_BANS)
        m = sum(len(v) for v in markers.SCANNER.values())
        fresh_rust = rustfmt(render_rust())
        if args.check:
            current = OUT_RUST.read_text(encoding="utf-8") if OUT_RUST.exists() else ""
            if current != fresh_rust:
                print(f"[export] ✗ {OUT_RUST.relative_to(ROOT)} отстаёт от Python-источников: "
                      "запустите python scripts/export_web_rules.py --rust")
                return 1
            print(f"[export] ✓ rules.rs актуален: банов {n}, маркеров {m}")
            return 0
        OUT_RUST.parent.mkdir(parents=True, exist_ok=True)
        OUT_RUST.write_text(fresh_rust, encoding="utf-8")
        print(f"[export] записан {OUT_RUST.relative_to(ROOT)} ({len(fresh_rust)} байт)")
        return 0

    fresh = render()
    if args.check:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != fresh:
            print(f"[export] ✗ {OUT.relative_to(ROOT)} отстаёт от markers.py/score.py: "
                  "запустите python scripts/export_web_rules.py")
            return 1
        n = len(markers.HARD_BANS)
        m = sum(len(v) for v in markers.SCANNER.values())
        print(f"[export] ✓ scan-rules.js актуален: банов {n}, маркеров {m}")
        return 0
    OUT.write_text(fresh, encoding="utf-8")
    print(f"[export] записан {OUT.relative_to(ROOT)} ({len(fresh)} байт)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
