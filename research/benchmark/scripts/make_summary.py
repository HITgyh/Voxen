"""Generate results/SUMMARY.md from the raw benchmark JSON files."""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RESULTS = ROOT / "results"

ORDER = [
    "fw_turbo_libri_fp16",
    "fw_turbo_libri_int8",
    "fw_small_en_libri_fp16",
    "fw_turbo_earnings22_fp16",
    "nemo_nemotron_stream_q8_libri",
    "nemo_nemotron_stream_q8_earnings22",
    "nemo_nemotron_stream_q8_continuous34",
    "nemo_nemotron_ws_libri30",
    "nemo_nemotron_ws_continuous34",
    "nemo_parakeet_v3_q8_libri",
    "nemo_parakeet_v3_q8_earnings22",
    "nemo_parakeet_v3_q8_earnings22_chunk300",
    "nemo_parakeet_v3_q8_earnings22_chunk60",
    "nemo_parakeet_v3_q8_earnings22_vad",
    "sherpa_parakeet_v3_int8_libri_cpu",
    "sherpa_zipformer_kroko_libri_throughput",
    "sherpa_zipformer_kroko_libri_realtime30",
    "sherpa_zipformer_kroko_earnings22_throughput",
    "qwen3_asr_06b_libri50",
]

LABEL = {
    "fw_turbo_libri_fp16": "Whisper large-v3-turbo | faster-whisper FP16 CUDA | LibriSpeech 200",
    "fw_turbo_libri_int8": "Whisper large-v3-turbo | faster-whisper INT8 (int8_float16) CUDA | LibriSpeech 200",
    "fw_small_en_libri_fp16": "Whisper small.en | faster-whisper FP16 CUDA | LibriSpeech 200",
    "fw_turbo_earnings22_fp16": "Whisper large-v3-turbo | faster-whisper FP16 CUDA | Earnings22 full files",
    "nemo_nemotron_stream_q8_libri": "Nemotron Streaming EN 0.6B | NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) | LibriSpeech 200",
    "nemo_nemotron_stream_q8_earnings22": "Nemotron Streaming EN 0.6B | NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) | Earnings22 full files",
    "nemo_nemotron_stream_q8_continuous34": "Nemotron Streaming EN 0.6B | NeMo-Speech.cpp Q8_0 CUDA --stream (160 ms) | 34.5 min continuous",
    "nemo_nemotron_ws_libri30": "Nemotron Streaming EN 0.6B | NeMo-Speech.cpp WebSocket realtime | LibriSpeech 30 utts",
    "nemo_nemotron_ws_continuous34": "Nemotron Streaming EN 0.6B | NeMo-Speech.cpp WebSocket realtime | 34.5 min continuous",
    "nemo_parakeet_v3_q8_libri": "Parakeet TDT 0.6B v3 | NeMo-Speech.cpp Q8_0 CUDA offline | LibriSpeech 200",
    "nemo_parakeet_v3_q8_earnings22": "Parakeet TDT 0.6B v3 | NeMo-Speech.cpp Q8_0 CUDA offline | Earnings22 full files (negative control)",
    "nemo_parakeet_v3_q8_earnings22_chunk300": "Parakeet TDT 0.6B v3 | NeMo-Speech.cpp Q8_0 CUDA offline | Earnings22 300 s chunks (negative control)",
    "nemo_parakeet_v3_q8_earnings22_chunk60": "Parakeet TDT 0.6B v3 | NeMo-Speech.cpp Q8_0 CUDA offline | Earnings22 60 s chunks (negative control)",
    "nemo_parakeet_v3_q8_earnings22_vad": "Parakeet TDT 0.6B v3 | NeMo-Speech.cpp Q8_0 CUDA offline | Earnings22 VAD segments ≤25 s",
    "sherpa_parakeet_v3_int8_libri_cpu": "Parakeet TDT 0.6B v3 | sherpa-onnx int8 ONNX CPU (6 threads) | LibriSpeech 200",
    "sherpa_zipformer_kroko_libri_throughput": "Zipformer Kroko 65.7M | sherpa-onnx online CPU throughput | LibriSpeech 200",
    "sherpa_zipformer_kroko_libri_realtime30": "Zipformer Kroko 65.7M | sherpa-onnx online CPU realtime | LibriSpeech 30 utts",
    "sherpa_zipformer_kroko_earnings22_throughput": "Zipformer Kroko 65.7M | sherpa-onnx online CPU throughput | Earnings22 full files",
    "qwen3_asr_06b_libri50": "Qwen3-ASR 0.6B | qwen-asr Transformers bf16 CUDA offline | LibriSpeech 50 utts",
}


def fmt(v, nd=2):
    return "—" if v is None else f"{v:.{nd}f}"


def main() -> None:
    env = None
    rows = []
    for name in ORDER:
        p = RESULTS / f"{name}.json"
        if not p.exists():
            continue
        d = json.loads(p.read_text(encoding="utf-8"))
        env = env or d.get("environment")
        wh = d.get("wer_whisper_normalizer") or d.get("wer") or {}
        simple = d.get("wer_simple_normalizer") or {}
        r = d.get("resources") or {}
        rows.append({
            "name": name,
            "label": LABEL.get(name, name),
            "audio_min": (d.get("total_audio_sec") or 0) / 60,
            "wh": wh.get("wer_percent"),
            "simple": simple.get("wer_percent"),
            "rtf": d.get("rtf"),
            "rtfx": d.get("rtfx"),
            "rss": r.get("peak_process_tree_rss_mb"),
            "gpu": r.get("peak_gpu_used_mb_total"),
            "load": d.get("model_load_sec"),
            "d": d,
        })

    lines = []
    lines.append("# Benchmark Results Summary (generated from raw JSON)\n")
    lines.append("All numbers below are **actual measurements** on the machine in `../README.md` "
                 "(Windows 11, RTX 4060 Ti 8 GB, i5-13400F, 32 GB RAM) unless explicitly marked NOT TESTED. "
                 "WER uses the official Whisper English normalizer; simple-normalizer WER is in parentheses where it differs materially.\n")
    if env:
        lines.append("```json")
        lines.append(json.dumps(env, indent=2))
        lines.append("```\n")
    lines.append("## Throughput and accuracy\n")
    lines.append("| Benchmark | Audio (min) | WER % (Whisper norm) | WER % (simple) | RTF | ×RT | Peak RSS MB | Peak GPU MB (total) |")
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|")
    for x in rows:
        if x["name"].endswith("ws_libri30") or x["name"].endswith("ws_continuous34"):
            continue
        rtf_txt = "—" if x["rtf"] is None else f"{x['rtf']:.4f}"
        label = x["label"].replace("|", "\\|")
        lines.append(
            f"| {label} | {x['audio_min']:.1f} | {fmt(x['wh'])} | {fmt(x['simple'])} | "
            f"{rtf_txt} | {fmt(x['rtfx'], 1)} | {fmt(x['rss'], 0)} | {fmt(x['gpu'], 0)} |"
        )
    lines.append("")
    lines.append("Notes:\n"
                 "- RTF for real-time paced runs is ~1.0 by construction; throughput figures are unpaced compute RTF.\n"
                 "- Nemotron Earnings22 full-files RTF is slightly pessimistic because a short Parakeet chunk job overlapped part of the run; WER is unaffected. The clean 34.5-min run is RTF 0.0269.\n"
                 "- Peak GPU total includes ~1.3 GB Windows desktop baseline.\n"
                 "- Parakeet full-file/60 s/300 s rows are negative controls documenting long-context tail truncation in this runtime/GPU; use the VAD row for accuracy.\n"
                 "- Zipformer outputs are lower-case without punctuation/capitalization; WER normalization strips punctuation/case, so this table does not penalize its missing PnC. In the product it requires a punctuation/casing post-processor.\n")

    lines.append("## Latency (real-time paced)\n")
    lines.append("| Run | Mode | TTFT p50 / p90 (s) | Inference lag p50 / p90 (s) | Text complete after speech end p50 / p90 (s) | Final event after audio end p50 / p90 (s) | Send lag max (s) | Dropped/late chunks |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|")
    for x in rows:
        d = x["d"]
        if x["name"] == "nemo_nemotron_ws_libri30":
            def pp(key):
                v = d.get(key) or {}
                return f"{fmt(v.get('p50'),3)} / {fmt(v.get('p90'),3)}"
            lines.append(f"| Nemotron Streaming EN 0.6B, NeMo-Speech.cpp WS | native 160 ms | {pp('ttft_wall')} | {pp('processing_lag')} | {pp('last_delta_after_audio_end')} | {pp('final_after_audio_end')} | {fmt(d.get('send_lag_max_sec'),3)} | {d.get('late_chunks_over_200ms')} |")
        if x["name"] == "sherpa_zipformer_kroko_libri_realtime30":
            lat = d.get("latency_sec") or {}
            def lp(key):
                v = lat.get(key) or {}
                return f"{fmt(v.get('p50'),3)} / {fmt(v.get('p90'),3)}"
            lines.append(f"| Zipformer Kroko, sherpa-onnx CPU | native streaming, 80 ms chunks, 0.8 s endpoint | {lp('ttft')} | — | {lp('last_change_after_audio_end')} | {lp('final_after_audio_end')} | n/a (in-process) | 0 |")
        if x["name"] == "nemo_nemotron_ws_continuous34":
            lat = d.get("processing_lag") or {}
            lines.append(f"| Nemotron Streaming EN 0.6B, 34.5-min realtime stream | native 160 ms, single WebSocket | first delta {fmt((d.get('ttft_wall') or {}).get('p50'),3)} (once) | {fmt(lat.get('p50'),3)} / {fmt(lat.get('p90'),3)} | — | — | {fmt(d.get('send_lag_max_sec'),3)} | {d.get('late_chunks_over_200ms')} |")
    lines.append("")
    lines.append("Definitions: **TTFT** is wall time from stream start to first non-empty delta (includes the model's initial ~0.72 s chunk and leading clip silence). **Inference lag** is event wall time minus `audio_processed` (processing delay beyond real time). **Text complete after speech end** is the last non-empty delta minus original clip duration (negative = text finished before the file's trailing silence ended). **Final event after audio end** includes the configured endpoint silence (800 ms) plus inference lag.\n")

    lines.append("## Not tested / unmeasured\n")
    lines.append("- macOS / Apple Silicon base M1–M4 16 GB: **NOT TESTED** (no hardware); all macOS figures are published or third-party and labelled as such in the evaluation report.\n"
                 "- RTX 4060 (non-Ti): **NOT TESTED**; this report used RTX 4060 Ti 8 GB.\n"
                 "- whisper.cpp, NVIDIA NeMo Python, ONNX Runtime CUDA/CoreML EPs, vLLM, WhisperKit, FluidAudio, MLX: **NOT TESTED** here.\n"
                 "- Qwen3-ASR 1.7B and vLLM streaming: **NOT TESTED**; Qwen3-ASR 0.6B offline Transformers was measured on 50 LibriSpeech utterances (see table).\n"
                 "- Parakeet TDT 0.6B v2, Parakeet TDT 1.1B, Parakeet Unified EN 0.6B, Nemotron 3.5 ASR Streaming, Whisper small.en Earnings22, Q5/Q4 quantizations: **NOT TESTED**.\n"
                 "- WASAPI loopback capture latency, ScreenCaptureKit capture latency, Silero VAD latency, Tauri/React render latency, 60-minute soak: **NOT TESTED** (pipeline still to be implemented; design budgets in the architecture document).\n")
    (RESULTS / "SUMMARY.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("wrote", RESULTS / "SUMMARY.md", "rows", len(rows))


if __name__ == "__main__":
    main()
