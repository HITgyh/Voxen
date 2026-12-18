# Release Guide

Voxen releases are produced by a tag-triggered GitHub Actions workflow that runs on
`windows-latest`. Pushing a valid version tag builds the exact tagged commit, runs quality checks,
stages the verified NeMo-Speech.cpp runtime, builds both NSIS installers, verifies required files and
checksums, and publishes a GitHub Release with both installers and `SHA256SUMS.txt`.

## 1. Version convention

Accepted tags:

- Stable: `v0.1.0`, `v0.2.0`, `v1.0.0`, `v1.0.1`
- Prerelease: `v0.1.0-alpha.1`, `v0.1.0-beta.1`, `v0.1.0-rc.1`

Rejected: tags without `v`, incomplete versions, leading-zero numbers, unsupported channels,
missing/invalid prerelease numbers, build metadata, or any other malformed form. Validation is
implemented by `scripts/version-sync.mjs` and tested by `scripts/version-sync.test.mjs` via
`npm run test:scripts`.

### Version synchronization strategy

The single source of truth for a release is the pushed Git tag, with `package.json` as the
developer-edited version source. `scripts/version-sync.mjs` keeps these files synchronized and the
release workflow refuses to build if any mismatch exists:

- `package.json` (`version`) — also used as frontend fallback version (`src/app/AppShell.tsx`)
- `package-lock.json` (`version` and `packages[""].version`)
- `src-tauri/tauri.conf.json` (`version`) — Tauri bundle/installer version and filename
- `src-tauri/Cargo.toml` (`[package] version`) — Rust crate/app version (`env!("CARGO_PKG_VERSION")`
  exposed by `get_app_info`, Windows executable metadata)
- `src-tauri/Cargo.lock` (`voxen` package version)

Commands:

```bash
# Set all manifests to a new version (with or without leading v)
npm run version:set -- 0.2.0
npm run version:set -- 0.2.0-beta.1

# Check all manifests match each other
npm run version:check

# Validate a release tag and all manifests match it
node scripts/version-sync.mjs check v0.2.0
```

Do not edit the four version locations independently; use the script.

## 2. Prerequisites for a release

- `master` contains the intended release commit and CI is green.
- Working tree is clean.
- Version manifests match the intended tag (`npm run version:check`).
- Repository owner has configured `origin` and pushed `master`.
- No GitHub Release already exists for the intended tag.
- The repository is on GitHub with Actions enabled.

## 3. Local pre-release validation (recommended)

```powershell
# 1. Checks
powershell -ExecutionPolicy Bypass -File scripts/check.ps1

# 2. Stage the official verified NeMo-Speech.cpp runtime into src-tauri/resources/nemo-speech
pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1

# 3. Build the native translation bridge with MSVC x64.
pwsh -NoProfile -File scripts/stage-translation-runtime.ps1

# 4. Build and verify locally without publishing. Use a fresh output directory.
$tag = "v" + (Get-Content package.json -Raw | ConvertFrom-Json).version
pwsh -NoProfile -File scripts/windows-installer/build.ps1 -Tag $tag -OutputDir "src-tauri/target/local-$tag"
```

The local command above stages three files under the specified output directory. The tag workflow uses `release-assets/` by default.

- `Voxen_<version>_x64-setup.exe`
- `Voxen-Lite_<version>_x64-setup.exe`
- `SHA256SUMS.txt` with one lowercase SHA-256 and filename per installer, separated by two spaces.

Standard builds in `src-tauri/target/release`. Lite builds in `src-tauri/target/lite/release` using the same version and a distinct identifier and executable. The staging script changes the space in the Lite installer filename to a hyphen. Use a fresh output directory for each tag. See [Lite](LITE.md) for product differences.

Local staging contents are ignored by Git. You can remove `src-tauri/resources/nemo-speech/{bin,share}`
and `release-assets/` afterwards if desired.

## 4. Creating a release

```bash
# After committing and pushing master:
git tag v0.1.0
git push origin v0.1.0
```

Later releases:

```bash
npm run version:set -- 0.2.0
git add package.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/tauri.conf.json
git commit -m "Release v0.2.0"
git push origin master
git tag v0.2.0
git push origin v0.2.0
```

Pushing the tag triggers `.github/workflows/release.yml`.

## 5. What the release workflow does

1. Checks out the exact pushed tag commit (`ref: github.ref`, `fetch-depth: 0`) and verifies
   `HEAD == git rev-parse <tag>^{commit}`.
2. Validates tag format and all manifest versions with `scripts/version-sync.mjs check <tag>`.
3. Fails clearly if a GitHub Release already exists for the tag.
4. Installs Node.js 24 and stable Rust with `npm ci`.
5. Runs release-script tests, typecheck, frontend build, `cargo fmt --check`, clippy `-D warnings`,
   `cargo test`, and `scripts/check.ps1`.
6. Runs `scripts/stage-nemo-runtime.ps1` to download the official v0.3.1 Windows x64 CUDA archive,
   verify SHA-256 `bb10ec6d...84279`, and copy required DLLs + license/notice/CUDA EULA files into
   `src-tauri/resources/nemo-speech`.
7. Builds both x64 installers via `scripts/windows-installer/build.ps1`. The online OpenMP hook replaces the development DLL for packaging.
8. Runs `scripts/verify-release.ps1 -OnlineOpenMP -Tag <tag>` for Standard, then repeats with `-Lite`:
   - required NeMo/CUDA/VAD/ONNX resources and licenses exist,
   - no `.gguf`/model weights are staged or referenced by the NSIS script,
   - each executable (`voxen.exe` or `voxen-lite.exe`) is x64 PE and its version metadata matches the release,
   - installer exists at the deterministic expected name, is marked x64, and generated NSIS script
     contains the required runtime files/licenses,
   - copies installer to `release-assets/` and writes/verifies `SHA256SUMS.txt`.
9. Installs each edition silently into a separate runner directory, checks installed files and tests the Intel download in verification-only mode. Verify interactive consent, cancellation, offline retry, upgrade, uninstall, WebView2 and MSVC on a clean Windows system separately.
10. Creates a draft using docs/releases/<tag>.md when present or generated notes otherwise. Uploads both installers and checksums and verifies their names and hashes.
11. Checks the remote tag again before publishing. Failed drafts are retained for inspection.
12. Downloads all three public files again and compares their hashes to the local outputs.

## 6. Expected release assets

| Asset | Description |
|---|---|
| `Voxen_<version>_x64-setup.exe` | Windows x64 NSIS per-user installer. Bundles the app executable, Silero VAD ONNX, ONNX Runtime DLL, and staged NeMo-Speech.cpp/CUDA runtime DLLs + licenses. Does **not** include Nemotron/Parakeet model weights. |
| `Voxen-Lite_<version>_x64-setup.exe` | Windows x64 per-user installer for Lite. Same runtime checks and separate model downloads. |
| `SHA256SUMS.txt` | Check the row for the downloaded edition with Get-FileHash, or download both installers and run sha256sum -c SHA256SUMS.txt. |

## 7. Signing and security

- The current pipeline produces **unsigned** installers. Windows SmartScreen may warn about an
  unknown publisher. No certificate or private key is created or committed.
- Do not add certificates/signing keys to the repository or workflow logs. Code signing is future
  release infrastructure work.
- Tauri updater signing is intentionally **not** configured; Voxen has no automatic update checking
  or installation in this release pipeline.
- Workflow uses GitHub's built-in `GITHUB_TOKEN` (`contents: write` only for release creation);
  no personal access token is required.

## 8. Inspecting results

- GitHub → **Actions** → **Windows Release** → latest tag run.
- Check the run summary for CI scope/failure details and each step log.
- GitHub → **Releases** → verify tag, release title, generated notes, prerelease flag, asset names,
  and SHA-256.

## 9. Failure recovery

- **Tag/version validation fails:** run `npm run version:check`/`scripts/version-sync.mjs check <tag>`,
  synchronize versions with `npm run version:set -- <version>`, commit, and ensure the tag points
  to the fixed commit before retrying.
- **Quality checks fail:** fix locally, run `scripts/check.ps1`, push `master` if needed, and
  re-tag only if no release was published.
- **Runtime download/checksum fails:** verify GitHub release availability/network; rerun the
  workflow. The staging script re-verifies the archive digest on every run.
- **Installer missing/architecture/version/verification fails:** fix build/config and rerun; no
  release is published because publication is the final step after all verification.
- **Draft upload fails:** inspect the unpublished draft and logs before retrying.
- **Release already exists:** the workflow fails clearly. For a published release, do not delete or
  overwrite it casually—publish a new patch/pre-release version. For an unpublished draft, delete
  it manually before rerunning.
- **First-run status:** the workflows were validated locally for YAML syntax, version parsing,
  NSIS build, staging, verification, and checksum generation. Actual GitHub-hosted execution is
  **pending** until you create the repository, push, and run the first tag workflow.

## 10. Clean-machine validation limitation

Local NSIS build verification confirms the installer and generated NSIS script include the required
files, licenses, x64 payload, and matching version/checksum. Installation on a fresh clean Windows
11 VM (with and without an NVIDIA GPU) has **not** been completed yet; do not claim clean-machine
portability until that validation is performed.
