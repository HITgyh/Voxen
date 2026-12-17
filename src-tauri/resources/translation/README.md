# Native translation runtime staging directory

This directory holds the pinned CPU translation runtime used by Voxen's optional
local translation feature:

- `voxen_translation_bridge.dll` — Voxen C ABI bridge built from
  `src-tauri/native/translation/` against CTranslate2 4.9.3 headers and
  SentencePiece 0.1.99 (statically linked).
- `ctranslate2.dll` — CTranslate2 4.9.3 runtime from the `ctranslate2==4.9.3`
  Windows wheel (MIT).
- `libiomp5md.dll` — Intel OpenMP runtime shipped with the CTranslate2 4.9.3
  wheel.
- License/notice files (`CTRANSLATE2_LICENSE.txt`, `SENTENCEPIECE_LICENSE.txt`,
  `INTEL_OPENMP_NOTICE.txt`, `THIRD_PARTY_NOTICES.md`).

The three DLLs are staged by `scripts/stage-translation-runtime.ps1` and are
intentionally not committed to Git. The Tauri installer bundles this directory
under `resources/translation/`. No CUDA runtime DLLs are included because
translation runs on CPU INT8 only.

Translation model weights (OPUS-MT, Apache-2.0) are **not** bundled here or in
the installer; they are downloaded individually through Model Manager and
verified per-file with SHA-256.
