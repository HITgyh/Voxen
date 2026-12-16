"""Offline sherpa-onnx transducer benchmark (Parakeet TDT / Zipformer)."""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import sherpa_onnx

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, ResourceSampler, corpus_wer, environment, load_manifest, summarize_latency, write_result  # noqa: E402

BENCH = ROOT


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--model-type", choices=["parakeet", "zipformer"], default="parakeet")
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--out", required=True)
    ap.add_argument("--num-threads", type=int, default=4)
    ap.add_argument("--provider", default="cpu")
    ap.add_argument("--limit", type=int, default=0)
    args = ap.parse_args()

    md = Path(args.model_dir)
    d = md.resolve() if md.exists() else (BENCH / md).resolve()

    def pick(name: str) -> str:
        for cand in [f"{name}.int8.onnx", f"{name}.onnx", f"{name}.fp16.onnx"]:
            if (d / cand).exists():
                return str(d / cand)
        matches = sorted(d.glob(f"{name}*.onnx"))
        if not matches:
            raise FileNotFoundError(f"no {name} onnx in {d}")
        return str(matches[0])

    items = load_manifest(args.manifest, args.key)
    if args.limit:
        items = items[: args.limit]

    sampler = ResourceSampler().start()
    t0 = time.perf_counter()
    rec = sherpa_onnx.OfflineRecognizer.from_transducer(
        encoder=pick("encoder"),
        decoder=pick("decoder"),
        joiner=pick("joiner"),
        tokens=str(d / "tokens.txt"),
        num_threads=args.num_threads,
        sample_rate=16000,
        feature_dim=80,
        decoding_method="greedy_search",
        provider=args.provider,
        model_type="nemo_transducer" if args.model_type == "parakeet" else "transducer",
    )
    load_sec = time.perf_counter() - t0

    pairs, records = [], []
    total_audio = total_proc = 0.0
    for idx, it in enumerate(items):
        p = (BENCH / it["wav"]).resolve()
        import soundfile as sf

        audio, sr = sf.read(str(p), dtype="float32")
        if audio.ndim > 1:
            audio = audio.mean(axis=1)
        t = time.perf_counter()
        stream = rec.create_stream()
        stream.accept_waveform(sr, audio)
        rec.decode_stream(stream)
        text = stream.result.text.strip()
        dt = time.perf_counter() - t
        dur = len(audio) / sr
        total_audio += dur
        total_proc += dt
        pairs.append((it["text"], text))
        records.append({"id": it["id"], "duration": round(dur, 3), "process_sec": round(dt, 4), "text": text, "ref": it["text"]})
        print(f"[{idx+1}/{len(items)}] {it['id']} dur={dur:.1f}s proc={dt:.2f}s rtf={dt/dur:.3f}", flush=True)

    result = {
        "benchmark": "sherpa-onnx offline transducer",
        "environment": environment(),
        "software": {"sherpa_onnx": sherpa_onnx.__version__},
        "config": {"model_dir": args.model_dir, "model_type": args.model_type, "provider": args.provider,
                   "num_threads": args.num_threads, "manifest": args.manifest, "items": len(items)},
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
