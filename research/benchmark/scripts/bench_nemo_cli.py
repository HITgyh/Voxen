"""Benchmark NVIDIA NeMo-Speech.cpp CLI (CUDA / CPU / Metal / Vulkan).

Wraps `nemo-speech transcribe INPUT --format json --output-dir ...` and records
wall time, process-tree RSS, GPU memory, WER and RTF. Supports offline models
(Parakeet TDT) and native streaming models (Nemotron Speech Streaming) with
`--stream`.
"""
from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT, ResourceSampler, corpus_wer, environment, load_manifest, write_result  # noqa: E402

BENCH = ROOT.parent if ROOT.name == "scripts" else ROOT  # research/benchmark


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--key", default="utterances")
    ap.add_argument("--mode", choices=["offline", "stream"], default="offline")
    ap.add_argument("--device", default="cuda:0")
    ap.add_argument("--out", required=True)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--single-wav", help="Override manifest with one long WAV + inline text file")
    ap.add_argument("--text-file", help="Reference transcript for --single-wav")
    ap.add_argument("--extra", nargs="*", default=[])
    args = ap.parse_args()

    items = []
    if args.single_wav:
        ref = Path(args.text_file).read_text(encoding="utf-8") if args.text_file else ""
        items = [{"id": "single", "wav": str(Path(args.single_wav).resolve()), "text": ref}]
    else:
        items = load_manifest(args.manifest, args.key)
        if args.limit:
            items = items[: args.limit]

    work = Path(tempfile.mkdtemp(prefix="voxen_nemo_"))
    in_dir = work / "in"
    out_dir = work / "out"
    in_dir.mkdir()
    out_dir.mkdir()
    # Hard-link WAVs where possible; fall back to copy across volumes.
    stems = {}
    for it in items:
        src = (BENCH / it["wav"]).resolve() if not Path(it["wav"]).is_absolute() else Path(it["wav"])
        dst = in_dir / f"{it['id']}.wav"
        try:
            dst.hardlink_to(src)
        except Exception:
            shutil.copy2(src, dst)
        stems[it["id"]] = it

    model_arg = Path(args.model)
    if not model_arg.is_absolute():
        model_arg = model_arg.resolve() if model_arg.exists() else (BENCH / model_arg).resolve()
    cmd = [
        str(Path(args.exe).resolve()),
        "transcribe",
        str(in_dir),
        "--model",
        str(model_arg),
        "--device",
        args.device,
        "--format",
        "json",
        "--output-dir",
        str(out_dir),
    ]
    if args.mode == "stream":
        cmd.append("--stream")
    cmd.extend(args.extra)

    t0 = time.perf_counter()
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    sampler = ResourceSampler(pid=proc.pid).start()
    out, _ = proc.communicate()
    wall = time.perf_counter() - t0
    resources = sampler.stop()

    log_path = Path(args.out)
    log_path = (BENCH / log_path) if not log_path.is_absolute() else log_path
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.with_suffix(".log").write_text(out or "", encoding="utf-8")

    pairs, records, total_audio = [], [], 0.0
    for jf in sorted(out_dir.glob("*.json")):
        data = json.loads(jf.read_text(encoding="utf-8"))
        it = stems.get(jf.stem)
        if it is None:
            # stem may be original id with dots etc.; match by order fallback
            continue
        text = data.get("text", "")
        dur = float(data.get("duration") or it.get("duration") or 0.0)
        total_audio += dur
        pairs.append((it["text"], text))
        records.append({"id": it["id"], "duration": dur, "text": text, "ref": it["text"], "n_words": len((data.get("words") or [])),
                        "source_id": it.get("source_id"), "chunk_index": it.get("chunk_index")})

    # Segmented evaluation: concatenate chunk hypotheses per source file and score
    # once against the complete reference transcript.
    if records and any(r.get("source_id") for r in records):
        grouped: dict[str, list[dict]] = {}
        refs: dict[str, str] = {}
        for r in sorted(records, key=lambda x: (x["source_id"], x.get("chunk_index") or 0)):
            grouped.setdefault(r["source_id"], []).append(r)
        for it in items:
            if it.get("source_id"):
                refs[it["source_id"]] = it.get("full_ref", it["text"])
        agg_pairs = []
        agg_records = []
        for sid, rs in grouped.items():
            r = next(x for x in items if x.get("source_id") == sid)
            text = " ".join(x["text"].strip() for x in rs).strip()
            agg_pairs.append((refs[sid], text))
            agg_records.append(
                {
                    "id": sid,
                    "text": text,
                    "ref": refs[sid],
                    "chunks": len(rs),
                    "duration": round(sum(x["duration"] for x in rs), 2),
                }
            )
        pairs = agg_pairs
        records = agg_records

    result = {
        "benchmark": f"NeMo-Speech.cpp {args.mode}",
        "environment": environment(),
        "config": {
            "exe": args.exe,
            "model": args.model,
            "mode": args.mode,
            "device": args.device,
            "items": len(items),
            "extra": args.extra,
            "command": cmd,
        },
        "exit_code": proc.returncode,
        "wall_sec": round(wall, 3),
        "total_audio_sec": round(total_audio, 2),
        "rtf": round(wall / total_audio, 4) if total_audio else None,
        "rtfx": round(total_audio / wall, 2) if wall else None,
        "wer": corpus_wer(pairs) if pairs else None,
        "resources": resources,
        "stdout_tail": (out or "")[-2000:],
        "records": records,
    }
    write_result(args.out, result)
    print(json.dumps({k: result[k] for k in ["exit_code", "wall_sec", "total_audio_sec", "rtf", "rtfx", "wer", "resources"]}, indent=2))


if __name__ == "__main__":
    main()
