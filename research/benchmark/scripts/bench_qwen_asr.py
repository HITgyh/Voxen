"""Qwen3-ASR offline benchmark via the official qwen-asr Transformers backend.

Requires the isolated .venv-qwen environment and the librosa stub on PYTHONPATH.
Streaming is not benchmarked here: official streaming requires the vLLM backend.
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import soundfile as sf
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, ResourceSampler, corpus_wer, environment, load_manifest, summarize_latency, write_result  # noqa: E402

BENCH = ROOT


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--device", default="cuda:0")
    ap.add_argument("--dtype", default="bfloat16")
    ap.add_argument("--language", default="English")
    ap.add_argument("--max-new-tokens", type=int, default=512)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    from qwen_asr import Qwen3ASRModel

    items = load_manifest(args.manifest, args.key)
    if args.limit:
        items = items[: args.limit]
    md = Path(args.model_dir)
    model_dir = md.resolve() if md.exists() else (BENCH / md).resolve()
    dtype = torch.bfloat16 if args.dtype == "bfloat16" else torch.float16 if args.dtype == "float16" else torch.float32
    sampler = ResourceSampler().start()
    t0 = time.perf_counter()
    model = Qwen3ASRModel.from_pretrained(
        str(model_dir),
        dtype=dtype,
        device_map=args.device,
        max_inference_batch_size=1,
        max_new_tokens=args.max_new_tokens,
    )
    load_sec = time.perf_counter() - t0

    pairs, records = [], []
    total_audio = total_proc = 0.0
    for i, it in enumerate(items):
        audio, sr = sf.read(str((BENCH / it["wav"]).resolve()), dtype="float32")
        if audio.ndim > 1:
            audio = audio.mean(axis=1)
        dur = len(audio) / sr
        t = time.perf_counter()
        res = model.transcribe(audio=(audio, sr), language=args.language)
        dt = time.perf_counter() - t
        text = res[0].text.strip() if res else ""
        total_audio += dur
        total_proc += dt
        pairs.append((it["text"], text))
        records.append({"id": it["id"], "duration": round(dur, 3), "process_sec": round(dt, 4),
                        "rtf": round(dt / dur, 4), "text": text, "ref": it["text"]})
        print(f"[{i+1}/{len(items)}] {it['id']} dur={dur:.1f}s proc={dt:.2f}s rtf={dt/dur:.3f}", flush=True)

    result = {
        "benchmark": "Qwen3-ASR offline (transformers backend)",
        "environment": environment(),
        "software": {"torch": torch.__version__, "cuda": torch.version.cuda, "transformers": __import__("transformers").__version__},
        "config": {"model_dir": args.model_dir, "device": args.device, "dtype": args.dtype, "language": args.language,
                   "max_new_tokens": args.max_new_tokens, "manifest": args.manifest, "items": len(items)},
        "model_load_sec": round(load_sec, 3),
        "total_audio_sec": round(total_audio, 2),
        "total_processing_sec": round(total_proc, 2),
        "rtf": round(total_proc / total_audio, 4) if total_audio else None,
        "rtfx": round(total_audio / total_proc, 2) if total_proc else None,
        "wer": corpus_wer(pairs),
        "per_item_process_sec": summarize_latency([r["process_sec"] for r in records]),
        "resources": sampler.stop(),
        "records": records,
    }
    write_result(args.out, result)
    print(json.dumps({k: result[k] for k in ["model_load_sec", "total_audio_sec", "total_processing_sec", "rtf", "rtfx", "wer", "resources"]}, indent=2))


if __name__ == "__main__":
    main()
