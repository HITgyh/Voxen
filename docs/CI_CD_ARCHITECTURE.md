# CI/CD Architecture

Voxen uses two GitHub Actions workflows on `windows-latest`:

| Workflow | File | Trigger | Purpose |
|---|---|---|---|
| Windows CI | `.github/workflows/ci-windows.yml` | Push to `master`, PR targeting `master`, manual `workflow_dispatch` | Hardware-independent quality checks + temporary executable artifact. Never publishes a release. |
| Windows Release | `.github/workflows/release.yml` | Push of tag `v*` | Validate tag/versions, quality checks, stage verified NeMo runtime, build/verify NSIS installer + checksums, draft-verify-publish GitHub Release. |

The old `.github/workflows/ci.yml` was replaced by `ci-windows.yml` to match the documented naming
and pinned-action policy.

## Permissions and security

- CI workflow: `permissions: contents: read`.
- Release workflow: `permissions: contents: write` (required for GitHub Release creation/uploads);
  uses built-in `GITHUB_TOKEN`, no PAT. Checkout uses `persist-credentials: false`.
- No signing certificates, private keys, API keys, or secrets are stored in the repository.
- Workflows never disable security controls and do not bundle model weights or audio recordings.
- Release builds are unsigned (documented SmartScreen warning).
- Third-party actions are pinned to reviewed commit SHAs (with version comments):
  - `actions/checkout` **v7.0.1** — `3d3c42e5aac5ba805825da76410c181273ba90b1`
  - `actions/setup-node` **v7.2.0** — `8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce`
  - `actions/upload-artifact` **v7.0.2** — `cf430e030ddbb5b0abf93d22962f4752f3646cd9`
  - `dtolnay/rust-toolchain` **v1** — `d915a31d3cb64096b97269d1c7dd6373c82e7d31`
  - `Swatinem/rust-cache` **v2.9.3** — `d1527c8f67ef9af357290475d4af4b0fab8f12e0`
- GitHub Release creation/upload/publish uses the preinstalled GitHub CLI (`gh`) with
  `GH_TOKEN: ${{ github.token }}` rather than a third-party release action, allowing explicit
  draft → upload → verify → publish → failure-cleanup control.

## Toolchain and caching

- **Node.js:** `24` (matching project requirements/package-lock), `actions/setup-node` npm cache
  keyed by `package-lock.json`; installs exclusively with `npm ci`.
- **Rust:** stable toolchain, target `x86_64-pc-windows-msvc`, components `rustfmt` and `clippy`.
- **Cargo cache:** `Swatinem/rust-cache` with `workspaces: "src-tauri -> target"` and
  `cache-on-failure: true`, caching the Cargo registry, git dependencies, and build output.
- Hosted runner provides Windows SDK/MSVC build tools and WebView2.
- NeMo runtime archive is downloaded/verified during release (not cached by Git; no binaries in
  repository).

## Windows CI workflow (`ci-windows.yml`)

Triggers: push to `master`, pull request to `master`, manual dispatch. Concurrency cancels
superseded runs for the same ref. Steps:

1. Checkout.
2. Setup Node 24 + npm cache.
3. Setup Rust stable + rustfmt/clippy + x86_64-pc-windows-msvc.
4. Restore Rust cache.
5. `npm ci`.
6. `npm run test:scripts` (version tag parsing + manifest sync tests).
7. `npm run version:check`.
8. `npm run typecheck`.
9. `npm run build` (Vite production multi-entry frontend).
10. `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`.
11. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`.
12. `cargo test --manifest-path src-tauri/Cargo.toml` (hardware-independent unit tests; ignored
    hardware tests reported as ignored, not passed).
13. `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1` (repository validation
    script mirroring local quality gate).
14. `npm run tauri build -- --no-bundle` (release executable, no installer).
15. Always-run summary notes hosted runner lacks NVIDIA GPU/interactive audio endpoint; hardware
    CUDA/ASR/WASAPI tests are not run here.
16. Upload `src-tauri/target/release/voxen.exe` as artifact
    `voxen-windows-x64-ci-<run_id>-<run_attempt>` with **7-day retention**.

The CI workflow does **not** generate NSIS installers or publish releases.

## Release workflow (`release.yml`)

Trigger: `push` on tags matching `v*`. Concurrency group per tag without cancel-in-progress;
permissions `contents: write`.

Pipeline:

```text
Tag push (v*)
  → checkout exact tag commit + assert HEAD == tag^{commit}
  → validate tag format + manifest versions (scripts/version-sync.mjs check)
  → fail if GitHub Release already exists for tag
  → setup Node/Rust + caches
  → npm ci + release-script tests + typecheck/build/fmt/clippy/cargo test/scripts/check.ps1
  → stage verified NeMo-Speech.cpp runtime (scripts/stage-nemo-runtime.ps1)
  → npm run tauri build -- --bundles nsis
  → verify resources/architecture/version/installer/checksum (scripts/verify-release.ps1)
  → gh release create <tag> --draft --verify-tag --title "Voxen <tag>" --generate-notes [--prerelease]
  → gh release upload <tag> release-assets/Voxen_<version>_x64-setup.exe release-assets/SHA256SUMS.txt
  → verify draft assets exactly match expected names and draft state
  → gh release edit <tag> --draft=false (publish)
  → verify published state
  → on any failure: failure summary + delete unpublished draft only (never touches published release)
```

### Version validation

`scripts/version-sync.mjs check <tag>` accepts strict `vMAJOR.MINOR.PATCH` and
`vMAJOR.MINOR.PATCH-(alpha|beta|rc).N`, rejects malformed tags, and requires `package.json`,
`src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock` to all match the tag
version. The tag determines the installer filename (`Voxen_<version>_x64-setup.exe`) and release
metadata. Prerelease tags (`-alpha`, `-beta`, `-rc`) mark the GitHub Release as prerelease.

### Runtime staging and installer verification

`scripts/stage-nemo-runtime.ps1` downloads/reuses the official NeMo-Speech.cpp v0.3.1 Windows x64
CUDA archive, verifies archive SHA-256
`bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`, extracts only the 20 required
runtime DLLs + license/notice/CUDA EULA files + doc README to
`src-tauri/resources/nemo-speech/`, and writes `runtime-info.json`. Tauri config maps
`resources/nemo-speech/` → `nemo-speech/` in the installer.

`scripts/verify-release.ps1 -Tag <tag>` fails the release if:

- tag/manifest version mismatch or malformed tag;
- required NeMo DLLs, CUDA DLLs, Silero VAD ONNX, ONNX Runtime DLL, or license/notice/EULA files are
  missing/empty;
- model weights (`.gguf`, `.ggml`, `.safetensors`, `.pt`, etc.) are present in bundle resources or
  referenced in the generated NSIS script;
- `voxen.exe` is missing, not x64 PE, or version metadata mismatches;
- NSIS installer has unexpected name/missing payload, generated installer script lacks required
  files, or installer stub PE machine is unexpected;
- SHA-256 generation/verification fails.

It then cleans/creates `release-assets/`, copies the installer, writes/validates `SHA256SUMS.txt`,
and prints a summary.

### Release assets

- `Voxen_<version>_x64-setup.exe` (NSIS per-user x64 installer; locally verified at 469.96 MiB for
  0.1.0 with runtime bundled; excludes model weights)
- `SHA256SUMS.txt` (`<sha256>  Voxen_<version>_x64-setup.exe`)

Release notes use GitHub-generated notes (`--generate-notes`), not manually invented changelog
content. The workflow is safe to rerun while no release exists; once a release exists for the tag,
it fails clearly instead of overwriting. Draft publication happens only after upload verification.

## Hardware-dependent tests

Hosted `windows-latest` runners do not have an NVIDIA GPU or interactive audio endpoint. The
following remain `#[ignore]`d integration tests and are **not run or claimed as passed in CI**:

- Real NeMo runtime + Nemotron model CUDA/CPU streaming WAV tests
- Silero VAD ONNX runtime + research WAV tests
- Live Chrome/PowerShell WASAPI process-loopback/capture/recovery tests

They require manual validation on the Windows/NVIDIA test machine (see `validation/*/README.md`).
CI reports ignored tests truthfully and adds a step-summary note.

## Validation status

- Workflow YAML syntax validated locally (`yaml.safe_load`).
- Version parsing/synchronization tested via `npm run test:scripts`.
- Local NSIS build, installer generation, resource inspection, architecture/version metadata check,
  and SHA-256 generation/verification passed via `scripts/verify-release.ps1 -Tag v0.1.0`.
- **GitHub-hosted workflow execution is pending** until the user creates the GitHub repository,
  pushes `master`, and pushes the first tag. Do not claim GitHub Actions passed until a real GitHub
  run succeeds.
