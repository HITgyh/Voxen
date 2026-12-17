# Native translation runtime third-party notices

Voxen's optional local translation runtime includes the following unmodified
third-party components outside the translation model weights:

| Component | Version | License | Source |
|---|---|---|---|
| CTranslate2 runtime (`ctranslate2.dll`) | 4.9.3 | MIT | https://github.com/OpenNMT/CTranslate2 (tag `v4.9.3`) |
| SentencePiece (statically linked into `voxen_translation_bridge.dll`) | 0.1.99 | Apache-2.0 | https://github.com/google/sentencepiece (tag `v0.1.99`) |
| Intel(R) OpenMP Runtime (`libiomp5md.dll`) | 5.0 / 20250910 | Intel oneAPI runtime terms (see `INTEL_OPENMP_NOTICE.txt`) | Shipped in the `ctranslate2==4.9.3` Windows wheel |

License texts and notices in this directory include the SentencePiece dependencies Abseil, Darts-clone and protobuf-lite. Intel redistribution is pending review.

- `CTRANSLATE2_LICENSE.txt` — MIT license for CTranslate2
- `SENTENCEPIECE_LICENSE.txt` — Apache License 2.0 for SentencePiece
- `INTEL_OPENMP_NOTICE.txt` — Intel OpenMP runtime attribution and terms notice

`voxen_translation_bridge.dll` is Voxen's own C ABI wrapper linking the pinned
CTranslate2 and SentencePiece runtime versions above. No Python, CUDA runtime,
or additional model weights are included in this runtime.

Translation model weights (Helsinki-NLP OPUS-MT, Apache-2.0) are downloaded
separately through Model Manager. Each installed model directory retains its
upstream README, Apache-2.0 license text, modification notice, and SHA-256
manifest; the model names and pinned revisions are recorded in the embedded
translation catalog and in `docs/TRANSLATION_NATIVE_POC_REPORT.md`.
