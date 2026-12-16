"""Recompute WER for every result file with the official Whisper English normalizer.

The benchmark runners stored both reference and hypothesis text for every item,
so WER can be recomputed without re-running inference. The Whisper normalizer
is the one used by the Hugging Face Open ASR Leaderboard (numbers, fillers,
contractions, British/American spellings).
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import jiwer

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "third_party"))
from common import ROOT, corpus_wer  # noqa: E402
from whisper_normalizer.english import EnglishTextNormalizer  # noqa: E402

NORM = EnglishTextNormalizer()


def wer_whisper(pairs: list[tuple[str, str]]) -> dict:
    sub = ins = dele = refw = 0
    for ref, hyp in pairs:
        m = jiwer.process_words(NORM(ref), NORM(hyp))
        sub += m.substitutions
        dele += m.deletions
        ins += m.insertions
        refw += m.hits + m.substitutions + m.deletions
    return {
        "wer": round((sub + ins + dele) / refw, 5) if refw else None,
        "wer_percent": round(100 * (sub + ins + dele) / refw, 2) if refw else None,
        "ref_words": refw, "substitutions": sub, "insertions": ins, "deletions": dele,
    }


def main() -> None:
    summary = {}
    for p in sorted((ROOT / "results").glob("*.json")):
        if p.name.startswith("summary"):
            continue
        d = json.loads(p.read_text(encoding="utf-8"))
        recs = d.get("records") or []
        pairs = []
        for r in recs:
            if "ref" in r:
                hyp = r.get("text", r.get("final_text", ""))
                pairs.append((r["ref"], hyp))
        if not pairs:
            continue
        wh = wer_whisper(pairs)
        simple = corpus_wer(pairs)
        d["wer_simple_normalizer"] = simple
        d["wer_whisper_normalizer"] = wh
        d["wer"] = wh  # primary metric is the Open ASR Leaderboard normalizer
        p.write_text(json.dumps(d, indent=2, ensure_ascii=False), encoding="utf-8")
        summary[p.stem] = {
            "wer_whisper_pct": wh["wer_percent"],
            "wer_simple_pct": simple["wer_percent"],
            "ref_words": wh["ref_words"],
            "rtf": d.get("rtf"),
            "rtfx": d.get("rtfx"),
            "total_audio_sec": d.get("total_audio_sec"),
            "total_processing_sec": d.get("total_processing_sec") or d.get("wall_sec"),
        }
        print(f"{p.stem:52s} whisper-WER={wh['wer_percent']:>6.2f}%  simple-WER={simple['wer_percent']:>6.2f}%  rtf={d.get('rtf')}")
    (ROOT / "results" / "summary_wer.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
