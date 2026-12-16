# Phase 7A Report — English / Simplified Chinese Localization

## Outcome

Voxen supports `en-US` (default) and `zh-CN` (简体中文) interface languages using `i18next` +
`react-i18next`, with a centralized module at `src/i18n/` and matching locale resources
`locales/en-US.json` / `locales/zh-CN.json` (969 keys each, feature-grouped: common, errors,
navigation, app, dialogs, sessionStatus, audio, overlay, dashboard, shell, history,
transcriptViewer, settings, models, vocab, live, quickPanel, and tray/backend strings in Rust).

- Language is stored in `settings.json` (`AppSettings.language`), no SQLite migration required.
  Legacy `"en"` is normalized to `"en-US"`; unsupported values fall back to `"en-US"` without
  resetting other settings.
- Settings → General → **Interface language** exposes English / 简体中文. Changes persist and apply
  immediately after saving (or immediately when changed from the Quick Panel) to:
  main window, floating subtitle overlay, tray menu/tooltips, Quick Panel, dialog/notice surfaces.
- Recognition language remains English. Interface language never changes ASR or translates
  recognized transcript text (verified live while UI was Chinese).
- Backend native strings (tray menu/tooltips, action notices, recovery tooltips) are localized in
  Rust via `src-tauri/src/i18n.rs` (`Locale::EnUs` / `Locale::ZhCn`, `tr`/`tr_args`); the tray
  `TrayManager` carries locale in its refresh view and refreshes labels immediately on language save.
- Structured error codes are preserved; frontend `src/i18n/errors.ts` maps known backend codes
  (`device_changed`, `target_process_exited`, `application_unavailable`, `model_corrupt`,
  `asr_failed`, `audio_overflow`, `persistence_error`, `reconnect_failed`, etc.) to localized
  messages through `toAppError` / capture-error mapping. Unknown errors use a localized generic
  message plus the technical detail.
- Language selection uses native option labels (English / 简体中文) and updates
  `document.documentElement.lang`, driving Phase 7 CSS tweaks for Chinese line-height, letter
  spacing, wrapping, button widths and dialog sizing.

## Coverage checklist

| Surface | Status | Notes |
|---|---|---|
| Sidebar / topbar / navigation / exit dialog / notices | Translated | `AppShell`, `routes` keys, dialogs |
| Global loading / backend error screen | Translated | `App`, `errors.unknown` fallback |
| Dashboard (hero, stats, roadmap, hardware strip) | Translated | checklist and dynamic labels use keys |
| Live Transcript (capture card, controls, diagnostics, WAV harness, notices) | Translated | status labels/error messages use structured code mapping; technical runtime paths/identifiers stay as-is |
| History (filters, table, empty states, pagination) | Translated | tag/model/application/date filters |
| Transcript Viewer (toolbar, metadata/tag edit, segment edit, export version) | Translated | server data text untouched |
| Settings sections: General, Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage, About | Translated | all section tabs + new Language card; model/vocabulary/shortcut/startup dynamic notices localized |
| Floating subtitle overlay (toolbar, modes, waiting/paused/click-through/error badges) | Translated | `overlay` keys + `app-language` listener |
| System tray menu + tooltips | Translated | Rust `i18n.rs`, live refresh; unit tests assert zh labels/tooltips |
| Action notices / exit confirmation / remove-model confirmation | Translated | backend notices localized; frontend dialogs via keys |
| Quick Panel | Translated | new window built using shared i18n (`en-US`/`zh-CN`) |
| Error codes | Mapped | localized via `localizeBackendError`; code remains visible for diagnostics |

## Verification

- `npm run typecheck`, `npm run build`, `cargo fmt --all -- --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` passed (152 tests at final Phase 7).
- Real release validation: default English, switch to zh-CN in Settings, immediate Chinese UI,
  persistence across restart, Chinese tray menu and overlay toolbar, Quick Panel en-US ↔ zh-CN
  synchronization with main/overlay, localized capture error after killing Chrome, English
  transcript unchanged. Evidence: `validation/phase7/` (`01-dashboard-zh-CN.png`,
  `02-tray-zh-CN.png`, `10-quick-panel-zh.png`, `11-quick-panel-capturing.png`,
  `manual_checks_raw.log`).

## Known limitations

- Some backend-provided technical metadata/descriptive notes (model registry notes, raw diagnostic
  notes, endpoint IDs, runtime paths) remain English and are treated as technical identifiers;
  all primary navigation, controls, settings, notices, dialogs, tray, overlay and Quick Panel text
  are localized.
- Notification messages already captured in React state before a language switch remain in the old
  language until dismissed/next event; newly emitted messages use the current locale.
