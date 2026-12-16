"""Shared benchmark helpers: normalization, WER, manifests, resource sampling."""
from __future__ import annotations

import json
import os
import platform
import re
import subprocess
import sys
import threading
import time
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import numpy as np
import psutil
import soundfile as sf

ROOT = Path(__file__).resolve().parents[1]


def normalize_text(text: str) -> str:
    """Deterministic English WER normalization applied identically to ref and hyp.

    Lowercase, NFKC, strip punctuation (apostrophes removed so it's/its match),
    collapse whitespace. Numbers are left as written. This is NOT the Whisper
    normalizer and is intentionally documented as a simple reproducible normalizer.
    """
    if text is None:
        return ""
    s = unicodedata.normalize("NFKC", text).lower()
    s = s.replace("’", "'").replace("‘", "'")
    s = re.sub(r"[^a-z0-9'\s]", " ", s)
    s = s.replace("'", "")
    s = re.sub(r"\s+", " ", s).strip()
    return s


@dataclass
class WordOp:
    ref_words: int
    sub: int
    ins: int
    del_: int

    @property
    def wer(self) -> float:
        return (self.sub + self.ins + self.del_) / self.ref_words if self.ref_words else 0.0


def edit_stats(ref: str, hyp: str) -> WordOp:
    import jiwer

    m = jiwer.process_words(normalize_text(ref), normalize_text(hyp))
    return WordOp(int(m.hits + m.substitutions + m.deletions), int(m.substitutions), int(m.insertions), int(m.deletions))


def corpus_wer(pairs: list[tuple[str, str]]) -> dict[str, Any]:
    total = WordOp(0, 0, 0, 0)
    for ref, hyp in pairs:
        o = edit_stats(ref, hyp)
        total.ref_words += o.ref_words
        total.sub += o.sub
        total.ins += o.ins
        total.del_ += o.del_
    return {
        "wer": round(total.wer, 5),
        "wer_percent": round(total.wer * 100, 2),
        "ref_words": total.ref_words,
        "substitutions": total.sub,
        "insertions": total.ins,
        "deletions": total.del_,
    }


def read_audio(path: str | Path) -> tuple[np.ndarray, int]:
    audio, sr = sf.read(str(path), dtype="float32", always_2d=True)
    audio = audio.mean(axis=1)
    return audio, sr


def load_manifest(path: str | Path, key: str) -> list[dict[str, Any]]:
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    return data[key]


def git_commit(path: Path | None = None) -> str | None:
    try:
        return subprocess.check_output(
            ["git", "-C", str(path or ROOT.parent), "rev-parse", "--short", "HEAD"],
            text=True, stderr=subprocess.DEVNULL,
        ).strip()
    except Exception:
        return None


def environment() -> dict[str, Any]:
    env: dict[str, Any] = {
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "platform": platform.platform(),
        "python": sys.version.split()[0],
        "processor": platform.processor(),
        "cpu_count_logical": os.cpu_count(),
        "ram_total_gib": round(psutil.virtual_memory().total / 1024**3, 2),
    }
    try:
        out = subprocess.check_output(
            [
                "nvidia-smi",
                "--query-gpu=name,driver_version,memory.total,memory.used",
                "--format=csv,noheader,nounits",
            ],
            text=True, timeout=10,
        ).strip()
        env["gpu"] = out
    except Exception:
        env["gpu"] = None
    return env


class ResourceSampler:
    """Samples process-tree RSS and whole-GPU memory usage in a background thread."""

    def __init__(self, pid: int | None = None, interval: float = 0.25):
        self.pid = pid or os.getpid()
        self.interval = interval
        self.peak_rss_mb = 0.0
        self.peak_gpu_used_mb = 0.0
        self.samples = 0
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, daemon=True)

    def _gpu_used_mb(self) -> float | None:
        try:
            out = subprocess.check_output(
                ["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"],
                text=True, timeout=5,
            ).strip().splitlines()[0]
            return float(out)
        except Exception:
            return None

    def _process_tree_rss_mb(self) -> float:
        try:
            proc = psutil.Process(self.pid)
            procs = [proc] + proc.children(recursive=True)
            rss = 0
            for p in procs:
                try:
                    rss += p.memory_info().rss
                except Exception:
                    pass
            return rss / 1024**2
        except Exception:
            return 0.0

    def _run(self) -> None:
        while not self._stop.is_set():
            rss = self._process_tree_rss_mb()
            self.peak_rss_mb = max(self.peak_rss_mb, rss)
            gpu = self._gpu_used_mb()
            if gpu is not None:
                self.peak_gpu_used_mb = max(self.peak_gpu_used_mb, gpu)
            self.samples += 1
            self._stop.wait(self.interval)

    def start(self):
        self._thread.start()
        return self

    def stop(self) -> dict[str, float]:
        self._stop.set()
        self._thread.join(timeout=2)
        return {
            "peak_process_tree_rss_mb": round(self.peak_rss_mb, 1),
            "peak_gpu_used_mb_total": round(self.peak_gpu_used_mb, 1),
            "samples": self.samples,
        }


def summarize_latency(values: list[float]) -> dict[str, float | None]:
    if not values:
        return {"p50": None, "p90": None, "mean": None, "max": None}
    a = np.asarray(values, dtype=float)
    return {
        "p50": round(float(np.percentile(a, 50)), 3),
        "p90": round(float(np.percentile(a, 90)), 3),
        "mean": round(float(a.mean()), 3),
        "max": round(float(a.max()), 3),
        "n": int(a.size),
    }


def write_result(name: str, payload: dict[str, Any]) -> Path:
    rel = Path(name)
    out = (ROOT / rel) if rel.parts and rel.parts[0] == "results" else (ROOT / "results" / rel)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    return out
