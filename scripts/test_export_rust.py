#!/usr/bin/env python3
"""Гейт `--rust`: rules.rs не расходится с Python, и ни одна константа не забыта.

export_web_rules.py печатает rust/humanizer-core/src/lang/ru/rules.rs из тех
же модулей humanizer_metrics, что и docs/scan-rules.js (см. export_web_rules.py
и .superpowers/sdd/2026-12-27-humanizer-rust-core/task-2-brief.md). Если кто-то
поправит markers.py/score.py и забудет перегенерировать rules.rs — или забудет
завести новую калиброванную константу в сам генератор, — тест обязан упасть,
а не положиться на то, что расхождение заметят глазами.

Запуск: python scripts/test_export_rust.py
"""
from __future__ import annotations

import importlib.util
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RULES_RS = ROOT / "rust" / "humanizer-core" / "src" / "lang" / "ru" / "rules.rs"

# Консоль Windows (cp1252, cp1251) не печатает кириллицу и ✓/✗: тест пишет UTF-8.
for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

_spec = importlib.util.spec_from_file_location("export_web_rules", ROOT / "scripts" / "export_web_rules.py")
assert _spec is not None and _spec.loader is not None
export_web_rules = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(export_web_rules)

passed = 0


def check(cond: bool, msg: str) -> None:
    global passed
    assert cond, f"FAIL: {msg}"
    passed += 1


# Ключи build()["score"/"markdown"/"repeats"] (тот самый словарь, из которого
# уже печатается docs/scan-rules.js) -> имя константы в rules.rs. Список здесь,
# а не "сравнить глазами": новый ключ в build(), забытый в этой карте или в
# export_web_rules.build_rust(), роняет тест. Имя отличается от JSON-ключа
# там, где у исходной Python-константы другое имя (например "n" -> REPEAT_N):
# сверяем с РЕАЛЬНЫМ именем константы, а не с его JSON-псевдонимом.
SCORE_KEY_TO_RUST = {
    "em_dash_name": "EM_DASH_NAME", "copy_paste_category": "COPY_PASTE_CATEGORY",
    "signature_category": "SIGNATURE_CATEGORY", "signature_first": "SIGNATURE_FIRST",
    "signature_next": "SIGNATURE_NEXT", "signature_max": "SIGNATURE_MAX",
    "chat_wrap_category": "CHAT_WRAP_CATEGORY", "chat_wrap_each": "CHAT_WRAP_EACH",
    "chat_wrap_max": "CHAT_WRAP_MAX", "band_clean": "BAND_CLEAN", "band_edit": "BAND_EDIT",
    "cv_human_target": "CV_HUMAN_TARGET", "density_min_words": "DENSITY_MIN_WORDS",
    "para_cv_ai": "PARA_CV_AI", "para_min_count": "PARA_MIN_COUNT",
    "listicle_share_ai": "LISTICLE_SHARE_AI", "listicle_min_items": "LISTICLE_MIN_ITEMS",
    "human_zero_share": "HUMAN_ZERO_SHARE", "sterile_min_words": "STERILE_MIN_WORDS",
    "staccato_max_words": "STACCATO_MAX_WORDS", "staccato_min_run": "STACCATO_MIN_RUN",
    "staccato_penalty": "STACCATO_PENALTY", "staccato_penalty_max": "STACCATO_PENALTY_MAX",
    "nv_target": "NV_TARGET", "nv_max_penalty": "NV_PENALTY_MAX",
    "lex_window": "LEX_WINDOW", "lex_max_tokens": "LEX_MAX_TOKENS", "lex_min_tokens": "LEX_MIN_TOKENS",
    "lex_threshold": "LEX_THRESHOLD", "lex_slope": "LEX_SLOPE", "lex_penalty_max": "LEX_PENALTY_MAX",
    "lex_muted_genres": "LEX_MUTED_GENRES",
}
MARKDOWN_KEY_TO_RUST = {"quote_max_words": "QUOTE_MAX_WORDS", "gap": "GAP"}
REPEATS_KEY_TO_RUST = {
    "n": "REPEAT_N", "max_tokens": "REPEAT_MAX_TOKENS", "min_content": "REPEAT_MIN_CONTENT",
    "min_phrases": "REPEAT_MIN_PHRASES", "show": "REPEAT_SHOW", "function_words": "FUNCTION_WORDS",
}
# Сверх групп JS-экспорта (решение 2 брифа задачи 2): значения, которые
# docs/scan.js и docs/hints.js прописывают руками, а Rust нужны как данные.
# ALL_PATTERNS — не калибровка из Python, а внутренняя бухгалтерия самого
# генератора (решение ревью задачи 2 этапа 2): снимок каждого вызова
# rust_pattern(), по которому rust/humanizer-core/tests/rules_patterns_compile.rs
# компилирует весь каталог в fancy-regex. Присутствие в этом списке не даёт
# полноты её СОСТАВА (это делает сам Rust-тест), только то, что константа не
# потерялась целиком.
EXTRA_RUST_NAMES = ("NON_RUSSIAN_SHARE", "NON_RUSSIAN_WARNING", "NOMINAL_SUFFIXES", "VERBAL", "NOUN",
                     "READINESS_LINK_DEFINITION", "ALL_PATTERNS")


def check_rust_export_matches_source() -> None:
    """Гейт: файл в репозитории совпадает со свежим экспортом --rust."""
    res = subprocess.run(
        [sys.executable, str(ROOT / "scripts" / "export_web_rules.py"), "--rust", "--check"],
        cwd=ROOT, capture_output=True, text=True,
    )
    check(res.returncode == 0,
          f"export_web_rules.py --rust --check упал (код {res.returncode}):\n{res.stdout}{res.stderr}")


def check_every_python_constant_is_exported() -> None:
    """Ни одного числа руками: все калиброванные константы score/burstiness/
    structure/lexical/repeats/markdown из Python (через build()) и значения из
    решения 2 брифа присутствуют в сгенерированном rules.rs — по имени."""
    check(RULES_RS.exists(), f"нет {RULES_RS} — запустите python scripts/export_web_rules.py --rust")
    rust_src = RULES_RS.read_text(encoding="utf-8")
    data = export_web_rules.build()
    for group, mapping in (("score", SCORE_KEY_TO_RUST),
                            ("markdown", MARKDOWN_KEY_TO_RUST),
                            ("repeats", REPEATS_KEY_TO_RUST)):
        extra = set(mapping) - set(data[group])
        missing = set(data[group]) - set(mapping)
        check(not extra, f"{group}: в карте лишние ключи {extra} — удалите из "
                         f"{group.upper()}_KEY_TO_RUST, их больше нет в build()")
        check(not missing, f"{group}: build() завёл новые ключи {missing}, не описанные в "
                           f"{group.upper()}_KEY_TO_RUST — добавьте их туда и в export_web_rules.build_rust()")
        for key, name in mapping.items():
            check(re.search(rf"\b{name}\b", rust_src) is not None,
                  f"build()['{group}']['{key}'] -> {name} не найдена в rules.rs")
    for name in EXTRA_RUST_NAMES:
        check(re.search(rf"\b{name}\b", rust_src) is not None,
              f"{name} (решение 2 брифа задачи 2) не найдена в rules.rs")


# Задача 2 этапа 2 (факт-замок, .superpowers/sdd/2026-12-28-humanizer-rust-facts/
# task-2-brief.md): каждое имя из Interfaces брифа, кроме PROPER_TAGS — он
# сверен и переиспользует structure.rs:97 руками, не из генератора (R1).
#
# CLAIM_PHRASE_RE/CODE_RE/QUOTE_MIN_WORDS добавлены ревью задачи 5 этапа 2
# (Important): все три — именованные константы facts.py (строки 138/61/316),
# структурных препятствий к экспорту не было, в отличие от анонимного
# литерала внутри facts.py:_sentence_starts (тот остаётся перенесённым
# руками в facts.rs — см. его doc-комментарий).
FACTS_LOCK_NAMES = (
    "REVIEW_RULES", "PROBABILITY", "CONTEXT_PATTERNS", "CONTEXT_COMMANDS",
    "CONTEXT_MESSAGES", "TIME_PATTERN", "TIME_UNITS", "DAY_KIND",
    "SOFT_QUANTITIES", "HARD_NUMERALS", "CLAIM_WORDS", "CLAIM_PHRASE_RE", "ALIASES", "UNIT_LEMMAS",
    "MONTH_RE", "URL_RE", "CODE_RE", "NUMBER_RE", "UNIT_RE", "HEDGE_RE", "QUOTE_RE", "QUOTE_MIN_WORDS",
    "STRUCTURE_RE", "EMPHASIS_RE", "FENCE_RE", "LINE_LEAD_RE", "PART_RE", "TOKEN_RE",
)


def check_facts_lock_names_are_exported() -> None:
    """Все значения facts.py/editorial.py/context_review.py из Interfaces
    брифа задачи 2 ушли в rules.rs — по имени, как `EXTRA_RUST_NAMES` выше.
    Для групп-словарей (REVIEW_RULES, CONTEXT_PATTERNS/COMMANDS/MESSAGES,
    TIME_UNITS, DAY_KIND, STRUCTURE_RE, EMPHASIS_RE, ALIASES,
    SOFT_QUANTITIES/HARD_NUMERALS/CLAIM_WORDS/UNIT_LEMMAS) полноту СОСТАВА
    (а не только имени контейнера) уже проверяет `check_rust_export_matches_source`:
    `build_rust()` читает их через `.items()`/перебором живого словаря или
    множества, так что новый ключ/лемма/алиас в Python попадёт в свежий
    экспорт сам, без правки `export_web_rules.py`, и `--rust --check`
    расходится, если rules.rs не перегенерирован. Эта проверка — что сама
    константа как таковая не потерялась.

    Предел (minor, ревью задачи 2 этапа 2, вне скоупа задачи, тот же стиль,
    что уже заведён в этапе 1 у `SCORE_KEY_TO_RUST`/`REPEATS_KEY_TO_RUST`
    выше): `FACTS_LOCK_NAMES` — зашитый кортеж, а не обход пространства имён
    Python. Он ловит имя, выпавшее из генератора, но НЕ ловит новую
    константу, которую завели в facts.py/editorial.py/context_review.py и
    не внесли ни сюда, ни в сам генератор — такую находит только код-ревью,
    не этот тест."""
    check(RULES_RS.exists(), f"нет {RULES_RS} — запустите python scripts/export_web_rules.py --rust")
    rust_src = RULES_RS.read_text(encoding="utf-8")
    for name in FACTS_LOCK_NAMES:
        check(re.search(rf"\bpub const {name}\b", rust_src) is not None,
              f"{name} (факт-замок, задача 2 этапа 2) не найдена в rules.rs как pub const")


def check_facts_lock_patterns_carry_source_flags() -> None:
    """R3 ревью задачи 2 (взамен снятого распределения 17/14/5/2/1 — оно
    хрупкое: новый безобидный паттерн красит счётчик, а не расхождение).
    Проверка пословная: каждый паттерн факт-замка в build_rust() несёт ровно
    те флаги, что его питоновский двойник — `re.Pattern.flags` для
    скомпилированных объектов (facts.MONTH_RE и т.п.), и флаги места вызова
    для паттернов-строк в словарях (`REVIEW_RULES` — только `re.I`,
    `editorial.py:128`; `context_review.PATTERNS` — `re.I | re.M`,
    `context_review.py:48`). Фрагменты без собственных флагов (PROBABILITY,
    TIME_UNITS, DAY_KIND) печатаются без префикса `(?...)` — тоже под
    проверкой, прямо противоположной: префикс обязан ОТСУТСТВОВАТЬ."""
    import humanizer_metrics.context_review as context_review_mod
    import humanizer_metrics.editorial as editorial_mod
    import humanizer_metrics.facts as facts_mod

    data = export_web_rules.build_rust()

    def flags_of(p: re.Pattern) -> str:
        f = p.flags
        out = ""
        if f & re.IGNORECASE:
            out += "i"
        if f & re.MULTILINE:
            out += "m"
        if f & re.DOTALL:
            out += "s"
        return out

    def expect(got: str, flags: str, label: str) -> None:
        prefix = f"(?{flags})" if flags else ""
        ok = got.startswith(prefix) if prefix else not re.match(r"^\(\?[a-z]*\)", got)
        check(ok, f"{label}: rules.rs несёт {got[:12]!r}, а Python — "
                  f"флаги {flags or '(нет)'}")

    for name in ("MONTH_RE", "URL_RE", "CODE_RE", "NUMBER_RE", "UNIT_RE", "HEDGE_RE", "QUOTE_RE",
                 "FENCE_RE", "LINE_LEAD_RE", "PART_RE", "TOKEN_RE", "CLAIM_PHRASE_RE"):
        expect(data[name.lower()], flags_of(getattr(facts_mod, name)), name)
    expect(data["time_pattern"], flags_of(facts_mod.TIME_RE), "TIME_RE")

    for k, p in facts_mod.STRUCTURE_RE.items():
        expect(dict(data["structure_re"])[k], flags_of(p), f"STRUCTURE_RE[{k!r}]")
    for k, p in facts_mod.EMPHASIS_RE.items():
        expect(dict(data["emphasis_re"])[k], flags_of(p), f"EMPHASIS_RE[{k!r}]")

    # REVIEW_RULES/PATTERNS — строки в словарях, не re.Pattern: флаги им
    # придаёт единственное место вызова (review_spans/_RX), не сам объект.
    for k in editorial_mod.REVIEW_RULES:
        expect(dict(data["review_rules"])[k], "i", f"REVIEW_RULES[{k!r}]")
    for k in context_review_mod.PATTERNS:
        expect(dict(data["context_patterns"])[k], "im", f"CONTEXT_PATTERNS[{k!r}]")

    # Фрагменты без собственных флагов.
    expect(data["probability"], "", "PROBABILITY")
    for k in facts_mod.TIME_UNITS:
        expect(dict(data["time_units"])[k], "", f"TIME_UNITS[{k!r}]")
    for k in facts_mod.DAY_KIND:
        expect(dict(data["day_kind"])[k], "", f"DAY_KIND[{k!r}]")


def check_band_names_come_from_band_function() -> None:
    """Задача 10, решение 1: CLI Rust печатает полосу вердикта
    («чисто»/«правка»/«рерайт») из трёх констант rules::score::BAND_*_NAME.
    Они обязаны приходить вызовом самого `score._band()` на представительных
    баллах (не литералом) — иначе следующая правка `_band()` в Python молча
    разойдётся со строкой, зашитой в генератор. Тест ловит и забытую
    регенерацию, и будущий соблазн заменить вызов литералом."""
    import humanizer_metrics.score as score_mod

    expected = {
        "BAND_CLEAN_NAME": score_mod._band(100),
        "BAND_EDIT_NAME": score_mod._band(score_mod.BAND_CLEAN - 1),
        "BAND_REWRITE_NAME": score_mod._band(0),
    }
    check(len(set(expected.values())) == 3,
          f"_band отдал не три разных полосы: {expected}")
    rust_src = RULES_RS.read_text(encoding="utf-8")
    for name, value in expected.items():
        m = re.search(rf'pub const {name}: &str = r#*"([^"]*)"#*;', rust_src)
        check(m is not None, f"{name} не найдена в rules.rs как pub const &str")
        if m:
            check(m.group(1) == value,
                  f"{name} = {m.group(1)!r} в rules.rs, а score._band() сейчас отдаёт {value!r}")


def check_readiness_patterns_carry_multiline_flag() -> None:
    """editorial.py:79 зовёт readiness() через
    `re.finditer(pattern, masked, re.IGNORECASE | re.MULTILINE)` — ДВА флага.
    `wrapper`/`note` заякорены `^...$`: без (?m) в сгенерированном паттерне
    они совпадут только на границах всего текста, а не каждой строки. Без
    этого теста регенерация, вернувшая только (?i), пройдёт тихо."""
    data = export_web_rules.build_rust()
    for kind, pattern in data["readiness"]:
        check(pattern.startswith("(?im)"),
              f"READINESS[{kind!r}] = {pattern!r} не несёт (?im) — "
              "editorial.py:79 зовёт re.IGNORECASE | re.MULTILINE")


def check_link_definition_is_case_sensitive_multiline() -> None:
    """editorial.py:17-20 компилирует `_LINK_DEFINITION` с `re.M` БЕЗ
    `re.IGNORECASE` — единственный регистрозависимый паттерн этого модуля
    (task-7 review, Important 4: регекс теперь экспортируется генератором,
    не переписан руками в readiness.rs; этот тест — гарантия, что экспорт
    несёт верный, а не умолчальный набор флагов)."""
    pattern = export_web_rules.build_rust()["readiness_link_definition"]
    check(pattern.startswith("(?m)") and not pattern.startswith("(?im)"),
          f"READINESS_LINK_DEFINITION = {pattern!r} должен начинаться с (?m), "
          "не (?im) — editorial.py:17-20 зовёт re.M БЕЗ re.IGNORECASE")


def main() -> int:
    check_rust_export_matches_source()
    check_every_python_constant_is_exported()
    check_facts_lock_names_are_exported()
    check_facts_lock_patterns_carry_source_flags()
    check_band_names_come_from_band_function()
    check_readiness_patterns_carry_multiline_flag()
    check_link_definition_is_case_sensitive_multiline()
    print(f"OK — {passed} проверок прошли.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
