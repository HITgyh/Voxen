import { useMicrophone } from "../hooks/useMicrophone";
import { startMicrophone } from "../services/tauri";
import { localizeBackendError } from "../i18n/errors";
import { InputMeter } from "../components/LiveControls";
import { acceptStatus, stillTranscribing, nextMetrics, isActive, orderRecent, recentRank, remember } from "../services/liveControls";
import type { CaptureMetrics } from "../services/tauri";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon } from "../components/Icon";
import { useResolvedTheme } from "../hooks/useTheme";
import { normalizeLanguage, setInterfaceLanguage, type AppLanguage } from "../i18n";
import { friendlyApplicationName } from "../services/applicationNames";
import {
  findApplicationSource,
  selectableApplicationSources,
} from "../services/applicationSelection";
import {
  RECOGNITION_LANGUAGE_CODES,
  isModelLicenseAccepted,
  normalizeRecognitionLanguage,
  routedModelForSettings,
} from "../services/recognitionLanguages";
import {
  getAsrStatus,
  getCaptureStatus,
  getOverlayState,
  getSettings,
  hideOverlay,
  hideQuickPanel,
  listCaptureSources,
  listModels,
  openQuickPanelDashboard,
  openQuickPanelSettings,
  patchLiveSettings,
  showOverlay,
  startCapture,
  stopCapture,
  toAppError,
  type AppSettings,
  type ApplicationSource,
  type AsrStatus,
  type CaptureStatus,
  type ModelsResponse,
  type OverlayState,
} from "../services/tauri";

const RECONNECTING_STATES = ["device_changed", "reconnecting", "resuming"];

export function QuickPanelApp({ lite }: { lite?: {
  version?: string;
  models: ModelsResponse | null;
  openModels: () => void;
  render: (props: {
    settings: AppSettings;
    controls: React.ReactNode;
    actions: React.ReactNode;
    active: boolean;
    busy: boolean;
    save: (patch: Partial<AppSettings>) => Promise<boolean>;
  }) => React.ReactNode;
} }) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [sources, setSources] = useState<ApplicationSource[]>([]);
  const [metrics, setMetrics] = useState<CaptureMetrics | null>(null);
  const [sourceFailed, setSourceFailed] = useState(false);
  const sourceRevision = useRef(0);
  const isLite = !!lite;
  const [capture, setCapture] = useState<CaptureStatus | null>(null);
  const [asr, setAsr] = useState<AsrStatus | null>(null);
  const [overlay, setOverlay] = useState<OverlayState | null>(null);
  const [models, setModels] = useState<ModelsResponse | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const sourceSelectRef = useRef<HTMLSelectElement | null>(null);
  const captureRef = useRef<CaptureStatus | null>(null);
  const applyCapture = useCallback((next: CaptureStatus, sample: CaptureMetrics | null = null) => {
    if (!acceptStatus(captureRef.current, next)) return false;
    captureRef.current = next;
    setCapture(next);
    setMetrics(previous => nextMetrics(next, previous, sample));
    return true;
  }, []);
  const autoSelectedRef = useRef<string | null>(null);
  useResolvedTheme(settings?.theme ?? "system");

  const refreshSources = useCallback(async () => {
    const revision = ++sourceRevision.current;
    try {
      const response = await listCaptureSources();
      if (revision !== sourceRevision.current) return;
      setSourceFailed(false);
      setSources(response.sources);
    } catch {
      if (revision === sourceRevision.current) setSourceFailed(true);
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void (async () => {
      try {
        const [nextSettings, captureSnapshot, asrStatus, overlayState, modelsResponse] =
          await Promise.all([
            getSettings(),
            getCaptureStatus(),
            getAsrStatus(),
            getOverlayState(),
            listModels(),
          ]);
        if (disposed) return;
        setSettings(nextSettings);
        setInterfaceLanguage(nextSettings.language);
        applyCapture(captureSnapshot.status, captureSnapshot.metrics);
        setAsr(asrStatus);
        setOverlay(overlayState);
        setModels(modelsResponse);
      } catch (cause) {
        if (!disposed) setError(toAppError(cause).message);
      }
      await refreshSources();
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };
      if (isLite) await register<CaptureMetrics>("capture-metrics", next => {
        const current = captureRef.current;
        setMetrics(previous => nextMetrics(current, previous, next));
      });
      await register<CaptureStatus>("capture-status", (next) => {
        const previous = captureRef.current;
        if (!applyCapture(next)) return;
        if (previous && isActive(previous.state) && !isActive(next.state)) void refreshSources();
      });
      await register<AsrStatus>("asr-status", (next) => setAsr(next));
      await register<OverlayState>("overlay-state", (next) => setOverlay(next));
      await register<string>("app-language", (next) => {
        setInterfaceLanguage(next);
      });
      await register<AppSettings["subtitle"]>("subtitle-settings", subtitle => {
        setSettings(previous => previous ? {...previous, subtitle} : previous);
      });
      await register<AppSettings>("app-settings", (next) => {
        setSettings(next);
        setInterfaceLanguage(next.language);
      });
      try {
        const unlistenFocus = await getCurrentWindow().onFocusChanged(({ payload }) => {
          if (payload && !disposed) void refreshSources();
        });
        if (disposed) unlistenFocus();
        else unlisteners.push(unlistenFocus);
      } catch {
        // Window focus refresh is optional; source selection still works.
      }
    })();
    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [refreshSources, isLite]);

  const captureState = capture?.state ?? "idle";
  const mic = useMicrophone(lite?.version, capture, !!busy);
  const captureActive = isActive(captureState);
  const reconnecting = RECONNECTING_STATES.includes(captureState);
  const captureErrorState = ["error", "reconnect_failed", "target_process_exited"].includes(
    captureState,
  );
  const asrState = asr?.state ?? "unloaded";
  const asrError = asrState === "error";
  const asrLoading = ["loading_runtime", "loading_model", "stopping"].includes(asrState);

  const savedAppId = settings?.audio.applicationId ?? null;
  const selectableSources = useMemo(
    () => selectableApplicationSources(sources),
    [sources],
  );
  const confirmedSource = useMemo(
    () => findApplicationSource(sources, savedAppId),
    [sources, savedAppId],
  );
  const confirmedValid = Boolean(savedAppId && confirmedSource?.captureSupported);
  const sourceUnavailable = Boolean(savedAppId) && !confirmedValid;

  const modelInfo = routedModelForSettings(lite?.models ?? models, settings?.recognitionLanguage);
  const licenseOk = Boolean(modelInfo && settings && isModelLicenseAccepted(modelInfo, settings));
  const modelUnavailable = Boolean(
    !modelInfo || !modelInfo.installed || !licenseOk || !modelInfo.inferenceSupported,
  );

  async function handleRecognitionLanguageChange(value: string) {
    if (!settings) return;
    const next = normalizeRecognitionLanguage(value);
    if (next === normalizeRecognitionLanguage(settings.recognitionLanguage)) return;
    if (captureActive) {
      setError(t("recognitionLanguage.recordingLock"));
      return;
    }
    setBusy("recognition-language");
    setError(null);
    setNotice(null);
    try {
      const saved = await patchLiveSettings({ recognitionLanguage: next });
      setSettings(saved);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusy(null);
    }
  }

  async function persistSourceSelection(source: ApplicationSource) {
    if (!settings) return;
    setBusy("source");
    setError(null);
    setNotice(null);
    try {
      // Selecting a supported source immediately persists it as confirmed.
      const saved = await patchLiveSettings({
        audio: {
          ...settings.audio,
          mode: "application",
          applicationId: source.applicationId,
          applicationName: source.displayName,
          deviceId: null,
          deviceName: null,
        },
      });
      remember(source);
      setSettings(saved);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusy(null);
    }
  }

  async function handleSelectSource(applicationId: string) {
    if (!settings) return;
    if (captureActive) {
      setError(t("quickPanel.v2.sourceChangedWhileCapturing"));
      return;
    }
    if (!applicationId) return;
    const source = selectableSources.find((item) => item.applicationId === applicationId);
    if (!source) {
      setError(t("quickPanel.v2.unavailable"));
      return;
    }
    await persistSourceSelection(source);
  }

  // Same default-selection rule as Live Transcript: only when nothing has ever
  // been saved; an unavailable saved identity is never silently replaced.
  useEffect(() => {
    if (!settings) return;
    if (settings.audio.applicationId) return;
    if (captureActive || busy !== null) return;
    const first = selectableSources[0];
    if (!first) return;
    if (autoSelectedRef.current === first.applicationId) return;
    autoSelectedRef.current = first.applicationId;
    void persistSourceSelection(first);
    // persistSourceSelection reads the latest settings closure from this render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settings, captureActive, busy, selectableSources]);

  async function handleStart() {
    if (!settings || busy || (mic.enabled ? !mic.confirmedDevice : !settings.audio.applicationId)) return;
    setBusy("start");
    setError(null);
    setNotice(null);
    try {
      const snapshot = mic.confirmedDevice ? await startMicrophone(mic.confirmedDevice, false) : await startCapture(settings.audio.applicationId!);
      applyCapture(snapshot.status, snapshot.metrics);
      const current = captureRef.current;
      if (!stillTranscribing(current, snapshot.status)) return;
      if (lite && !overlay?.visible) {
        try {
          setOverlay(await showOverlay());
        } catch (cause) {
          setNotice(t("lite.overlayFailed") + " " + toAppError(cause).message);
        }
      }
    } catch (cause) {
      const err = toAppError(cause);
      if (mic.enabled) mic.revoke();
      setError(mic.enabled ? localizeBackendError(err.code, err.message) : err.message);
    } finally {
      setBusy(null);
    }
  }

  async function handleStop() {
    if (busy && busy !== "start") return;
    setBusy("stop");
    setError(null);
    try {
      await stopCapture();
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusy(null);
    }
  }

  async function handleToggleOverlay() {
    if (!overlay || busy) return;
    setBusy("overlay");
    setError(null);
    try {
      const next = overlay.visible ? await hideOverlay() : await showOverlay();
      setOverlay(next);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusy(null);
    }
  }

  async function handleLanguageChange(language: AppLanguage) {
    if (!settings) return;
    setInterfaceLanguage(language);
    setError(null);
    try {
      const saved = await patchLiveSettings({ language });
      setSettings(saved);
      setInterfaceLanguage(saved.language);
    } catch (cause) {
      setInterfaceLanguage(settings.language);
      setError(toAppError(cause).message);
    }
  }

  if (!settings) {
    return (
      <div className="quick-panel quick-panel--loading">
        <div className="quick-panel__drag" data-tauri-drag-region>
          <span className="quick-panel__logo">
            <Icon name="wave" size={16} />
          </span>
          <span>{t("quickPanel.title")}</span>
        </div>
        {error && <div className="quick-panel__notice quick-panel__notice--danger">{error}</div>}
      </div>
    );
  }

  const statusLabel = captureState === "stopping" ? t("quickPanel.stopping")
    : asrLoading ? t("lite.loading") : captureState === "starting" ? t("quickPanel.starting")
    : reconnecting
    ? t("quickPanel.v2.reconnecting")
    : captureActive
      ? t("quickPanel.v2.capturing")
      : captureErrorState
        ? t("quickPanel.v2.stopped")
        : t("quickPanel.v2.ready");

  type PrimaryAction = {
    label: string;
    disabled: boolean;
    run: () => void | Promise<void>;
  };
  let primary: PrimaryAction;
  if (captureActive) {
    primary = { label: t("quickPanel.v2.stop"), disabled: captureState === "stopping" || (busy !== null && !(mic.enabled && busy === "start")), run: handleStop };
  } else if (mic.enabled && !mic.ready) {
    primary = { label: t("mic.start"), disabled: true, run: () => {} };
  } else if (!mic.enabled && !confirmedValid) {
    primary = {
      label: t("quickPanel.v2.selectSourceAction"),
      disabled: busy !== null,
      run: async () => {
        setError(sourceUnavailable ? t("quickPanel.v2.unavailable") : null);
        await refreshSources();
        sourceSelectRef.current?.focus();
      },
    };
  } else if (modelUnavailable) {
    primary = {
      label: t("quickPanel.v2.openModels"),
      disabled: false,
      run: lite?.openModels ?? (() => openQuickPanelSettings("models")),
    };
  } else if (asrError) {
    primary = {
      label: t("quickPanel.v2.retry"),
      disabled: false,
      run: lite ? handleStart : () => openQuickPanelDashboard(),
    };
  } else if (captureErrorState) {
    primary = { label: t("quickPanel.v2.retry"), disabled: busy !== null, run: handleStart };
  } else if (asrLoading) {
    primary = { label: t("quickPanel.modelLoading"), disabled: true, run: () => {} };
  } else {
    primary = { label: t("quickPanel.v2.start"), disabled: busy !== null, run: handleStart };
  }

  const selectValue = selectableSources.some((source) => source.applicationId === savedAppId)
    ? (savedAppId ?? "")
    : "";

  if (lite) {
    const missingSource = !mic.enabled && !confirmedValid;
    const blocked = missingSource || (mic.enabled && !mic.ready) || modelUnavailable || asrLoading;
    const hint = captureActive ? "" : missingSource ? t("lite.needSource")
      : mic.enabled && !mic.ready ? t("lite.needMic")
      : modelUnavailable ? t("lite.needModel") : asrLoading ? t("quickPanel.modelLoading") : "";
    const actionLabel = captureActive
      ? t(mic.test ? "mic.cancel" : captureState === "stopping" ? "quickPanel.stopping" : "lite.stop")
      : t(busy === "start" ? "quickPanel.starting" : "lite.start");
    return lite.render({
      settings, active: captureActive, busy: busy !== null,
      save: async (patch) => {
        if (busy) return false;
        setBusy("settings");
        setError(null);
        try {
          setSettings(await patchLiveSettings(patch));
          return true;
        } catch (cause) {
          setError(toAppError(cause).message);
          return false;
        } finally {
          setBusy(null);
        }
      },
      controls: <>
        <header><strong>{lite.version?.includes("-beta.") ? "Voxen Lite Beta" : "Voxen Lite"}</strong><span>{!captureActive && blocked && !asrLoading ? t("lite.setup") : statusLabel}</span></header>
        {captureActive && <InputMeter metrics={metrics} />}
        {mic.controls}
        {!mic.enabled && <>
        {sourceFailed && <small role="alert">{t("lite.failed")}</small>}
        <div className="lite-line lite-source-row">
          <select id="lite-source" aria-label={t("quickPanel.v2.selectSource")} ref={sourceSelectRef} value={selectValue} disabled={captureActive || !!busy}
            onFocus={() => void refreshSources()}
            onChange={e => void handleSelectSource(e.target.value)}>
            <option value="">{t("quickPanel.v2.selectSource")}</option>
            {orderRecent(selectableSources).map(s => <option key={s.applicationId} value={s.applicationId}>
              {friendlyApplicationName(s)}{recentRank(s) < 5 && " · " + t("lite.recent")}
            </option>)}
          </select>
          <button disabled={captureActive || !!busy} onClick={() => void refreshSources()}>{t("live.simple.refresh")}</button>
        </div>
        </>}
        <select aria-label={t("lite.language")}
          value={settings.recognitionLanguage} disabled={captureActive || !!busy}
          onChange={e => void handleRecognitionLanguageChange(e.target.value)}>
          {RECOGNITION_LANGUAGE_CODES.map(code =>
            <option key={code} value={code}>{t("recognitionLanguage." + code)}</option>)}
        </select>
        {!mic.enabled && sourceUnavailable && <small>{settings.audio.applicationName} · {t("quickPanel.v2.unavailable")}</small>}
        {!captureActive && modelUnavailable && <button className="lite-model-link" disabled={!!busy} onClick={lite.openModels}>
          {modelInfo && !licenseOk ? t("models.acceptLicense") + " · " + modelInfo.name : t("quickPanel.v2.openModels")} →
        </button>}
        {(error || notice || captureErrorState || asrError) && <small role="alert">
          {error || notice || (capture?.lastError && localizeBackendError(capture.lastError.code, capture.lastError.message)) || asr?.lastError?.message}
        </small>}
      </>,
      actions: <>
        {hint && <small id="lite-start-hint" role="status">{hint}</small>}
        <button className="lite-start" data-active={captureActive} aria-describedby={hint ? "lite-start-hint" : undefined}
          disabled={captureActive ? primary.disabled : blocked || !!busy}
          onClick={() => void (captureActive ? handleStop() : handleStart())}>
          <span aria-hidden="true">{captureActive ? "■" : "▶"}</span> {actionLabel}
        </button>
        <button className="lite-overlay" disabled={!overlay || !!busy}
          onClick={() => void handleToggleOverlay()}>
          {t(overlay?.visible ? "quickPanel.v2.hideSubtitles" : "quickPanel.v2.showSubtitles")}
        </button>
      </>,
    });
  }

  return (
    <div className="quick-panel quick-panel--minimal">
      {sourceFailed && <button className="quick-panel__notice" onClick={() => void refreshSources()}>{t("lite.failed")}</button>}
      <header className="quick-panel__header">
        <div className="quick-panel__drag" data-tauri-drag-region>
          <span className="quick-panel__logo">
            <Icon name="wave" size={16} />
          </span>
          <div className="quick-panel__heading quick-panel__heading--inline">
            <span className="quick-panel__status-dot" data-state={captureState} aria-hidden="true" />
            <span className="quick-panel__status" data-state={captureState}>
              {statusLabel}
            </span>
          </div>
        </div>
        <div className="quick-panel__header-actions">
          <button
            type="button"
            className="quick-panel__icon-btn"
            aria-label={t("quickPanel.v2.close")}
            title={t("quickPanel.v2.close")}
            onClick={() => void hideQuickPanel()}
          >
            ×
          </button>
        </div>
      </header>

      <div className="quick-panel__body">
        {error && (
          <div className="quick-panel__notice quick-panel__notice--danger" role="alert">
            {error}
          </div>
        )}
        {notice && !error && (
          <div className="quick-panel__notice quick-panel__notice--info" role="status">
            {notice}
          </div>
        )}

        <div className="quick-panel__source-field">
          <select
            ref={sourceSelectRef}
            className="quick-panel__select quick-panel__select--large"
            aria-label={t("quickPanel.v2.selectSource")}
            value={selectValue}
            disabled={captureActive || busy !== null}
            onChange={(event) => void handleSelectSource(event.target.value)}
          >
            <option value="">{t("quickPanel.v2.selectSource")}</option>
            {selectableSources.map((source) => (
              <option key={source.applicationId} value={source.applicationId}>
                {friendlyApplicationName(source)}
              </option>
            ))}
          </select>
          {sourceUnavailable && (
            <div className="quick-panel__warn" role="status">
              {t("quickPanel.v2.unavailable")}
            </div>
          )}
        </div>
      </div>

      <div className="quick-panel__primary quick-panel__primary--minimal">
        <button
          type="button"
          className="quick-panel__primary-btn"
          disabled={primary.disabled || busy !== null}
          onClick={() => void primary.run()}
        >
          {busy === "start"
            ? t("quickPanel.starting")
            : busy === "stop"
              ? t("quickPanel.stopping")
              : primary.label}
        </button>
        <button
          type="button"
          className="quick-panel__secondary-btn"
          disabled={!overlay || busy !== null}
          onClick={() => void handleToggleOverlay()}
        >
          {overlay?.visible
            ? t("quickPanel.v2.hideSubtitles")
            : t("quickPanel.v2.showSubtitles")}
        </button>
      </div>

      <footer className="quick-panel__footer quick-panel__footer--minimal">
        <button
          type="button"
          onClick={() =>
            void openQuickPanelSettings("general").catch((cause) =>
              setError(toAppError(cause).message),
            )
          }
        >
          {t("quickPanel.v2.settings")}
        </button>
        <select
          className="quick-panel__language quick-panel__language--recognition"
          aria-label={t("recognitionLanguage.label")}
          title={
            captureActive
              ? t("recognitionLanguage.recordingLock")
              : t("recognitionLanguage.appliesNextSession")
          }
          value={normalizeRecognitionLanguage(settings.recognitionLanguage)}
          disabled={captureActive || busy !== null}
          onChange={(event) => void handleRecognitionLanguageChange(event.target.value)}
        >
          {RECOGNITION_LANGUAGE_CODES.map((code) => (
            <option key={code} value={code}>
              {t(`recognitionLanguage.${code}`)}
            </option>
          ))}
        </select>
        <select
          className="quick-panel__language"
          aria-label={t("quickPanel.v2.language")}
          value={normalizeLanguage(settings.language)}
          onChange={(event) => void handleLanguageChange(event.target.value as AppLanguage)}
        >
          <option value="en-US">English</option>
          <option value="zh-CN">简体中文</option>
        </select>
      </footer>
    </div>
  );
}
