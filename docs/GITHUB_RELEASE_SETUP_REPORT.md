# GitHub Release Setup Report — Voxen

Date: 2026-12-16
Scope: repository cleanup/Git hygiene, public documentation, Windows CI, tag-triggered automated
release pipeline, NSIS installer verification, version synchronization, dependency audit, and local
release verification. No GitHub push, tag push, or public release was performed by this task.

## 1. Git repository state

### Before changes

- Repository root: `D:/SyncWinMac/Voxen` (`git rev-parse --show-toplevel`).
- Existing `.git` directory present; **not re-initialized**, not deleted, not reset.
- Current branch: `master`.
- Commits: none (`git log --oneline -5` → `your current branch 'master' does not have any commits yet`).
- Remotes: none (`git remote -v` empty).
- Config user: `HITgyh <905479603@qq.com>` (local Git config only; not added to repository files).
- All project files were untracked; no history was rewritten.

### After changes

- Preserved existing `.git` on `master`.
- Added comprehensive `.gitignore` and `.gitattributes`.
- Staged 295 files (~27 MB) after review; staged content reviewed for unwanted artifacts, secrets,
  large binaries, model weights, recordings, and personal paths.
- Created one local initial commit:
  `Initial commit: Voxen Windows desktop application`
  (no remote configured; no push/pull/tag operation performed).
- Remaining working tree is clean relative to that commit except ignored local build/validation
  artifacts intentionally excluded from Git.
- No remote URL was invented or added. `origin` remains unconfigured.

## 2. Files included in Git (staged/committed inventory)

Total: **295 tracked files** (including `docs/GITHUB_RELEASE_SETUP_REPORT.md`), approximately 27 MB.

| Area | Count | Notable contents |
|---|---:|---|
| `.github/workflows/` | 2 | `ci-windows.yml`, `release.yml` (old `ci.yml` replaced to avoid duplicate workflows) |
| Root files | 12 | `.gitignore`, `.gitattributes`, `README.md`, `RESEARCH_HANDOFF.md`, `THIRD_PARTY_NOTICES.md`, `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `index.html`, `overlay.html`, `quick-panel.html` |
| `src/` | 52 | React/TypeScript application source, styles, i18n locales, hooks, stores, services, overlay and Quick Panel entries |
| `src-tauri/` | 112 | Rust source (`asr/`, `audio/`, `commands/`, `models/`, `overlay/`, `sessions/`, `settings/`, `storage/`, `transcript/`, `vocabulary/`, etc.), `Cargo.toml`, `Cargo.lock`, `build.rs`, `tauri.conf.json`, capabilities, icons, required runtime resources |
| `src-tauri/resources/` | 5 | `vad/silero_vad.onnx` + `SILERO_VAD_LICENSE.txt`, `onnxruntime/onnxruntime.dll` + `ONNXRUNTIME_LICENSE.txt`, `nemo-speech/README.md` placeholder |
| `scripts/` | 6 | `check.ps1`, `install-nemo-runtime.ps1`, `stage-nemo-runtime.ps1`, `verify-release.ps1`, `version-sync.mjs`, `version-sync.test.mjs` |
| `docs/` | 39 | Public guides (`README`, installation, user guide, architecture, dependency manifest, privacy, GitHub setup, release guide, CI/CD architecture, this report), 5 curated screenshots under `docs/images/`, and 23 development/phase documents under `docs/development/` |
| `licenses/` | 1 | `NVIDIA-Open-Model-License.html` snapshot |
| `research/` | 60 | Research reports and architecture docs, benchmark scripts and third-party normalizer stubs, benchmark result JSON/Markdown/config snapshots (~3.5 MB) |
| `validation/` | 11 | Reproducible validation READMEs for phases 1–8/UI refinement plus small phase3 launch fixtures (`player_a.html`, `play_wav_loop.ps1`) |

The initial staged content was reviewed with `git diff --cached --name-only`, extension audits,
secret scans, `.gitignore` checks, and broken-link checks. No unexpected generated outputs,
dependencies, build caches, model weights, recordings, secrets, certificates, or personal paths were
staged.

## 3. Files excluded from Git (`.gitignore` decisions)

- **Dependencies/build output:** `node_modules/`, `dist/`, `build/`, `target/`, `src-tauri/target/`,
  `src-tauri/gen/`, `src-tauri/target/release/bundle/`, `*.tsbuildinfo`, `coverage/`, `release-assets/`.
- **Environment/secrets/signing:** `.env`, `.env.*`, `*.local`, `*.pem`, `*.key`, `*.pfx`, `*.p12`,
  `*.cer`, `*.crt`, `*.jks`, `*.keystore`, `*.mobileprovision`, `secrets/`, `.secrets/`, `signing/`,
  `certificates/`, `*.sig`, `tauri-signing-*`, `*.ppk`.
- **Local data/recordings:** `*.db`, `*.db-shm`, `*.db-wal`, `*.sqlite*`, `*.wav`, `*.mp3`, `*.flac`,
  `*.m4a`, `*.aac`, `*.ogg`, `*.opus`, `validation/recordings/`, `validation/output/`.
- **Model weights/large research assets:** `*.gguf`, `*.gguf.partial`, `*.ggml`, `*.safetensors`,
  `*.pt`, `*.pth`, `*.ckpt`, `*.bin`, `*.onnx` **except** the required VAD model
  `!src-tauri/resources/vad/silero_vad.onnx`; `research/benchmark/models/`, `datasets/`, `tools/`,
  `logs/`, `.venv/`, `.venv-*/`, `results/configs/model_checksums.txt`.
- **Staged NeMo runtime:** `src-tauri/resources/nemo-speech/*` ignored except tracked placeholder
  `README.md` (`bin/`, `share/`, `runtime-info.json` ignored). Staged locally by
  `scripts/stage-nemo-runtime.ps1` at release time from the verified official archive.
- **Logs/crash/temp:** `*.log`, `*.dmp`, `*.mdmp`, `*.stackdump`, `*.obj`, `*.pdb`, `*.ilk`, `*.exp`,
  `*.tmp`, `*.temp`, `*.bak`, `*.orig`, `*.rej`, `~$*`.
- **IDE/OS/Python caches:** `.vscode/*` (keeps `extensions.json`), `.idea/`, `*.iml`, `.DS_Store`,
  `Thumbs.db`, `Desktop.ini`, `.cache/`, `__pycache__/`, `*.py[cod]`, `.pytest_cache/`,
  `.mypy_cache/`, `.ruff_cache/`, `.eslintcache`.
- **Validation evidence:** retained reusable procedures (READMEs) and tiny launch fixtures; ignored
  local screenshots/logs/JSON/CSV/raw audio/perf snapshots under `validation/**` (machine-specific
  local evidence). Curated public screenshots copied into tracked `docs/images/`.

### ONNX and native-binary decision

- `src-tauri/resources/vad/silero_vad.onnx` (2.2 MB, MIT) — required runtime asset; explicitly
  un-ignored and tracked.
- `src-tauri/resources/onnxruntime/onnxruntime.dll` (17.8 MB, MIT, v1.28.2) — required runtime
  asset; tracked with license text.
- `research/benchmark/models/**/*.onnx` and other research model files — downloadable/temporary
  benchmark artifacts; ignored.
- NeMo-Speech.cpp runtime DLLs — required at runtime and bundled in the release installer, but large
  third-party binaries (~630 MB staged) are acquired reproducibly from the verified upstream
  archive during release staging rather than committed to Git. A release-time download failure is a
  build failure (no silent omission).

## 4. Documentation and repository organization

- Rewrote root `README.md` with logo, tagline, product introduction, key features, curated
  screenshots, supported platform (Windows 11 x64 only), system requirements, installation,
  first-run setup, model download, usage, audio capture explanation, language support, architecture,
  privacy, dependencies/licenses, known limitations, development setup, building from source,
  roadmap, contributing, license status, and documentation index.
- Created public guides: `docs/README.md`, `docs/INSTALLATION_GUIDE.md`, `docs/USER_GUIDE.md`,
  `docs/ARCHITECTURE.md`, `docs/DEPENDENCY_MANIFEST.md`, `docs/PRIVACY_AND_DATA_POLICY.md`,
  `docs/GITHUB_SETUP.md`, `docs/RELEASE_GUIDE.md`, `docs/CI_CD_ARCHITECTURE.md`, this report.
- Preserved all existing development history: moved phase plans/reports/review package and focused
  refinement reports into `docs/development/` (with a `docs/development/README.md` index) and fixed
  internal relative links. Research materials/benchmark results remained under `research/`; no
  reports were deleted.
- Added curated real application screenshots in `docs/images/` (Dashboard, diagnostics, Live
  Transcript selector, Quick Panel, floating subtitles) from existing validation captures; no
  fabricated screenshots.
- Removed machine-specific absolute paths from tracked docs/fixtures and benchmark result metadata
  (`<repo-root>` placeholders / relative paths), and sanitized tracked benchmark JSON path strings
  while preserving all measured results/transcripts.
- **License:** no existing Voxen application license file was found. No arbitrary `LICENSE` was
  created. README/docs explain options (MIT, Apache-2.0, GPL-3.0, proprietary) and state the
  decision is left to the repository owner. Third-party model/library licenses are documented
  independently in `THIRD_PARTY_NOTICES.md` (updated for current bundled runtime) and
  `docs/DEPENDENCY_MANIFEST.md`.

## 5. Dependency audit summary

| Dependency | Version / size | Required at runtime | Bundled in installer | Git | License / redistribution | Acquisition |
|---|---|---|---|---|---|---|
| NeMo-Speech.cpp Windows x64 CUDA runtime | v0.3.1, 20 DLLs, ~630.1 MB staged | Yes (ASR) | **Yes** (`resources/nemo-speech/`) | No | Apache-2.0 + upstream third-party notices; CUDA/cuBLAS under NVIDIA CUDA EULA; MSVC runtime DLLs as packaged upstream | Official GitHub release archive 508,634,333 bytes, SHA-256 `bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279`; verified by `scripts/stage-nemo-runtime.ps1` |
| CUDA/cuBLAS DLLs (`ggml-cuda.dll`, `cublas64_13.dll`, `cublasLt64_13.dll`) | CUDA 13-compatible from NeMo archive | Yes for CUDA | **Yes** | No | NVIDIA CUDA Toolkit EULA Attachment A redistributables; EULA bundled | Same verified archive |
| Silero VAD v5 ONNX | 2,204,103 bytes, SHA-256 `f6f4407b...8e09b31` | Yes | **Yes** (`resources/vad/`) | **Yes** | MIT | Bundled upstream model + license |
| ONNX Runtime | 1.28.2, 17,799,168 bytes, SHA-256 `7f66f939...7d8a25` | Yes | **Yes** (`resources/onnxruntime/`) | **Yes** | MIT | Bundled official Windows x64 DLL + license |
| Nemotron Speech Streaming EN 0.6B Q8_0 | 699,872,960 bytes, SHA-256 `d9a01898...03812d` | Yes (model) | No | No | NVIDIA Open Model License | User-initiated Model Manager download, size+SHA verified |
| Parakeet TDT 0.6B v3 Q8_0 | 713,975,456 bytes, SHA-256 `e3880d0a...f4d32e` | Optional; inference unsupported | No | No | CC-BY-4.0 | Registered/downloadable only |
| WebView2 / NVIDIA driver / Windows APIs | OS/user-provided | Yes | No | No | OS/vendor terms | Windows 11 / user driver |

Full details (including Rust/npm direct dependency versions, NeMo license tree, staged file paths,
and unresolved compliance notes) are in `docs/DEPENDENCY_MANIFEST.md`.

## 6. Installer configuration and local build results

- `src-tauri/tauri.conf.json` bundling:
  - target `nsis`, `installMode: currentUser`
  - resources: `vad/silero_vad.onnx` + license, `onnxruntime/onnxruntime.dll` + license,
    `resources/nemo-speech/` → `nemo-speech/`.
- Added `scripts/stage-nemo-runtime.ps1` to verify and stage the official NeMo runtime (20 required
  DLLs + full upstream `share/licenses/nemo-speech/` tree including CUDA EULA + doc README +
  `runtime-info.json`).
- Added `scripts/verify-release.ps1` to fail on missing runtime/license/model-weight violations,
  x64/version mismatch, missing/misnamed installer, missing NSIS payload entries, or checksum
  failure, and to produce `release-assets/<installer>` + `release-assets/SHA256SUMS.txt`.
- **Local NSIS build performed successfully** with staged runtime:
  - `src-tauri/target/release/voxen.exe`: 16,898,048 bytes; FileVersion/ProductVersion `0.1.0`;
    PE machine `0x8664` (x64).
  - `src-tauri/target/release/bundle/nsis/Voxen_0.1.0_x64-setup.exe`: 492,786,814 bytes
    (469.96 MiB); FileVersion/ProductVersion `0.1.0`; NSIS stub PE machine `0x014C` (32-bit NSIS
    installer stub); generated `installer.nsi` confirmed to include `nemo-speech\bin\*` runtime
    DLLs, NeMo licenses/CUDA EULA, Silero VAD, ONNX Runtime and `voxen.exe`; no `.gguf` references.
  - `release-assets/SHA256SUMS.txt`:
    `1f326a5a781927e64310bba8003ffb783cd876441c8fc9350763f4b46455ca8f  Voxen_0.1.0_x64-setup.exe`
    (verified with `sha256sum` and re-hash check).
- `scripts/verify-release.ps1 -Tag v0.1.0` → `Release verification passed`.
- `scripts/stage-nemo-runtime.ps1` verified local archive SHA-256
  `bb10ec6d...84279` and staged 20 DLLs / 630.1 MB; negative test with a fake archive failed with
  checksum mismatch exit 1.
- Negative validation: malformed tag (`badtag`) exit 1; mismatched version (`v0.2.0`) exit 1.
- **Not performed:** clean Windows VM installation validation.

## 7. Version synchronization strategy

- Added `scripts/version-sync.mjs` + `scripts/version-sync.test.mjs`:
  - `check [tag]`: strict tag parser (stable `vX.Y.Z`, prerelease `vX.Y.Z-(alpha|beta|rc).N`),
    rejects malformed tags, verifies `package.json`, `src-tauri/tauri.conf.json`,
    `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock` (`voxen` package) all match.
  - `set <version>`: updates all four manifests from one input; tested on a temp fixture.
  - `print`: prints current versions.
- `package.json` scripts: `test:scripts`, `version:check`, `version:set`.
- Frontend fallback version now imports `package.json` instead of hardcoded `"0.1.0"` in
  `src/app/AppShell.tsx`; runtime `get_app_info` uses `env!("CARGO_PKG_VERSION")` from
  `src-tauri/Cargo.toml`; Tauri installer metadata/name derives from `tauri.conf.json`.
- Workflow uses tag as expected release version and fails if manifests mismatch; exact tag commit is
  verified against `HEAD` before build.

## 8. CI workflow design

`.github/workflows/ci-windows.yml`:
- Triggers: push/PR to `master`, `workflow_dispatch`; `permissions: contents: read`; concurrency
  cancellation per ref.
- `windows-latest`, Node 24 + npm cache, Rust stable x86_64-pc-windows-msvc + rustfmt/clippy,
  Swatinem/rust-cache.
- `npm ci`, release script tests, version manifest check, typecheck, Vite build, cargo fmt check,
  clippy `-D warnings`, cargo tests, `scripts/check.ps1`, `npm run tauri build -- --no-bundle`.
- Uploads temporary `voxen.exe` artifact retention **7 days**.
- Does not publish releases. Records that hardware-dependent CUDA/ASR/WASAPI tests are `#[ignore]`d
  and not run on hosted runners (13 ignored reported, not claimed passed).
- Actions pinned to commit SHAs (checkout v7.0.1, setup-node v7.2.0, upload-artifact v7.0.2,
  rust-toolchain v1, rust-cache v2.9.3).

## 9. Release workflow design

`.github/workflows/release.yml`:
- Trigger: push tags `v*`; `permissions: contents: write`; concurrency per tag.
- Checks out exact tag ref, verifies `HEAD == tag^{commit}`, validates tag/version manifests with
  `scripts/version-sync.mjs check`, fails early if a release already exists for tag.
- Setup Node/Rust caches, `npm ci`, release script tests, quality checks (`typecheck`, build, fmt,
  clippy, cargo test, `scripts/check.ps1`).
- Stages NeMo runtime (`scripts/stage-nemo-runtime.ps1`), builds NSIS
  (`npm run tauri build -- --bundles nsis`), runs `scripts/verify-release.ps1 -Tag <tag>`.
- Creates **draft** GitHub Release using GitHub CLI + `GITHUB_TOKEN` (`--verify-tag`,
  `--generate-notes`, `--prerelease` for prerelease tags), uploads installer + `SHA256SUMS.txt`,
  verifies uploaded asset names and draft state, then publishes (`--draft=false`).
- On failure, writes a clear failure summary and attempts to delete only an unpublished draft;
  published releases are never overwritten. Duplicate release check fails clearly.
- Uses minimum `contents: write` permission, no PAT, no signing keys/certs/secrets, no updater.
- Workflow YAML syntax validated locally with PyYAML; `scripts/check.ps1` passed; local NSIS build,
  staging, verification, and checksums succeeded. **GitHub-hosted execution is pending** first push
  and has not been claimed as passed.

## 10. Local validation summary

| Check | Result |
|---|---|
| `npm run test:scripts` | **6 passed, 0 failed** (tag parsing valid/invalid, manifest sync, `setVersion` fixture) |
| `npm run version:check` | Pass (all 4 manifests = 0.1.0) |
| `npm run typecheck` | Pass |
| `npm run build` | Pass |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass |
| `cargo test --manifest-path src-tauri/Cargo.toml` | **153 passed, 0 failed, 13 ignored** (hardware-dependent ignored tests not run) |
| `scripts/check.ps1` | `All Voxen quality checks passed.` |
| `scripts/stage-nemo-runtime.ps1` | Verified archive hash; staged 20 DLLs + licenses (630.1 MB) |
| `npm run tauri build -- --bundles nsis` | Built `Voxen_0.1.0_x64-setup.exe` (492,786,814 bytes) |
| `scripts/verify-release.ps1 -Tag v0.1.0` | Passed; SHA-256 `1f326a5a...55ca8f`; `SHA256SUMS.txt` verified |
| Workflow YAML syntax | Valid for both workflow files |
| `.gitignore` validations | Required resources/source/docs trackable; build/models/logs/secrets excluded |
| Git push | **Not performed** (no remote configured/pushed) |
| GitHub Actions run | **Pending** first user upload/tag run |

## 11. Unresolved blockers / open items

1. **Voxen application license not selected** — no `LICENSE` file exists; owner must choose
   (MIT/Apache-2.0/GPL/proprietary) before public open-source distribution. Not a CI blocker, but a
   repository/legal decision blocker.
2. **Clean Windows VM installer validation pending** — local NSIS build/verification passed, but a
   fresh-VM install/run (with/without NVIDIA GPU) has not been executed; treat as release-readiness
   blocker before claiming broad clean-machine portability.
3. **CUDA/VC++ runtime redistribution legal review** — upstream archive ships CUDA EULA +
   third-party notices and the installer bundles those files unmodified; final legal/compliance
   review for public binary distribution is recommended. If bundling CUDA runtime is not accepted,
   the fallback (manual runtime install) would make the installer functionally incomplete for ASR
   and is a release blocker.
4. **GitHub Actions not yet observed on GitHub** — pending first push/tag run; workflow design has
   only local syntax/script/build validation.
5. **Code signing / clean-machine SmartScreen** — unsigned installer may trigger SmartScreen;
   code signing is future work. No automatic updater/signing is configured.
6. **Hardware-dependent tests** — CUDA/ASR/WASAPI integration tests remain ignored on hosted CI and
   require manual/self-hosted NVIDIA validation.

## 12. Exact commands for the user next

The repository is local-only with no remote. Create an empty GitHub repository manually (no
README/license/.gitignore), then from the repository root in PowerShell/Git Bash:

```bash
# 1. Configure the real remote URL you created (replace USERNAME)
git remote add origin https://github.com/USERNAME/Voxen.git
git remote -v

# 2. Verify local state / commit
git status
git log --oneline -1

# 3. Initial upload (only after reviewing; no automation has pushed)
git push -u origin master

# 4. Trigger the first automated Windows release build
git tag v0.1.0
git push origin v0.1.0
```

Then open GitHub → **Actions** → **Windows Release** to inspect the tag-triggered run and GitHub →
**Releases** to verify `Voxen_0.1.0_x64-setup.exe` and `SHA256SUMS.txt`.

If `origin` already exists, inspect it with `git remote -v` before changing it; never force-push.
For later releases use `npm run version:set -- 0.2.0`, commit/push `master`, then `git tag v0.2.0`
and `git push origin v0.2.0` (see `docs/GITHUB_SETUP.md` and `docs/RELEASE_GUIDE.md`).

---

## 13. Follow-up fix — GitHub Release existence detection for `v0.1.0` retry

### Root cause

The first `v0.1.0` GitHub Actions release run failed at the step
`Fail clearly if a release already exists for this tag`, before `npm ci` or Windows compilation,
even though manual inspection confirmed the repository had no published GitHub Release and no draft
release for `v0.1.0`.

The original step used:

```powershell
$ErrorActionPreference = "Stop"
$tag = "${{ github.ref_name }}"
gh release view $tag --repo $env:GH_REPO --json tagName,isDraft *> $null
if ($LASTEXITCODE -eq 0) {
    throw "A GitHub Release already exists for tag $tag. ..."
}
```

Problems with this approach:

- `gh release view` returns a nonzero exit code when the release does not exist, but also returns
  nonzero for authentication/permission/API/network failures; the workflow treated every nonzero
  result as "no release" and only handled exit code 0.
- All command output was discarded (`*> $null`), so an actual GitHub CLI/API error could not be
  diagnosed.
- `$ErrorActionPreference = "Stop"` combined with PowerShell native-command stderr/exit handling
  can terminate the script before the intended `$LASTEXITCODE` branch is applied; the failure was
  therefore surfaced as a terminating step error rather than a clean absent-release continuation.
- The probe queried a single release view by tag rather than listing the repository's Releases and
  matching the exact tag, making the absent-vs-error distinction unreliable.

### Exact changes

1. **`.github/workflows/release.yml`** — only the existing-release step was changed:
   - The step now invokes `scripts/check-release-exists.ps1` with `GH_REPO` and `GH_TAG` from the
     workflow event and `GH_TOKEN: ${{ github.token }}`:
     `pwsh -NoProfile -File scripts/check-release-exists.ps1 -Repository "$env:GH_REPO" -Tag "$env:GH_TAG"`.
   - Tag validation, exact tagged commit checkout, version checks, NSIS build/runtime staging,
     installer verification, SHA-256 generation, draft create/upload/publish sequence, and failure
     cleanup were **not modified**.
2. **`scripts/check-release-exists.ps1`** (new) — reliable release existence probe:
   - Runs exactly `gh release list --repo <repository> --limit 1000 --json tagName,isDraft`
     (GitHub Releases API only; never queries Git tags).
   - Runs as an isolated child process (`System.Diagnostics.Process`), capturing stdout, stderr,
     and exit code separately. This avoids PowerShell 5.1/7 native-command error/exit-code
     inconsistencies; the exit code is inspected explicitly before parsing.
   - If the command fails (nonzero exit, launch failure), prints the actual stdout/stderr and exits
     nonzero with a clear API-failure message; never misclassifies an API error as an absent release.
   - Parses JSON with `ConvertFrom-Json`; reports malformed/empty output as an error rather than
     absence.
   - Matches exact `tagName` using ordinal case-sensitive comparison
     (`[string]::Equals(..., [System.StringComparison]::Ordinal)`).
   - Missing release exits `0` and logs the count checked so the build continues.
   - Matching draft or published release with the exact tag fails clearly with the release state
     (`draft`/`published`) and refuses to overwrite/upload duplicate assets.
3. **`scripts/check-release-exists.test.mjs`** (new automated tests, picked up by existing
   `npm run test:scripts` via `node --test scripts/*.test.mjs`) — mocks `gh` locally; no real
   GitHub API calls:
   - Case A: empty release list → success for `v0.1.0`, build continues.
   - Case B: matching draft release (`isDraft: true`) → fails clearly with draft duplicate error.
   - Case C: matching published release (`isDraft: false`) → fails clearly; never overwritten.
   - Case D: other tags / case-mismatched tag / different repository scope (`--repo` verified) do
     not conflict.
   - Case E: API/auth failure (exit 1 + stderr) → stops, reports actual API error output, not
     misclassified as absent/duplicate.
   - Additional safety tests: stdout+stderr both preserved on failure; malformed JSON fails with
     output; empty output with exit 0 fails and is not treated as absent.
4. **`docs/GITHUB_RELEASE_SETUP_REPORT.md`** — this follow-up section added.

### Test results

| Check | Result |
|---|---|
| `npm run test:scripts` | **14 passed, 0 failed** (8 release-existence tests + 6 existing version-sync tests) |
| `npm run typecheck` | Pass |
| `npm run build` | Pass |
| `cargo fmt --all -- --check` (in `src-tauri/`) | Pass |
| `cargo clippy --all-targets -- -D warnings` (in `src-tauri/`) | Pass (0 warnings) |
| `cargo test` (in `src-tauri/`) | **153 passed, 0 failed, 13 ignored** (hardware-dependent tests not run) |
| `release.yml` / `ci-windows.yml` YAML parse | Valid |
| Real GitHub Actions rerun | **Pending** — requires the user to push the local fix commit and trigger the tag workflow; not yet observed on GitHub |

### Remaining limitations

- The real `v0.1.0` release workflow has not been re-run on GitHub yet; verification is local/mocked
  until the user retries it.
- `--limit 1000` matches the requested query; if the repository ever has more than 1000 newer
  releases and an older tag falls outside that window, a future iteration may need pagination.
- Existing release-safety limits remain: unsigned installer / SmartScreen notice, clean-Windows-VM
  validation pending, project LICENSE selection pending, CUDA/VC++ redistribution legal review
  recommended, hardware-dependent tests ignored on hosted CI.

### Exact retry procedure for the user (`v0.1.0`)

The existing `v0.1.0` tag currently points to `4ef78f1` (the initial commit containing the old
workflow). GitHub Actions runs the workflow file from the tagged commit, so pushing only `master`
will not rerun `v0.1.0` with the fixed workflow. No push, tag deletion, tag recreation, or release
creation was performed by this task.

After inspecting the local fix commit on `master` (message: `Fix GitHub release existence check`),
run from the repository root:

```bash
# 1. Verify local state and inspect the fix commit hash
git status
git log --oneline -3
git rev-parse HEAD

# 2. Upload the fix commit to master
git push origin master

# 3. Move the existing v0.1.0 tag to the fix commit (no release exists yet;
#    this only updates the workflow/commit used for the retry)
git tag -f v0.1.0 <FIX_COMMIT_SHA>
git push --force origin refs/tags/v0.1.0

# 4. Confirm the new run with the same tag
gh run list --workflow release.yml --limit 3
```

If you prefer not to move the existing tag, an alternative is to publish a new patch version
(`npm run version:set -- 0.1.1`, commit, push `master`, `git tag v0.1.1`,
`git push origin v0.1.1`). Do not overwrite a published GitHub Release; none existed for `v0.1.0`
at the time of the failed run.

---

## 14. Follow-up fix — PowerShell `$IsWindows` variable collision in release detection

### Root cause

The second `v0.1.0` GitHub Actions run failed again at
`Fail clearly if a release already exists for this tag` with:

```text
check-release-exists.ps1: Cannot overwrite variable IsWindows because it is read-only or constant.
```

`scripts/check-release-exists.ps1` declared a local helper variable:

```powershell
$isWindows = ($env:OS -eq "Windows_NT") -or ([System.IO.Path]::DirectorySeparatorChar -eq '\')
```

PowerShell variable names are case-insensitive, and PowerShell 6+ (including `pwsh` on GitHub's
`windows-latest` runner) provides a built-in read-only automatic variable `$IsWindows`. Assigning
`$isWindows` therefore attempted to overwrite the protected automatic variable and terminated the
script before the `gh release list` command ran.

The earlier test suite executed locally with Windows PowerShell 5.1 (`5.1.26100.10248`), where
`$IsWindows` is not defined as an automatic variable, so the collision was not exercised locally.
The GitHub-hosted runner uses PowerShell 7 (`pwsh`), where `$IsWindows` exists and is read-only.

### Exact changes

1. **`scripts/check-release-exists.ps1`** — renamed the conflicting variable and made other local
   variable names descriptive/application-specific after reviewing all assignments:
   - `$isWindows` → **`$isWindowsReleaseEnvironment`** (fixes the read-only collision)
   - `$isBatchShim` → `$isWindowsBatchShim`
   - `$psi` → `$processStartInfo`
   - `$process` → `$ghProcess`
   - `$comspec` → `$commandProcessorPath`
   - `$stdoutTask` / `$stderrTask` → `$stdoutReadTask` / `$stderrReadTask`
   - `$parsed` → `$parsedReleaseJson`
   - `$releases` → `$existingReleases`
   - `$state` → `$existingReleaseState`
   - function parameter `$Value` → `$argumentValue`
   - No remaining `$IsWindows`/`$isWindows` reference exists in the script. `$ErrorActionPreference`
     is intentionally assigned (mutable preference variable, not read-only).
   - Release detection behavior is unchanged: missing release exits `0`; matching draft or published
     release fails clearly with state; API/auth failure reports actual stdout/stderr; exact
     case-sensitive `tagName` matching; repository-scoped `gh release list --limit 1000 --json
     tagName,isDraft`.
2. **`scripts/check-release-exists.test.mjs`** — extended regression tests:
   - PowerShell selection now prefers `pwsh.exe`/`pwsh` (actual GitHub runner/PS7 runtime) and falls
     back to `powershell.exe` (Windows PowerShell 5.1) locally; actual script is executed directly.
   - Added AST regression test that parses the actual `scripts/check-release-exists.ps1`, verifies
     zero parse errors, enumerates every assignment target variable, asserts none collides with
     read-only automatic PowerShell variables (`IsWindows`, `IsLinux`, `IsMacOS`, `PSVersionTable`,
     `Host`, `PID`, etc. case-insensitively), verifies no `$isWindows` text reference remains, and
     confirms the renamed `$isWindowsReleaseEnvironment` variable exists.
   - Added direct-execution test under the detected PowerShell with mocked `gh` output.
   - Existing mocked cases A–E, stdout/stderr preservation, malformed JSON, and empty output tests
     remain and all execute the actual script file (not a copied implementation).
3. **`docs/GITHUB_RELEASE_SETUP_REPORT.md`** — this follow-up section added.

### Test results

| Check | Result |
|---|---|
| `scripts/check-release-exists.ps1` direct command with mock `gh` (`[]`) on PATH | Exit `0`; output: `No existing GitHub Release found for tag 'v0.1.0' in repository 'owner/Voxen' (checked 0 release(s)). Continuing.`; mock args recorded `release list --repo owner/Voxen --limit 1000 --json tagName,isDraft` |
| `npm run test:scripts` | **16 passed, 0 failed** (10 release-check tests including AST variable-collision regression + 6 version-sync tests) |
| `scripts/check.ps1` | `All Voxen quality checks passed.` (includes `npm run test:scripts`, `npm run version:check`, typecheck, build, cargo fmt, clippy, cargo test) |
| `cargo test` | **153 passed, 0 failed, 13 ignored** |
| PowerShell used for local tests | Windows PowerShell **5.1.26100.10248** (test harness automatically prefers `pwsh` when available; run on GitHub runner uses PowerShell 7) |
| AST parse/assignment audit | `PARSE_ERRORS=0`; assigned variables: `commandInfo, commandProcessorPath, details, detailText, ErrorActionPreference, existingReleases, existingReleaseState, exitCode, ghArgs, ghProcess, isWindowsBatchShim, isWindowsReleaseEnvironment, launchError, matchingRelease, parsedReleaseJson, parseError, processStartInfo, quotedArgs, releaseTag, resolvedCommand, stderrReadTask, stderrText, stderrTrimmed, stdoutReadTask, stdoutText, stdoutTrimmed` — no read-only/automatic collision |
| Workflow YAML parse | Both `release.yml` and `ci-windows.yml` valid |
| Real GitHub Actions rerun (PowerShell 7) | **Pending** — requires user to push this fix commit and update/retry `v0.1.0` |

### Remaining limitations

- `pwsh` is not installed on the local validation machine, so local runtime execution was under
  Windows PowerShell 5.1; the AST collision check covers `$IsWindows` and other read-only automatic
  variables, and the test harness will execute under `pwsh` on GitHub's `windows-latest` runner.
- The actual GitHub Actions release run has not yet been observed after this fix; verification is
  local/mocked until the user retries.
- Prior release-pipeline limitations remain unchanged: unsigned installer/SmartScreen, clean-VM
  validation pending, project LICENSE selection pending, CUDA/VC++ redistribution legal review
  recommended, hardware-dependent tests ignored on hosted CI, and `--limit 1000` release list window.

### Commands required to retry the `v0.1.0` release

Current local history before this fix:

- `4ef78f1` — Initial commit
- `ed227d0` — Previous release existence check fix
- New fix commit on `master` (message: `Rename IsWindows variable in release check`; use
  `git rev-parse HEAD` / `<NEW_FIX_COMMIT_SHA>` below)

The local `v0.1.0` tag currently points to `ed227d0`; no push, tag deletion, tag recreation, or
release creation was performed by this task. Because GitHub Actions runs the workflow file from the
tagged commit, update the tag to the new fix commit after pushing `master`:

```bash
# 1. Verify local state and get the new fix commit hash
git status
git log --oneline -4
git rev-parse HEAD

# 2. Push the new fix commit to master
git push origin master

# 3. Move v0.1.0 to the new fix commit (no GitHub Release exists yet)
git tag -f v0.1.0 <NEW_FIX_COMMIT_SHA>
git push --force origin refs/tags/v0.1.0

# 4. Inspect the new Windows Release workflow run
gh run list --workflow release.yml --limit 3
```

If the tag update does not create a new Actions run, delete and re-push the tag from the user side:

```bash
git push origin :refs/tags/v0.1.0
git push origin refs/tags/v0.1.0
```

Alternative: keep `v0.1.0` immutable and release a new patch version:
`npm run version:set -- 0.1.1`, commit, `git push origin master`, then `git tag v0.1.1` and
`git push origin v0.1.1`.

---

## 15. Follow-up fix — PowerShell 7 test-output formatting failure after the `$IsWindows` rename

### Root cause

After the `$isWindows` → `$isWindowsReleaseEnvironment` rename, the `v0.1.0` Windows Release and
`master` Windows CI runs both progressed past the release-existence step and failed at the
**`Release script tests`** step on GitHub's PowerShell 7 (`pwsh`) runner.

The release-detection script itself was executing correctly under PowerShell 7, but two Node
assertions in `scripts/check-release-exists.test.mjs` failed:

- PowerShell 7 renders `throw` errors with ANSI color escape sequences and wraps long error lines
  with line breaks / `|` continuation markers in captured stderr.
- The tests asserted the raw combined output contained the contiguous literal
  `/Refusing to overwrite/`, which appeared as `Refusing to |` followed by `overwrite` in
  PowerShell 7 output (and ANSI codes surrounded the text).
- Windows PowerShell 5.1 locally used a different error rendering, so the same tests passed under
  PS 5.1 while failing under PS 7.

### Exact changes

1. **`scripts/check-release-exists.ps1`**
   - Added `Fail-ReleaseCheck` helper that writes the message as plain text to stderr via
     `[Console]::Error.WriteLine($Message)` and exits with code `1`.
   - Replaced all `throw` statements with `Fail-ReleaseCheck` so error output is deterministic,
     plain (no ANSI/line-wrapping/stack formatting differences), and still fails the step.
   - Detection behavior is preserved: missing release exits `0`; draft/published duplicates exit `1`
     with state; API failures exit `1` with actual stdout/stderr; malformed/empty JSON exits `1`;
     case-sensitive exact tag matching and repository-scoped `gh release list --limit 1000 --json
     tagName,isDraft` unchanged.
2. **`scripts/check-release-exists.test.mjs`**
   - Added `normalizeOutput` that strips ANSI escape sequences and collapses whitespace for
     assertions while keeping `rawOutput` for diagnostics.
   - Tests execute the actual script under the detected PowerShell runtime (prefers `pwsh`, falls
     back to Windows PowerShell) with mocked `gh`; no real GitHub API calls.
   - All existing regression cases (A–E, stdout/stderr preservation, malformed/empty JSON, AST
     variable-collision check, direct execution) remain.
3. **`.github/workflows/release.yml`**
   - Made runtime staging and release verification invocation explicit and shell-independent:
     - `pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1`
     - `pwsh -NoProfile -File scripts/verify-release.ps1 -Tag "$env:GITHUB_REF_NAME"`
   - No other release-safety behavior was changed.
4. **`docs/GITHUB_RELEASE_SETUP_REPORT.md`** — this follow-up section added.

### Test results

| Check | Result |
|---|---|
| `npm run test:scripts` under Windows PowerShell **5.1.26100.10248** | **16 passed, 0 failed** |
| `VOXEN_POWERSHELL=<portable pwsh> npm run test:scripts` under PowerShell **7.7.1** | **16 passed, 0 failed** |
| Direct `scripts/check-release-exists.ps1` under PowerShell 7.7.1 with mocked `gh` on `PATH` | Exit `0`; output `No existing GitHub Release found for tag 'v0.1.0' in repository 'owner/Voxen' (checked 0 release(s)). Continuing.`; mock args `release list --repo owner/Voxen --limit 1000 --json tagName,isDraft` |
| `scripts/stage-nemo-runtime.ps1` under PowerShell 7.7.1 | Pass; archive hash verified; 20 DLLs staged |
| `scripts/verify-release.ps1 -Tag v0.1.0` under PowerShell 7.7.1 | Pass; installer/runtime/checksum verification passed |
| `scripts/check.ps1` | `All Voxen quality checks passed.` (`cargo test`: **153 passed, 0 failed, 13 ignored**) |
| Workflow YAML parse | Both workflows valid |
| AST collision audit across all `scripts/*.ps1` | 0 parse errors; 0 read-only automatic variable collisions |
| Real GitHub Actions rerun | **Pending** until user pushes this fix commit and updates/retries `v0.1.0` |

### Remaining limitations

- Portable PowerShell 7.7.1 was used for local reproduction; GitHub's hosted runner PowerShell
  version may differ slightly in error rendering (the script now emits plain messages and tests
  normalize output, so this is mitigated).
- The actual GitHub-hosted workflow has not yet been observed after this fix.
- Prior limitations remain: unsigned installer/SmartScreen, clean-Windows-VM validation pending,
  project LICENSE selection pending, CUDA/VC++ redistribution legal review recommended,
  hardware-dependent tests ignored on hosted CI, and release-list `--limit 1000` window.

### Commands required to retry the `v0.1.0` release

After this fix, the local `master` history is:

- `4ef78f1` — Initial commit
- `ed227d0` — Release existence check fix
- `30e6765` — PowerShell `$IsWindows` variable rename
- New fix commit on `master` (message: `Fix release check output on PowerShell 7`; use
  `git rev-parse HEAD` / `<NEW_FIX_COMMIT_SHA>` below)

No push, tag deletion/recreation, or release publication was performed by this task. Push `master`
and point `v0.1.0` at the new fix commit so GitHub Actions runs the updated workflow and tests:

```bash
# 1. Verify local state and get the new fix commit hash
git status
git log --oneline -5
git rev-parse HEAD

# 2. Push the fix commit to master
git push origin master

# 3. Move v0.1.0 to the new fix commit (no GitHub Release exists yet)
git tag -f v0.1.0 <NEW_FIX_COMMIT_SHA>
git push --force origin refs/tags/v0.1.0

# 4. Watch the workflow run
gh run list --workflow release.yml --limit 3
```

If the forced tag update does not produce a fresh Actions run, delete and re-push the tag from the
user side:

```bash
git push origin :refs/tags/v0.1.0
git push origin refs/tags/v0.1.0
```

Alternatively, keep `v0.1.0` immutable and publish a new patch version:
`npm run version:set -- 0.1.1`, commit, `git push origin master`, then `git tag v0.1.1` and
`git push origin v0.1.1`.
