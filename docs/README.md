# Voxen Documentation

Voxen is a local-first, real-time English speech recognition desktop application for Windows 11
(x64). **Listen locally. Transcribe instantly.**

## Core guides

| Document | Description |
|---|---|
| [Installation Guide](INSTALLATION_GUIDE.md) | Installer usage, first-run setup, model download, runtime acquisition, and building from source. |
| [User Guide](USER_GUIDE.md) | Live Transcript workflow, application selector rules, floating subtitles, Quick Panel, History, Vocabulary, Settings, shortcuts, and trays. |
| [Architecture](ARCHITECTURE.md) | Tauri/React/Rust architecture, ASR FFI, audio pipeline, capture recovery, SQLite persistence, windows, and release packaging. |
| [Dependency Manifest](DEPENDENCY_MANIFEST.md) | Audited third-party models, native libraries, Rust/npm dependencies, licenses, sources, versions, hashes, and redistribution notes. |
| [Privacy and Data Policy](PRIVACY_AND_DATA_POLICY.md) | Local-only processing, files stored on disk, network operations, and user data controls. |

## Release engineering & GitHub

| Document | Description |
|---|---|
| [GitHub Setup](GITHUB_SETUP.md) | First repository upload, remote configuration, normal development commands, and release tag commands. |
| [Release Guide](RELEASE_GUIDE.md) | Version synchronization, local NSIS build, tag push, release assets, verification, failure recovery, and unsigned-installer notice. |
| [CI/CD Architecture](CI_CD_ARCHITECTURE.md) | Windows CI and tag-triggered release workflows, pinned actions, permissions, caching, artifacts, and hardware-test boundaries. |
| [GitHub Release Setup Report](GITHUB_RELEASE_SETUP_REPORT.md) | Engineering report for repository cleanup, dependency audit, workflows, installer configuration, local build results, blockers, and next commands. |
| [V0.1.1 Bugfix Report](V0.1.1_BUGFIX_REPORT.md) | Root-cause fix for floating subtitle initialization after automatic default audio-source selection, regression tests, installed v0.1.1 validation, and release preparation. |

## Development history

Completed phase plans, reports, review packages, and focused refinement reports are preserved under
[`development/`](development/):

- [Development reports index](development/README.md)
- Phase 1–6 plans/reports, Phase 7A/7B/7C localization/audio-recovery/Quick Panel plans and reports
- Phase 8 UX simplification plan/report and floating-overlay simplification report
- [UI Refinement Report](development/UI_REFINEMENT_REPORT.md) (Dashboard overflow and audio source
  selector)

## Validation procedures

Reproducible validation notes remain under [`validation/`](../validation/README.md). Detailed local
machine screenshots/logs are intentionally excluded from Git; curated public screenshots live in
[`docs/images/`](images/).

## Project license status

Voxen's own application source has **no selected software license** yet and no `LICENSE` file has
been created. The project owner must choose a license before public open-source distribution.
Third-party model and library licenses are documented independently in
[`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) and
[Dependency Manifest](DEPENDENCY_MANIFEST.md).
