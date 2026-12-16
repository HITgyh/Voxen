import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import i18n, { setInterfaceLanguage } from "../i18n";
import {
  getSettings,
  hideOverlay,
  toAppError,
  type AppSettings,
  type OverlayState,
  type SubtitleSettings,
  type TranscriptEvent,
} from "../services/tauri";
import {
  effectiveOverlaySize,
  hexToRgba,
  overlayTextStyle,
  verticalJustify,
} from "../services/subtitleStyle";
import { useOverlayTranscript } from "./useOverlayTranscript";

interface FrozenSnapshot {
  finals: TranscriptEvent[];
  partial: TranscriptEvent | null;
  sessionId: string | null;
}

function clampStyle(settings: SubtitleSettings, lines: number): CSSProperties {
  return {
    ...overlayTextStyle(settings, { clampLines: lines }),
    margin: 0,
    overflowWrap: "anywhere",
    textOverflow: "ellipsis",
  };
}

function waitingMessage(captureState: string, hasError: boolean): string {
  if (
    hasError ||
    captureState === "error" ||
    captureState === "reconnect_failed" ||
    captureState === "target_process_exited"
  ) {
    return i18n.t("overlay.waiting.captureStopped");
  }
  switch (captureState) {
    case "capturing":
    case "starting":
    case "reconnected":
      return i18n.t("overlay.waiting.listening");
    case "stopping":
      return i18n.t("overlay.waiting.stopping");
    case "device_changed":
      return i18n.t("overlay.waiting.deviceChanged");
    case "reconnecting":
      return i18n.t("overlay.waiting.reconnecting");
    case "resuming":
      return i18n.t("overlay.waiting.resuming");
    default:
      return i18n.t("overlay.waiting.start");
  }
}

/**
 * Minimal floating subtitle surface: transcript display, a single close/hide
 * control, dragging via the top strip and native resizing. All appearance and
 * behavior configuration lives in Settings → Subtitles.
 */
export function OverlayApp() {
  const { t } = useTranslation();
  const transcript = useOverlayTranscript();
  const [settings, setSettings] = useState<SubtitleSettings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [frozen, setFrozen] = useState<FrozenSnapshot | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const liveTranscriptRef = useRef(transcript);
  liveTranscriptRef.current = transcript;
  const settingsRef = useRef<SubtitleSettings | null>(null);
  settingsRef.current = settings;
  const settingsRequestRef = useRef(0);

  const applySettings = useCallback((appSettings: AppSettings) => {
    settingsRef.current = appSettings.subtitle;
    setSettings(appSettings.subtitle);
    setLoadError(null);
    setInterfaceLanguage(appSettings.language);
  }, []);

  const loadSettings = useCallback(async () => {
    const requestId = ++settingsRequestRef.current;
    try {
      const appSettings = await getSettings();
      if (requestId !== settingsRequestRef.current) return;
      applySettings(appSettings);
    } catch (cause) {
      if (requestId !== settingsRequestRef.current) return;
      // Preserve the original technical error for diagnostics while showing
      // the localized overlay error surface with a retry action.
      console.error("[voxen] overlay settings initialization failed:", cause);
      setLoadError(toAppError(cause).message);
    }
  }, [applySettings]);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void loadSettings();
    void (async () => {
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };
      await register<AppSettings>("app-settings", (next) => {
        if (!disposed) applySettings(next);
      });
      await register<SubtitleSettings>("subtitle-settings", (next) => {
        if (disposed) return;
        settingsRef.current = next;
        setSettings(next);
        setLoadError(null);
      });
      await register<string>("app-language", (next) => {
        if (!disposed) setInterfaceLanguage(next);
      });
      // Reopening/showing the overlay retries initialization if the earlier
      // load failed, without stopping capture or touching the active session.
      await register<OverlayState>("overlay-state", (next) => {
        if (!disposed && next.visible && !settingsRef.current) {
          void loadSettings();
        }
      });
    })();
    return () => {
      disposed = true;
      settingsRequestRef.current += 1;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [applySettings, loadSettings]);

  // followLatest=false is an explicit Settings preference: freeze the displayed
  // snapshot until re-enabled. Default is true (automatic follow-latest).
  useEffect(() => {
    if (!settings) return;
    if (!settings.followLatest) {
      setFrozen((previous) => {
        if (previous) return previous;
        const snapshot = liveTranscriptRef.current;
        return {
          finals: snapshot.finals,
          partial: snapshot.partial,
          sessionId: snapshot.sessionId,
        };
      });
    } else {
      setFrozen(null);
    }
  }, [settings?.followLatest]);

  const view = frozen ?? transcript;

  const scrollKey = view.partial?.revision ?? 0;
  const finalsCount = view.finals.length;
  useEffect(() => {
    if (!settings || frozen) return;
    if (settings.displayMode !== "transcript" || !settings.autoScroll || !settings.followLatest) {
      return;
    }
    const container = scrollRef.current;
    if (container) container.scrollTop = container.scrollHeight;
  }, [
    scrollKey,
    finalsCount,
    settings?.displayMode,
    settings?.autoScroll,
    settings?.followLatest,
    frozen,
  ]);

  const latestFinal = view.finals.length > 0 ? view.finals[view.finals.length - 1] : null;
  const previousFinal =
    settings?.showPrevious && view.finals.length >= 2
      ? view.finals[view.finals.length - 2]
      : null;
  const recentFinals = useMemo(() => {
    if (!settings) return [];
    const limit = Math.max(1, Math.min(settings.maxLines, 12));
    return view.finals.slice(-limit);
  }, [view.finals, settings?.maxLines]);

  async function handleHide() {
    try {
      await hideOverlay();
    } catch {
      // Hiding is best-effort; the overlay remains readable if the command fails.
    }
  }

  function handleResizeMouseDown(event: MouseEvent) {
    event.preventDefault();
    void getCurrentWindow()
      .startResizeDragging("SouthEast")
      .catch(() => undefined);
  }

  if (!settings) {
    return (
      <div className="overlay-root">
        <div className="overlay-surface overlay-surface--empty">
          {loadError ? (
            <>
              <p className="overlay-error-message">
                {t("overlay.overlayError", { detail: loadError })}
              </p>
              <button
                type="button"
                className="overlay-retry-btn"
                onClick={() => void loadSettings()}
              >
                {t("common.retry")}
              </button>
            </>
          ) : (
            t("overlay.loading")
          )}
        </div>
      </div>
    );
  }

  const size = effectiveOverlaySize(settings);
  const hasContent = latestFinal !== null || view.partial !== null;
  const lineHeightPx = Math.max(1, settings.fontSize * settings.lineHeight);
  const usableHeight = Math.max(lineHeightPx, size.height - settings.padding * 2 - 16);
  const lineBudget = Math.max(
    1,
    Math.min(Math.max(1, settings.maxLines), Math.floor(usableHeight / lineHeightPx)),
  );
  const showPreviousNow = Boolean(previousFinal) && settings.showPrevious && lineBudget >= 5;
  const remainingLines = Math.max(1, lineBudget - (showPreviousNow ? 1 : 0));
  let latestLines = remainingLines;
  let partialLines = remainingLines;
  if (latestFinal && view.partial) {
    partialLines = Math.max(1, Math.min(2, Math.floor(remainingLines / 2)));
    latestLines = Math.max(1, remainingLines - partialLines);
  }

  return (
    <div className="overlay-root">
      <div
        className={`overlay-surface overlay-v-${settings.verticalAlign}`}
        style={{
          backgroundColor: hexToRgba(settings.backgroundColor, settings.backgroundOpacity),
          color: settings.fontColor,
          opacity: settings.windowOpacity,
          padding: `${settings.padding}px`,
          borderRadius: `${settings.borderRadius}px`,
        }}
      >
        <div className="overlay-drag-bar" data-tauri-drag-region aria-hidden="true" />
        <button
          type="button"
          className="overlay-close-btn"
          aria-label={t("overlay.close")}
          title={t("overlay.close")}
          onClick={() => void handleHide()}
        >
          ×
        </button>

        <div className="overlay-content-wrap">
          {settings.displayMode === "captions" ? (
            <div
              className="overlay-captions"
              style={{ justifyContent: verticalJustify(settings.verticalAlign) }}
            >
              {showPreviousNow && previousFinal && (
                <p
                  className="overlay-line overlay-line--previous"
                  style={clampStyle(settings, 1)}
                >
                  {previousFinal.text}
                </p>
              )}
              {latestFinal && (
                <p
                  className="overlay-line overlay-line--latest"
                  style={clampStyle(settings, latestLines)}
                >
                  {latestFinal.text}
                </p>
              )}
              {view.partial && (
                <p
                  className="overlay-line overlay-line--partial"
                  style={clampStyle(settings, partialLines)}
                >
                  {view.partial.text}
                  <span className="overlay-caret" aria-hidden="true" />
                </p>
              )}
              {!hasContent && (
                <p
                  className={`overlay-waiting${
                    transcript.captureError || transcript.captureState === "error"
                      ? " overlay-waiting--error"
                      : ""
                  }`}
                  style={overlayTextStyle(settings)}
                >
                  {waitingMessage(transcript.captureState, Boolean(transcript.captureError))}
                </p>
              )}
            </div>
          ) : (
            <div
              className="overlay-transcript-scroll"
              ref={scrollRef}
              tabIndex={0}
              aria-label={t("overlay.recentTranscriptAria")}
            >
              <div
                className="overlay-transcript-inner"
                style={{ justifyContent: verticalJustify(settings.verticalAlign) }}
              >
                {recentFinals.map((segment) => (
                  <p
                    key={segment.segmentId}
                    className="overlay-line overlay-line--final"
                    style={overlayTextStyle(settings)}
                  >
                    {segment.text}
                  </p>
                ))}
                {view.partial && (
                  <p
                    className="overlay-line overlay-line--partial"
                    style={overlayTextStyle(settings)}
                  >
                    {view.partial.text}
                    <span className="overlay-caret" aria-hidden="true" />
                  </p>
                )}
                {recentFinals.length === 0 && !view.partial && (
                  <p
                    className={`overlay-waiting${
                      transcript.captureError || transcript.captureState === "error"
                        ? " overlay-waiting--error"
                        : ""
                    }`}
                    style={overlayTextStyle(settings)}
                  >
                    {waitingMessage(transcript.captureState, Boolean(transcript.captureError))}
                  </p>
                )}
              </div>
            </div>
          )}
        </div>

        <div
          className="overlay-resize-handle"
          role="button"
          tabIndex={0}
          aria-label={t("overlay.resize.aria")}
          title={t("overlay.resize.title")}
          onMouseDown={handleResizeMouseDown}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
              event.preventDefault();
              void getCurrentWindow()
                .startResizeDragging("SouthEast")
                .catch(() => undefined);
            }
          }}
        >
          <span aria-hidden="true" />
        </div>
      </div>
    </div>
  );
}
