# Changelog

## Voxen v0.1.1

### Fixed
- Fixed floating subtitle initialization when using an automatically selected default audio source.
- Improved synchronization between audio source selection, application settings, and overlay initialization.
- Improved overlay recovery and error handling where applicable.

### Release notes
- Application windows are now created only after Tauri managed state and shared window managers are
  registered, removing the cold-start `get_settings` managed-state race.
- Overlay initialization now retries settings loading on show/reopen and exposes localized error
  feedback with a retry action without stopping capture or finalizing the active session.

## Voxen v0.1.0

- Initial Windows 11 x64 release: local real-time English transcription, application process-tree
  audio capture, floating subtitles, Quick Panel, tray/global shortcuts, history/search/export,
  model management, vocabulary, English/Simplified Chinese interface, and audio device-change
  recovery.
