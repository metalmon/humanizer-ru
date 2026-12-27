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
ключа "file", он только у бинаря), список полей, исключённых из сравнения
(exclude — нужен Task 5: не всё в report сравнимо один в один, например
плавающая точка), и список полей с контрактом «до бита» (bitwise — нужен
ревью Task 6: для MATTR спецификация обещает не допуск, а побитовое
совпадение f64, которое FLOAT_TOLERANCE физически не способен проверить —
см. ModuleSpec.bitwise и _float_bits ниже).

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
import struct
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[1]
RUST_DIR = ROOT / "rust"
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

from humanizer_metrics import mask_foreign, strip_foreign  # noqa: E402
from humanizer_metrics.burstiness import _word_count, rhythm  # noqa: E402
from humanizer_metrics.editorial import readiness, readiness_lines  # noqa: E402
from humanizer_metrics.lexical import lexical_stats  # noqa: E402
from humanizer_metrics.markers import scan_hard_bans, scan_markers  # noqa: E402
from humanizer_metrics.repeats import repeat_stats  # noqa: E402
from humanizer_metrics.structure import structure_stats  # noqa: E402
from razdel import sentenize  # noqa: E402

FLOAT_TOLERANCE = 1e-9  # шаг 5 task-5-brief.md: плавающая точка — не строковое равенство.


def _float_bits(value: float) -> int:
    """Биты `f64` как беззнаковое 64-битное целое, little-endian — то же
    представление, что даёт Rust `f64::to_bits()` на x86/x64/ARM (везде, где
    реально гоняется этот харнесс: `to_bits()` — это `transmute` без обмена
    байт, и сравнивать его с `struct.pack('<d', ...)` корректно ровно на
    little-endian архитектурах).

    Нужна для полей из `ModuleSpec.bitwise` (ревью Task 6): `FLOAT_TOLERANCE`
    (1e-9) на семь порядков шире одного ULP вблизи типичных значений MATTR
    (~1e-16–1e-17) и физически не ловит расхождение в последнем бите —
    «совпадает до бита» проверяется только явным сравнением битового
    представления, не разностью с допуском."""
    return struct.unpack("<Q", struct.pack("<d", value))[0]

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


def _structure_boundary_cases() -> list[tuple[str, str]]:
    """Границы `structure_stats`/`is_truncated`, которых нет в корпусе
    `eval/corpus` — ревью задачи 5 (Important 2): `str.splitlines()` в Python
    режет строки шире, чем `\\n` (LS/PS/NEL/`\\v`/`\\f`/`\\x1c-\\x1e`/CR), и это
    переживает copy-paste из веб-страниц и rich-text редакторов. Без этого на
    стороне Rust `is_truncated` переворачивает результат."""
    return [
        (
            "[u2028-last-line-short]",
            "Вводные слова тут достаточно длинные чтобы хватило слов. Коротко тут",
        ),
    ]


def _compute_rhythm(text: str) -> dict:
    """Ритм предложений — `rhythm()` на ПРОЗЕ (`strip_foreign`), тот же вход,
    что получает `rhythm()` внутри `humanizer_metrics.analyze`."""
    return rhythm(strip_foreign(text)).as_dict()


def _compute_structure(text: str) -> dict:
    """Структура документа — `structure_stats()` на той же прозе, что и ритм."""
    return structure_stats(strip_foreign(text)).as_dict()


def _compute_lexical(text: str) -> dict:
    """Лексическое разнообразие — `lexical_stats()` на той же прозе, что и ритм.

    `mattr_bits` — побитовое представление `mattr` (см. `_float_bits`), для
    сверки по контракту «до бита» (`ModuleSpec.bitwise`, ревью Task 6).
    `mattr` остаётся в словаре и сравнивается как раньше, на допуске — это
    не дублирование, а дополнительный сигнал: если когда-нибудь разойдётся
    именно `mattr_bits` при совпадающем (в допуске) `mattr`, диагностика
    харнесса укажет точно на это поле, а не потеряется в допуске."""
    stats = lexical_stats(strip_foreign(text)).as_dict()
    stats["mattr_bits"] = _float_bits(stats["mattr"])
    return stats


def _compute_repeats(text: str) -> dict:
    """Повтор фраз между абзацами — `repeat_stats()` на той же прозе, что и ритм."""
    return repeat_stats(strip_foreign(text)).as_dict()


def _compute_readiness(text: str) -> dict:
    """Готовность текста к отправке — `readiness(text)` на ТЕКСТЕ хоста как
    есть (не на прозе и не на `masked`): `editorial.py:readiness()` сама
    зовёт `mask_foreign` внутри, но кладёт в каждый хит срез ОРИГИНАЛЬНОГО
    текста (см. doc-комментарий `readiness.rs`). Python считает позиции в
    кодовых точках, Rust — в байтах; как и в `_compute_markers`, здесь
    позиции переводятся в байтовые смещения — но смещения ТЕКСТА `text`, а
    не `masked`: результат `readiness()` адресует оригинал, не маскированную
    проекцию.

    `lines` сверяется отдельно, на СЫРЫХ (кодоточечных) хитах Python, без
    перевода в байты: `readiness_lines`/`readiness.rs::lines` печатают
    позицию в кодовых точках, как `editorial.py:86` (ревью задачи 7,
    Important 3) — байтового перевода здесь не требуется. `truncated` у
    Python всегда `False`: `re` не ограничивает число возвратов, поэтому
    любой `true` у Rust на корпусе — настоящая находка (как в
    `_compute_markers`), не ожидаемое расхождение."""
    def to_bytes(codepoint_pos: int) -> int:
        return len(text[:codepoint_pos].encode("utf-8"))

    hits = readiness(text)
    return {
        "hits": [
            {"kind": h["kind"], "start": to_bytes(h["start"]), "end": to_bytes(h["end"]), "text": h["text"]}
            for h in hits
        ],
        "truncated": False,
        "lines": readiness_lines(hits),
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


def _values_equal(py_value, rust_value) -> bool:
    """Сверка одного поля: плавающая точка — с допуском FLOAT_TOLERANCE (шаг 5
    task-5-brief.md), остальное — строгим равенством, как раньше. `bool` в
    Python — подкласс `int`, но `isinstance(True, float)` всё равно False,
    так что bool-поля (`truncated_ending`) сюда не попадают по ошибке."""
    if isinstance(py_value, float) or isinstance(rust_value, float):
        if not isinstance(py_value, (int, float)) or not isinstance(rust_value, (int, float)):
            return False
        return abs(float(py_value) - float(rust_value)) <= FLOAT_TOLERANCE
    return py_value == rust_value


@dataclass
class ModuleSpec:
    cases: Callable[[], list[tuple[str, str]]]
    compute: Callable[[str], dict]
    rust_module: str = ""  # пусто — тот же ключ, что в MODULES
    exclude: tuple[str, ...] = field(default_factory=tuple)
    # Поля с контрактом «до бита», не «в пределах допуска» (ревью Task 6).
    # Видимая запись, как и exclude — не ветка, зашитая в run_module под
    # конкретное имя модуля. compute() обязан положить в словарь целое
    # (`_float_bits(...)`, не сам float) под этим именем с обеих сторон —
    # у целых `_values_equal` и так строгое равенство, но run_module ниже
    # вдобавок проверяет, что поле вообще присутствует, и на расхождении
    # печатает ULP, а не просто "py != rust".
    bitwise: tuple[str, ...] = field(default_factory=tuple)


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
    "rhythm": ModuleSpec(cases=_corpus_cases, compute=_compute_rhythm),
    # title_case_headings требует морфологии (_is_common_noun_capitalized,
    # pymorphy3) — в Rust до задачи 8 эта ветка без морфологии и всегда даёт
    # 0 (см. rust/humanizer-core/src/structure.rs). Явное исключение, не
    # молчаливое отсутствие поля: задача 8 вернёт его в сравнение.
    "structure": ModuleSpec(cases=_corpus_cases, compute=_compute_structure,
                             exclude=("title_case_headings",)),
    # Границы str.splitlines() (LS/PS и т.п.) — не на корпусе, см. ревью задачи 5.
    "structure-cases": ModuleSpec(cases=_structure_boundary_cases, compute=_compute_structure,
                                   rust_module="structure", exclude=("title_case_headings",)),
    # mattr — контракт «до бита» (см. doc-комментарий lexical.rs и ревью
    # Task 6): FLOAT_TOLERANCE для него слишком грубый допуск.
    "lexical": ModuleSpec(cases=_corpus_cases, compute=_compute_lexical,
                           bitwise=("mattr_bits",)),
    "repeats": ModuleSpec(cases=_corpus_cases, compute=_compute_repeats),
    "readiness": ModuleSpec(cases=_corpus_cases, compute=_compute_readiness),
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

        case_failures: list[str] = []
        for bf in spec.bitwise:
            # Громкая проверка самого контракта, не только значений: если
            # compute() или Rust-ветка когда-нибудь перестанут класть это
            # поле, молчаливый пропуск превратил бы «сверено до бита» в
            # непроверку под тем же зелёным именем модуля.
            if bf not in py or bf not in rust:
                case_failures.append(
                    f"{label} [{name}.{bf}]: поле для сверки «до бита» не нашлось "
                    f"(py есть={bf in py}, rust есть={bf in rust}) — контракт не проверен"
                )
            elif py[bf] != rust[bf]:
                ulp = abs(int(py[bf]) - int(rust[bf]))
                case_failures.append(
                    f"{label} [{name}.{bf}]: побитовое расхождение, ULP={ulp}\n"
                    f"      py   {py[bf]!r}\n      rust {rust[bf]!r}"
                )

        skip = set(spec.exclude) | set(spec.bitwise)
        diffs = {
            k: (v, rust.get(k))
            for k, v in py.items()
            if k not in skip and not _values_equal(v, rust.get(k))
        }
        for fld, (pv, rv) in diffs.items():
            case_failures.append(f"{label} [{name}.{fld}]: py != rust\n      py   {pv!r}\n      rust {rv!r}")

        if case_failures:
            failures.extend(case_failures)
        else:
            passed += 1
    return passed, len(cases), failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    # action="append": флаг можно повторить (--module rhythm --module structure),
    # чтобы сверить несколько модулей за один прогон, не пересобирая бинарь заново.
    group.add_argument("--module", choices=sorted(MODULES), action="append",
                        help="сверить модуль (можно повторять)")
    group.add_argument("--all", action="store_true", help="сверить все зарегистрированные модули")
    args = parser.parse_args()

    cargo = shutil.which("cargo")
    if not cargo:
        print("[rust-parity] ! cargo не найден, паритет не проверен")
        return 0

    names = sorted(MODULES) if args.all else sorted(dict.fromkeys(args.module))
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
