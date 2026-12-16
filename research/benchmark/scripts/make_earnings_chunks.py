"""Split Earnings22 files into fixed 300 s chunks for segmented offline evaluation."""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import soundfile as sf

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, load_manifest  # noqa: E402

CHUNK_SEC = 300.0
BENCH = ROOT


def main() -> None:
    files = load_manifest(BENCH / "datasets/earnings22/manifest.json", "files")
    out_dir = BENCH / "datasets/earnings22_chunks"
    out_dir.mkdir(parents=True, exist_ok=True)
    chunks = []
    for f in files:
        audio, sr = sf.read(str(BENCH / f["wav"]), dtype="float32")
        step = int(CHUNK_SEC * sr)
        n = math.ceil(len(audio) / step)
        for i in range(n):
            part = audio[i * step : (i + 1) * step]
            cid = f"{f['id']}_c{i:02d}"
            wav = out_dir / f"{cid}.wav"
            sf.write(wav, part, sr, subtype="PCM_16")
            chunks.append(
                {
                    "id": cid,
                    "wav": str(wav.relative_to(BENCH)).replace("\\", "/"),
                    "text": "",
                    "duration": round(len(part) / sr, 3),
                    "source_id": f["id"],
                    "chunk_index": i,
                    "chunk_count": n,
                    "full_ref": f["text"],
                }
            )
    (out_dir / "manifest.json").write_text(
        json.dumps(
            {
                "dataset": f"Earnings22-Cleaned-AA split into {int(CHUNK_SEC)} s chunks",
                "note": "Fixed cuts may split a word at each boundary; WER is computed on concatenated chunk hypotheses against the full reference.",
                "chunks": chunks,
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    print(f"{len(chunks)} chunks across {len(files)} files")


if __name__ == "__main__":
    main()
