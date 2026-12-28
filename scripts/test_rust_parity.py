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

`--cli` (задача 10) — отдельный режим: сверяет не внутренний харнесс-бинарь
humanizer-parity, а НАСТОЯЩИЙ `humanizer --json` (`rust/humanizer-cli`) с
`ScanReport.as_dict()` на корпусе × 5 жанров — контракт, который видит
скилл, вызывая CLI вместо Python. См. `run_cli_parity`/`_compare_cli` ниже.

Без cargo тест пропускается с пометкой; в CI toolchain ставится отдельным шагом.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import shutil
import statistics
import struct
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[1]
RUST_DIR = ROOT / "rust"
sys.path.insert(0, str(ROOT / "skills" / "humanizer-ru" / "scripts"))

# Консоль Windows (cp1251, cp866) не печатает ⛔/✗/кириллицу в сообщениях о
# расхождении — без этого само сообщение об упавшей сверке роняло бы скрипт
# UnicodeEncodeError раньше, чем его кто-то прочитает (поймано вживую при
# отладке `--cli`, задача 10).
for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

from humanizer_metrics import cyrillic_share, mask_foreign, scan_report, strip_foreign  # noqa: E402
from humanizer_metrics.burstiness import _word_count, rhythm  # noqa: E402
from humanizer_metrics.editorial import readiness, readiness_lines  # noqa: E402
from humanizer_metrics.facts import diff_facts, facts_verdict  # noqa: E402
from humanizer_metrics.lexical import lexical_stats  # noqa: E402
from humanizer_metrics.markers import GENRES, scan_hard_bans, scan_markers  # noqa: E402
from humanizer_metrics.morphology import _is_cyrillic_word, get_morph, morph_stats  # noqa: E402
from humanizer_metrics.repeats import repeat_stats  # noqa: E402
from humanizer_metrics.score import BAND_CLEAN, NV_PENALTY_MAX, NV_TARGET, _band  # noqa: E402
from humanizer_metrics.structure import structure_stats  # noqa: E402
from razdel import sentenize, tokenize  # noqa: E402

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


def _compute_morphology(text: str) -> dict:
    """Морфология — `morph_stats()` на той же прозе, что structure/lexical/repeats.

    `MorphStats.as_dict()` не кладёт пословный разбор (`words` в ответе
    `humanizer-parity` — только у Rust, для послойного отчёта, см.
    `generate_morphology_report`); обычная сверка по `nouns`/`verbs`/
    `noun_verb_ratio`/`nominalizations`/`tokens` игнорирует лишнее поле."""
    return morph_stats(strip_foreign(text)).as_dict()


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


def _synthetic_cases() -> list[tuple[str, str]]:
    """11 синтетических случаев из `scripts/test_web_parity.py` (`SYNTHETIC`) —
    границы Markdown, ложные диапазоны, устойчивые выражения, артефакты
    копипасты, стерильность, токенизация лексики, повтор фраз, аббревиатура в
    конце предложения, нумерованный список, ссылка Markdown, диалог со слэшем.

    Импортом (exec_module), не копией: это ровно те стыки, на которых ломаются
    порты и которых нет в `eval/corpus`, и копия разошлась бы с эталоном,
    который она должна проверять. `test_web_parity.py` при импорте ничего не
    исполняет (весь прогон под `if __name__ == "__main__"`).
    """
    spec = importlib.util.spec_from_file_location(
        "_test_web_parity_for_rust_parity", ROOT / "scripts" / "test_web_parity.py",
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return [(f"[{name}]", text) for name, text in module.SYNTHETIC.items()]


# Полоса вердикта в машинный ключ. Словарь строится из самого `_band`, а не из
# выписанных руками «чисто»/«правка»/«рерайт»: переименование полосы в
# score.py должно ронять сверку, а не тихо расходиться с Rust. Нужен модулю
# `scan:<жанр>` humanizer-parity, который сверяет диагностический
# `score_wo_nv`/`band` машинным ключом (см. doc-комментарий `band_name` в
# rust/humanizer-parity/src/main.rs) — настоящий CLI (`--cli` ниже) сверяется
# по самой русской строке `Band::as_str()` (задача 10), без этой карты.
BAND_NAMES = {_band(100): "clean", _band(BAND_CLEAN - 1): "edit", _band(0): "rewrite"}
assert len(BAND_NAMES) == 3, f"_band отдал не три разных полосы: {BAND_NAMES}"
# Тот же префикс, которым отбирает причину «номинальность»
# `scripts/test_web_parity.py` (NV_REASON_PREFIX) и Rust-бинарь.
NV_REASON_PREFIX = "номинальность"


def _compute_scan(text: str, genre: str) -> dict:
    """Полный отчёт сканера — `scan_report(text, genre)`.

    Балл и полосу НЕЛЬЗЯ требовать точно целиком: `score.py:244` считает штраф
    за номинальность от `noun_verb_ratio`, а полосы — жёсткие отсечки на 85 и
    60, поэтому любое расхождение в ранжировании разборов (объявленный допуск
    задачи 8, `rust/PARITY.md`) двигает и балл, и полосу. Форма проверки — та
    же, что в `scripts/test_web_parity.py:147-151`:

    - `score_wo_nv` — балл, пересобранный из штрафов БЕЗ причины
      «номинальность» и зажатый в [0, 100] (собирается из штрафов ДО зажима:
      у очень грязного текста счёт уходит в минус, и прибавка к зажатому нулю
      дала бы ложный разрыв), — сверяется точно;
    - `band` — полоса, посчитанная по `score_wo_nv`, — сверяется точно, и
      любое расхождение валит гейт;
    - `nv_penalty`, `noun_verb_ratio` и сам `score` — в допуске,
      объявленном в `rust/PARITY.md` (`ModuleSpec.tolerant` ниже).

    `penalties` сверяются дословно, тоже без причины «номинальность»: строки
    собираются теми же f-строками и из тех же чисел, что и сами штрафы, так
    что расхождение в строке — это расхождение в расчёте.

    `unmeasured` у Python пуст всегда: морфология есть, а предела возвратов у
    `re` не существует. Поэтому любой непустой `unmeasured` у Rust на корпусе
    — настоящая находка (молчаливое усечение), а не ожидаемое расхождение.

    Позиции переводятся из кодовых точек в байты `text` — ИСХОДНОГО текста, а
    не `mask_foreign(text)`, по которому попадания искались (ревью задачи 9,
    Critical: раньше здесь стоял `masked`, и эталон был подогнан под неверную
    систему координат Rust, из-за чего зелёный прогон про спаны не доказывал
    ничего). Это отличается от `_compute_markers`, где `masked` на месте
    ЗАКОННО: там заглушенный текст подаётся на вход намеренно и его координаты
    и есть результат модуля. Здесь же результат — отчёт для хоста, который
    адресует текст хоста.
    """
    rep = scan_report(text, genre)

    def to_bytes(codepoint_pos: int) -> int:
        return len(text[:codepoint_pos].encode("utf-8"))

    def hits(items: list) -> list[dict]:
        return [{"category": h.category, "name": h.marker, "count": h.count,
                 "positions": [to_bytes(p) for p in h.positions]} for h in items]

    nv_penalty = sum(-pts for reason, pts in rep.score.penalties
                     if reason.startswith(NV_REASON_PREFIX))
    score_wo_nv = max(0, min(100, 100 + sum(pts for reason, pts in rep.score.penalties
                                            if not reason.startswith(NV_REASON_PREFIX))))
    return {
        "score": rep.score.score,
        "score_wo_nv": score_wo_nv,
        "band": BAND_NAMES[_band(score_wo_nv)],
        "nv_penalty": nv_penalty,
        "noun_verb_ratio": rep.report.morph.noun_verb_ratio,
        "penalties": [{"reason": r, "points": p} for r, p in rep.score.penalties
                      if not r.startswith(NV_REASON_PREFIX)],
        "notes": list(rep.score.notes),
        "genre": rep.genre,
        "words": rep.report.rhythm.words,
        "hard_bans": hits(rep.hard_bans),
        "markers": hits(rep.markers),
        "muted_by_genre": {"hard_bans": rep.muted_bans, "markers": rep.muted_markers},
        "readiness": [{"kind": h["kind"], "start": to_bytes(h["start"]),
                       "end": to_bytes(h["end"]), "text": h["text"]} for h in rep.readiness],
        "cyrillic": cyrillic_share(text),
        "warning": rep.as_dict().get("warning"),
        "unmeasured": [],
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


def _facts_cases() -> list[tuple[str, str]]:
    """Пары до/после для факт-замка — источник задачи 1 этапа 2
    (`scripts/measure_facts_morph.py::gather_pairs`): корпус
    `eval/corpus/raw↔humanized` по совпадающим именам плюс встроенные случаи
    `test_editorial.py`/`test_facts_numbers.py`, импортом. Переиспользуется
    тем же приёмом (`exec_module`), что `_markdown_boundary_cases`/
    `_synthetic_cases` выше — второй сборщик пар разошёлся бы с тем, которому
    он должен быть эталоном (решение задачи 1, см. doc-комментарий
    `measure_facts_morph.py`). Источник громко падает при пустом/малом наборе
    (`gather_pairs` сама бросает `SystemExit` меньше семи пар) — отдельного
    механизма здесь заводить не нужно.

    `facts`, в отличие от остальных модулей, сравнивает ДВА текста на случай,
    а не один — пара кодируется JSON-строкой `{"before", "after"}` в то же
    поле "один текст на случай", которым пользуется общий `run_module`
    (`_compute_facts` ниже её раскодирует; `humanizer-parity` — тоже, см.
    `rust/humanizer-parity/src/main.rs`): заводить для facts второй прогон
    мимо разделяемого ModuleSpec/run_module дороже, чем закодировать пару.
    """
    spec = importlib.util.spec_from_file_location(
        "_measure_facts_morph_for_rust_parity", ROOT / "scripts" / "measure_facts_morph.py",
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    pairs = module.gather_pairs()
    return [(label, json.dumps({"before": before, "after": after})) for label, before, after in pairs]


def _compute_facts(text: str) -> dict:
    """Факт-замок на паре до/после — `diff_facts(before, after)` (задача 6
    этапа 2). `text` — не текст хоста, а JSON-пара `{"before", "after"}`
    (см. `_facts_cases`).

    `requires_review` — свойство `FactsDiff`, не ключ `as_dict()` (его там
    нет вовсе) — сверяется отдельным вызовом, не через словарь.

    `review_spans` сверяется по контракту задачи (вид, позиции, текст) —
    `side`/счётчики `before`/`after` каждого спана в сравнение НЕ входят
    (`ReviewSpan` в Rust не несёт поля `side`: сторона выводится из
    счётчиков, см. doc-комментарий `review.rs`; сами счётчики с версии
    финального разбора этапа 2 питоновские и у контекстных видов тоже, но
    контракт задачи их не называет): поэтому здесь список спанов
    схлопывается до ровно тех
    четырёх полей, которые печатает `humanizer-parity`, иначе строгое
    равенство словарей (`_values_equal` в `run_module`) упало бы на лишних
    ключах Python, не на настоящем расхождении. Позиции — кодовые точки той
    стороны (`before`/`after`), на которой найден спан; переводятся в байты
    ТОЙ ЖЕ строки перед сверкой — тем же приёмом, что `_compute_markers`/
    `_compute_readiness`.
    """
    pair = json.loads(text)
    before, after = pair["before"], pair["after"]
    diff = diff_facts(before, after)
    d = diff.as_dict()

    def to_bytes(side_text: str, codepoint_pos: int) -> int:
        return len(side_text[:codepoint_pos].encode("utf-8"))

    spans = [
        {
            "kind": item["kind"],
            "start": to_bytes(before if item["side"] == "before" else after, item["start"]),
            "end": to_bytes(before if item["side"] == "before" else after, item["end"]),
            "text": item["text"],
        }
        for item in d["review_spans"]
    ]
    return {
        "ok": d["ok"], "lost": d["lost"], "added": d["added"], "kept": d["kept"],
        "soft_added": d["soft_added"], "claims_added": d["claims_added"],
        "emphasis_lost": d["emphasis_lost"], "swapped": d["swapped"],
        "review": d["review"], "review_spans": spans,
        "requires_review": diff.requires_review,
        # Флага усечения у Python нет (`re` не знает предела возвратов) —
        # сверяется с литеральным False: на этих 145 парах Rust обязан
        # досматривать тела до конца. Сверка, не видящая усечения, способна
        # его ратифицировать (финальный разбор этапа 2).
        "truncated": False,
        "status": d["status"],
        "facts_verdict": facts_verdict(diff),
    }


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
    # Поле -> максимальное допустимое |py - rust| (ревью задачи 8, Critical).
    # Видимая запись данных, как exclude/bitwise выше — не молчаливое
    # исключение поля из сверки (это запрещено отдельно), а ОБЪЯВЛЕННЫЙ
    # допуск: число берётся из наблюдённого максимума на корпусе (см.
    # rust/PARITY.md, раздел "Базовая линия"), не придумывается с запасом.
    # run_module печатает фактический максимум по каждому такому полю на
    # каждом прогоне и валит случай, где |py - rust| больше базовой линии —
    # рост допуска виден в выводе сразу, не через полгода.
    tolerant: dict[str, float] = field(default_factory=dict)
    # Метка случая -> переопределение `tolerant` для него одного. Нужно там,
    # где допуск оправдан ОДНИМ случаем, а записанный на весь модуль он
    # оставил бы поле фактически непроверенным на остальных (ревью ветки,
    # Minor 4: 138.0 по `noun_verb_ratio` оправдан `[lexical]`, а стоял на
    # всех одиннадцати синтетических случаях). Тот же стиль объявленной
    # базовой линии: числа — наблюдённые максимумы, не круглые с запасом.
    tolerant_by_label: dict[str, dict[str, float]] = field(default_factory=dict)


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
    # pymorphy3) — задача 8 реализовала эту ветку в Rust (rs-morphy4) и сняла
    # исключение: поле снова сверяется наравне с остальными.
    "structure": ModuleSpec(cases=_corpus_cases, compute=_compute_structure),
    # Границы str.splitlines() (LS/PS и т.п.) — не на корпусе, см. ревью задачи 5.
    "structure-cases": ModuleSpec(cases=_structure_boundary_cases, compute=_compute_structure,
                                   rust_module="structure"),
    # Ранжирование разбора у rs-morphy4 и pymorphy3 — независимые реализации
    # над одной моделью P(t|w) (см. morphology.rs, doc-комментарий модуля):
    # спецификация прямо объявляет штраф за номинальность и noun_verb_ratio
    # измеренным допуском, не точным совпадением (ревью задачи 8, Critical).
    # Базовая линия — наблюдённый максимум |py - rust| на корпусе из 48
    # файлов, см. "Базовая линия" в rust/PARITY.md (там же команда прогона).
    # Числа НЕ взяты с запасом: это сами измеренные максимумы.
    "morphology": ModuleSpec(cases=_corpus_cases, compute=_compute_morphology,
                              tolerant={"nouns": 7, "verbs": 3,
                                        "noun_verb_ratio": 2.42, "nominalizations": 2}),
    # mattr — контракт «до бита» (см. doc-комментарий lexical.rs и ревью
    # Task 6): FLOAT_TOLERANCE для него слишком грубый допуск.
    "lexical": ModuleSpec(cases=_corpus_cases, compute=_compute_lexical,
                           bitwise=("mattr_bits",)),
    "repeats": ModuleSpec(cases=_corpus_cases, compute=_compute_repeats),
    "readiness": ModuleSpec(cases=_corpus_cases, compute=_compute_readiness),
    # Гейт паритета факт-замка на парах до/после (задача 7 этапа 2). Источник
    # случаев — не корпус, а пары `_facts_cases` (задача 1 этапа 2: риск
    # измерен и равен нулю — 0/32 по ключам «имя:», 0/2 по «число словами:»,
    # 513/513 по опознанию имени собственного, см. `rust/PARITY-FACTS.md`).
    # Поэтому точный паритет здесь ожидается без `tolerant`: `ok`,
    # `requires_review` и `status` в допуск не входят ни при каких
    # обстоятельствах (решение задачи), а остальные поля в допуск не
    # потребовались — измеренный риск оказался нулевым.
    "facts": ModuleSpec(cases=_facts_cases, compute=_compute_facts),
    # Сборка целиком: балл, полоса, причины, заметки, границы измерения — в
    # каждом из ПЯТИ жанров (жанр снимает часть банов и категорий, а в
    # news/academic/legal ещё и штраф за лексическое разнообразие: на одном
    # жанре эти ветки не проверены вовсе).
    #
    # `score_wo_nv`, `band`, `penalties`, `notes`, `cyrillic`, `readiness`,
    # `warning` и `unmeasured` допуска НЕ имеют — сверяются точно, и любое
    # расхождение полосы валит гейт. В допуске только морфология, и ровно по
    # базовым линиям из `rust/PARITY.md`.
    #
    # Корпус и синтетика разведены по разным записям намеренно: базовая линия
    # `noun_verb_ratio` = 2.42 измерена на КОРПУСЕ (задача 8) и здесь держится
    # там же, где измерена. На синтетике она другая, см. соседний блок —
    # растянуть корпусную линию до синтетической значило бы отменить тесную
    # проверку там, где она работает.
    **{
        f"scan-{genre}": ModuleSpec(
            cases=_corpus_cases,
            compute=(lambda text, g=genre: _compute_scan(text, g)),
            rust_module=f"scan:{genre}",
            tolerant={"score": 1, "nv_penalty": 1, "noun_verb_ratio": 2.42},
        )
        for genre in GENRES
    },
    # Те же пять жанров на 11 синтетических случаях из test_web_parity.py.
    # Отличие одно: базовая линия `noun_verb_ratio`, и она объявлена ПО
    # СЛУЧАЯМ, а не на весь модуль (ревью ветки, Minor 4): 138.0 оправдан
    # ровно одним случаем, а записанный на все одиннадцать оставлял поле на
    # остальных десяти фактически непроверенным. Теперь модульная линия —
    # 0.26 (наблюдённый максимум на тех десяти, случай `[repeats]`:
    # 1.47 против 1.21), а 138.0 поднят только для `[lexical]`.
    # Случай `[lexical]` —
    # двенадцать повторов одних только словарно НЕИЗВЕСТНЫХ форм, и на двух из
    # них ранжирование предсказанных разборов расходится целиком: «нибудь»
    # (pymorphy3 → VERB «нибыть», rs-morphy4 → ADVB «нибудь») и «за́мок» с
    # комбинируемым ударением (pymorphy3 → VERB «за́мокнуть», rs-morphy4 →
    # NOUN «за́мка»). Глаголы схлопываются в ноль, и отношение становится
    # равным числу существительных: 6.0 против 144.0. Токенизация при этом
    # совпадает (240 токенов с обеих сторон) — расходится именно ранжирование,
    # тот же класс расхождения, что уже объявлен в rust/PARITY.md.
    # Важно: на САМ БАЛЛ это не влияет — штраф упирается в NV_PENALTY_MAX с
    # обеих сторон, поэтому `score` и `nv_penalty` на синтетике сошлись ТОЧНО,
    # и допуск у них нулевой (ревью задачи 9, Important: базовая линия — это
    # измеренный максимум, а не круглое число с запасом; с допуском 1 гейт
    # пропустил бы регрессию в балл, которую пропускать незачем).
    **{
        f"scan-synth-{genre}": ModuleSpec(
            cases=_synthetic_cases,
            compute=(lambda text, g=genre: _compute_scan(text, g)),
            rust_module=f"scan:{genre}",
            tolerant={"score": 0, "nv_penalty": 0, "noun_verb_ratio": 0.26},
            tolerant_by_label={"[lexical]": {"noun_verb_ratio": 138.0}},
        )
        for genre in GENRES
    },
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


def build_cli_binary(cargo: str) -> Path:
    """Тот же приём, что `build_binary`, но для настоящего `humanizer-cli`
    (задача 10, `--cli` ниже): отдельная функция, а не параметр у
    `build_binary` — пакет и имя бинаря у CLI другие (`humanizer`, не
    `humanizer-parity`), а дублировать десяток строк дешевле, чем усложнять
    сигнатуру уже проверенной функции."""
    res = subprocess.run(
        [cargo, "build", "--release", "-p", "humanizer-cli"],
        cwd=RUST_DIR, capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if res.returncode != 0:
        print(res.stdout)
        print(res.stderr)
        raise SystemExit("[rust-parity] ✗ сборка humanizer-cli упала")
    name = "humanizer.exe" if os.name == "nt" else "humanizer"
    return RUST_DIR / "target" / "release" / name


def _write_temp_cases(cases: list[tuple[str, str]], tmp_root: Path, subdir: str) -> list[Path]:
    """Пишет случаи во временные файлы (LF на обеих сторонах) и возвращает пути —
    общий код `run_module` и `generate_morphology_report`."""
    tmp = tmp_root / subdir
    tmp.mkdir(parents=True, exist_ok=True)
    temp_paths: list[Path] = []
    for i, (_label, text) in enumerate(cases):
        tf = tmp / f"case_{i}.txt"
        tf.write_text(text, encoding="utf-8", newline="\n")
        temp_paths.append(tf)
    return temp_paths


def _run_binary(binary: Path, module: str, paths: list[Path]) -> dict[str, dict]:
    """Гонит `humanizer-parity --module <module> <paths>...`, парсит построчный
    JSON в словарь по пути файла. Общий код `run_module` и
    `generate_morphology_report`: `RuntimeError`, не `SystemExit` — это
    обычное исключение для отказа одного вызова, не сигнал «завершить
    процесс» (`run_module` ловит его и продолжает остальные модули;
    `generate_morphology_report` не ловит — там единственный прогон, и отказ
    должен уронить весь скрипт)."""
    res = subprocess.run(
        [str(binary), "--module", module, *map(str, paths)],
        capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if res.returncode != 0:
        raise RuntimeError(f"humanizer-parity упал ({module}):\n{res.stderr}")
    rust_by_file: dict[str, dict] = {}
    for line in res.stdout.splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        rust_by_file[obj["file"]] = obj
    return rust_by_file


def run_module(
    name: str, spec: ModuleSpec, binary: Path, tmp_root: Path,
) -> tuple[int, int, list[str], dict[str, float]]:
    """Возвращает (совпало, всего случаев, расхождения, фактический максимум
    |py - rust| по каждому полю `spec.tolerant` — на весь прогон, не на
    случай; пусто у модулей без `tolerant`)."""
    cases = spec.cases()
    if not cases:
        # Пустой провайдер — не "нечего сравнивать значит всё совпало", а
        # отдельный отказ: сломанный путь к корпусу или сломанный провайдер
        # случаев не должен тихо превратиться в зелёный прогон.
        return 0, 0, [f"[{name}]: ни одного случая для сверки — провайдер вернул пустой список"], {}

    temp_paths = _write_temp_cases(cases, tmp_root, name)
    rust_module = spec.rust_module or name
    try:
        rust_by_file = _run_binary(binary, rust_module, temp_paths)
    except RuntimeError as exc:
        return 0, len(cases), [f"[{name}] {exc}"], {}

    failures: list[str] = []
    passed = 0
    tolerant_observed: dict[str, float] = dict.fromkeys(spec.tolerant, 0.0)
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

        # `tolerant` (ревью задачи 8, Critical): поле допускает объявленное
        # расхождение |py - rust| <= базовая линия, а не точное совпадение —
        # не то же самое, что `exclude` (молчаливое исключение из сверки
        # вообще). Громкая проверка контракта, как у `bitwise` выше: поле,
        # пропавшее с одной из сторон, — расхождение, а не "нечего сравнивать".
        case_tolerant = dict(spec.tolerant)
        case_tolerant.update(spec.tolerant_by_label.get(label, {}))
        for fld, max_diff in case_tolerant.items():
            if fld not in py or fld not in rust:
                case_failures.append(
                    f"{label} [{name}.{fld}]: поле для допуска не нашлось "
                    f"(py есть={fld in py}, rust есть={fld in rust}) — контракт не проверен"
                )
                continue
            diff = abs(float(py[fld]) - float(rust[fld]))
            tolerant_observed[fld] = max(tolerant_observed.get(fld, 0.0), diff)
            if diff > max_diff:
                case_failures.append(
                    f"{label} [{name}.{fld}]: допуск превышен — |py - rust| = {diff} > "
                    f"базовая линия {max_diff} (rust/PARITY.md)\n"
                    f"      py   {py[fld]!r}\n      rust {rust[fld]!r}"
                )

        # `| по-меточным полям` (ревью): поле, объявленное ТОЛЬКО в
        # `tolerant_by_label` (без записи в `tolerant` на весь модуль), иначе
        # осталось бы вне `skip` и сверх допуска ещё раз сверялось бы строгим
        # `_values_equal` ниже — допуск на него был бы обманом.
        skip = (
            set(spec.exclude) | set(spec.bitwise) | set(spec.tolerant)
            | {fld for tol in spec.tolerant_by_label.values() for fld in tol}
        )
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
    return passed, len(cases), failures, tolerant_observed


def _nominality_penalty(nv: float) -> int:
    """Штраф за номинальность — буквально `score.py:242-247`(`nv = ...;
    if nv > NV_TARGET: pen = min(NV_PENALTY_MAX, round((nv - NV_TARGET) / 0.5 * 3))`),
    без гейта `if pen: penalties.append(...)`: тут нужно само число, а не
    список причин для вывода пользователю."""
    if nv <= NV_TARGET:
        return 0
    return min(NV_PENALTY_MAX, round((nv - NV_TARGET) / 0.5 * 3))


def _word_layer_counts(py_words: list[str], rust_words: list[dict], morph) -> tuple[int, int, int, int, int, int]:
    """Пословная сверка `pos`/`normal_form`/`is_known` — тело цикла слоёв 1-3
    `generate_morphology_report`, вынесенное отдельной функцией (R2
    progress.md задачи 1 этапа 2: `scripts/measure_facts_morph.py` сверяет
    то же самое на парах, не корпусе, и не должен заводить для этого
    параллельный измеритель — он переиспользует ровно этот код через
    импорт). Возвращает (pos_match, pos_total, lemma_match, lemma_total,
    known_match, known_total); вызывающий сам ведёт накопление по случаям."""
    pos_total = pos_match = lemma_total = lemma_match = known_total = known_match = 0
    for w, rw in zip(py_words, rust_words):
        p = morph.parse(w)[0]
        pos_total += 1
        # `p.tag.POS` — `None` у pymorphy3 для спецтокенов (латиница,
        # пунктуация, числа: LATN/PNCT/NUMB/UNKN не входят в категорию
        # POS этого тегсета вовсе, только в `grammemes`). У rs-morphy4
        # `tag.pos` — всегда строка, этим же кодом "LATN"/"UNKN" и
        # помечает такие токены. `str(...)` — чтобы просто не упасть
        # на сравнении `None == "LATN"` через `__eq__` тегсета
        # pymorphy3 (см. task-8-report.md): это намеренно НЕ матч, а
        # честно учтённое расхождение представления тега, а не догадка
        # о равенстве.
        pos_match += str(p.tag.POS) == rw["pos"]
        lemma_total += 1
        lemma_match += p.normal_form == rw["normal_form"]
        known_total += 1
        known_match += p.is_known == rw["is_known"]
    return pos_match, pos_total, lemma_match, lemma_total, known_match, known_total


def generate_morphology_report(report_path: Path, binary: Path, tmp_root: Path) -> None:
    """Решение 4 брифа задачи 8: мерить послойно, не только по итоговому
    штрафу. Пишет `report_path` (`rust/PARITY.md`) с: пословным совпадением
    `pos`, пословным совпадением `normal_form`, пословным совпадением
    `is_known`, расхождением `noun_verb_ratio`, расхождением
    `title_case_headings`, и только потом медианой/максимумом разницы в
    штрафе за номинальность (`score.py` формула, см. `_nominality_penalty`).
    """
    cases = _corpus_cases()
    if not cases:
        raise SystemExit("[rust-parity] ✗ морфология: пустой корпус, отчёт не создан")

    temp_paths = _write_temp_cases(cases, tmp_root, "morphology-report")
    morph_by_file = _run_binary(binary, "morphology", temp_paths)
    struct_by_file = _run_binary(binary, "structure", temp_paths)
    morph = get_morph()

    pos_total = pos_match = 0
    lemma_total = lemma_match = 0
    known_total = known_match = 0
    length_mismatches: list[str] = []
    ratio_diffs: list[float] = []
    heading_mismatches = 0
    penalty_diffs: list[int] = []
    baseline_observed: dict[str, float] = dict.fromkeys(
        ("nouns", "verbs", "noun_verb_ratio", "nominalizations"), 0.0,
    )

    for (label, text), tf in zip(cases, temp_paths):
        prose = strip_foreign(text)
        key = str(tf)
        rust_morph = morph_by_file.get(key)
        rust_struct = struct_by_file.get(key)
        if rust_morph is None or rust_struct is None:
            length_mismatches.append(f"{label}: нет ответа от humanizer-parity")
            continue

        py_stats = morph_stats(prose)
        py_struct = structure_stats(prose)

        # --- Слои 1-3: пословно pos / normal_form / is_known ---------------
        py_words = [t.text for t in tokenize(prose) if _is_cyrillic_word(t.text)]
        rust_words = rust_morph.get("words", [])
        if len(py_words) != len(rust_words):
            length_mismatches.append(
                f"{label}: число кириллических токенов разошлось "
                f"(py={len(py_words)}, rust={len(rust_words)})"
            )
        else:
            pm, pt, lm, lt, km, kt = _word_layer_counts(py_words, rust_words, morph)
            pos_match += pm
            pos_total += pt
            lemma_match += lm
            lemma_total += lt
            known_match += km
            known_total += kt

        # --- Слой 4: noun_verb_ratio -----------------------------------------
        ratio_diffs.append(abs(py_stats.noun_verb_ratio - rust_morph["noun_verb_ratio"]))

        # --- Базовая линия допуска (ModuleSpec.tolerant, ревью задачи 8,
        # Critical): те же четыре поля MorphStats, что и в агрегатной сверке
        # `_compute_morphology` — максимум |py - rust| на этом самом прогоне.
        for fld in ("nouns", "verbs", "nominalizations"):
            diff = abs(getattr(py_stats, fld) - rust_morph[fld])
            baseline_observed[fld] = max(baseline_observed[fld], diff)
        baseline_observed["noun_verb_ratio"] = max(
            baseline_observed["noun_verb_ratio"], ratio_diffs[-1],
        )

        # --- Слой 5: title_case_headings ---------------------------------------
        if py_struct.title_case_headings != rust_struct["title_case_headings"]:
            heading_mismatches += 1

        # --- Штраф за номинальность (после слоёв, не вместо них) -------------
        py_pen = _nominality_penalty(py_stats.noun_verb_ratio)
        rust_pen = _nominality_penalty(rust_morph["noun_verb_ratio"])
        penalty_diffs.append(abs(py_pen - rust_pen))

    median_penalty = statistics.median(penalty_diffs) if penalty_diffs else 0.0
    max_penalty = max(penalty_diffs) if penalty_diffs else 0.0
    ratio_exact = sum(1 for d in ratio_diffs if d <= FLOAT_TOLERANCE)

    def pct(match: int, total: int) -> str:
        return f"{match}/{total} ({match / total * 100:.1f}%)" if total else "0/0 (н/д)"

    lines = [
        "# Паритет Rust/Python: морфология (задача 8)",
        "",
        f"Корпус: {len(cases)} файлов (`eval/corpus/{{raw,human,humanized,literary,modern}}`).",
        "Словарь: `rs-morphy4 0.1.3` (pymorphy 2.4, OpenCorpora), один `MorphAnalyzer`",
        "на процесс. Эталон: `pymorphy3` через",
        "`skills/humanizer-ru/scripts/humanizer_metrics/morphology.py`.",
        "",
        "## Послойно (решение 4 брифа задачи 8)",
        "",
        "| Слой | Результат |",
        "|---|---|",
        f"| `pos` пословно | {pct(pos_match, pos_total)} |",
        f"| `normal_form` пословно | {pct(lemma_match, lemma_total)} |",
        f"| `is_known` пословно | {pct(known_match, known_total)} |",
        f"| `noun_verb_ratio` совпал точно (≤{FLOAT_TOLERANCE}) | {pct(ratio_exact, len(ratio_diffs))} |",
        f"| `title_case_headings` разошёлся | {heading_mismatches}/{len(cases)} файлов |",
        "",
        "`is_known` отображён на `MorphAnalyzer::word_is_known()` (точное "
        "словарное совпадение), а не на `first_parse().is_known` отдельного "
        "разбора — на этом корпусе дало те же 100%, но тождественность в "
        "общем случае не доказана (синтетические разборы вроде превосходной "
        "степени и дефисных повторов идут в обход словарной ветки — см. "
        "doc-комментарий `morphology.rs::is_known`).",
        "",
        "## Базовая линия допуска (`ModuleSpec.tolerant`, ревью задачи 8, Critical)",
        "",
        "Наблюдённый максимум |py - rust| по корпусу из этого же прогона "
        "(`python scripts/test_rust_parity.py --module morphology --report "
        "rust/PARITY.md`) — ровно те числа, что записаны в "
        "`MODULES[\"morphology\"].tolerant` в `scripts/test_rust_parity.py`, "
        "без запаса:",
        "",
        "| Поле | Базовая линия (макс. \\|py - rust\\|) |",
        "|---|---|",
        f"| `nouns` | {baseline_observed['nouns']} |",
        f"| `verbs` | {baseline_observed['verbs']} |",
        f"| `noun_verb_ratio` | {baseline_observed['noun_verb_ratio']} |",
        f"| `nominalizations` | {baseline_observed['nominalizations']} |",
        "",
        "`python scripts/test_rust_parity.py --all` печатает фактический "
        "максимум по каждому из этих полей на каждом прогоне и падает, если "
        "он превысит записанную здесь базовую линию — рост допуска виден в "
        "выводе сразу, не обнаруживается через полгода.",
        "",
    ]
    if length_mismatches:
        lines.append("## Токенизация: файлы, где число слов разошлось")
        lines.append("")
        lines.extend(f"- {m}" for m in length_mismatches)
        lines.append("")

    lines += [
        "## Штраф за номинальность (score.py:242-247)",
        "",
        f"- Медиана |Δ штраф|: **{median_penalty}**",
        f"- Максимум |Δ штраф|: **{max_penalty}**",
        "",
        "Условие остановки (бриф задачи 8, шаг 5): если медиана > 1 балла — "
        "остановиться, не расширять допуск. " +
        ("ПРЕВЫШЕНО." if median_penalty > 1 else "Не превышено."),
        "",
    ]
    # Раздел задачи 9 (полный гейт сборки) ведётся руками и живёт в том же
    # файле ВЫШЕ морфологического заголовка — перегенерация морфологии обязана
    # его сохранить, иначе `--report` молча стирал бы объявленные базовые линии
    # гейта вместе с объяснением, откуда они взялись.
    head = ""
    if report_path.exists():
        existing = report_path.read_text(encoding="utf-8")
        marker = lines[0]
        if marker not in existing:
            # Молчаливая подстановка пустого head стёрла бы раздел задачи 9
            # вместе с объявленными базовыми линиями гейта — тот самый класс
            # тихой потери, который этот проект ловит везде. Лучше упасть.
            raise SystemExit(
                f"[rust-parity] ✗ в {report_path} не найден заголовок {marker!r}: "
                "перегенерация стёрла бы разделы, которые ведутся руками"
            )
        head = existing[: existing.index(marker)]
    report_path.write_text(head + "\n".join(lines), encoding="utf-8")


# --- `--cli`: паритет настоящего бинаря humanizer-cli (задача 10) ---------
#
# Отличие от `scan-<жанр>`/`MODULES` выше: те сверяют humanizer-parity
# (внутренний харнесс-бинарь, печатает диагностические поля вроде
# score_wo_nv не из контракта хоста). Этот блок гоняет САМ `humanizer --json`
# — ровно то, что получит скилл вместо Python, — и сверяет его с
# `ScanReport.as_dict()` по контракту задачи 10 (брифа, шаг 5): состав полей
# и значения, а не внутренняя диагностика.
#
# Допуск нужен ровно там же, где у `scan-<жанр>`: ранжирование разбора
# `rs-morphy4` независимо от `pymorphy3` (ревью задачи 8) двигает
# `noun_verb_ratio`, штраф за номинальность и — у текстов на границе 85/60 —
# саму полосу. Базовые линии те же самые (`rust/PARITY.md`), не придуманы
# заново для этого блока.
CLI_MORPH_TOLERANT = {"nouns": 7, "verbs": 3, "noun_verb_ratio": 2.42, "nominalizations": 2}
CLI_SCORE_TOLERANCE = 1  # та же базовая линия, что MODULES["scan-<genre>"].tolerant["score"]


def _run_cli_json(binary: Path, path: Path, genre: str) -> dict:
    res = subprocess.run(
        [str(binary), "--json", "--genre", genre, str(path)],
        capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if res.returncode not in (0, 1):
        raise RuntimeError(f"humanizer --json упал неожиданно (код {res.returncode}): {res.stderr}")
    try:
        return json.loads(res.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"humanizer --json вернул не-JSON: {exc}\n{res.stdout[:500]}") from exc


def _deep_equal(py_value, rust_value) -> bool:
    """`_values_equal` (допуск FLOAT_TOLERANCE на плавающей точке), только
    рекурсивно — поля верхнего уровня у `ScanReport.as_dict()` сами вложенные
    словари/списки (`rhythm`, `structure`, `hard_bans`, ...), а плавающая
    точка там внутри, не только снаружи."""
    if isinstance(py_value, dict) and isinstance(rust_value, dict):
        return set(py_value) == set(rust_value) and all(
            _deep_equal(py_value[k], rust_value[k]) for k in py_value
        )
    if isinstance(py_value, list) and isinstance(rust_value, list):
        return len(py_value) == len(rust_value) and all(
            _deep_equal(a, b) for a, b in zip(py_value, rust_value)
        )
    return _values_equal(py_value, rust_value)


def _compare_cli(tag: str, py: dict, rust: dict) -> list[str]:
    """Сверяет один ответ `humanizer --json` с `scan_report(...).as_dict()`.
    `score`/`band`/`penalties`/`morph` — особые (см. doc-комментарий блока
    выше и `_compute_scan`, тот же приём: `score_wo_nv`/`_band` точно, сам
    `score` и морфология — в допуске). Всё остальное — `_deep_equal`."""
    failures: list[str] = []

    py_morph = py.get("morph") or {}
    rust_morph = rust.get("morph") or {}
    for fld, max_diff in CLI_MORPH_TOLERANT.items():
        if fld not in py_morph or fld not in rust_morph:
            failures.append(
                f"{tag}: morph.{fld} отсутствует (py={fld in py_morph}, rust={fld in rust_morph})"
            )
            continue
        diff = abs(float(py_morph[fld]) - float(rust_morph[fld]))
        if diff > max_diff:
            failures.append(
                f"{tag}: morph.{fld} допуск превышен |py - rust| = {diff} > {max_diff} (rust/PARITY.md)"
            )

    def score_wo_nv(penalties: list[dict]) -> int:
        return max(0, min(100, 100 + sum(
            p["points"] for p in penalties if not p["reason"].startswith(NV_REASON_PREFIX)
        )))

    # Полосу (как и в `_compute_scan`/`scan:<жанр>` выше) нельзя требовать
    # точно на САМОМ экспортируемом `band`: `score.py:244` считает штраф за
    # номинальность от `noun_verb_ratio`, независимый разбор `rs-morphy4`
    # иногда толкает текст через жёсткую отсечку 60/85 (это и значит
    # «допуск на морфологию» — не намёк, что CLI посчитал неверно). Поэтому
    # полоса сверяется через ОДИНАКОВО построенный на обеих сторонах прокси
    # `_band(score_wo_nv)` — то же самое, чем доказывает паритет
    # `scan:<жанр>` (`rust/humanizer-parity/src/main.rs`), а не настоящим
    # полем `rust["band"]`/`py["band"]` (оба — реальные, с номинальностью,
    # и полосу настоящего CLI это не отменяет, просто ею нельзя мерить
    # паритет буквально).
    py_wo_nv = score_wo_nv(py["penalties"])
    rust_wo_nv = score_wo_nv(rust["penalties"])
    if py_wo_nv != rust_wo_nv:
        failures.append(f"{tag}: score_wo_nv py={py_wo_nv} rust={rust_wo_nv}")
    if _band(py_wo_nv) != _band(rust_wo_nv):
        failures.append(
            f"{tag}: полоса-прокси (от score_wo_nv) py={_band(py_wo_nv)!r} rust={_band(rust_wo_nv)!r} "
            f"(настоящие band: py={py['band']!r} rust={rust['band']!r})"
        )
    if abs(py["score"] - rust["score"]) > CLI_SCORE_TOLERANCE:
        failures.append(f"{tag}: score py={py['score']} rust={rust['score']} "
                         f"(допуск {CLI_SCORE_TOLERANCE}, rust/PARITY.md)")
    # Имя полосы: когда баллы совпали ТОЧНО, расхождения в названии быть не
    # может ни по какой уважительной причине — полоса считается от балла.
    # Без этой строки `Band::as_str` (rust/humanizer-core/src/score.rs) был
    # не прикрыт вообще: генератор печатает BAND_*_NAME под гейтом, но
    # сопоставление «вариант -> имя» делается руками, а полоса-прокси выше
    # сверяет машинные ключи, не русские строки. Переставленные руки
    # печатали бы «рерайт» на чистом тексте при 995 зелёных случаях
    # (ревью ветки, Minor 1). Условие на равенство баллов, а не безусловная
    # сверка: при расхождении балла в пределах допуска полоса законно может
    # разойтись на отсечках 85/60 — ровно то, из-за чего `band` и попал в
    # `skip` ниже. Гейт ничего не ослабляет: он только закрывает дыру.
    if py["score"] == rust["score"] and py["band"] != rust["band"]:
        failures.append(
            f"{tag}: band при равном балле {py['score']}: "
            f"py={py['band']!r} rust={rust['band']!r}"
        )

    py_pen = [p for p in py["penalties"] if not p["reason"].startswith(NV_REASON_PREFIX)]
    rust_pen = [p for p in rust["penalties"] if not p["reason"].startswith(NV_REASON_PREFIX)]
    if py_pen != rust_pen:
        failures.append(f"{tag}: penalties (без номинальности)\n      py   {py_pen}\n      rust {rust_pen}")

    skip = {"score", "band", "penalties", "morph"}
    for key, value in py.items():
        if key in skip:
            continue
        if key not in rust:
            failures.append(f"{tag}: поля {key!r} нет в ответе humanizer")
            continue
        if not _deep_equal(value, rust[key]):
            failures.append(f"{tag}: {key} py != rust\n      py   {value!r}\n      rust {rust[key]!r}")
    # `unmeasured` — известное поле ТОЛЬКО у Rust (см. `_compute_scan` выше):
    # у `ScanReport.as_dict()` его нет и быть не может, это не расхождение
    # схемы. Непустой `unmeasured` — усечённый скан (движок упёрся в предел
    # возвратов), и называется этим именем, а не «лишними полями».
    if rust.get("unmeasured"):
        failures.append(
            f"{tag}: скан усечён — humanizer объявил unmeasured={rust['unmeasured']!r} "
            f"(движок упёрся в предел возвратов, результат неполон)"
        )
    extra = set(rust) - set(py) - {"unmeasured"}
    if extra:
        failures.append(f"{tag}: у humanizer лишние поля {extra}, которых нет в ScanReport.as_dict()")
    return failures


def run_cli_parity(binary: Path, tmp_root: Path) -> tuple[int, int, list[str]]:
    """Корпус × 5 жанров через САМ бинарь `humanizer --json` (не
    humanizer-parity). Синтетику сюда намеренно не берём: это нагрузочный,
    а не граничный тест — границы уже покрыты модулями `MODULES` выше, а
    здесь цель — доказать, что сам CLI (разбор аргументов, чтение файла,
    сборка JSON) не потерял и не исказил то, что уже посчитал `Scanner`."""
    cases = _corpus_cases()
    if not cases:
        return 0, 0, ["[cli]: ни одного случая для сверки — пустой корпус"]
    temp_paths = _write_temp_cases(cases, tmp_root, "cli")
    passed = 0
    total = 0
    failures: list[str] = []
    for genre in GENRES:
        for (label, _text), tf in zip(cases, temp_paths):
            total += 1
            tag = f"{label} [cli:{genre}]"
            text = tf.read_text(encoding="utf-8")
            py = scan_report(text, genre).as_dict()
            try:
                rust = _run_cli_json(binary, tf, genre)
            except RuntimeError as exc:
                failures.append(f"{tag}: {exc}")
                continue
            case_failures = _compare_cli(tag, py, rust)
            if case_failures:
                failures.extend(case_failures)
            else:
                passed += 1
    return passed, total, failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    # action="append": флаг можно повторить (--module rhythm --module structure),
    # чтобы сверить несколько модулей за один прогон, не пересобирая бинарь заново.
    group.add_argument("--module", choices=sorted(MODULES), action="append",
                        help="сверить модуль (можно повторять)")
    group.add_argument("--all", action="store_true", help="сверить все зарегистрированные модули")
    group.add_argument("--cli", action="store_true",
                        help="сверить настоящий бинарь humanizer-cli (`humanizer --json`) с "
                             "ScanReport.as_dict() на корпусе × 5 жанров (задача 10, шаг 5)")
    parser.add_argument("--report", type=Path,
                         help="послойный отчёт о морфологии (шаг 5 task-8-brief.md); "
                              "нужен --module morphology")
    args = parser.parse_args()

    if args.report and not (args.module and "morphology" in args.module):
        print("[rust-parity] ✗ --report поддержан только вместе с --module morphology")
        return 1

    cargo = shutil.which("cargo")
    if not cargo:
        print("[rust-parity] ! cargo не найден, паритет не проверен")
        return 0

    names = sorted(MODULES) if args.all else sorted(dict.fromkeys(args.module or ()))
    tmp_root = ROOT / "eval" / "out" / "rust_parity"

    total_passed = 0
    total_checked = 0
    total_failures: list[str] = []
    tolerant_report: list[str] = []

    if names:
        binary = build_binary(cargo)
        for name in names:
            passed, checked, failures, tolerant_observed = run_module(name, MODULES[name], binary, tmp_root)
            total_passed += passed
            total_checked += checked
            total_failures += failures
            # Ревью задачи 8 (Critical), п.4: наблюдаемый максимум по каждому
            # допускаемому полю печатается на КАЖДОМ прогоне, не только когда
            # допуск превышен — иначе дрейф к потолку обнаружится только в
            # момент самого превышения, а не заранее.
            for fld, observed in tolerant_observed.items():
                baseline = MODULES[name].tolerant.get(fld)
                # Переопределения по меткам (`tolerant_by_label`) печатаются
                # рядом: наблюдённый максимум модуля может прийти именно из
                # случая с поднятым допуском, и без этой подписи строка
                # выглядела бы как превышение базовой линии.
                by_label = {
                    lbl: tol[fld]
                    for lbl, tol in MODULES[name].tolerant_by_label.items()
                    if fld in tol
                }
                # Поле без записи в `tolerant` на весь модуль (объявлено
                # только по меткам) не имеет общей базовой линии — печатать
                # `None` вместо числа было бы молчаливой дырой. Сами
                # по-меточные допуски и есть база в этом случае.
                if baseline is None:
                    baseline_str = f"по случаям {by_label}" if by_label else "?"
                    suffix = ""
                else:
                    baseline_str = str(baseline)
                    suffix = f", по случаям {by_label}" if by_label else ""
                tolerant_report.append(
                    f"  допуск [{name}.{fld}]: наблюдённый максимум {observed} "
                    f"(базовая линия {baseline_str}{suffix}, rust/PARITY.md)"
                )

        if args.report:
            generate_morphology_report(args.report, binary, tmp_root)
            print(f"[rust-parity] отчёт записан: {args.report}")

    if args.cli:
        cli_binary = build_cli_binary(cargo)
        passed, checked, failures = run_cli_parity(cli_binary, tmp_root)
        total_passed += passed
        total_checked += checked
        total_failures += failures
        names = ["cli"]

    print("=== test_rust_parity ===")
    print(f"  модули: {', '.join(names)}; случаев: {total_checked}; совпало: {total_passed}")
    for line in tolerant_report:
        print(line)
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
