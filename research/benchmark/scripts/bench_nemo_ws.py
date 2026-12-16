"""Real-time WebSocket latency benchmark for NeMo-Speech.cpp `serve`.

Starts the local server, streams 80 ms PCM16 chunks paced to wall-clock time,
and records delta/completed event timing. Modes:
  utts       -- one utterance per session (LibriSpeech subset), latency metrics
  continuous -- one long stream (e.g., 34.5-minute file), continuous stability
"""
from __future__ import annotations

import argparse
import asyncio
import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import numpy as np
import soundfile as sf
import websockets

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, ResourceSampler, corpus_wer, environment, load_manifest, summarize_latency, write_result  # noqa: E402

BENCH = ROOT


async def run_stream(port: int, audio: np.ndarray, sr: int, realtime: bool, endpoint_ms: int, stop_on_first_completed: bool = True) -> dict:
    pcm = (np.clip(audio, -1.0, 1.0) * 32767).astype("<i2").tobytes()
    chunk_seconds = 0.08
    chunk_bytes = int(sr * chunk_seconds) * 2
    silence = np.zeros(sr, dtype="<i2").tobytes()
    events: list[dict] = []
    t0 = None
    send_lag_max = 0.0
    late_chunks = 0
    async with websockets.connect(f"ws://127.0.0.1:{port}/v1/audio/transcriptions/realtime", max_size=None) as ws:
        first = json.loads(await ws.recv())
        assert first.get("type") == "session.created", first
        await ws.send(json.dumps({"type": "session.update", "session": {
            "sample_rate": sr, "automatic_punctuation": True, "endpointing_ms": endpoint_ms}}))
        await ws.recv()  # session.updated

        async def rx():
            try:
                async for raw in ws:
                    now = time.perf_counter()
                    try:
                        msg = json.loads(raw)
                    except Exception:
                        continue
                    events.append({"type": msg.get("type"), "wall": now - t0,
                                   "audio_processed": msg.get("audio_processed"),
                                   "delta": msg.get("delta"), "transcript": msg.get("transcript")})
                    if stop_on_first_completed and msg.get("type") == "conversation.item.input_audio_transcription.completed":
                        return
            except Exception:
                return

        t0 = time.perf_counter()
        rt = asyncio.create_task(rx())
        total = len(pcm) + len(silence)
        for pos in range(0, total, chunk_bytes):
            piece = pcm[pos:pos + chunk_bytes] if pos < len(pcm) else silence[pos - len(pcm): pos - len(pcm) + chunk_bytes]
            if realtime:
                target = t0 + min((pos + len(piece)) / (sr * 2), len(pcm) / (sr * 2)) + (0.0 if pos < len(pcm) else (pos - len(pcm) + len(piece)) / (sr * 2))
                delay = target - time.perf_counter()
                if delay > 0:
                    await asyncio.sleep(delay)
                else:
                    lag = -delay
                    send_lag_max = max(send_lag_max, lag)
                    if lag > 0.2:
                        late_chunks += 1
            await ws.send(piece)
        try:
            await ws.send(json.dumps({"type": "input_audio_buffer.commit"}))
        except Exception:
            pass
        if stop_on_first_completed:
            try:
                await asyncio.wait_for(rt, timeout=5.0)
            except asyncio.TimeoutError:
                rt.cancel()
        else:
            await asyncio.sleep(2.0)  # drain final completed event
            rt.cancel()
        send_end = time.perf_counter() - t0
    return {"events": events, "send_lag_max": send_lag_max, "late_chunks": late_chunks, "send_end": send_end}


def analyze_events(events: list[dict]) -> dict:
    deltas = [e for e in events if e["type"] and e["type"].endswith(".delta") and e.get("delta")]
    completed = [e for e in events if e["type"] and e["type"].endswith(".completed")]
    lags = [e["wall"] - e["audio_processed"] for e in deltas if e.get("audio_processed") is not None]
    return {
        "n_delta_events": len(deltas),
        "n_empty_or_other": sum(1 for e in events if e["type"] and e["type"].endswith(".delta") and not e.get("delta")),
        "n_completed": len(completed),
        "ttft_wall": round(deltas[0]["wall"], 3) if deltas else None,
        "first_delta_processing_lag": round(lags[0], 3) if lags else None,
        "processing_lag": summarize_latency(lags),
        "completed_transcript": " ".join((e.get("transcript") or "").strip() for e in completed).strip(),
        "last_delta_wall": round(deltas[-1]["wall"], 3) if deltas else None,
        "last_completed_wall": round(completed[-1]["wall"], 3) if completed else None,
    }


async def main_async(args) -> dict:
    exe = Path(args.exe).resolve()
    model = Path(args.model)
    model = model.resolve() if model.exists() else (BENCH / model).resolve()
    log_path = BENCH / "logs" / f"nemo_serve_{args.port}.log"
    log_path.parent.mkdir(exist_ok=True)
    server = subprocess.Popen(
        [str(exe), "serve", "--host", "127.0.0.1", "--port", str(args.port), "--no-ui",
         "--asr-model", str(model), "--device", args.device],
        stdout=open(log_path, "w", encoding="utf-8", errors="replace"),
        stderr=subprocess.STDOUT,
    )
    try:
        for _ in range(100):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{args.port}/ready", timeout=1) as r:
                    if r.status == 200:
                        break
            except Exception:
                time.sleep(0.3)
        else:
            raise RuntimeError("server did not become ready")

        sampler = ResourceSampler(pid=server.pid).start()
        records = []
        if args.single_wav:
            ref = Path(args.text_file).read_text(encoding="utf-8") if args.text_file else ""
            audio, sr = sf.read(args.single_wav, dtype="float32")
            if audio.ndim > 1:
                audio = audio.mean(axis=1)
            r = await run_stream(args.port, audio, sr, realtime=not args.fast, endpoint_ms=args.endpointing_ms,
                                 stop_on_first_completed=False)
            a = analyze_events(r["events"])
            rec = {
                "id": "continuous",
                "duration": round(len(audio) / sr, 3),
                "wall_sec": round(r["send_end"], 3),
                "rtf": round(r["send_end"] / (len(audio) / sr), 4),
                "send_lag_max_sec": round(r["send_lag_max"], 3),
                "late_chunks_over_200ms": r["late_chunks"],
                "ref": ref,
                "text": a["completed_transcript"],
                **{k: v for k, v in a.items() if k != "completed_transcript"},
            }
            records.append(rec)
            print(json.dumps({k: v for k, v in rec.items() if k not in ("ref", "text")}, indent=2))
        else:
            items = load_manifest(args.manifest, args.key)
            if args.limit:
                items = items[: args.limit]
            for i, it in enumerate(items):
                audio, sr = sf.read(str((BENCH / it["wav"]).resolve()), dtype="float32")
                if audio.ndim > 1:
                    audio = audio.mean(axis=1)
                dur = len(audio) / sr
                r = await run_stream(args.port, audio, sr, realtime=True, endpoint_ms=args.endpointing_ms,
                                     stop_on_first_completed=True)
                a = analyze_events(r["events"])
                rec = {
                    "id": it["id"],
                    "duration": round(dur, 3),
                    "ref": it["text"],
                    "text": a["completed_transcript"],
                    "ttft_wall": a["ttft_wall"],
                    "ttft_processing_lag": a["first_delta_processing_lag"],
                    "processing_lag_p50": a["processing_lag"]["p50"],
                    "processing_lag_p90": a["processing_lag"]["p90"],
                    "final_after_audio_end": round(a["last_completed_wall"] - dur, 3) if a["last_completed_wall"] is not None else None,
                    "last_delta_after_audio_end": round(a["last_delta_wall"] - dur, 3) if a["last_delta_wall"] is not None else None,
                    "send_lag_max_sec": round(r["send_lag_max"], 3),
                    "late_chunks_over_200ms": r["late_chunks"],
                    "n_delta_events": a["n_delta_events"],
                    "n_empty_delta": a["n_empty_or_other"],
                }
                records.append(rec)
                print(f"[{i+1}/{len(items)}] {it['id']} dur={dur:.1f}s ttft={rec['ttft_wall']} lag_p50={rec['processing_lag_p50']} final_lag={rec['final_after_audio_end']}", flush=True)
        resources = sampler.stop()
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()

    pairs = [(r["ref"], r["text"]) for r in records]
    result = {
        "benchmark": f"NeMo-Speech.cpp WebSocket realtime ({'continuous' if args.single_wav else 'utterances'})",
        "environment": environment(),
        "config": {"exe": args.exe, "model": args.model, "device": args.device, "port": args.port,
                   "endpointing_ms": args.endpointing_ms, "realtime_paced": not args.fast,
                   "items": len(records), "single_wav": args.single_wav},
        "total_audio_sec": round(sum(r["duration"] for r in records), 2),
        "total_wall_sec": round(sum(r.get("wall_sec", 0) for r in records), 2),
        "wer": corpus_wer(pairs) if pairs else None,
        "ttft_wall": summarize_latency([r["ttft_wall"] for r in records if r.get("ttft_wall") is not None]),
        "ttft_processing_lag": summarize_latency([r["ttft_processing_lag"] for r in records if r.get("ttft_processing_lag") is not None]),
        "processing_lag": summarize_latency([r["processing_lag_p50"] for r in records if r.get("processing_lag_p50") is not None]),
        "final_after_audio_end": summarize_latency([r["final_after_audio_end"] for r in records if r.get("final_after_audio_end") is not None]),
        "last_delta_after_audio_end": summarize_latency([r["last_delta_after_audio_end"] for r in records if r.get("last_delta_after_audio_end") is not None]),
        "send_lag_max_sec": max((r["send_lag_max_sec"] for r in records), default=0.0),
        "late_chunks_over_200ms": sum(r["late_chunks_over_200ms"] for r in records),
        "resources": resources,
        "records": records,
    }
    write_result(args.out, result)
    return result


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--device", default="cuda:0")
    ap.add_argument("--manifest")
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--single-wav")
    ap.add_argument("--text-file")
    ap.add_argument("--fast", action="store_true", help="Do not pace to real time (continuous only)")
    ap.add_argument("--port", type=int, default=8093)
    ap.add_argument("--endpointing-ms", type=int, default=800)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    result = asyncio.run(main_async(args))
    print(json.dumps({k: result[k] for k in ["total_audio_sec", "total_wall_sec", "wer", "ttft_wall",
                                               "ttft_processing_lag", "processing_lag", "final_after_audio_end",
                                               "send_lag_max_sec", "late_chunks_over_200ms", "resources"]}, indent=2))


if __name__ == "__main__":
    main()
