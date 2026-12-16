# Voxen User Guide

Voxen turns audio from **one selected Windows application** into live local English captions and
saved transcripts. It never captures system-wide audio or a microphone and never silently switches
to another source.

## Workspace

- **Dashboard** — readiness overview and real-time diagnostics (ASR, audio, device recovery,
  storage, system information), plus recent sessions and the legacy WAV engine test harness.
- **Live Transcript** — the daily workflow: choose an application, Start/Stop Listening, toggle
  floating subtitles, and read live provisional/final text.
- **History** — search, filter, view, edit display text, copy, export, and delete saved sessions.
- **Settings** — General, Audio, Recognition, Models, Vocabulary, Subtitles, Shortcuts, Storage,
  and About.
- **Quick Panel** — a compact always-accessible panel opened from the sidebar or tray.
- **Floating subtitles** — a minimal transparent overlay shown over other windows.

## Live Transcript workflow

1. Start audio playback in the target application (browser, media player, meeting app, etc.).
2. Open **Live Transcript**. The left column lists available applications with Windows audio
   sessions using friendly names (for example Google Chrome, Microsoft Edge, VLC Media Player,
   Spotify). Click an application to select it; no confirmation button is required.
3. Select an application:
   - A valid previously saved source stays selected.
   - If no source has ever been saved and at least one application is available, the first
     available application is selected and saved automatically.
   - If a previously saved source is unavailable, Voxen shows the unavailable warning and does
     **not** silently replace it; choose a replacement explicitly.
   - Clicking an application immediately highlights it and saves it as the selected source.
4. Press **Start Listening**. The button becomes **Stop Listening** while capturing. Source changes
   are blocked during an active session; stop first.
5. Press **Show Floating Subtitles** to show/hide the overlay. Subtitle appearance and behavior
   are configured in **Settings → Subtitles**.
6. Press **Stop Listening** to finalize the session. Confirmed segments are already saved.

The right-hand panel shows the selected application, availability (`Ready` / `Unavailable`),
Refresh, capture state, and the process-tree-only capture scope. No PID/path/process details are
shown in the normal selector; technical identity is in Dashboard → Audio diagnostics.

### Application selector details

- **Empty state:** if no application has an active audio session, a concise message explains that
  playback must start in an application, with a Refresh button. There is no empty dropdown.
- **Refresh:** re-enumerates through the existing backend. A valid saved selection is preserved;
  unavailable saved sources remain unavailable until you select another.
- **Keyboard:** Tab reaches list items; ArrowUp/ArrowDown/Home/End move focus between applications;
  Enter/Space selects. Focus-visible outlines are provided.
- **Errors:** if the selected application exits, capture stops with the
  `target_process_exited` error and the session is finalized as failed (committed segments remain
  preserved). Voxen does not attach to a reused PID or switch sources.

## Floating subtitles

- The overlay is a clean minimal surface: transcript text, a small hide button (`×`) that appears
  on hover/focus, a slim top drag strip, and a bottom-right native resize grip.
- Dragging over transcript text selects it; the drag strip is limited to the top edge and does not
  interfere with text selection.
- Closing the overlay only hides it. Capture, ASR, and the session keep running.
- Reopen from Live Transcript, Quick Panel, the tray, or Settings → Subtitles.
- All advanced controls live in **Settings → Subtitles**: Live Captions / Live Transcript mode,
  show previous sentence, follow latest (default on), auto-scroll (default on), always-on-top,
  click-through mode, font/weight/size/line-height/alignment, colors, opacity, width/height,
  padding, corner radius, maximum lines, preview, Show/Hide overlay, and Reset position.
- Click-through passes mouse events through the overlay; settings editing suspends it, and it can
  be restored from Settings → Subtitles or the main-window banner/controls.
- Geometry and position are remembered across restarts with monitor-aware restoration.

## Quick Panel

Open from the sidebar **Quick Panel** button or tray **Open Quick Panel**.

- Shows overall status (Ready / Capturing / Reconnecting / Capture stopped), one application-name
  source selector, primary Start/Stop Transcription, secondary Show/Hide Floating Subtitles, and
  footer Open Settings + compact manual recognition-language selector + interface-language
  selector.
- Source selection follows the same rules as Live Transcript and stays synchronized in real time
  (no separate Confirm step; first available app selected only when nothing was saved; unavailable
  saved source is never auto-replaced; changes blocked while capturing).
- Hiding Quick Panel with `×` does not stop capture. Position is remembered.
- Quick Panel is intentionally compact, not a second Dashboard.

## History and transcript viewer

- Each live session stores title, source app, model, manually selected recognition language,
  timestamps, duration, status, and confirmed segments/words.
- Search uses SQLite FTS5 (with escaped LIKE fallback), with filters for application, model, date,
  tag, and status, plus sorting and pagination.
- Open a session to view chronological segments with timestamps and word counts; search inside the
  transcript; copy the full transcript or a segment to the clipboard; rename sessions and add
  description/tags.
- Manual segment edits create display text while preserving the original ASR text; switch between
  Display text and Original ASR before exporting.
- Exports: TXT (optional metadata/timestamps), SRT, WebVTT, and JSON (metadata + segments + words;
  JSON includes the manually selected recognition language and model id, plus
  original/corrected/edited fields; transcripts are never translated). Existing files are never
  overwritten silently.
- Deleting a session requires inline confirmation; active recording sessions cannot be deleted.

## Custom vocabulary

Settings → Vocabulary supports adding terms, descriptions, and subject categories, enabling or
disabling entries, searching/filtering, and CSV/JSON import/export. Optional conservative
whole-word/phrase correction applies canonical spelling to finalized live transcripts and displayed
transcripts. It is case-insensitive and does not use fuzzy matching or an LLM; raw ASR text and word
timestamps are preserved.

## Settings overview

- **General:** theme (system/dark/light), application language (English / 简体中文), startup
  options (start with Windows, start minimized, restore overlay on launch).
- **Audio:** application-only capture mode, selected source info, VAD parameters (frame/threshold/
  minimum speech/endpoint silence/pre-roll/post-roll/max speech).
- **Recognition:** manual recognition language (English default; Simplified Chinese, Japanese,
  German, Portuguese, French, Spanish, Korean), routed model readout, and inference backend
  (Auto / CUDA / CPU) with device selection.
- **Models:** license, download/verify/remove, load/unload, compatibility notes.
- **Vocabulary:** described above.
- **Subtitles:** full overlay appearance/behavior/preview/geometry.
- **Shortcuts:** configurable global shortcuts validated against duplicates and reserved Windows
  combinations, with per-action status.
- **Storage:** database path/status/size, schema version, FTS5 status, open data directory.
- **About:** version, platform, config/data paths, runtime discovery details.

## Tray and global shortcuts

- Tray menu: **Show Voxen**, **Open Quick Panel**, dynamic **Show/Hide Floating Subtitles** and
  **Start/Stop Transcription**, **Settings…**, **Exit Voxen**.
- Closing the main window hides it to the tray; capture and subtitles keep running.
- Exiting with an active session prompts to stop and finalize (confirmed segments saved) before
  exiting.
- Global shortcuts are registered via Win32 `RegisterHotKey` and can be changed/disabled in
  Settings → Shortcuts.
- Startup registration uses the current-user Run key and can be disabled in Settings → General.
  Recording is never auto-started.

## Language

- Interface: English (`en-US`) and Simplified Chinese (`zh-CN`). Switching applies immediately and
  persists; main window, Quick Panel, overlay, tray, notifications, and dialogs stay synchronized.
- Recognition language is a separate manual setting with eight values: English (`en`, default),
  Simplified Chinese (`zh-CN`), Japanese (`ja`), German (`de`), Portuguese (`pt`), French
  (`fr`), Spanish (`es`), Korean (`ko`). There is no automatic language-detection option or automatic language selection.
- English uses Nemotron EN 0.6B; the other seven languages use Nemotron 3.5 ASR Streaming 0.6B with
  the selected language's explicit prompt. Change the language in the Live Transcript header
  selector, Quick Panel or Settings → Recognition while not recording; the selection persists
  immediately and applies to the next transcription session. It is disabled/blocked during an
  active session and the current session keeps its language.
- If the required model is not installed, Voxen shows a localized message and an Open Model
  Manager action; it never silently falls back to English or another language. English-only users
  do not need to download the multilingual model.
- Transcripts stay in the spoken language and are never translated. See
  [`MULTILINGUAL_MODEL_GUIDE.md`](MULTILINGUAL_MODEL_GUIDE.md).
