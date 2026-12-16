"""Native streaming benchmark for sherpa-onnx OnlineRecognizer (Zipformer).

Modes:
  throughput -- feed 80 ms chunks as fast as possible, measure RTF and WER.
  realtime   -- feed 80 ms chunks paced to wall-clock, append 1 s silence,
                record partial revisions and latency metrics.
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import sherpa_onnx
import soundfile as sf

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, ResourceSampler, corpus_wer, environment, load_manifest, summarize_latency, write_result  # noqa: E402

BENCH = ROOT


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--mode", choices=["throughput", "realtime"], default="throughput")
    ap.add_argument("--out", required=True)
    ap.add_argument("--num-threads", type=int, default=4)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--chunk-ms", type=int, default=80)
    ap.add_argument("--endpoint-silence", type=float, default=0.8)
    args = ap.parse_args()

    md = Path(args.model_dir)
    d = md.resolve() if md.exists() else (BENCH / md).resolve()

    def pick(name: str) -> str:
        m = sorted(d.glob(f"{name}*.onnx"))
        if not m:
            raise FileNotFoundError(f"no {name} onnx in {d}")
        return str(m[0])

    items = load_manifest(args.manifest, args.key)
    if args.limit:
        items = items[: args.limit]

    sampler = ResourceSampler().start()
    t0 = time.perf_counter()
    rec = sherpa_onnx.OnlineRecognizer.from_transducer(
        tokens=str(d / "tokens.txt"),
        encoder=pick("encoder"),
        decoder=pick("decoder"),
        joiner=pick("joiner"),
        num_threads=args.num_threads,
        sample_rate=16000,
        feature_dim=80,
        enable_endpoint_detection=True,
        rule1_min_trailing_silence=2.4,
        rule2_min_trailing_silence=args.endpoint_silence,
        rule3_min_utterance_length=100.0,
        decoding_method="greedy_search",
        provider="cpu",
    )
    load_sec = time.perf_counter() - t0

    chunk = int(16000 * args.chunk_ms / 1000)
    silence = np.zeros(int(16000 * 1.0), dtype=np.float32)

    pairs, records = [], []
    total_audio = total_proc = 0.0
    for idx, it in enumerate(items):
        audio, sr = sf.read(str((BENCH / it["wav"]).resolve()), dtype="float32")
        if audio.ndim > 1:
            audio = audio.mean(axis=1)
        dur = len(audio) / sr
        stream = rec.create_stream()
        last_text = ""
        partials = []
        first_text_wall = None
        last_change_wall = None
        final_wall = None
        final_parts: list[str] = []
        t_start = time.perf_counter()
        if args.mode == "realtime":
            next_tick = t_start
        feed = np.concatenate([audio, silence])
        for pos in range(0, len(feed), chunk):
            piece = feed[pos : pos + chunk]
            if args.mode == "realtime":
                next_tick += len(piece) / 16000
                delay = next_tick - time.perf_counter()
                if delay > 0:
                    time.sleep(delay)
            stream.accept_waveform(16000, piece)
            while rec.is_ready(stream):
                rec.decode_stream(stream)
            text = rec.get_result(stream).strip()
            now = time.perf_counter()
            if text != last_text:
                if text and first_text_wall is None:
                    first_text_wall = now
                last_text = text
                last_change_wall = now
                partials.append({"audio_t": round(min(pos + chunk, len(audio)) / 16000, 2),
                                 "wall_t": round(now - t_start, 3), "text": text})
            if rec.is_endpoint(stream):
                if text:
                    final_parts.append(text)
                final_wall = now
                rec.reset(stream)
                last_text = ""
        remainder = rec.get_result(stream).strip()
        if remainder:
            final_parts.append(remainder)
        t_end = time.perf_counter()
        if final_wall is None:
            final_wall = t_end
        final_text = " ".join(final_parts).strip()
        proc = t_end - t_start
        total_audio += dur
        total_proc += proc
        pairs.append((it["text"], final_text))
        rec_out = {
            "id": it["id"],
            "duration": round(dur, 3),
            "process_sec": round(proc, 4),
            "rtf": round(proc / dur, 4),
            "final_text": final_text,
            "ref": it["text"],
            "ttft_sec": round(first_text_wall - t_start, 3) if first_text_wall else None,
            "last_change_after_audio_end_sec": round(last_change_wall - (t_start + dur), 3) if last_change_wall else None,
            "final_after_audio_end_sec": round(final_wall - (t_start + dur), 3),
            "revisions": max(0, len(partials) - 1),
            "partials": partials[:40],
        }
        records.append(rec_out)
        print(f"[{idx+1}/{len(items)}] {it['id']} dur={dur:.1f}s proc={proc:.2f}s ttft={rec_out['ttft_sec']} final_lag={rec_out['final_after_audio_end_sec']}", flush=True)

    result = {
        "benchmark": f"sherpa-onnx native streaming ({args.mode})",
        "environment": environment(),
        "software": {"sherpa_onnx": sherpa_onnx.__version__},
        "config": {"model_dir": args.model_dir, "mode": args.mode, "num_threads": args.num_threads,
                   "chunk_ms": args.chunk_ms, "endpoint_silence_sec": args.endpoint_silence,
                   "manifest": args.manifest, "items": len(items)},
        "model_load_sec": round(load_sec, 3),
        "total_audio_sec": round(total_audio, 2),
        "total_processing_sec": round(total_proc, 2),
        "rtf": round(total_proc / total_audio, 4) if total_audio else None,
        "rtfx": round(total_audio / total_proc, 2) if total_proc else None,
        "wer": corpus_wer(pairs),
        "latency_sec": {
            "ttft": summarize_latency([r["ttft_sec"] for r in records if r["ttft_sec"] is not None]),
            "last_change_after_audio_end": summarize_latency([r["last_change_after_audio_end_sec"] for r in records if r["last_change_after_audio_end_sec"] is not None]),
            "final_after_audio_end": summarize_latency([r["final_after_audio_end_sec"] for r in records]),
        },
        "revisions_total": sum(r["revisions"] for r in records),
        "resources": sampler.stop(),
        "records": records,
    }
    write_result(args.out, result)
    print(json.dumps({k: result[k] for k in ["model_load_sec", "total_audio_sec", "total_processing_sec", "rtf", "rtfx", "wer", "latency_sec", "revisions_total", "resources"]}, indent=2))


if __name__ == "__main__":
    main()
