# Native translation C ABI bridge

`voxen_translation_bridge.h` / `voxen_translation_bridge.cpp` are the validated
Phase T1 C ABI bridge adopted unchanged for production. They are compiled into
`voxen_translation_bridge.dll` with MSVC and dynamically loaded by Rust
(`src-tauri/src/translation/native.rs`).

Pinned build inputs (all outside Git):

- CTranslate2 **4.9.3** headers: `OpenNMT/CTranslate2` tag `v4.9.3` source archive
  SHA-256 `617a47c0879cad3ead9f937644c2bf968faf7b1cd9b26868cfeb0abb5c39153a`.
- CTranslate2 runtime from `ctranslate2==4.9.3` Windows wheel:
  `ctranslate2.dll` SHA-256 `14b6670714bd7969e6d2f310ee46a2b3901b77e317e1d75d62870401a00823df`,
  `libiomp5md.dll` SHA-256 `982233366b0afcda1e0f55a0b134097e35b779613f54ddb69e685e6cd06b755f`.
- SentencePiece **0.1.99** source archive SHA-256
  `63617eaf56c7a3857597dcd8780461f57dd21381b56a27716ef7d7e02e14ced4`,
  statically linked into the bridge.

Run `pwsh -NoProfile -File scripts/stage-translation-runtime.ps1` from the repository
root with MSVC x64 tools installed. The script checks the three download digests,
extracts only the required sources and DLLs, builds the bridge from this checkout,
and records its build-specific SHA-256 under `src-tauri/target/` for packaging checks.
The optional `-SourceDir` accepts the three original archives named in the script.
Binary redistribution requires separate Intel licensing clearance.

The bridge exposes an opaque model handle, `create`/`translate`/`destroy`,
explicit `free` for allocated strings, structured status codes, and a static
version string. No C++ STL types cross the C ABI. CTranslate2 is configured for
CPU INT8 (`Device::CPU`, `ComputeType::INT8`, four intra-op threads) only; no
Python or CUDA runtime is involved. Punctuation normalization matching the
Marian/sacremoses tokenizer path is applied in Rust before native encoding
(`src-tauri/src/translation/normalize.rs`).
