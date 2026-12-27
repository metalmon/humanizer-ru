#!/usr/bin/env python3
"""Паритет Rust-порта (rust/humanizer-core) с движком Python.

humanizer-core переносится модуль за модулем с одним и тем же эталоном —
skills/humanizer-ru/scripts/humanizer_metrics/. Этот харнесс не даёт Rust-ветке
стать вторым, расходящимся сканером: на eval/corpus результат Rust и Python
сверяется построчно по каждому зарегистрированному модулю.

Новый модуль добавляется в MODULES одной записью — comparison-функцией,
которая сводит текст к сравнимым полям (без ключа "file", он только у
бинаря). Поля можно частично исключить через "exclude" (нужно Task 5 —
не всё в report сравнимо один в один, например плавающая точка).

Python читает файлы через Path.read_text() — это universal newlines,
CRLF и одинокий CR уже схлопнуты в LF. Rust-крейт сам такого не делает
(хост передаёт текст как есть, с \\r), поэтому для честного сравнения
харнесс сам нормализует CRLF→LF и кормит Rust тем же текстом через
временные файлы — нормализация живёт здесь, а не внутри крейта.

Без cargo тест пропускается с пометкой; в CI toolchain ставится отдельным шагом.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[1]
RUST_DIR = ROOT / "rust"
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

from humanizer_metrics import mask_foreign, strip_foreign  # noqa: E402

CORPUS_DIRS = ("raw", "human", "humanized", "literary", "modern")


def corpus_files() -> list[Path]:
    return [p for d in CORPUS_DIRS for p in sorted((ROOT / "eval" / "corpus" / d).glob("*.txt"))]


def _compute_markdown(text: str) -> dict:
    return {"mask": mask_foreign(text), "strip": strip_foreign(text)}


# Модуль → (функция text->сравнимые поля, поля, исключённые из сравнения).
MODULES: dict[str, tuple[Callable[[str], dict], tuple[str, ...]]] = {
    "markdown": (_compute_markdown, ()),
}


def build_binary(cargo: str) -> Path:
    res = subprocess.run(
        [cargo, "build", "--release", "-p", "humanizer-parity"],
        cwd=RUST_DIR, capture_output=True, text=True, check=False,
    )
    if res.returncode != 0:
        print(res.stdout)
        print(res.stderr)
        raise SystemExit("[rust-parity] ✗ сборка humanizer-parity упала")
    name = "humanizer-parity.exe" if os.name == "nt" else "humanizer-parity"
    return RUST_DIR / "target" / "release" / name


def run_module(name: str, compute: Callable[[str], dict], exclude: tuple[str, ...],
                binary: Path, tmp_root: Path) -> tuple[int, list[str]]:
    tmp = tmp_root / name
    tmp.mkdir(parents=True, exist_ok=True)
    files = corpus_files()
    temp_paths: list[Path] = []
    for f in files:
        text = f.read_text(encoding="utf-8")  # universal newlines: CRLF/CR уже LF
        tf = tmp / f.name
        tf.write_text(text, encoding="utf-8", newline="\n")
        temp_paths.append(tf)

    res = subprocess.run(
        [str(binary), "--module", name, *map(str, temp_paths)],
        capture_output=True, text=True, check=False,
    )
    if res.returncode != 0:
        return 0, [f"[{name}] humanizer-parity упал:\n{res.stderr}"]

    rust_by_file: dict[str, dict] = {}
    for line in res.stdout.splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        rust_by_file[obj["file"]] = obj

    failures: list[str] = []
    passed = 0
    for src, tf in zip(files, temp_paths):
        py = compute(tf.read_text(encoding="utf-8"))
        rust = rust_by_file.get(str(tf))
        if rust is None:
            failures.append(f"{src.name} [{name}]: нет ответа от humanizer-parity")
            continue
        diffs = {k: (v, rust.get(k)) for k, v in py.items() if k not in exclude and v != rust.get(k)}
        if diffs:
            for field, (pv, rv) in diffs.items():
                failures.append(f"{src.name} [{name}.{field}]: py != rust\n      py   {pv!r}\n      rust {rv!r}")
        else:
            passed += 1
    return passed, failures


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
    total_failures: list[str] = []
    for name in names:
        compute, exclude = MODULES[name]
        passed, failures = run_module(name, compute, exclude, binary, tmp_root)
        total_passed += passed
        total_failures += failures

    total_files = len(corpus_files()) * len(names)
    print("=== test_rust_parity ===")
    print(f"  модули: {', '.join(names)}; файлов: {total_files}; совпало: {total_passed}")
    if total_failures:
        for msg in total_failures:
            print("  ✗", msg)
        return 1
    print("OK — Rust совпадает с Python по модулям:", ", ".join(names))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
