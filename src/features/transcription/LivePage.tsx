import { useMicrophone } from "../../hooks/useMicrophone";
import { InputMeter } from "../../components/LiveControls";
import { isActive, orderRecent, recentRank, remember } from "../../services/liveControls";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SegmentedControl } from "../../components/SegmentedControl";
import { StatusPill, type PillTone } from "../../components/StatusPill";
import { Toggle } from "../../components/Toggle";
import { useAsrEngine } from "../../hooks/useAsrEngine";
import { captureErrorToAppError, useLiveCapture } from "../../hooks/useLiveCapture";
import { friendlyApplicationName } from "../../services/applicationNames";
import {
  applicationBadgeText,
  findApplicationSource,
  selectableApplicationSources,
} from "../../services/applicationSelection";
import {
  formatDurationMs,
  formatSegmentRange,
  shortId,
} from "../../services/format";
import {
  RECOGNITION_LANGUAGE_CODES,
  isModelLicenseAccepted,
  normalizeRecognitionLanguage,
  recognitionLanguageDisplayName,
  routedModelForSettings,
} from "../../services/recognitionLanguages";
import {
  segmentDisplayTexts,
  isTranslationToggleDisabled,
  normalizeTranslationDisplayMode,
  translationRouteForLanguage,
  translationProblem,
} from "../../services/translation";
import {
  openSettingsSection,
  toAppError,
  type CaptureState,
  type TranslationDisplayMode,
} from "../../services/tauri";
import { useAppStore } from "../../stores/AppStore";
import { sessionStatusPresentation } from "../history/sessionStatus";



function captureStatePresentation(
  state: CaptureState | undefined,
  t: (key: string) => string,
): { label: string; tone: PillTone } {
  switch (state) {
    case "starting":
      return { label: t("live.capture.starting"), tone: "warn" };
    case "capturing":
    case "reconnected":
      return { label: t("live.capture.capturing"), tone: "accent" };
    case "stopping":
      return { label: t("live.capture.stopping"), tone: "warn" };
    case "device_changed":
      return { label: t("live.capture.deviceChanged"), tone: "warn" };
    case "reconnecting":
      return { label: t("live.capture.reconnecting"), tone: "warn" };
    case "resuming":
      return { label: t("live.capture.resuming"), tone: "warn" };
    case "reconnected":
      return { label: t("live.capture.reconnected"), tone: "good" };
    case "reconnect_failed":
      return { label: t("live.capture.reconnectFailed"), tone: "danger" };
    case "target_process_exited":
      return { label: t("live.capture.targetExited"), tone: "danger" };
    case "error":
      return { label: t("live.capture.error"), tone: "danger" };
    default:
      return { label: t("live.capture.idle"), tone: "muted" };
  }
}

export function LivePage() {
  const { t } = useTranslation();
  const store = useAppStore();
  const { settings, models, translationStatus } = store;
  const streamContainerRef = useRef<HTMLDivElement | null>(null);
  const sourcePickerRef = useRef<HTMLDivElement | null>(null);
  const [overlayActionError, setOverlayActionError] = useState<string | null>(null);
  const [languageError, setLanguageError] = useState<string | null>(null);
  const [translationError, setTranslationError] = useState<string | null>(null);

  const selectedModel = routedModelForSettings(models, settings?.recognitionLanguage);

  const engine = useAsrEngine({
    modelId: selectedModel?.id ?? null,
    onModelsChanged: store.refreshModels,
    onSettingsChanged: store.applySettings,
    onEngineChanged: store.refreshBackendStatus,
  });

  const capture = useLiveCapture({
    confirmedApplicationId: settings?.audio.applicationId ?? null,
    onSelectSource: async (source) => {
      if (!settings) throw toAppError("Settings are still loading.");
      // Selecting a valid supported source immediately makes it the active
      // confirmed source for Live Transcript, Quick Panel and tray actions.
      const savedSource = await store.saveSettings({
        audio: {
          ...settings.audio,
          mode: "application",
          applicationId: source.applicationId,
          applicationName: source.displayName,
          deviceId: null,
          deviceName: null,
        },
      });
      if (savedSource.audio.applicationId === source.applicationId) remember(source);
    },
    onCaptureStarted: () => engine.resetTranscript(),
  });

  useEffect(() => {
    const container = streamContainerRef.current;
    if (container) {
      container.scrollTop = container.scrollHeight;
    }
  }, [engine.transcript.partial?.revision, engine.transcript.finals, engine.transcript.translations]);

  useEffect(() => {
    if (capture.error) return;
    // No-op: capture errors drive the notice; clearing happens via Dismiss.
  }, [capture.error]);

  const mic = useMicrophone(store.appInfo?.version, capture.status, !!capture.busyAction);
  if (!settings || !models || !selectedModel) return null;

  const status = engine.status;
  const captureStatus = capture.status;
  const captureMetrics = capture.metrics;
  const captureState: CaptureState = captureStatus?.state ?? "idle";
  const captureRunning = isActive(captureState);

  const captureErrorState = ["error", "reconnect_failed", "target_process_exited"].includes(
    captureState,
  );
  const capturePres = captureStatePresentation(captureState, t);

  const allSources = capture.sources?.sources ?? [];
  const selectableSources = selectableApplicationSources(allSources);
  const confirmedId = settings.audio.applicationId;
  const confirmedSource = findApplicationSource(allSources, confirmedId);
  const confirmedValid = Boolean(
    confirmedId && confirmedSource && confirmedSource.captureSupported,
  );
  const savedSourceUnavailable = Boolean(confirmedId) && Boolean(capture.sources) && !confirmedValid;
  const selectedSource =
    capture.selectedId && capture.selectedId !== ""
      ? (selectableSources.find((source) => source.applicationId === capture.selectedId) ?? null)
      : null;
  const selectedValid = Boolean(selectedSource);
  const selectedApplicationId = selectedSource?.applicationId ?? null;
  const activeSource =
    (captureRunning && captureStatus?.application) ||
    selectedSource ||
    (confirmedValid ? confirmedSource : null);
  const savedSourceName = confirmedId
    ? friendlyApplicationName(settings.audio.applicationName ?? "")
    : "";
  const sourceLabel = mic.enabled ? (captureRunning ? captureStatus?.microphone?.name : undefined) ?? t("mic.label") : activeSource
    ? friendlyApplicationName(activeSource)
    : savedSourceName;
  const selectedDisplaySource =
    selectedSource ?? (confirmedValid ? confirmedSource : null);
  const selectedDisplayName = selectedDisplaySource
    ? friendlyApplicationName(selectedDisplaySource)
    : "";

  const licenseAccepted = isModelLicenseAccepted(selectedModel, settings);
  const modelUnavailable =
    !selectedModel.inferenceSupported || !selectedModel.installed || !licenseAccepted;
  const asrState = status?.state ?? "unloaded";
  const asrError = asrState === "error";
  const asrLoading = ["loading_runtime", "loading_model", "stopping"].includes(asrState);

  const captureError = capture.error ?? captureErrorToAppError(captureStatus?.lastError ?? null);
  const engineError = engine.error ?? (status?.lastError
    ? {
        code: status.lastError.code,
        message: t("errors.asr_failed"),
      }
    : null);
  const activeError = engineError ?? captureError;

  const overlayVisible = Boolean(store.overlay?.visible);

  async function handleSelectSource(applicationId: string) {
    if (!applicationId) return;
    await capture.selectSource(applicationId);
  }

  async function handleRecognitionLanguageChange(value: string) {
    if (!settings) return;
    const next = normalizeRecognitionLanguage(value);
    if (next === normalizeRecognitionLanguage(settings.recognitionLanguage)) return;
    if (captureRunning) {
      setLanguageError(t("recognitionLanguage.recordingLock"));
      return;
    }
    setLanguageError(null);
    try {
      const saved = await store.saveSettings({ recognitionLanguage: next });
      if (settings.translationEnabled && !saved.translationEnabled) setTranslationError(t("translation.paused"));
      else setTranslationError(null);
    } catch (cause) {
      setLanguageError(toAppError(cause).message);
    }
  }

  function handleSourceListKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    const items = Array.from(
      event.currentTarget.querySelectorAll<HTMLButtonElement>(".source-item:not(:disabled)"),
    );
    if (items.length === 0) return;
    const currentIndex = items.indexOf(document.activeElement as HTMLButtonElement);
    let nextIndex = currentIndex;
    if (event.key === "ArrowDown") nextIndex = currentIndex < 0 ? 0 : (currentIndex + 1) % items.length;
    else if (event.key === "ArrowUp") nextIndex = currentIndex <= 0 ? items.length - 1 : currentIndex - 1;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = items.length - 1;
    event.preventDefault();
    items[nextIndex]?.focus();
  }

  function focusSourceSelector() {
    setOverlayActionError(null);
    const focusable = sourcePickerRef.current?.querySelector<HTMLButtonElement>(
      "button.source-item:not(:disabled), button.source-refresh-action:not(:disabled)",
    );
    focusable?.focus();
    void capture.refreshSources();
  }

  async function handleToggleOverlay() {
    if (overlayVisible) {
      await store.hideOverlay();
    } else {
      await store.showOverlay();
    }
  }

  async function openSubtitleSettings() {
    try {
      await openSettingsSection("subtitles");
    } catch (cause) {
      setOverlayActionError(toAppError(cause).message);
    }
  }

  async function openModelSettings(modelId?: string) {
    try {
      await openSettingsSection("models", modelId);
    } catch (cause) {
      setOverlayActionError(toAppError(cause).message);
    }
  }

  async function handleTranslationToggle(enabled: boolean) {
    if (!settings) return;
    setTranslationError(null);
    if (enabled && !translationStatus?.available) {
      setTranslationError(t("translation.unavailableHint"));
      return;
    }
    try {
      await store.saveSettings({ translationEnabled: enabled });
    } catch (cause) {
      setTranslationError(toAppError(cause).message);
    }
  }

  async function handleTranslationDisplayModeChange(mode: TranslationDisplayMode) {
    if (!settings) return;
    setTranslationError(null);
    try {
      await store.saveSettings({ subtitleDisplayMode: mode });
    } catch (cause) {
      setTranslationError(toAppError(cause).message);
    }
  }

  async function retryOrOpenDiagnostics() {
    await engine.refreshStatus();
    store.setPage("dashboard");
  }

  let primary: {
    label: string;
    disabled: boolean;
    loading: boolean;
    run: () => void | Promise<void>;
  };
  if (captureRunning) {
    primary = {
      label: t(mic.test ? "mic.cancel" : "live.simple.stopListening"),
      disabled: captureState === "stopping" || capture.busyAction === "stop" || (!mic.enabled && capture.busyAction !== null),
      loading: capture.busyAction === "stop",
      run: async () => {
        await capture.stopLive();
      },
    };
  } else if (mic.enabled && !mic.ready) {
    primary = { label: t("mic.start"), disabled: true, loading: false, run: () => {} };
  } else if (!mic.enabled && !selectedValid) {
    primary = {
      label: t("live.simple.selectSourceFirst"),
      disabled: capture.busyAction !== null,
      loading: false,
      run: focusSourceSelector,
    };
  } else if (modelUnavailable) {
    primary = {
      label: t("live.simple.openModelManager"),
      disabled: false,
      loading: false,
      run: openModelSettings,
    };
  } else if (asrError) {
    primary = {
      label: t("live.simple.retryDiagnostics"),
      disabled: false,
      loading: false,
      run: retryOrOpenDiagnostics,
    };
  } else if (asrLoading) {
    primary = { label: t("live.simple.modelLoading"), disabled: true, loading: false, run: () => {} };
  } else {
    primary = {
      label: t(mic.enabled ? "mic.start" : "live.simple.startListening"),
      disabled: capture.busyAction !== null || capture.busyAction === "start",
      loading: capture.busyAction === "start",
      run: async () => {
        if (mic.enabled && !mic.confirmedDevice) return;
        const started = await capture.startLive(mic.confirmedDevice);
        if (mic.enabled && !started) mic.revoke();
      },
    };
  }

  const liveSession = capture.sessionEvent;
  const liveSessionPres = liveSession ? sessionStatusPresentation(liveSession.status) : null;
  const transcriptHasContent =
    engine.transcript.finals.length > 0 || engine.transcript.partial !== null;
  const friendlyActiveName = sourceLabel || t("live.transcriptPlaceholderApp");
  const recognitionLanguage = normalizeRecognitionLanguage(settings.recognitionLanguage);
  const translationRoute = translationRouteForLanguage(recognitionLanguage);
  const translationEnabled = Boolean(settings.translationEnabled);
  const translationAvailable = Boolean(translationStatus?.available);
  const translationToggleDisabled = isTranslationToggleDisabled(
    translationEnabled,
    translationAvailable,
  );
  const missingTranslationModels = [
    ...(translationStatus?.missingModels ?? []),
    ...(translationStatus?.corruptModels ?? []),
  ];
  const translationDisplayMode = normalizeTranslationDisplayMode(
    settings.subtitleDisplayMode,
  );

  return (
    <div className="live-page live-page--simple">
      <section className="card live-workflow">
        <div className="live-workflow__source" ref={sourcePickerRef}>
          {mic.controls}
          {mic.enabled ? (captureRunning && <InputMeter metrics={captureMetrics} />) : <>
          <div className="live-picker-heading">
            <span className="field__label">{t("live.simple.sourceLabel")}</span>
            {captureRunning && (
              <span className="action-hint">{t("live.simple.sourceChangedNotice")}</span>
            )}
          </div>
          <div className="live-source-picker">
            <div className="source-picker__list-panel">
              <div className="source-picker__panel-head">
                <span className="source-picker__panel-title">
                  {t("live.simple.availableApplications")}
                </span>
                {selectableSources.length > 0 && (
                  <span className="source-picker__count" aria-hidden="true">
                    {selectableSources.length}
                  </span>
                )}
              </div>
              {!capture.sources ? (
                <div className="source-empty source-empty--loading">
                  <span>{t("live.simple.sourcesLoading")}</span>
                </div>
              ) : selectableSources.length === 0 ? (
                <div className="source-empty">
                  <span className="source-empty__icon" aria-hidden="true">
                    <Icon name="wave" size={18} />
                  </span>
                  <strong>{t("live.simple.noApplicationsAvailable")}</strong>
                  <p>{t("live.simple.startPlaybackToDiscover")}</p>
                  <Button
                    size="sm"
                    variant="secondary"
                    className="source-refresh-action"
                    loading={capture.refreshing}
                    disabled={captureRunning || capture.busyAction !== null}
                    onClick={() => void capture.refreshSources()}
                  >
                    <Icon name="refresh" size={14} />
                    {t("live.simple.refresh")}
                  </Button>
                </div>
              ) : (
                <div
                  className="source-list"
                  role="listbox"
                  aria-label={t("live.simple.availableApplications")}
                  onKeyDown={handleSourceListKeyDown}
                >
                  {orderRecent(selectableSources).map((source) => {
                    const friendlyName = friendlyApplicationName(source) + (recentRank(source) < 5 ? " · " + t("lite.recent") : "");
                    const selected = selectedApplicationId === source.applicationId;
                    return (
                      <button
                        key={source.applicationId}
                        type="button"
                        role="option"
                        aria-selected={selected}
                        className={`source-item${selected ? " source-item--selected" : ""}`}
                        disabled={captureRunning || capture.busyAction !== null}
                        onClick={() => void handleSelectSource(source.applicationId)}
                      >
                        <span className="source-item__icon" aria-hidden="true">
                          {applicationBadgeText(source)}
                        </span>
                        <span className="source-item__name">{friendlyName}</span>
                        {selected && (
                          <span className="source-item__check" aria-hidden="true">
                            <Icon name="check" size={15} />
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            <div className="source-picker__detail-panel">
              <div className="source-picker__panel-head">
                <span className="source-picker__panel-title">
                  {t("live.simple.selectedSource")}
                </span>
                <Button
                  size="sm"
                  variant="secondary"
                  className="source-refresh-action"
                  loading={capture.refreshing}
                  disabled={captureRunning || capture.busyAction !== null}
                  title={t("live.simple.refreshSources")}
                  onClick={() => void capture.refreshSources()}
                >
                  <Icon name="refresh" size={14} />
                  {t("live.simple.refresh")}
                </Button>
              </div>

              {!capture.sources ? (
                <p className="action-hint">{t("live.simple.sourcesLoading")}</p>
              ) : savedSourceUnavailable ? (
                <div className="source-detail source-detail--unavailable" role="status">
                  <div className="source-detail__title-row">
                    <strong className="source-detail__name">
                      {savedSourceName || t("live.noApplicationSelected")}
                    </strong>
                    <StatusPill tone="warn" dot={false}>
                      {t("live.simple.unavailable")}
                    </StatusPill>
                  </div>
                  <span className="source-detail__status-label">
                    {t("live.simple.previouslySelectedUnavailable")}
                  </span>
                  <p>{t("live.simple.sourceUnavailable")}</p>
                </div>
              ) : selectedDisplaySource ? (
                <div className="source-detail">
                  <div className="source-detail__title-row">
                    <strong className="source-detail__name">{selectedDisplayName}</strong>
                    <StatusPill tone="good" dot={false}>
                      {t("live.simple.ready")}
                    </StatusPill>
                  </div>
                  <span className="source-detail__status-label">
                    {t("live.simple.selectedSource")}
                  </span>
                </div>
              ) : (
                <div className="source-detail source-detail--empty">
                  <div className="source-detail__title-row">
                    <strong className="source-detail__name">
                      {t("live.noApplicationSelected")}
                    </strong>
                    <StatusPill tone="muted" dot={false}>
                      {t("dashboard.v2.noSource")}
                    </StatusPill>
                  </div>
                  <p>{t("live.simple.noSource")}</p>
                </div>
              )}

              <div className="source-detail__capture-row">
                <StatusPill tone={capturePres.tone}>{capturePres.label}</StatusPill>
                {captureRunning ? <InputMeter metrics={captureMetrics} /> : <span className="live-scope-hint">
                  <Icon name="shield" size={13} />
                  {t("live.simple.sourceScopeHint")}
                </span>}
              </div>
            </div>
          </div>
          </>}
        </div>

        <div className="live-workflow__actions">
          <button
            type="button"
            className="live-primary-action"
            disabled={primary.disabled}
            onClick={() => void primary.run()}
          >
            <Icon name="live" size={18} />
            <span>{primary.label}</span>
          </button>
          <Button
            variant="secondary"
            className="live-subtitle-toggle"
            onClick={() => void handleToggleOverlay()}
          >
            <Icon name="monitor" size={17} />
            {overlayVisible ? t("live.simple.hideSubtitles") : t("live.simple.showSubtitles")}
          </Button>
        </div>

        <div className="live-workflow__status">
          <div className="live-workflow__status-left">
            <span className="live-source-name">
              {sourceLabel || t("live.noApplicationSelected")}
            </span>
            {liveSessionPres && (
              <StatusPill tone={liveSessionPres.tone} dot={false}>
                {liveSessionPres.label}
              </StatusPill>
            )}
          </div>
          <div className="live-workflow__status-right">
            <span>
              {overlayVisible
                ? t("live.simple.subtitlesVisible")
                : t("live.simple.subtitlesHidden")}
            </span>
            <button
              type="button"
              className="link-button"
              onClick={() => void openSubtitleSettings()}
            >
              {t("live.simple.openSubtitleSettings")}
            </button>
          </div>
        </div>
        <p className="action-hint live-subtitle-hint">{t("live.simple.subtitlesHint")}</p>
        {modelUnavailable && (
          <div className="notice notice--soft compact-notice live-language-notice" role="status">
            <Icon name="alert" size={15} />
            <span>
              {t("recognitionLanguage.missingModel", {
                language: recognitionLanguageDisplayName(recognitionLanguage, t),
                model: selectedModel.name,
              })}
            </span>
            <button
              type="button"
              className="link-button"
              onClick={() => void openModelSettings()}
            >
              {t("live.simple.openModelManager")}
            </button>
          </div>
        )}
        {languageError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <span>{languageError}</span>
            <Button size="sm" variant="ghost" onClick={() => setLanguageError(null)}>
              {t("common.dismiss")}
            </Button>
          </div>
        )}
        {!translationRoute.supported && (
          <div className="notice notice--soft compact-notice" role="status">
            <Icon name="alert" size={15} />
            <span>
              {t("translation.languageNotAvailable", {
                language: recognitionLanguageDisplayName(recognitionLanguage, t),
              })}
            </span>
          </div>
        )}
        {translationRoute.supported &&
          !translationRoute.passthrough &&
          translationStatus &&
          !translationAvailable && (
            <div className="notice notice--soft compact-notice" role="status">
              <Icon name="alert" size={15} />
              <span>
                {translationProblem(translationStatus, t)}
              </span>
              {missingTranslationModels.map((modelId) => (
                <button
                  key={modelId}
                  type="button"
                  className="link-button"
                  onClick={() => void openModelSettings(modelId)}
                >
                  {t("translation.openModelEntry", { model: modelId })}
                </button>
              ))}
              {missingTranslationModels.length === 0 && (
                <button
                  type="button"
                  className="link-button"
                  onClick={() => void openModelSettings()}
                >
                  {t("live.simple.openModelManager")}
                </button>
              )}
            </div>
          )}
        {translationError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <span>{translationError}</span>
            <Button size="sm" variant="ghost" onClick={() => setTranslationError(null)}>
              {t("common.dismiss")}
            </Button>
          </div>
        )}
        {overlayActionError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <span>{overlayActionError}</span>
          </div>
        )}
      </section>

      {activeError && (
        <div className="notice notice--danger live-error" role="alert">
          <Icon name="alert" size={15} />
          <div className="live-error__body">
            <strong>{activeError.code}</strong>
            <span>{activeError.message}</span>
          </div>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              capture.clearError();
              engine.clearError();
            }}
          >
            {t("common.dismiss")}
          </Button>
        </div>
      )}

      <section className="card live-summary-card">
        <div className="live-summary-item">
          <span>{t("live.simple.sourceLabel")}</span>
          <strong>{sourceLabel || t("live.noApplicationSelected")}</strong>
        </div>
        <div className="live-summary-item">
          <span>{t("live.simple.session")}</span>
          <strong>
            {liveSession
              ? liveSession.title
              : captureRunning
                ? t("live.recordingSession")
                : t("live.simple.noActiveSession")}
          </strong>
        </div>
        <div className="live-summary-item">
          <span>{t("live.simple.duration")}</span>
          <strong>{formatDurationMs(captureMetrics?.capturedDurationMs ?? 0)}</strong>
        </div>
        <div className="live-summary-item">
          <span>{t("live.simple.segments")}</span>
          <strong>{liveSession?.segmentCount ?? engine.transcript.finals.length}</strong>
        </div>
      </section>

      <section className="card transcript-card live-transcript-card">
        <header className="transcript-card__header">
          <div>
            <div className="eyebrow">{t("live.simple.transcriptEyebrow")}</div>
            <h2 className="card__title">{t("live.simple.transcriptTitle")}</h2>
          </div>
          <div className="transcript-card__header-side">
            <label className="recognition-language-select">
              <span>{t("recognitionLanguage.label")}</span>
              <select
                className="select recognition-language-select__control"
                aria-label={t("recognitionLanguage.label")}
                value={recognitionLanguage}
                disabled={captureRunning || capture.busyAction !== null}
                title={
                  captureRunning
                    ? t("recognitionLanguage.recordingLock")
                    : t("recognitionLanguage.appliesNextSession")
                }
                onChange={(event) =>
                  void handleRecognitionLanguageChange(event.target.value)
                }
              >
                {RECOGNITION_LANGUAGE_CODES.map((code) => (
                  <option key={code} value={code}>
                    {t(`recognitionLanguage.${code}`)}
                  </option>
                ))}
              </select>
            </label>
            <span className="recognition-language-hint">
              {captureRunning
                ? t("recognitionLanguage.recordingLock")
                : t("recognitionLanguage.appliesNextSession")}
            </span>
            <div className="live-translation-controls">
              <Toggle
                label={t("translation.toggle")}
                description={t("translation.toggleHint")}
                checked={translationEnabled}
                disabled={translationToggleDisabled}
                onChange={(enabled) => void handleTranslationToggle(enabled)}
              />
              {translationEnabled && (
                <div className="live-translation-mode">
                  <span className="field__label">{t("translation.displayMode")}</span>
                  <SegmentedControl<TranslationDisplayMode>
                    ariaLabel={t("translation.displayMode")}
                    value={translationDisplayMode}
                    onChange={(mode) =>
                      void handleTranslationDisplayModeChange(mode)
                    }
                    options={[
                      { value: "original", label: t("translation.modeOriginal") },
                      { value: "bilingual", label: t("translation.modeBilingual") },
                      { value: "translation", label: t("translation.modeTranslation") },
                    ]}
                  />
                </div>
              )}
            </div>
            <div className="transcript-card__legend">
              <span className="legend-item">
                <span className="legend-swatch legend-swatch--partial" />
                {t("live.provisional")}
              </span>
              <span className="legend-item">
                <span className="legend-swatch legend-swatch--final" />
                {t("dashboard.confirmed")}
              </span>
            </div>
          </div>
        </header>

        <div className="transcript-stage">
          <div className="transcript-stage__glow" aria-hidden="true" />
          {transcriptHasContent ? (
            <div className="transcript-stream" ref={streamContainerRef}>
              {engine.transcript.finals[0]?.segmentIndex > 0 && <p>{t("translation.recentOnly")}</p>}
              {engine.transcript.finals.map((event) => {
                const translationEvent = engine.transcript.translations[event.segmentId];
                const displayed = segmentDisplayTexts(
                  event.text,
                  translationEvent,
                  translationEnabled,
                  translationDisplayMode,
                  true,
                );
                return (
                  <article
                    key={event.segmentId}
                    className="transcript-segment transcript-segment--final"
                  >
                    <div className="transcript-segment__meta">
                      <StatusPill tone="good">{t("dashboard.confirmed")}</StatusPill>
                      <span>{formatSegmentRange(event.startMs, event.endMs)}</span>
                    </div>
                    {displayed.lines.map((line, index) => (
                      <p
                        key={index}
                        className={
                          index === 0
                            ? "transcript-segment__text"
                            : "transcript-segment__text transcript-segment__translation"
                        }
                      >
                        {line}
                      </p>
                    ))}
                    {translationEnabled && translationEvent?.status === "failed" && (
                      <span className="live-translation-failed">
                        {t("translation.segmentFailed")}
                      </span>
                    )}
                  </article>
                );
              })}
              {engine.transcript.partial && (
                <article className="transcript-segment transcript-segment--partial">
                  <div className="transcript-segment__meta">
                    <StatusPill tone="accent">{t("live.provisional")}</StatusPill>
                    <span>
                      {formatSegmentRange(
                        engine.transcript.partial.startMs,
                        engine.transcript.partial.endMs,
                      )}
                    </span>
                  </div>
                  {segmentDisplayTexts(
                    engine.transcript.partial.text,
                    engine.transcript.translations[engine.transcript.partial.segmentId],
                    translationEnabled,
                    translationDisplayMode,
                    false,
                  ).lines.map((line, index) => (
                    <p key={index} className={index === 0 ? "transcript-segment__text" : "transcript-segment__text transcript-segment__translation"}>
                      {line}
                      {index === 0 && <span className="transcript-caret" aria-hidden="true" />}
                    </p>
                  ))}
                </article>
              )}
            </div>
          ) : (
            <div className="transcript-empty">
              <div className="transcript-empty__wave" aria-hidden="true">
                {[22, 42, 66, 38, 78, 54, 30, 62, 44, 26].map((height, index) => (
                  <span
                    key={index}
                    style={{ height: `${height}%`, animationDelay: `${index * 110}ms` }}
                  />
                ))}
              </div>
              <h3>
                {captureRunning
                  ? t("live.simple.listeningIn", { app: friendlyActiveName })
                  : captureErrorState
                    ? t("live.simple.stoppedTitle")
                    : t("live.simple.emptyTitle")}
              </h3>
              <p>
                {captureRunning
                  ? t("live.overlayContinue")
                  : captureErrorState
                    ? t("live.simple.stoppedCopy")
                    : t("live.simple.emptyCopy")}
              </p>
            </div>
          )}
          <div className="transcript-stage__footer">
            <span className="transcript-stage__hint">
              <Icon name="shield" size={14} />
              {captureRunning ? t("live.localLoopbackHint") : t("live.localOnlyHint")}
            </span>
            <span className="transcript-stage__hint">
              {captureRunning && captureStatus?.sessionId
                ? `Session ${shortId(captureStatus.sessionId)}`
                : t("live.simple.noActiveSession")}
            </span>
          </div>
        </div>
      </section>
    </div>
  );
}
