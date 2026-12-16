# Validation evidence — UI refinement (Dashboard overflow & audio source selector)

Date: 2026-12-16. Real release build (`src-tauri/target/release/voxen.exe`), Windows 11,
RTX 4060 Ti CUDA. Detailed findings and commands are in `docs/development/UI_REFINEMENT_REPORT.md`.

| File | Contents |
|---|---|
| `01-live-source-list.png` | Two-column Live Transcript source selector: clickable application list with selected highlight (Google Chrome), right-hand selected-source panel, Refresh, capture status and scope hint. |
| `02-unavailable-source-warning.png` | Previously saved application unavailable: no silently selected replacement, unavailable warning, primary action `Select Audio Source`. |
| `03-dashboard-long-text-stress.png` | Dashboard with injected long paths, long names and a long multi-line technical error to stress wrapping. |
| `04-dashboard-long-text-narrow.png` | Same long-text stress at minimum window width (2-column card grid; no card/child overflow or overlap). |
| `05-live-selector-narrow.png` | Live selector stacked at minimum window width (1024×680). |
| `06-live-empty-state.png` | Empty application list: concise empty state, playback guidance, Refresh button, no dropdown. |
| `07-dashboard-unavailable-cards.png` | Dashboard status cards with `Unavailable` pill and full wrapped unavailable-source warning, row-aligned card heights. |
| `08-live-selector-zh.png` | Simplified Chinese application selector layout. |

Test browser profiles (`voxen_ref_chrome`, `voxen_ref_edge`) and processes were removed after
validation. Local settings were restored to interface language `en-US` and capture idle. No git
commits or pushes were made.
