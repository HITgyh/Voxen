import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill, type PillTone } from "../../components/StatusPill";
import { useAsrEngine } from "../../hooks/useAsrEngine";
import { friendlyApplicationName } from "../../services/applicationNames";
import { findApplicationSource } from "../../services/applicationSelection";
import {
  formatBytes,
  formatDateTime,
  formatDecimal,
  formatDurationMs,
  formatLatencyMs,
} from "../../services/format";
import {
  isModelLicenseAccepted,
  routedModelForSettings,
} from "../../services/recognitionLanguages";
import {
  getActiveSession,
  getCaptureStatus,
  listCaptureSources,
  openSettingsSection,
  type ApplicationSource,
  type AsrState,
  type CaptureMetrics,
  type CaptureSourcesResponse,
  type CaptureState,
  type CaptureStatus,
  type LiveAsrMetrics,
  type SessionEvent,
} from "../../services/tauri";
import { useAppStore } from "../../stores/AppStore";
import { sessionStatusPresentation } from "../history/sessionStatus";

const RUNNING_STATES: CaptureState[] = [
  "starting",
  "capturing",
  "stopping",
  "device_changed",
  "reconnecting",
  "resuming",
  "reconnected",
];

function asrStateLabel(state: AsrState | undefined, t: (key: string) => string): string {
  switch (state) {
    case "loading_runtime":
      return t("live.state.loadingRuntime");
    case "loading_model":
      return t("live.state.loadingModel");
    case "ready":
      return t("live.state.ready");
    case "streaming":
      return t("live.state.streaming");
    case "stopping":
      return t("live.state.stopping");
    case "error":
      return t("live.state.error");
    case "unloaded":
      return t("live.state.unloaded");
    default:
      return t("live.state.checking");
  }
}

function captureStateLabel(state: CaptureState, t: (key: string) => string): string {
  switch (state) {
    case "starting":
      return t("live.capture.starting");
    case "capturing":
      return t("live.capture.capturing");
    case "stopping":
      return t("live.capture.stopping");
    case "device_changed":
      return t("live.capture.deviceChanged");
    case "reconnecting":
      return t("live.capture.reconnecting");
    case "resuming":
      return t("live.capture.resuming");
    case "reconnected":
      return t("live.capture.reconnected");
    case "reconnect_failed":
      return t("live.capture.reconnectFailed");
    case "target_process_exited":
      return t("live.capture.targetExited");
    case "error":
      return t("live.capture.error");
    default:
      return t("live.capture.idle");
  }
}

function captureTone(state: CaptureState): PillTone {
  if (["error", "reconnect_failed", "target_process_exited"].includes(state)) return "danger";
  if (["starting", "stopping", "device_changed", "reconnecting", "resuming"].includes(state)) {
    return "warn";
  }
  if (["capturing", "reconnected"].includes(state)) return "accent";
  return "muted";
}

function asrTone(state: AsrState | undefined): PillTone {
  if (state === "error") return "danger";
  if (state === "ready" || state === "streaming") return "good";
  if (state === "loading_model" || state === "loading_runtime" || state === "stopping") return "warn";
  return "muted";
}

function DiagRow({
  label,
  value,
  hint,
}: {
  label: string;
  value: string;
  hint?: string;
}) {
  return (
    <div className="diag-row">
      <span className="diag-row__label">{label}</span>
      <div className="diag-row__value">
        <strong>{value}</strong>
        {hint && <span className="diag-row__hint">{hint}</span>}
      </div>
    </div>
  );
}

function formatAudioFormat(
  format: { sampleRate: number; channels: number; sampleFormat: string } | null | undefined,
  t: (key: string, options?: Record<string, unknown>) => string,
): string {
  if (!format) return "—";
  const rate = format.sampleRate % 1000 === 0 ? format.sampleRate / 1000 : format.sampleRate / 1000;
  return t("dashboard.v2.diag.captureFormatValue", {
    rate,
    channels: format.channels,
    format: format.sampleFormat.toUpperCase(),
  });
}

export function DashboardPage() {
  const { t } = useTranslation();
  const store = useAppStore();
  const { appInfo, environment, backendStatus, settings, storageInfo, models, sessions } = store;

  const selectedModel = routedModelForSettings(models, settings?.recognitionLanguage);

  const engine = useAsrEngine({
    modelId: selectedModel?.id ?? null,
    onModelsChanged: store.refreshModels,
    onSettingsChanged: store.applySettings,
    onEngineChanged: store.refreshBackendStatus,
  });

  const [captureStatus, setCaptureStatus] = useState<CaptureStatus | null>(null);
  const [captureMetrics, setCaptureMetrics] = useState<CaptureMetrics | null>(null);
  const [liveMetrics, setLiveMetrics] = useState<LiveAsrMetrics | null>(null);
  const [sessionEvent, setSessionEvent] = useState<SessionEvent | null>(null);
  const [sourcesResponse, setSourcesResponse] = useState<CaptureSourcesResponse | null>(null);
  const [wavPath, setWavPath] = useState("");
  const [realtimePaced, setRealtimePaced] = useState(true);
  const lastRecoveryRef = useRef<number | null>(null);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void (async () => {
      try {
        const [snapshot, activeSession, sources] = await Promise.all([
          getCaptureStatus(),
          getActiveSession(),
          listCaptureSources(),
        ]);
        if (!disposed) {
          setCaptureStatus(snapshot.status);
          setCaptureMetrics(snapshot.metrics);
          setSessionEvent(activeSession);
          setSourcesResponse(sources);
        }
      } catch {
        // Dashboard diagnostics can still load once state is available via events.
      }
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };
      await register<CaptureStatus>("capture-status", (next) => {
        setCaptureStatus(next);
        const recoveryAt = next.recovery?.notificationTimestampMs ?? null;
        const needsEndpointRefresh =
          recoveryAt !== lastRecoveryRef.current ||
          ["device_changed", "reconnecting", "reconnected"].includes(next.state) ||
          ["idle", "error", "reconnect_failed", "target_process_exited"].includes(next.state);
        if (needsEndpointRefresh) {
          lastRecoveryRef.current = recoveryAt;
          void listCaptureSources()
            .then((sources) => {
              if (!disposed) setSourcesResponse(sources);
            })
            .catch(() => {});
        }
      });
      await register<CaptureMetrics>("capture-metrics", (next) => setCaptureMetrics(next));
      await register<LiveAsrMetrics>("live-asr-metrics", (next) => setLiveMetrics(next));
      await register<SessionEvent>("session-event", (next) => setSessionEvent(next));
    })();
    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, []);

  const savedSource = useMemo<ApplicationSource | null>(
    () => findApplicationSource(sourcesResponse?.sources, settings?.audio.applicationId),
    [sourcesResponse, settings?.audio.applicationId],
  );
  const savedSourceValid = Boolean(settings?.audio.applicationId && savedSource?.captureSupported);
  const activeSource = useMemo<ApplicationSource | null>(() => {
    if (
      captureStatus?.application &&
      RUNNING_STATES.includes(captureStatus.state)
    ) {
      return captureStatus.application;
    }
    if (savedSourceValid) return savedSource;
    return null;
  }, [captureStatus, savedSource, savedSourceValid]);

  if (!appInfo || !environment || !settings || !models || !storageInfo || !selectedModel) {
    return null;
  }

  const asrState = engine.status?.state;
  const captureState: CaptureState = captureStatus?.state ?? "idle";
  const captureRunning = RUNNING_STATES.includes(captureState);
  const captureErrorState = ["error", "reconnect_failed", "target_process_exited"].includes(captureState);
  const gpu = environment.gpus[0];
  const licenseAccepted = isModelLicenseAccepted(selectedModel, settings);
  const modelStatus = !selectedModel.inferenceSupported
    ? t("dashboard.v2.modelUnsupported")
    : !selectedModel.installed
      ? t("dashboard.v2.modelMissing")
      : !licenseAccepted
        ? t("dashboard.v2.modelLicenseNeeded")
        : engine.status?.modelReady && engine.status.modelId === selectedModel.id
          ? t("dashboard.v2.modelReady")
          : t("dashboard.v2.modelInstalled");
  const modelTone: PillTone =
    modelStatus === t("dashboard.v2.modelReady")
      ? "good"
      : modelStatus === t("dashboard.v2.modelMissing") || modelStatus === t("dashboard.v2.modelUnsupported")
        ? "warn"
        : modelStatus === t("dashboard.v2.modelLicenseNeeded")
          ? "warn"
          : "good";
  const configuredSource = friendlyApplicationName(
    activeSource ?? (savedSourceValid ? savedSource : null) ?? settings.audio.applicationName ?? "",
  );
  const sourceUnavailable =
    Boolean(settings.audio.applicationId) &&
    Boolean(sourcesResponse) &&
    !savedSourceValid;
  const activeSession =
    sessionEvent &&
    (captureRunning || sessionEvent.sessionId === captureStatus?.sessionId)
      ? sessionEvent
      : null;
  const activeSessionPres = activeSession
    ? sessionStatusPresentation(activeSession.status)
    : null;

  const overallError =
    asrState === "error" ||
    captureErrorState ||
    Boolean(engine.error) ||
    Boolean(captureStatus?.lastError && captureErrorState);
  const setupNeeded =
    !settings.audio.applicationId ||
    sourceUnavailable ||
    !selectedModel.installed ||
    !licenseAccepted ||
    !selectedModel.inferenceSupported;
  const overall = overallError
    ? {
        tone: "danger" as PillTone,
        label: t("dashboard.v2.overallError"),
        hint: t("dashboard.v2.overallErrorHint"),
      }
    : setupNeeded
      ? {
          tone: "warn" as PillTone,
          label: t("dashboard.v2.overallSetupNeeded"),
          hint: t("dashboard.v2.overallSetupHint"),
        }
      : {
          tone: "good" as PillTone,
          label: t("dashboard.v2.overallReady"),
          hint: t("dashboard.v2.overallReadyHint"),
        };

  const recovery = captureStatus?.recovery ?? null;
  const runtime = engine.status?.runtime;
  const vad = captureMetrics?.vad;
  const hasLiveMetrics = Boolean(liveMetrics || engine.metrics);
  const rtfValue = liveMetrics?.totalRtf ?? engine.metrics?.rtf ?? null;
  const firstTextValue =
    liveMetrics?.firstTextLatencyMs ?? engine.metrics?.firstTextLatencyMs ?? null;
  const finalizationValue =
    liveMetrics?.finalizationLatencyMs ?? engine.metrics?.finalizationLatencyMs ?? null;
  const engineErrorText =
    engine.error?.message ??
    engine.status?.lastError?.message ??
    t("dashboard.v2.diag.none");

  const engineWorking =
    engine.busyAction !== null ||
    ["loading_runtime", "loading_model", "streaming", "stopping"].includes(asrState ?? "");
  const wavStopAvailable =
    engine.started !== null &&
    (asrState === "streaming" ||
      asrState === "stopping" ||
      asrState === "loading_runtime" ||
      asrState === "loading_model" ||
      Boolean(engine.status?.activeSessionId) ||
      engine.busyAction === "start");
  const wavStartDisabledReason =
    !selectedModel.inferenceSupported
      ? t("live.modelUnsupportedInference")
      : !selectedModel.installed
        ? t("live.downloadVerifyFirst")
        : !licenseAccepted
          ? t("live.acceptLicenseFirst")
          : !wavPath.trim()
            ? t("live.chooseWav")
            : engineWorking
              ? t("live.waitAsrOp")
              : null;
  const wavStartDisabled = Boolean(wavStartDisabledReason);

  async function handleBrowse() {
    const picked = await engine.pickWav();
    if (picked) setWavPath(picked);
  }

  async function handleWavStart() {
    await engine.startWav(wavPath.trim(), realtimePaced);
  }

  async function handleWavStop() {
    await engine.stop();
  }

  async function openSection(section: string) {
    try {
      await openSettingsSection(section);
    } catch {
      // Settings navigation is handled by the main window; ignore transient errors.
    }
  }

  const transcript = engine.transcript;

  const technicalErrors: Array<{ origin: string; code: string; message: string }> = [];
  const pushTechnicalError = (origin: string, code: string, message: string) => {
    if (!message) return;
    if (technicalErrors.some((item) => item.code === code && item.message === message)) return;
    technicalErrors.push({ origin, code, message });
  };
  if (engine.status?.lastError) {
    pushTechnicalError(
      t("dashboard.v2.errorOriginAsr"),
      engine.status.lastError.code,
      engine.status.lastError.message,
    );
  }
  if (engine.error) {
    pushTechnicalError(t("dashboard.v2.errorOriginAsr"), engine.error.code, engine.error.message);
  }
  if (captureStatus?.lastError) {
    pushTechnicalError(
      t("dashboard.v2.errorOriginCapture"),
      captureStatus.lastError.code,
      captureStatus.lastError.message,
    );
  }

  return (
    <div className="dashboard dashboard-v2">
      <section className="card dashboard-overview">
        <div className="dashboard-overview__main">
          <div>
            <div className="eyebrow">{t("dashboard.v2.eyebrow")}</div>
            <h2 className="dashboard-overview__title">{t("dashboard.v2.title")}</h2>
            <p className="dashboard-overview__copy">{t("dashboard.v2.subtitle")}</p>
          </div>
          <div className="dashboard-overview__overall">
            <StatusPill tone={overall.tone}>{overall.label}</StatusPill>
            <span>{overall.hint}</span>
            <div className="inline-actions">
              <Button size="sm" variant="primary" onClick={() => store.setPage("transcription")}>
                <Icon name="live" size={14} />
                {t("dashboard.v2.diag.openLive")}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void openSection("models")}>
                <Icon name="folder" size={14} />
                {t("dashboard.v2.diag.openModels")}
              </Button>
            </div>
          </div>
        </div>
        {technicalErrors.length > 0 && (
          <details className="dashboard-error-details">
            <summary>
              <span className="dashboard-error-details__summary">
                <Icon name="alert" size={14} />
                {t("dashboard.v2.errorDetails")}
                <span className="dashboard-error-details__count">{technicalErrors.length}</span>
              </span>
              <Icon name="chevronRight" size={14} />
            </summary>
            <div className="dashboard-error-details__body">
              {technicalErrors.map((error, index) => (
                <div className="dashboard-error-detail" key={`${error.code}-${index}`}>
                  <div className="dashboard-error-detail__meta">
                    <span>{error.origin}</span>
                    <code>{error.code}</code>
                  </div>
                  <pre className="dashboard-error-detail__message">{error.message}</pre>
                </div>
              ))}
            </div>
          </details>
        )}
      </section>

      <section className="dashboard-status-grid" aria-label={t("dashboard.v2.eyebrow")}>
        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.asrEngine")}</span>
            <StatusPill tone={asrTone(asrState)} dot={false}>
              {asrStateLabel(asrState, t)}
            </StatusPill>
          </div>
          <div className="status-card__value">{selectedModel.name}</div>
          <div className="status-card__meta">
            {(engine.status?.activeBackend ?? settings.inference.backend).toString().toUpperCase()}
            {engine.status?.runtimeVersion ? ` · ${engine.status.runtimeVersion}` : ""}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.model")}</span>
            <StatusPill tone={modelTone} dot={false}>
              {modelStatus}
            </StatusPill>
          </div>
          <div className="status-card__value">{selectedModel.name}</div>
          <div className="status-card__meta">
            {selectedModel.quantization} · {formatBytes(selectedModel.sizeBytes)}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.backend")}</span>
            <StatusPill tone={environment.cudaDeviceDetected ? "accent" : "muted"} dot={false}>
              {backendStatus?.effective === "cuda" ? "CUDA" : "CPU"}
            </StatusPill>
          </div>
          <div className="status-card__value">{gpu ? gpu.name : t("dashboard.noNvidiaGpu")}</div>
          <div className="status-card__meta">
            {gpu
              ? `${formatBytes(gpu.memoryBytes)} · ${gpu.driverVersion || "—"}`
              : t("dashboard.v2.card.backend")}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.capture")}</span>
            <StatusPill tone={captureTone(captureState)} dot={false}>
              {captureStateLabel(captureState, t)}
            </StatusPill>
          </div>
          <div className="status-card__value">
            {configuredSource || t("dashboard.v2.noSource")}
          </div>
          <div className="status-card__meta">
            {captureRunning
              ? `${t("live.simple.duration")} ${formatDurationMs(captureMetrics?.capturedDurationMs ?? 0)}`
              : t("dashboard.v2.captureIdle")}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.source")}</span>
            <StatusPill tone={sourceUnavailable ? "warn" : activeSource ? "good" : "muted"} dot={false}>
              {sourceUnavailable
                ? t("live.simple.unavailable")
                : activeSource
                  ? t("dashboard.confirmed")
                  : t("dashboard.v2.noSource")}
            </StatusPill>
          </div>
          <div className="status-card__value">
            {configuredSource || t("dashboard.v2.noSource")}
          </div>
          <div className="status-card__meta">
            {sourceUnavailable
              ? t("live.simple.sourceUnavailable")
              : activeSource
                ? t("dashboard.v2.card.sourceMeta")
                : t("dashboard.v2.noSource")}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.session")}</span>
            {activeSessionPres && (
              <StatusPill tone={activeSessionPres.tone} dot={false}>
                {activeSessionPres.label}
              </StatusPill>
            )}
          </div>
          <div className="status-card__value">
            {activeSession
              ? activeSession.title
              : t("live.simple.noActiveSession")}
          </div>
          <div className="status-card__meta">
            {activeSession
              ? `${formatDurationMs(activeSession.durationMs ?? captureMetrics?.capturedDurationMs ?? 0)} · ${activeSession.segmentCount} ${t("live.simple.segments").toLowerCase()}`
              : captureRunning
                ? captureStateLabel(captureState, t)
                : t("dashboard.v2.captureIdle")}
          </div>
        </article>

        <article className="status-card">
          <div className="status-card__top">
            <span className="status-card__label">{t("dashboard.v2.card.storage")}</span>
            <StatusPill tone="good" dot={false}>
              {storageInfo.ftsEnabled ? "FTS5" : "LIKE"}
            </StatusPill>
          </div>
          <div className="status-card__value">
            {sessions.length === 1 ? t("dashboard.sessionCountOne") : t("dashboard.sessionCountMany", { count: sessions.length })}
          </div>
          <div className="status-card__meta">
            SQLite {storageInfo.sqliteVersion} · {formatBytes(storageInfo.fileSizeBytes)}
          </div>
        </article>
      </section>

      <SectionCard
        eyebrow={t("dashboard.v2.recentEyebrow")}
        title={t("dashboard.v2.recentTitle")}
        subtitle={t("dashboard.v2.recentSubtitle")}
        action={
          sessions.length > 0 ? (
            <Button size="sm" variant="ghost" onClick={() => store.setPage("history")}>
              {t("dashboard.viewAll")}
              <Icon name="chevronRight" size={14} />
            </Button>
          ) : undefined
        }
      >
        {sessions.length === 0 ? (
          <div className="empty-inline">
            <span className="empty-inline__icon">
              <Icon name="history" size={20} />
            </span>
            <div>
              <div className="empty-inline__title">{t("dashboard.v2.noSessions")}</div>
              <p className="empty-inline__copy">{t("dashboard.v2.noSessionsCopy")}</p>
            </div>
          </div>
        ) : (
          <ul className="session-list dashboard-recent-list">
            {sessions.slice(0, 4).map((session) => {
              const pres = sessionStatusPresentation(session.status);
              return (
                <li key={session.id} className="session-list__item">
                  <span className="session-list__icon">
                    <Icon name="wave" size={16} />
                  </span>
                  <div className="session-list__text">
                    <span className="session-list__title">{session.title}</span>
                    <span className="session-list__meta">
                      {formatDateTime(session.startedAt)}
                      {session.sourceApplication
                        ? ` · ${friendlyApplicationName(session.sourceApplication)}`
                        : ""}
                      {" · "}
                      {formatDurationMs(session.durationMs)}
                    </span>
                  </div>
                  <StatusPill tone={pres.tone} dot={false}>
                    {pres.label}
                  </StatusPill>
                  <span className="session-list__meta">
                    {session.segmentCount} {t("live.simple.segments").toLowerCase()}
                  </span>
                </li>
              );
            })}
          </ul>
        )}
      </SectionCard>

      <section className="card diagnostics-panel">
        <header className="card__header">
          <div>
            <div className="eyebrow">{t("dashboard.v2.diagnosticsTitle")}</div>
            <h2 className="card__title">{t("dashboard.v2.diagnosticsTitle")}</h2>
            <p className="card__subtitle">{t("dashboard.v2.diagnosticsSubtitle")}</p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              void engine.refreshStatus();
              void store.refreshModels().catch(() => {});
              void store.refreshBackendStatus();
              void getCaptureStatus()
                .then((snapshot) => {
                  setCaptureStatus(snapshot.status);
                  setCaptureMetrics(snapshot.metrics);
                })
                .catch(() => {});
              void listCaptureSources()
                .then(setSourcesResponse)
                .catch(() => {});
            }}
          >
            <Icon name="refresh" size={14} />
            {t("dashboard.v2.diag.refresh")}
          </Button>
        </header>
        <div className="card__body diagnostics-body">
          <details className="diag-section">
            <summary>
              <span>{t("dashboard.v2.section.asr")}</span>
              <Icon name="chevronRight" size={15} />
            </summary>
            <div className="diag-section__content">
              <DiagRow
                label={t("dashboard.v2.diag.activeModel")}
                value={selectedModel.name}
                hint={`${selectedModel.id} · ${selectedModel.quantization} · ${selectedModel.architecture}`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.runtimeVersion")}
                value={engine.status?.runtimeVersion ?? t("dashboard.v2.diag.notAvailable")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.runtimePath")}
                value={engine.status?.runtimePath ?? t("dashboard.v2.diag.notAvailable")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.modelState")}
                value={asrStateLabel(asrState, t)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.cudaInitialized")}
                value={engine.status?.cudaInitialized ? t("dashboard.v2.diag.yes") : t("dashboard.v2.diag.no")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.activeBackend")}
                value={(engine.status?.activeBackend ?? backendStatus?.effective ?? "—").toUpperCase()}
              />
              <DiagRow
                label={t("dashboard.v2.diag.rtf")}
                value={hasLiveMetrics && rtfValue !== null ? formatDecimal(rtfValue, 3) : t("dashboard.v2.diag.notAvailable")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.firstTextLatency")}
                value={firstTextValue !== null ? formatLatencyMs(firstTextValue) : t("dashboard.v2.diag.notAvailable")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.finalizationLatency")}
                value={finalizationValue !== null ? formatLatencyMs(finalizationValue) : t("dashboard.v2.diag.notAvailable")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.inferenceErrors")}
                value={engineErrorText}
              />
              <div className="inline-actions diag-actions">
                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => void engine.loadModel()}
                  loading={engine.busyAction === "load"}
                  disabled={
                    !selectedModel.inferenceSupported ||
                    !selectedModel.installed ||
                    !licenseAccepted ||
                    engineWorking ||
                    Boolean(engine.status?.modelReady || engine.status?.engineLoaded)
                  }
                >
                  {t("models.loadModel")}
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => void engine.unloadModel()}
                  loading={engine.busyAction === "unload"}
                  disabled={engineWorking || !engine.status?.modelReady}
                >
                  {t("models.unloadModel")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void openSection("models")}>
                  {t("dashboard.v2.diag.openModels")}
                </Button>
              </div>
              <details className="diag-subsection">
                <summary>
                  <span>{t("dashboard.v2.diag.wavTitle")}</span>
                </summary>
                <div className="diag-subsection__content">
                  <label className="field">
                    <span className="field__label">{t("dashboard.v2.diag.wavPath")}</span>
                    <div className="input-row">
                      <input
                        className="input path-input"
                        value={wavPath}
                        onChange={(event) => setWavPath(event.target.value)}
                        placeholder={"C:\\path\\to\\speech.wav"}
                        spellCheck={false}
                        aria-label={t("dashboard.v2.diag.wavPath")}
                      />
                      <Button size="sm" variant="secondary" onClick={() => void handleBrowse()}>
                        {t("dashboard.v2.diag.wavBrowse")}
                      </Button>
                    </div>
                    <span className="field__hint">{t("dashboard.v2.diag.wavHint")}</span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={realtimePaced}
                      onChange={(event) => setRealtimePaced(event.target.checked)}
                    />
                    <span>{t("dashboard.v2.diag.wavPace")}</span>
                  </label>
                  <div className="inline-actions">
                    <Button
                      size="sm"
                      variant="primary"
                      onClick={() => void handleWavStart()}
                      loading={engine.busyAction === "start"}
                      disabled={wavStartDisabled}
                      title={wavStartDisabledReason ?? undefined}
                    >
                      {t("dashboard.v2.diag.wavStart")}
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => void handleWavStop()}
                      disabled={!wavStopAvailable}
                    >
                      {t("dashboard.v2.diag.wavStop")}
                    </Button>
                    {wavStartDisabledReason && (
                      <span className="action-hint">{wavStartDisabledReason}</span>
                    )}
                  </div>
                  {engine.started && (
                    <div className="diag-wav-transcript">
                      <div className="field__label">
                        {t("dashboard.v2.diag.wavTranscript")} · Session {engine.started.sessionId.slice(0, 12)} ·{" "}
                        {formatDurationMs(engine.started.audioDurationMs)}
                      </div>
                      {transcript.finals.length === 0 && !transcript.partial && (
                        <p className="action-hint">{t("dashboard.v2.diag.wavIdle")}</p>
                      )}
                      {transcript.finals.map((event) => (
                        <p key={event.segmentId} className="diag-wav-line">
                          <span className="mono">{formatDurationMs(event.startMs)}</span> {event.text}
                        </p>
                      ))}
                      {transcript.partial && (
                        <p className="diag-wav-line diag-wav-line--partial">
                          <span className="mono">{formatDurationMs(transcript.partial.startMs)}</span>{" "}
                          {transcript.partial.text}
                        </p>
                      )}
                    </div>
                  )}
                </div>
              </details>
            </div>
          </details>

          <details className="diag-section">
            <summary>
              <span>{t("dashboard.v2.section.audio")}</span>
              <Icon name="chevronRight" size={15} />
            </summary>
            <div className="diag-section__content">
              <DiagRow
                label={t("dashboard.v2.diag.captureBackend")}
                value={
                  captureStatus?.backend === "wasapi_process_loopback"
                    ? t("live.captureBackend")
                    : captureStatus?.backend ?? t("dashboard.v2.diag.notAvailable")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.selectedApplication")}
                value={
                  activeSource
                    ? friendlyApplicationName(activeSource)
                    : configuredSource || t("dashboard.v2.diag.sourceIdentityUnavailable")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.processIdentity")}
                value={
                  activeSource
                    ? `${activeSource.processName} · PID ${activeSource.processId}${activeSource.executablePath ? ` · ${activeSource.executablePath}` : ""}`
                    : t("dashboard.v2.diag.notAvailable")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.captureScope")}
                value={
                  captureStatus?.scope === "application_process_tree"
                    ? t("settings.audio.scopeValue")
                    : captureStatus?.scope ?? t("dashboard.v2.diag.notAvailable")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.inputFormat")}
                value={formatAudioFormat(captureStatus?.captureFormat, t)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.systemMixFormat")}
                value={formatAudioFormat(captureStatus?.systemMixFormat, t)}
                hint={captureStatus?.systemMixFormatNote ?? undefined}
              />
              <DiagRow
                label={t("dashboard.v2.diag.resampler")}
                value={t("dashboard.v2.diag.resamplerValue")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.vadState")}
                value={
                  !vad?.modelLoaded
                    ? t("dashboard.v2.diag.vadModelMissing")
                    : `${vad.speechActive ? t("dashboard.v2.diag.vadActive") : t("dashboard.v2.diag.vadIdle")} · ${t("dashboard.v2.diag.vadProbability")} ${formatDecimal(vad.speechProbability, 2)}`
                }
                hint={
                  vad?.modelLoaded
                    ? t("live.vadBadge")
                    : t("dashboard.v2.diag.vadModelMissing")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.capturedDuration")}
                value={formatDurationMs(captureMetrics?.capturedDurationMs ?? 0)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.processedDuration")}
                value={formatDurationMs(captureMetrics?.processedDurationMs ?? 0)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.backlog")}
                value={`${captureMetrics?.backlogMs ?? 0} ms`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.droppedFrames")}
                value={`${captureMetrics?.droppedFrames ?? 0}`}
              />
              {!captureStatus?.sessionId && (
                <p className="action-hint">{t("dashboard.v2.diag.noCapture")}</p>
              )}
            </div>
          </details>

          <details className="diag-section">
            <summary>
              <span>{t("dashboard.v2.section.recovery")}</span>
              <Icon name="chevronRight" size={15} />
            </summary>
            <div className="diag-section__content">
              <DiagRow
                label={t("dashboard.v2.diag.defaultEndpoint")}
                value={sourcesResponse?.defaultEndpointId ?? t("dashboard.v2.diag.notAvailable")}
              />
              {recovery ? (
                <>
                  <DiagRow
                    label={t("dashboard.v2.diag.previousEndpoint")}
                    value={recovery.previousEndpointId ?? t("dashboard.v2.diag.notAvailable")}
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.newEndpoint")}
                    value={recovery.newEndpointId ?? t("dashboard.v2.diag.notAvailable")}
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.notification")}
                    value={recovery.lastNotification ?? t("dashboard.v2.diag.none")}
                    hint={
                      recovery.notificationTimestampMs
                        ? formatDateTime(recovery.notificationTimestampMs)
                        : undefined
                    }
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.notificationMode")}
                    value={
                      recovery.notificationMode === "imm_notification"
                        ? t("live.recovery.modeImm")
                        : recovery.notificationMode === "polling_fallback"
                          ? t("live.recovery.modePolling")
                          : recovery.notificationMode ?? t("dashboard.v2.diag.notAvailable")
                    }
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.recoveryState")}
                    value={captureStateLabel(captureState, t)}
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.attempts")}
                    value={`${recovery.attemptCount} / ${recovery.maxAttempts}`}
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.lastResult")}
                    value={
                      recovery.activationResult ??
                      (recovery.endpointChangeObservedCaptureContinued
                        ? t("dashboard.v2.diag.recoveryContinued")
                        : recovery.rebuildRequired
                          ? t("dashboard.v2.diag.recoveryRebuilt")
                          : t("dashboard.v2.diag.notAvailable"))
                    }
                  />
                  <DiagRow
                    label={t("dashboard.v2.diag.audioGap")}
                    value={`${recovery.audioGapMs} ms`}
                    hint={`${recovery.gapFrames} frames`}
                  />
                </>
              ) : (
                <p className="action-hint">{t("dashboard.v2.diag.noRecoveryEvents")}</p>
              )}
              {captureStatus?.lastError && (
                <DiagRow
                  label={t("dashboard.v2.diag.inferenceErrors")}
                  value={captureStatus.lastError.code}
                  hint={captureStatus.lastError.message}
                />
              )}
            </div>
          </details>

          <details className="diag-section">
            <summary>
              <span>{t("dashboard.v2.section.storage")}</span>
              <Icon name="chevronRight" size={15} />
            </summary>
            <div className="diag-section__content">
              <DiagRow
                label={t("dashboard.v2.diag.dbStatus")}
                value={t("dashboard.v2.diag.dbOk")}
                hint={storageInfo.databasePath}
              />
              <DiagRow
                label={t("dashboard.v2.diag.sqliteVersion")}
                value={storageInfo.sqliteVersion}
              />
              <DiagRow
                label={t("dashboard.v2.diag.schemaVersion")}
                value={`v${storageInfo.schemaVersion}`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.fts")}
                value={
                  storageInfo.ftsEnabled
                    ? t("dashboard.v2.diag.ftsAvailable")
                    : t("dashboard.v2.diag.ftsUnavailable")
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.dbSize")}
                value={formatBytes(storageInfo.fileSizeBytes)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.sessionCount")}
                value={`${storageInfo.sessionCount}`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.segmentCount")}
                value={`${storageInfo.segmentCount}`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.persistenceErrors")}
                value={
                  sessionEvent?.persistenceError ??
                  t("dashboard.v2.diag.noPersistenceErrors")
                }
              />
            </div>
          </details>

          <details className="diag-section">
            <summary>
              <span>{t("dashboard.v2.section.system")}</span>
              <Icon name="chevronRight" size={15} />
            </summary>
            <div className="diag-section__content">
              <DiagRow
                label={t("dashboard.v2.diag.os")}
                value={`${environment.os} · ${environment.osVersion}`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.cpu")}
                value={`${environment.cpu.brand} · ${environment.cpu.physicalCores}C / ${environment.cpu.logicalCores}T`}
              />
              <DiagRow
                label={t("dashboard.v2.diag.gpu")}
                value={gpu ? gpu.name : t("dashboard.noNvidiaGpu")}
                hint={gpu ? `${gpu.computeCapability ? `CC ${gpu.computeCapability}` : ""}` : undefined}
              />
              <DiagRow
                label={t("dashboard.v2.diag.vram")}
                value={gpu ? formatBytes(gpu.memoryBytes) : "—"}
              />
              <DiagRow
                label={t("dashboard.v2.diag.ram")}
                value={formatBytes(environment.totalMemoryBytes)}
              />
              <DiagRow
                label={t("dashboard.v2.diag.driver")}
                value={gpu?.driverVersion || "—"}
              />
              <DiagRow
                label={t("lite.translationRuntime")}
                value={!store.translationStatus ? t("lite.untested") :
                  store.translationStatus.runtimeAvailable
                    ? store.translationStatus.runtimeVersion ?? t("dashboard.v2.diag.runtimeFound")
                    : t("translation.runtimeMissing")}
              />
              <DiagRow
                label={t("settings.section.models")}
                value={modelStatus}
                hint={t("lite.verifyHint")}
              />
              <DiagRow
                label={t("dashboard.v2.diag.nativeRuntime")}
                value={
                  runtime?.found
                    ? `${t("dashboard.v2.diag.runtimeFound")}${runtime.source ? ` · ${runtime.source}` : ""}`
                    : t("dashboard.v2.diag.runtimeMissing")
                }
                hint={runtime?.rootDir ?? undefined}
              />
              <DiagRow
                label={t("dashboard.v2.diag.nativeRequiredDlls")}
                value={
                  runtime?.requiredDllsPresent
                    ? t("dashboard.v2.diag.requiredDlls")
                    : t("dashboard.v2.diag.requiredDllsMissing", {
                        dlls: runtime?.missingDlls.join(", ") ?? "—",
                      })
                }
              />
              <DiagRow
                label={t("dashboard.v2.diag.nativeCuda")}
                value={
                  runtime?.cudaRuntimeAvailable
                    ? t("dashboard.v2.diag.nativeReady")
                    : t("dashboard.v2.diag.nativeUnavailable")
                }
                hint={
                  runtime?.missingCudaDlls.length
                    ? t("dashboard.v2.diag.requiredDllsMissing", {
                        dlls: runtime.missingCudaDlls.join(", "),
                      })
                    : undefined
                }
              />
            </div>
          </details>
        </div>
      </section>
    </div>
  );
}
