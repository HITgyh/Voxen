# NeMo-Speech.cpp runtime staging directory

This directory is intentionally empty in Git (only this placeholder is tracked).

Voxen's release workflow stages the official NeMo-Speech.cpp v0.3.1 Windows x86_64 CUDA
runtime here before building the Windows NSIS installer, using
`scripts/stage-nemo-runtime.ps1`. The script downloads the archive from the upstream
GitHub release, verifies its SHA-256, copies only the required runtime DLLs and copies
the upstream license/notice files.

The bundled runtime is placed at `<install-dir>/resources/nemo-speech/bin/...` and is
resolved automatically by the application (`resource_dir/nemo-speech`).

The large Nemotron ASR model weights (~700 MB GGUF) are **not** included here or in the
installer; they are downloaded separately through Voxen's Model Manager after explicit
license acceptance.
