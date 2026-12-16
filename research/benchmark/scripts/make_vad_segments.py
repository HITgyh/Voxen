"""Energy-based VAD segmentation for realistic Voxen-style chunking.

Splits Earnings22 calls at pauses (>=300 ms) into segments of roughly 5-25 s
with 250 ms padding, avoiding mid-word cuts. Used to benchmark offline models
the way Voxen will run them (VAD-segmented utterances, not 15-minute files).
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
import soundfile as sf

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, load_manifest  # noqa: E402

BENCH = ROOT
SR = 16000
FRAME = 320  # 20 ms
TARGET_MAX = 25.0
MIN_SEG = 1.0
PAD = 0.25


def speech_mask(audio: np.ndarray) -> np.ndarray:
    n = len(audio) // FRAME
    if n == 0:
        return np.zeros(0, dtype=bool)
    frames = audio[: n * FRAME].reshape(n, FRAME)
    rms = np.sqrt(np.mean(frames**2, axis=1) + 1e-12)
    db = 20 * np.log10(rms + 1e-9)
    floor = np.percentile(db, 10)
    thr = max(floor + 12.0, -45.0)
    mask = db > thr
    # smooth: close gaps < 150 ms (7 frames), remove blips < 80 ms (4 frames)
    def close_gaps(m, gap):
        out = m.copy(); i = 0
        while i < len(out):
            if not out[i]:
                j = i
                while j < len(out) and not out[j]:
                    j += 1
                if 0 < i and j < len(out) and (j - i) < gap:
                    out[i:j] = True
                i = j
            else:
                i += 1
        return out

    def remove_short(m, min_len):
        out = m.copy(); i = 0
        while i < len(out):
            if out[i]:
                j = i
                while j < len(out) and out[j]:
                    j += 1
                if (j - i) < min_len:
                    out[i:j] = False
                i = j
            else:
                i += 1
        return out

    mask = close_gaps(mask, 8)
    mask = remove_short(mask, 4)
    return mask


def segments_for(audio: np.ndarray) -> list[tuple[float, float]]:
    mask = speech_mask(audio)
    dur = len(audio) / SR
    # speech intervals (seconds)
    iv = []
    i = 0
    while i < len(mask):
        if mask[i]:
            j = i
            while j < len(mask) and mask[j]:
                j += 1
            iv.append((i * FRAME / SR, j * FRAME / SR))
            i = j
        else:
            i += 1
    if not iv:
        return [(0.0, dur)]
    segs = []
    cur_start = max(0.0, iv[0][0] - PAD)
    cur_end = iv[0][1]
    for s, e in iv[1:]:
        if e - cur_start <= TARGET_MAX:
            cur_end = e
        else:
            segs.append((cur_start, min(dur, cur_end + PAD)))
            cur_start = max(0.0, s - PAD)
            cur_end = e
    segs.append((cur_start, min(dur, cur_end + PAD)))
    return [(round(s, 3), round(e, 3)) for s, e in segs if e - s >= MIN_SEG]


def main() -> None:
    files = load_manifest(BENCH / "datasets/earnings22/manifest.json", "files")
    out_dir = BENCH / "datasets/earnings22_vad"
    out_dir.mkdir(parents=True, exist_ok=True)
    chunks = []
    for f in files:
        audio, sr = sf.read(str(BENCH / f["wav"]), dtype="float32")
        if sr != SR:
            raise ValueError("expected 16 kHz")
        segs = segments_for(audio)
        for i, (s, e) in enumerate(segs):
            cid = f"{f['id']}_v{i:03d}"
            wav = out_dir / f"{cid}.wav"
            sf.write(wav, audio[int(s * SR): int(e * SR)], SR, subtype="PCM_16")
            chunks.append({
                "id": cid, "wav": str(wav.relative_to(BENCH)).replace("\\", "/"),
                "text": "", "duration": round(e - s, 3), "source_id": f["id"],
                "chunk_index": i, "start": s, "end": e, "full_ref": f["text"],
            })
        print(f"{f['id']}: {len(segs)} segments, avg {sum(x['duration'] for x in chunks if x['source_id']==f['id'])/len(segs):.1f}s")
    (out_dir / "manifest.json").write_text(
        json.dumps({"dataset": "Earnings22 energy-VAD segments (max 25s, 250ms pad)",
                    "chunks": chunks}, indent=2), encoding="utf-8")
    print(f"total {len(chunks)} segments")


if __name__ == "__main__":
    main()
