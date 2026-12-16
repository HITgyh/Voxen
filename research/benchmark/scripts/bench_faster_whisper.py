"""Offline (full-file) faster-whisper benchmark.

Run with an environment that has CUDA-enabled faster-whisper, e.g.:
  python research/benchmark/scripts/bench_faster_whisper.py \
    --model research/benchmark/models/fw-turbo --device cuda --compute-type float16 \
    --manifest research/benchmark/datasets/librispeech_subset/manifest.json --key utterances \
    --out results/whisper_turbo_libri_fp16.json
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ResourceSampler, corpus_wer, environment, load_manifest, summarize_latency, write_result  # noqa: E402

import faster_whisper  # noqa: E402
import ctranslate2  # noqa: E402


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True)
    ap.add_argument("--device", default="cuda", choices=["cuda", "cpu"])
    ap.add_argument("--compute-type", default="float16")
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--out", required=True)
    ap.add_argument("--beam-size", type=int, default=5)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--cpu-threads", type=int, default=0)
    ap.add_argument("--language", default="en")
    ap.add_argument("--vad-filter", action="store_true")
    ap.add_argument("--condition-on-previous", action="store_true")
    args = ap.parse_args()

    items = load_manifest(args.manifest, args.key)
    if args.limit:
        items = items[: args.limit]

    sampler = ResourceSampler().start()
    t0 = time.perf_counter()
    kwargs = dict(
        device=args.device,
        compute_type=args.compute_type,
    )
    if args.cpu_threads:
        kwargs["cpu_threads"] = args.cpu_threads
    model = faster_whisper.WhisperModel(args.model, **kwargs)
    load_sec = time.perf_counter() - t0

    records = []
    pairs = []
    total_audio = 0.0
    total_proc = 0.0
    for idx, item in enumerate(items):
        t = time.perf_counter()
        segments, info = model.transcribe(
            str(Path(args.manifest).resolve().parent.parent.parent / item["wav"])
            if not Path(item["wav"]).is_absolute() else item["wav"],
            language=args.language,
            beam_size=args.beam_size,
            vad_filter=args.vad_filter,
            condition_on_previous_text=args.condition_on_previous,
            word_timestamps=False,
        )
        segs = list(segments)
        dt = time.perf_counter() - t
        text = " ".join(s.text.strip() for s in segs).strip()
        dur = float(item.get("duration") or 0.0)
        total_audio += dur
        total_proc += dt
        pairs.append((item["text"], text))
        records.append(
            {
                "id": item["id"],
                "duration": dur,
                "process_sec": round(dt, 4),
                "rtf": round(dt / dur, 4) if dur else None,
                "n_segments": len(segs),
                "text": text,
                "ref": item["text"],
                "segment_times": [[round(s.start, 2), round(s.end, 2)] for s in segs[:50]],
            }
        )
        print(f"[{idx+1}/{len(items)}] {item['id']} dur={dur:.1f}s proc={dt:.2f}s rtf={dt/dur if dur else 0:.3f}", flush=True)

    resources = sampler.stop()
    result = {
        "benchmark": "faster-whisper offline full-file",
        "environment": environment(),
        "software": {
            "faster_whisper": faster_whisper.__version__,
            "ctranslate2": ctranslate2.__version__,
            "ct2_cuda_device_count": ctranslate2.get_cuda_device_count(),
        },
        "config": {
            "model_path": args.model,
            "device": args.device,
            "compute_type": args.compute_type,
            "beam_size": args.beam_size,
            "language": args.language,
            "vad_filter": args.vad_filter,
            "condition_on_previous_text": args.condition_on_previous,
            "manifest": args.manifest,
            "items": len(items),
        },
        "model_load_sec": round(load_sec, 3),
        "total_audio_sec": round(total_audio, 2),
        "total_processing_sec": round(total_proc, 2),
        "rtf": round(total_proc / total_audio, 4) if total_audio else None,
        "rtfx": round(total_audio / total_proc, 2) if total_proc else None,
        "wer": corpus_wer(pairs),
        "per_item_process_sec": summarize_latency([r["process_sec"] for r in records]),
        "resources": resources,
        "records": records,
    }
    write_result(args.out, result)
    print(json.dumps({k: result[k] for k in ["model_load_sec", "total_audio_sec", "total_processing_sec", "rtf", "rtfx", "wer", "resources"]}, indent=2))


if __name__ == "__main__":
    main()
