#!/usr/bin/env python3
"""Задача 6 слоя проверки согласования: исполняемый гейт порога молчания.

Зачем. `rust/GRAMMAR-SILENCE.md` измерил и обосновал порог отключения —
**1 ложная находка на 1000 слов грамматичного текста** (нагрузка на
читателя, не подгонка под замер). До этого скрипта порог жил только в
тексте документа: ни один тест и ни один скрипт не сравнивал его с
остатком программно (ревью задачи 8, переповерено). Гейт, который никто
не исполняет, гейтом не является.

Этот скрипт:
1. Собирает `humanizer-parity` (модуль `grammar`, задача 6 добавляет его
   в `rust/humanizer-parity/src/main.rs` — гоняет `humanizer_gram::check`
   из задачи 2 со всеми тремя правилами: числовое согласование, падежное,
   цифра-против-прописи).
2. Прогоняет его по каталогу или файлу и считает находки **по каждому
   виду отдельно** и на 1000 слов (не только в процентах — абсолютная
   плотность читается прямо, без арифметики в уме).
3. Сравнивает КАЖДЫЙ вид с порогом и падает ненулевым кодом возврата,
   если хоть один вид его превысил — ровно то решение, которое описывает
   `GRAMMAR-SILENCE.md`: «если какой-то вид шумит выше порога, правило
   отключается, а не подкручивается».

Порог читается ИЗ ДОКУМЕНТА (`rust/GRAMMAR-SILENCE.md`, машиночитаемая
метка `max_findings_per_1000_words = ...` рядом с абзацем, где он
обоснован) — не продублирован здесь числом, который мог бы разойтись с
документом молча.

Деловая часть корпуса (документы заказчика) остаётся вне репозитория:
путь задаётся аргументом. Без аргумента берётся то, что уже в репозитории
— прозаическая часть `eval/corpus/human`. Локальный каталог для деловой
части — `eval/corpus/customer/` (гитигнорен, см. `.gitignore`) — не
обязателен, это просто предложенное место, если не хочется указывать
путь вне репозитория каждый раз.

Run:
    python scripts/measure_grammar_silence.py                     # eval/corpus/human
    python scripts/measure_grammar_silence.py eval/corpus/customer # деловая часть, если положена туда
    python scripts/measure_grammar_silence.py C:/путь/к/документам # деловая часть, любое место
"""

from __future__ import annotations

import argparse
import importlib.util
import re
import shutil
import sys
import types
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

from ru_plural import plural as ru_plural  # noqa: E402


def _load_module(path: Path, name: str) -> types.ModuleType:
    """Импорт файла как модуля (`exec_module`), не копия его содержимого —
    тот же приём, что `scripts/measure_facts_morph.py` применяет к
    `test_rust_parity.py`: один измеритель `build_binary`/`_run_binary` на
    все скрипты, а не второй рядом."""
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


TRP = _load_module(ROOT / "scripts" / "test_rust_parity.py", "_trp_for_grammar_silence")

# Соответствует `FindingKind` (`rust/humanizer-gram/src/lib.rs`) и
# `finding_kind_name` (`rust/humanizer-parity/src/main.rs`, модуль "grammar").
KINDS = [
    "numeral_agreement",
    "case_agreement",
    "spelled_number_mismatch",
    "spelled_form_mismatch",
]

SILENCE_DOC = ROOT / "rust" / "GRAMMAR-SILENCE.md"
THRESHOLD_RE = re.compile(r"max_findings_per_1000_words\s*=\s*([\d.]+)")

# Предел длины командной строки Windows (~32К символов) — тот же приём
# батчей, что `measure_facts_morph.py::_rust_word_info` применяет к словам.
CHUNK = 200


def read_threshold() -> float:
    if not SILENCE_DOC.exists():
        raise SystemExit(f"[grammar-silence] ✗ не найден {SILENCE_DOC}")
    text = SILENCE_DOC.read_text(encoding="utf-8")
    m = THRESHOLD_RE.search(text)
    if not m:
        raise SystemExit(
            f"[grammar-silence] ✗ не нашёл машиночитаемую метку "
            f"'max_findings_per_1000_words = ...' в {SILENCE_DOC} — порог "
            "живёт только в прозе документа, сравнить программно нечем"
        )
    return float(m.group(1))


def gather_files(path: Path) -> list[Path]:
    if path.is_file():
        return [path]
    if not path.is_dir():
        raise SystemExit(f"[grammar-silence] ✗ путь не найден: {path}")
    files = sorted(p for p in path.rglob("*") if p.is_file() and p.suffix.lower() in (".txt", ".md"))
    if not files:
        raise SystemExit(f"[grammar-silence] ✗ в {path} нет файлов .txt/.md")
    return files


def measure(binary: Path, files: list[Path]) -> dict:
    by_file: dict[str, dict] = {}
    for start in range(0, len(files), CHUNK):
        by_file.update(TRP._run_binary(binary, "grammar", files[start : start + CHUNK]))

    total_words = 0
    counts = {k: 0 for k in KINDS}
    examples: dict[str, list[str]] = {k: [] for k in KINDS}
    for f in files:
        # Байты, не `read_text()`: `Path.read_text()` переводит CRLF в LF
        # (universal newlines) и на каждом `\r\n` файла сдвигает байтовую
        # длину на единицу от того, что реально читает `fs::read_to_string`
        # Rust (он `\r` не трогает) — находка на CRLF-файле (у корневых
        # `*.md` они есть) съезжает на число строк ДО неё, и чем дальше в
        # файле, тем сильнее (проверено на `CHANGELOG.md`: без этой правки
        # фрагменты находок — мусор). Строгий `errors="strict"`: если Rust
        # прочитал файл как UTF-8 без ошибки (иначе он упал бы сам, см.
        # `run_module`), Python обязан декодировать те же байты так же —
        # тихая замена `errors="replace"` здесь снова рассинхронила бы
        # байтовые смещения, не исправив их.
        text_bytes = f.read_bytes()
        text = text_bytes.decode("utf-8")
        total_words += len(text.split())
        entry = by_file.get(str(f))
        if entry is None:
            raise SystemExit(f"[grammar-silence] ✗ нет ответа humanizer-parity для {f}")
        for finding in entry["findings"]:
            kind = finding["kind"]
            if kind not in counts:
                raise SystemExit(f"[grammar-silence] ✗ неизвестный вид находки: {kind}")
            counts[kind] += 1
            if len(examples[kind]) < 5:
                snippet = text_bytes[finding["start"] : finding["end"]].decode("utf-8", errors="replace")
                examples[kind].append(f"{f.name}: «{snippet}»")
    return {
        "n_files": len(files),
        "total_words": total_words,
        "counts": counts,
        "examples": examples,
    }


def report(stats: dict, threshold: float) -> tuple[str, bool]:
    words = stats["total_words"]
    lines = [
        f"[grammar-silence] корпус: {stats['n_files']} "
        f"{ru_plural(stats['n_files'], 'файл', 'файла', 'файлов')}, {words} слов",
        f"[grammar-silence] порог: {threshold} находок на 1000 слов "
        f"({SILENCE_DOC.relative_to(ROOT).as_posix()})",
    ]
    failed: list[tuple[str, int, float]] = []
    for kind in KINDS:
        n = stats["counts"][kind]
        rate = (n / words * 1000) if words else 0.0
        over = rate > threshold
        mark = "⛔ ПРЕВЫШЕН" if over else "ок"
        lines.append(f"  {kind:<24} {n:>5} находок   {rate:7.3f} на 1000 слов   [{mark}]")
        for ex in stats["examples"][kind]:
            lines.append(f"      - {ex}")
        if over:
            failed.append((kind, n, rate))

    total = sum(stats["counts"].values())
    total_rate = (total / words * 1000) if words else 0.0
    lines.append(f"  {'всего':<24} {total:>5} находок   {total_rate:7.3f} на 1000 слов")

    if failed:
        names = ", ".join(f"{k} ({r:.3f}/1000 > {threshold})" for k, _, r in failed)
        lines.append(f"[grammar-silence] ⛔ порог превышен: {names}")
    else:
        lines.append("[grammar-silence] OK — порог не превышен ни одним видом")
    return "\n".join(lines), bool(failed)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "path",
        nargs="?",
        default=str(ROOT / "eval" / "corpus" / "human"),
        help="файл или каталог грамматичного текста (по умолчанию — eval/corpus/human, часть в репозитории)",
    )
    args = parser.parse_args()

    cargo = shutil.which("cargo")
    if not cargo:
        print("[grammar-silence] ✗ cargo не найден — измерение требует humanizer-parity")
        return 1

    threshold = read_threshold()
    files = gather_files(Path(args.path))

    binary = TRP.build_binary(cargo)
    stats = measure(binary, files)

    text, failed = report(stats, threshold)
    print(text)
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
