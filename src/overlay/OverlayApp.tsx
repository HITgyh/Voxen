import { invoke } from "@tauri-apps/api/core";
import type { CaptureMetrics } from "../services/tauri";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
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
  type TranslationDisplayMode,
  type TranslationEvent,
} from "../services/tauri";
import {
  captionLayout,
  hexToRgba,
  overlayTextStyle,
  verticalJustify,
} from "../services/subtitleStyle";
import {
  normalizeTranslationDisplayMode,
  segmentDisplayTexts,
} from "../services/translation";
import { useOverlayTranscript } from "./useOverlayTranscript";

interface FrozenSnapshot {
  finals: TranscriptEvent[];
  partial: TranscriptEvent | null;
  translations: Record<string, TranslationEvent>;
  sessionId: string | null;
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
  const captionsRef = useRef<HTMLDivElement>(null);
  const [editing, setEditing] = useState(false);
  const [speaking, setSpeaking] = useState(false);
  const silent = useRef(false);
  const [captionHeight, setCaptionHeight] = useState(0);
  const [settings, setSettings] = useState<SubtitleSettings | null>(null);
  useEffect(() => {
    const element = captionsRef.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => setCaptionHeight(entry.contentRect.height));
    observer.observe(element);
    return () => observer.disconnect();
  }, [settings?.displayMode]);

  const [translationEnabled, setTranslationEnabled] = useState(false);
  const [translationDisplayMode, setTranslationDisplayMode] =
    useState<TranslationDisplayMode>("bilingual");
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
    setTranslationEnabled(Boolean(appSettings.translationEnabled));
    setTranslationDisplayMode(
      normalizeTranslationDisplayMode(appSettings.subtitleDisplayMode),
    );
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
        if (!disposed) { settingsRequestRef.current++; applySettings(next); }
      });
      await register<SubtitleSettings>("subtitle-settings", (next) => {
        if (disposed) return;
        settingsRequestRef.current++;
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
        if (!disposed) setEditing(next.editing);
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
          translations: snapshot.translations,
          sessionId: snapshot.sessionId,
        };
      });
    } else {
      setFrozen(null);
    }
  }, [settings?.followLatest]);

  const delay = settings?.hideAfterSeconds ?? 0;
  const listening = ["capturing", "reconnected"].includes(transcript.captureState);
  useEffect(() => {
    setSpeaking(false);
    if (!delay || !listening) return;
    let disposed = false;
    const stop = listen<CaptureMetrics>("capture-metrics", ({payload}) => {
      if (!disposed && payload.sessionId === transcript.sessionId) setSpeaking(payload.vad.speechActive);
    });
    return () => { disposed = true; void stop.then(unlisten => unlisten()); };
  }, [delay, listening, transcript.sessionId]);

  // Re-arm on an accepted revision or final translation, never on a meter tick.
  useEffect(() => {
    function change(next: boolean) {
      if (silent.current === next) return;
      silent.current = next;
      void invoke("set_overlay_silent", {silent: next}).catch(error => {
        if (silent.current === next) silent.current = !next;
        console.warn("Caption visibility", error);
      });
    }
    change(false);
    if (!delay || !listening || speaking || editing || frozen || settings?.displayMode !== "captions") return;
    const timer = window.setTimeout(() => change(true), delay * 1000);
    return () => window.clearTimeout(timer);
  }, [delay, listening, speaking, editing, frozen, settings?.displayMode, transcript.partial,
      transcript.finals, transcript.translations, transcript.sessionId]);

  const view = frozen ?? transcript;
  const effectiveDisplayMode = normalizeTranslationDisplayMode(translationDisplayMode);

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
    view.translations,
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

  function displayLines(segment: TranscriptEvent) {
    return segmentDisplayTexts(
      segment.text,
      view.translations[segment.segmentId],
      translationEnabled,
      effectiveDisplayMode,
      segment.isFinal,
    ).lines;
  }

  function segmentLines(
    segment: TranscriptEvent,
    className: string,
    limits: number[] | null,
  ) {
    return displayLines(segment).map((line, index) => (
      <p
        key={`${segment.segmentId}-${index}`}
        className={`${className}${index > 0 ? " overlay-line--translation" : ""}`}
        style={limits ? {
          ...overlayTextStyle(settings!),
          maxHeight: layout.rowHeight * limits[index],
          fontSize: layout.fontSize,
          lineHeight: `${layout.rowHeight}px`,
        } : overlayTextStyle(settings!)}
      >
        <span>
          {line}
          {!segment.isFinal && index === 0 && <span className="overlay-caret" aria-hidden="true" />}
        </span>
      </p>
    ));
  }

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

  const captions = [view.partial, !view.partial || settings.showPrevious ? latestFinal : null,
    view.partial ? null : previousFinal].filter(
    (item): item is TranscriptEvent => item !== null,
  );
  const layout = captionLayout(
    captions.map((segment) => displayLines(segment).length),
    captionHeight,
    settings,
  );

  return (
    <div className="overlay-root">
      <div
        className={`overlay-surface overlay-v-${settings.verticalAlign}`}
        style={{
          backgroundColor: hexToRgba(settings.backgroundColor, settings.backgroundOpacity),
          color: settings.fontColor,
          opacity: settings.windowOpacity,
          padding: `min(${settings.padding}px, 12vh) min(${settings.padding}px, 8vw)`,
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
              ref={captionsRef}
              style={{ justifyContent: verticalJustify(settings.verticalAlign), gap: layout.gap }}
            >
              {layout.rows.map((limits, index) => {
                const segment = captions[index];
                const kind = !segment.isFinal ? "partial" : segment === latestFinal ? "latest" : "previous";
                return segmentLines(segment, "overlay-line overlay-line--" + kind, limits);
              }).reverse()}
              {captions.length === 0 && (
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
                  <div className="overlay-transcript-segment" key={segment.segmentId}>
                    {segmentLines(
                      segment,
                      "overlay-line overlay-line--final",
                      null,
                    )}
                  </div>
                ))}
                {view.partial && (
                  segmentLines(view.partial, "overlay-line overlay-line--partial", null)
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
