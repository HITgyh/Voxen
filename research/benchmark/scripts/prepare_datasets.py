"""Prepare deterministic, 16 kHz mono WAV evaluation sets for Voxen.

Inputs (download separately; see README.md):
  - LibriSpeech test-clean parquet from ModelScope:
      openslr/librispeech_asr :: all/test.clean/0000.parquet
  - Earnings22-Cleaned-AA (AA-WER v2) audio + JSONL from ModelScope:
      ArtificialAnalysis/Earnings22-Cleaned-AA

Outputs:
  - datasets/librispeech_subset/*.wav + manifest.json (200 utterances)
  - datasets/earnings22/wav/*.wav + manifest.json (6 files, ~115 min)
  - datasets/continuous_30min/manifest.json (34.4 min concatenation)

All WAVs are PCM16, 16 kHz, mono. Selection is deterministic (seeded RNG).
"""
from __future__ import annotations

import argparse
import json
import math
import random
from pathlib import Path

import numpy as np
import pyarrow.parquet as pq
import soundfile as sf
from scipy.signal import resample_poly

ROOT = Path(__file__).resolve().parents[1]
DATASETS = ROOT / "datasets"
TARGET_SR = 16000
LIBRI_COUNT = 200
SEED = 20261215


def to_16k_mono(audio: np.ndarray, sr: int) -> np.ndarray:
    if audio.ndim > 1:
        audio = audio.mean(axis=1)
    audio = audio.astype(np.float32)
    if sr != TARGET_SR:
        g = math.gcd(sr, TARGET_SR)
        up, down = TARGET_SR // g, sr // g
        audio = resample_poly(audio, up, down).astype(np.float32)
    peak = float(np.max(np.abs(audio))) if audio.size else 0.0
    if peak > 1.0:
        audio = audio / peak
    return audio


def write_wav(path: Path, audio: np.ndarray, sr: int = TARGET_SR) -> float:
    path.parent.mkdir(parents=True, exist_ok=True)
    sf.write(path, audio, sr, subtype="PCM_16")
    return len(audio) / sr


def prepare_librispeech() -> None:
    src = DATASETS / "librispeech_test_clean.parquet"
    out_dir = DATASETS / "librispeech_subset"
    out_dir.mkdir(parents=True, exist_ok=True)
    rows = pq.read_table(src).to_pylist()
    rng = random.Random(SEED)
    # Sample across the corpus rather than taking one speaker/chapter prefix.
    indices = sorted(rng.sample(range(len(rows)), min(LIBRI_COUNT, len(rows))))
    manifest = []
    for i in indices:
        r = rows[i]
        raw = r["audio"]["bytes"]
        audio, sr = sf.read(__import__("io").BytesIO(raw), dtype="float32")
        audio = to_16k_mono(audio, sr)
        wav = out_dir / f"{r['id']}.wav"
        dur = write_wav(wav, audio)
        manifest.append(
            {
                "id": r["id"],
                "wav": str(wav.relative_to(ROOT)).replace("\\", "/"),
                "text": r["text"],
                "duration": round(dur, 3),
                "speaker_id": r["speaker_id"],
                "chapter_id": r["chapter_id"],
                "source": "librispeech_test_clean",
            }
        )
    (out_dir / "manifest.json").write_text(
        json.dumps({"dataset": "LibriSpeech test-clean (200-utterance deterministic sample)",
                    "normalization": "lowercase, punctuation removed, whitespace collapsed",
                    "utterances": manifest}, indent=2),
        encoding="utf-8",
    )
    total = sum(x["duration"] for x in manifest)
    print(f"LibriSpeech: {len(manifest)} utts, {total:.1f}s ({total/60:.1f} min)")


def prepare_earnings22() -> None:
    base = DATASETS / "earnings22"
    records = [json.loads(line) for line in (base / "earnings22_cleaned_aa_v1.jsonl").read_text(encoding="utf-8").splitlines() if line.strip()]
    by_name = {r["file_name"]: r for r in records}
    manifest = []
    for mp3 in sorted((base / "audio").glob("*.mp3")):
        rec = by_name.get(mp3.name)
        if rec is None:
            continue
        audio, sr = sf.read(str(mp3), dtype="float32")
        audio = to_16k_mono(audio, sr)
        wav = base / "wav" / (mp3.stem + ".wav")
        dur = write_wav(wav, audio)
        manifest.append(
            {
                "id": rec["id"],
                "wav": str(wav.relative_to(ROOT)).replace("\\", "/"),
                "text": rec["transcript"],
                "duration": round(dur, 3),
                "declared_duration": rec["duration"],
                "source": "earnings22_cleaned_aa_v1",
                "dataset": rec["dataset"],
            }
        )
    # Deterministic order: longest two files form the >30-minute continuous test.
    manifest.sort(key=lambda x: x["id"])
    (base / "manifest.json").write_text(
        json.dumps({"dataset": "Earnings22-Cleaned-AA (AA-WER v2), 6 files",
                    "normalization": "lowercase, punctuation removed, whitespace collapsed",
                    "files": manifest}, indent=2),
        encoding="utf-8",
    )
    total = sum(x["duration"] for x in manifest)
    print(f"Earnings22: {len(manifest)} files, {total:.1f}s ({total/60:.1f} min)")

    # 34.4-minute continuous test built from two complete earnings calls.
    pick = {m["id"]: m for m in manifest}
    order = ["4474955", "4483046"]
    selected = [pick[i] for i in order if i in pick]
    audio_parts, texts, offset = [], [], 0.0
    for m in selected:
        a, _ = sf.read(str(ROOT / m["wav"]), dtype="float32")
        audio_parts.append(a)
        seg = {"id": m["id"], "start": round(offset, 3), "end": round(offset + len(a) / TARGET_SR, 3), "text": m["text"]}
        texts.append(seg)
        offset += len(a) / TARGET_SR
    full = np.concatenate(audio_parts)
    cont_dir = DATASETS / "continuous_30min"
    wav = cont_dir / "continuous_34min.wav"
    dur = write_wav(wav, full)
    (cont_dir / "manifest.json").write_text(
        json.dumps(
            {
                "dataset": "Earnings22-Cleaned-AA continuous 34.4-minute test",
                "wav": str(wav.relative_to(ROOT)).replace("\\", "/"),
                "duration": round(dur, 3),
                "text": " ".join(s["text"] for s in texts),
                "segments": texts,
                "note": "Concatenation of two complete earnings calls with a hard cut at the join; no artificial gaps.",
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    print(f"Continuous: {dur:.1f}s ({dur/60:.1f} min)")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", choices=["libri", "earnings", "all"], default="all")
    args = ap.parse_args()
    if args.only in ("libri", "all"):
        prepare_librispeech()
    if args.only in ("earnings", "all"):
        prepare_earnings22()
