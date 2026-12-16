# Phase 7A Plan — English / Simplified Chinese Localization

## Scope

Add `en-US` (default, backwards compatible with legacy `"en"`) and `zh-CN` interface
languages across the main window, floating subtitle window, system tray, notifications,
dialogs, error surfaces, and the upcoming Quick Panel. ASR remains English; interface
language never changes recognition language or transcript text. No SQLite migration is
needed — language is stored in `settings.json`.

## Approach

1. **Backend**
   - Extend `AppSettings.language` validation to accept `en-US` / `zh-CN`, normalize legacy
     `en` → `en-US`, default `en-US`; keep recognition language constant.
   - Add `src-tauri/src/i18n.rs`: locale enum (`EnUs`, `ZhCn`), `tr()` / `tr_args()` message
     tables for native tray labels, tooltips, action notices, and recovery statuses.
   - Localize tray menu items and dynamic labels/tooltips from `AppState` language; refresh
     immediately on language change (`TrayManager::refresh_now`).
   - Emit `app-language` event from `save_settings`/`reset_settings` when language changes and
     add `language` to settings save validation.
   - Keep structured backend error codes unchanged; frontend maps codes to localized text.

2. **Frontend localization module (`src/i18n/`)**
   - `index.ts` initializes `i18next` with `react-i18next`, resources from
     `locales/en-US.json` and `locales/zh-CN.json`, fallback `en-US`, persisted cache for instant
     boot, `setLanguage()` updates `i18next`, `document.documentElement.lang`, and cache.
   - Locale JSON organized by feature: `common`, `navigation`, `dashboard`, `transcription`,
     `audio`, `history`, `transcriptViewer`, `settings`, `overlay`, `models`, `vocabulary`,
     `shortcuts`, `tray`, `quickPanel`, `notifications`, `dialogs`, `errors`, `export`.
   - `errors.ts` maps structured backend error codes (including `device_changed`,
     `target_process_exited`, `application_unavailable`, `model_corrupt`,
     `cuda_initialization_failed`, `asr_failed`, `audio_overflow`, `persistence_error`,
     `reconnect_failed`) to localized messages; unknown errors show localized generic text plus
     technical detail.
   - Components use semantic `t("feature.key")` calls; no scattered inline language conditionals.

3. **Main window, overlay, settings, tray, dialogs**
   - Add Language selector in Settings → General (English / 简体中文) bound to the real setting;
     changes apply immediately through `saveSettings`, persist, and synchronize all windows via
     `app-language` event.
   - Convert AppShell/navigation/topbar/exit dialog/notices, Dashboard, Live Transcript,
     History, Transcript Viewer, all Settings sections, model/vocabulary/startup/shortcuts
     sections, About, overlay toolbar/modes/states/tooltips, and session status labels.
   - Ensure layout adjustments for Chinese text (wrapping, min widths, dialog width, overlay
     line wrapping) using CSS without redesigning the visual language.

4. **Testing / validation**
   - Rust tests: language sanitization/default/legacy JSON, translation table lookup, tray
     localized labels/tooltips.
   - Frontend typecheck/build; real release validation switching English ↔ 简体中文, restart
     persistence, main/overlay sync, tray localized labels, error localization, English
     transcript text unchanged, long-label layout screenshots.
   - Coverage checklist in `docs/development/PHASE_7A_REPORT.md` and `validation/phase7/README.md`.

## Deliverables

- `docs/development/PHASE_7A_PLAN.md`, `docs/development/PHASE_7A_REPORT.md`
- `src/i18n/` module + locale files
- Updated Rust settings/tray/actions/i18n and frontend components
- Validation artifacts under `validation/phase7/`
