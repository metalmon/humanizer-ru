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
EXTRA_RUST_NAMES = ("NON_RUSSIAN_SHARE", "NON_RUSSIAN_WARNING", "NOMINAL_SUFFIXES", "VERBAL", "NOUN",
                     "READINESS_LINK_DEFINITION")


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
    check_band_names_come_from_band_function()
    check_readiness_patterns_carry_multiline_flag()
    check_link_definition_is_case_sensitive_multiline()
    print(f"OK — {passed} проверок прошли.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
