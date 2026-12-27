#!/usr/bin/env python3
"""Паритет Rust-порта (rust/humanizer-core) с движком Python.

humanizer-core переносится модуль за модулем с одним и тем же эталоном —
skills/humanizer-ru/scripts/humanizer_metrics/. Этот харнесс не даёт Rust-ветке
стать вторым, расходящимся сканером: результат Rust и Python сверяется по
каждому зарегистрированному модулю на двух источниках случаев:
- реальный корпус (eval/corpus/{raw,human,humanized,literary,modern}/*.txt);
- таблица граничных вариантов MARKDOWN_CASES из scripts/test_markers.py —
  импортом (exec_module), а не копией: копия разойдётся с эталоном, который
  она должна проверять.

Новый модуль добавляется в MODULES одной записью ModuleSpec: источник случаев
(cases), comparison-функция (compute, сводит текст к сравнимым полям — без
ключа "file", он только у бинаря) и список полей, исключённых из сравнения
(exclude — нужен Task 5: не всё в report сравнимо один в один, например
плавающая точка).

Python читает файлы через Path.read_text() — это universal newlines, CRLF и
одинокий CR уже схлопнуты в LF. Rust-крейт сам такого не делает (хост
передаёт текст как есть, с \\r), поэтому для честного сравнения харнесс сам
нормализует CRLF→LF и кормит Rust тем же текстом через временные файлы —
нормализация живёт здесь, а не внутри крейта.

Харнесс обязан падать громко, если сверять оказалось нечего (пустой корпус,
сломанный путь, недокачанный checkout): тихий "0 из 0, всё совпало" — это
не прошедшая проверка, а непроверка, которая маскируется под неё.

Без cargo тест пропускается с пометкой; в CI toolchain ставится отдельным шагом.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[1]
RUST_DIR = ROOT / "rust"
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

from humanizer_metrics import mask_foreign, strip_foreign  # noqa: E402
from humanizer_metrics.burstiness import _word_count  # noqa: E402
from humanizer_metrics.markers import scan_hard_bans, scan_markers  # noqa: E402
from razdel import sentenize  # noqa: E402

CORPUS_DIRS = ("raw", "human", "humanized", "literary", "modern")


def corpus_files() -> list[Path]:
    return [p for d in CORPUS_DIRS for p in sorted((ROOT / "eval" / "corpus" / d).glob("*.txt"))]


def _corpus_cases() -> list[tuple[str, str]]:
    return [(p.name, p.read_text(encoding="utf-8")) for p in corpus_files()]


def _markdown_boundary_cases() -> list[tuple[str, str]]:
    """Таблица вариантов границ markdown — та самая, что в scripts/test_markers.py.

    Импортируется (exec_module) и исполняется как есть, вместе с собственными
    check(...) этого файла: это цена честного "импорт, не копия" — таблица не
    может разойтись с тем, что реально гоняет регресс Python-сканера.
    """
    spec = importlib.util.spec_from_file_location(
        "_test_markers_for_rust_parity", ROOT / "scripts" / "test_markers.py",
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return [(f"[{name}]", text) for name, text, _expected in module.MARKDOWN_CASES]


def _compute_markdown(text: str) -> dict:
    return {"mask": mask_foreign(text), "strip": strip_foreign(text)}


def _compute_markers(text: str) -> dict:
    """Хард-баны и маркеры поверх `mask_foreign(text)` — тот же вход, что в
    `humanizer_metrics.analyze`. Позиции Python считает в кодовых точках
    (индексы строки), Rust — в байтах (см. markers.rs); сравнивать их сырыми
    нельзя, поэтому здесь позиции Python переводятся в байтовые смещения той
    же UTF-8 строки перед сверкой с ответом humanizer-parity.

    Форма результата зеркалит `MarkerScan` из markers.rs ({"hits": [...],
    "truncated": bool}): у Python `re` предела возвратов нет, он досчитывает
    любой текст до конца, поэтому `truncated` здесь всегда False — и сверка
    с Rust ловит как находку любое `true` в ответе humanizer-parity на
    корпусе (там, где эталон гарантированно полный)."""
    masked = mask_foreign(text)

    def to_bytes(codepoint_pos: int) -> int:
        return len(masked[:codepoint_pos].encode("utf-8"))

    def scan_to_json(hits):
        return {
            "hits": [
                {
                    "category": h.category,
                    "name": h.marker,
                    "count": h.count,
                    "positions": [to_bytes(p) for p in h.positions],
                }
                for h in hits
            ],
            "truncated": False,
        }

    return {
        "hard_bans": scan_to_json(scan_hard_bans(masked)),
        "markers": scan_to_json(scan_markers(masked)),
    }


def _compute_segment(text: str) -> dict:
    """Границы предложений и счёт слов — `razdel.sentenize` + `_word_count`
    из `humanizer_metrics.burstiness` (то же, что использует `rhythm()`).

    Сравниваются ТЕКСТЫ предложений, не позиции: в отличие от markers
    (Python считает в кодовых точках, Rust — в байтах, нужен перевод), здесь
    обе стороны режут один и тот же текст на подстроки, а подстроки сравнимы
    как строки один в один, без пересчёта смещений."""
    sents = [s.text for s in sentenize(text)]
    return {"sentences": sents, "word_counts": [_word_count(s) for s in sents]}


@dataclass
class ModuleSpec:
    cases: Callable[[], list[tuple[str, str]]]
    compute: Callable[[str], dict]
    rust_module: str = ""  # пусто — тот же ключ, что в MODULES
    exclude: tuple[str, ...] = field(default_factory=tuple)


# Новый модуль — одна запись здесь.
MODULES: dict[str, ModuleSpec] = {
    "markdown": ModuleSpec(cases=_corpus_cases, compute=_compute_markdown),
    # Та же пара функций модуля, но на граничных случаях из test_markers.py,
    # а не на корпусе: там представлены не все варианты (закрытие оградой
    # длиннее открывающей, тильды не закрывают кавычки и т.п.).
    "markdown-cases": ModuleSpec(cases=_markdown_boundary_cases, compute=_compute_markdown,
                                  rust_module="markdown"),
    "markers": ModuleSpec(cases=_corpus_cases, compute=_compute_markers),
    "segment": ModuleSpec(cases=_corpus_cases, compute=_compute_segment),
}


def build_binary(cargo: str) -> Path:
    res = subprocess.run(
        [cargo, "build", "--release", "-p", "humanizer-parity"],
        cwd=RUST_DIR, capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if res.returncode != 0:
        print(res.stdout)
        print(res.stderr)
        raise SystemExit("[rust-parity] ✗ сборка humanizer-parity упала")
    name = "humanizer-parity.exe" if os.name == "nt" else "humanizer-parity"
    return RUST_DIR / "target" / "release" / name


def run_module(name: str, spec: ModuleSpec, binary: Path, tmp_root: Path) -> tuple[int, int, list[str]]:
    """Возвращает (совпало, всего случаев, расхождения)."""
    cases = spec.cases()
    if not cases:
        # Пустой провайдер — не "нечего сравнивать значит всё совпало", а
        # отдельный отказ: сломанный путь к корпусу или сломанный провайдер
        # случаев не должен тихо превратиться в зелёный прогон.
        return 0, 0, [f"[{name}]: ни одного случая для сверки — провайдер вернул пустой список"]

    tmp = tmp_root / name
    tmp.mkdir(parents=True, exist_ok=True)
    temp_paths: list[Path] = []
    for i, (_label, text) in enumerate(cases):
        tf = tmp / f"case_{i}.txt"
        tf.write_text(text, encoding="utf-8", newline="\n")  # LF на обеих сторонах
        temp_paths.append(tf)

    rust_module = spec.rust_module or name
    res = subprocess.run(
        [str(binary), "--module", rust_module, *map(str, temp_paths)],
        capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if res.returncode != 0:
        return 0, len(cases), [f"[{name}] humanizer-parity упал:\n{res.stderr}"]

    rust_by_file: dict[str, dict] = {}
    for line in res.stdout.splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        rust_by_file[obj["file"]] = obj

    failures: list[str] = []
    passed = 0
    for (label, _text), tf in zip(cases, temp_paths):
        py = spec.compute(tf.read_text(encoding="utf-8"))
        rust = rust_by_file.get(str(tf))
        if rust is None:
            failures.append(f"{label} [{name}]: нет ответа от humanizer-parity")
            continue
        diffs = {k: (v, rust.get(k)) for k, v in py.items() if k not in spec.exclude and v != rust.get(k)}
        if diffs:
            for fld, (pv, rv) in diffs.items():
                failures.append(f"{label} [{name}.{fld}]: py != rust\n      py   {pv!r}\n      rust {rv!r}")
        else:
            passed += 1
    return passed, len(cases), failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--module", choices=sorted(MODULES), help="сверить один модуль")
    group.add_argument("--all", action="store_true", help="сверить все зарегистрированные модули")
    args = parser.parse_args()

    cargo = shutil.which("cargo")
    if not cargo:
        print("[rust-parity] ! cargo не найден, паритет не проверен")
        return 0

    names = sorted(MODULES) if args.all else [args.module]
    binary = build_binary(cargo)
    tmp_root = ROOT / "eval" / "out" / "rust_parity"

    total_passed = 0
    total_checked = 0
    total_failures: list[str] = []
    for name in names:
        passed, checked, failures = run_module(name, MODULES[name], binary, tmp_root)
        total_passed += passed
        total_checked += checked
        total_failures += failures

    print("=== test_rust_parity ===")
    print(f"  модули: {', '.join(names)}; случаев: {total_checked}; совпало: {total_passed}")
    if total_checked == 0:
        print("  ✗ не сравнено ни одного случая — см. сообщения выше")
        return 1
    if total_failures:
        for msg in total_failures:
            print("  ✗", msg)
        return 1
    print("OK — Rust совпадает с Python по модулям:", ", ".join(names))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
