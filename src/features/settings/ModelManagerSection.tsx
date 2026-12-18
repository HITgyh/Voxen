import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import i18n from "../../i18n";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import { formatBytes } from "../../services/format";
import {
  isModelLicenseAccepted,
  recognitionLanguageDisplayName,
  routedModelId,
} from "../../services/recognitionLanguages";
import {
  acceptModelLicense,
  cancelModelDownload,
  downloadModel,
  getAsrStatus,
  getCaptureStatus,
  getModelDownloadStatus,
  loadAsrModel,
  openModelLicense,
  removeModel,
  toAppError,
  unloadAsrModel,
  verifyModel,
  type AsrStatus,
  type CaptureStatus,
  type ModelDownloadEvent,
  type ModelInfo,
  type ModelVerification,
} from "../../services/tauri";
import { useAppStore } from "../../stores/AppStore";
import { useTranslation } from "react-i18next";

type VerificationState =
  | { state: "verifying" }
  | { state: "done"; result: ModelVerification }
  | { state: "failed"; message: string };

function downloadPhaseLabel(phase: ModelDownloadEvent["phase"]): string {
  switch (phase) {
    case "downloading":
      return i18n.t("models.downloading");
    case "verifying":
      return i18n.t("models.verifying");
    case "installing":
      return i18n.t("models.installing");
    case "installed":
      return i18n.t("models.installed");
    case "cancelled":
      return i18n.t("models.cancelled");
    case "failed":
      return i18n.t("models.failed");
    default:
      return phase;
  }
}

function downloadActive(phase: ModelDownloadEvent["phase"] | undefined): boolean {
  return phase === "downloading" || phase === "verifying" || phase === "installing";
}

export function ModelManagerSection({
  focusModelId = null,
  visibleIds,
}: {
  focusModelId?: string | null;
  visibleIds?: string[];
}) {
  const { t } = useTranslation();
  const store = useAppStore();
  const { models, settings } = store;
  const [asrStatus, setAsrStatus] = useState<AsrStatus | null>(null);
  const [captureActive, setCaptureActive] = useState(false);
  const [downloads, setDownloads] = useState<Record<string, ModelDownloadEvent>>({});
  const [verifications, setVerifications] = useState<Record<string, VerificationState>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlistenDownload: (() => void) | null = null;
    let unlistenAsr: (() => void) | null = null;
    let unlistenCapture: (() => void) | null = null;
    void getAsrStatus()
      .then((status) => {
        if (!disposed) setAsrStatus(status);
      })
      .catch(() => {});
    void getCaptureStatus()
      .then((snapshot) => {
        if (!disposed) {
          setCaptureActive(
            ["starting", "capturing", "stopping"].includes(snapshot.status.state),
          );
        }
      })
      .catch(() => {});
    void (async () => {
      const stopDownload = await listen<ModelDownloadEvent>("model-download", (message) => {
        if (disposed) return;
        setDownloads((prev) => ({ ...prev, [message.payload.modelId]: message.payload }));
        if (message.payload.phase === "installed") {
          void store.refreshModels();
        }
      });
      const stopAsr = await listen<AsrStatus>("asr-status", (message) => {
        if (!disposed) setAsrStatus(message.payload);
      });
      const stopCapture = await listen<CaptureStatus>("capture-status", (message) => {
        if (!disposed) {
          setCaptureActive(
            ["starting", "capturing", "stopping"].includes(message.payload.state),
          );
        }
      });
      if (disposed) {
        stopDownload();
        stopAsr();
        stopCapture();
      } else {
        unlistenDownload = stopDownload;
        unlistenAsr = stopAsr;
        unlistenCapture = stopCapture;
      }
    })();
    return () => {
      disposed = true;
      if (unlistenDownload) unlistenDownload();
      if (unlistenAsr) unlistenAsr();
      if (unlistenCapture) unlistenCapture();
    };
  }, []);

  useEffect(() => {
    const list = models?.models;
    if (!list) return;
    let cancelled = false;
    void Promise.all(
      list.map(async (model) => ({ id: model.id, event: await getModelDownloadStatus(model.id) })),
    )
      .then((results) => {
        if (cancelled) return;
        setDownloads((prev) => {
          const next = { ...prev };
          for (const item of results) {
            if (item.event && !next[item.id]) next[item.id] = item.event;
          }
          return next;
        });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [models?.models]);

  useEffect(() => {
    if (!focusModelId || !models?.models) return;
    const element = document.querySelector(
      `[data-model-id="${focusModelId.replace(/"/g, '\\"')}"]`,
    );
    if (element && "scrollIntoView" in element) {
      (element as HTMLElement).scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [focusModelId, models?.models]);

  if (!models || !settings) return null;

  const asrBusy =
    asrStatus !== null &&
    ["loading_runtime", "loading_model", "streaming", "stopping"].includes(asrStatus.state);
  const loadedModelId =
    asrStatus && (asrStatus.modelReady || asrStatus.engineLoaded) ? asrStatus.modelId : null;

  function licenseAccepted(model: ModelInfo): boolean {
    return isModelLicenseAccepted(model, settings!);
  }

  const activeModelId = routedModelId(settings.recognitionLanguage);

  async function handleRefresh() {
    setError(null);
    try {
      await Promise.all([store.refreshModels(), store.refreshBackendStatus()]);
      setAsrStatus(await getAsrStatus());
    } catch (cause) {
      setError(toAppError(cause).message);
    }
  }

  async function handleAcceptLicense(model: ModelInfo) {
    setBusyKey(`license:${model.id}`);
    setError(null);
    setNotice(null);
    try {
      const updated = await acceptModelLicense(model.id);
      store.applySettings(updated);
      setNotice(t("models.licenseAcceptedNotice", { name: model.name }));
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleOpenLicense(model: ModelInfo) {
    setError(null);
    try {
      await openModelLicense(model.id);
    } catch (cause) {
      setError(toAppError(cause).message);
    }
  }

  async function handleDownload(model: ModelInfo) {
    setBusyKey(`download:${model.id}`);
    setError(null);
    setNotice(null);
    try {
      const event = await downloadModel(model.id);
      setDownloads((prev) => ({ ...prev, [model.id]: event }));
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleCancelDownload(model: ModelInfo) {
    setBusyKey(`cancel:${model.id}`);
    setError(null);
    try {
      await cancelModelDownload(model.id);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleVerify(model: ModelInfo) {
    setBusyKey(`verify:${model.id}`);
    setError(null);
    setNotice(null);
    setVerifications((prev) => ({ ...prev, [model.id]: { state: "verifying" } }));
    try {
      const result = await verifyModel(model.id);
      setVerifications((prev) => ({
        ...prev,
        [model.id]: { state: "done", result },
      }));
      await store.refreshModels();
    } catch (cause) {
      const message = toAppError(cause).message;
      setVerifications((prev) => ({
        ...prev,
        [model.id]: { state: "failed", message },
      }));
      setError(message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleRemove(model: ModelInfo) {
    setBusyKey(`remove:${model.id}`);
    setError(null);
    setNotice(null);
    try {
      await removeModel(model.id);
      await store.refreshModels();
      setConfirmRemoveId(null);
      setDownloads((prev) => {
        const copy = { ...prev };
        delete copy[model.id];
        return copy;
      });
      setVerifications((prev) => {
        const copy = { ...prev };
        delete copy[model.id];
        return copy;
      });
      setNotice(t("models.removedNoticeFull", { name: model.name, file: model.filename }));
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleLoad(model: ModelInfo) {
    setBusyKey(`load:${model.id}`);
    setError(null);
    setNotice(null);
    try {
      const status = await loadAsrModel(model.id);
      setAsrStatus(status);
      setNotice(
        status.activeBackend
          ? t("models.loadedNoticeWithBackend", {
              name: model.name,
              backend: status.activeBackend.toUpperCase(),
            })
          : t("models.loadedNoticeSimple", { name: model.name }),
      );
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleUnload() {
    setBusyKey("unload");
    setError(null);
    setNotice(null);
    try {
      const status = await unloadAsrModel();
      setAsrStatus(status);
      setNotice(t("models.unloadedNotice"));
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setBusyKey(null);
    }
  }

  const modelLoadedName =
    models.models.find((model) => model.id === loadedModelId)?.name ?? loadedModelId;

  return (
    <SectionCard
      eyebrow={t("settings.section.models")}
      title={t("models.title")}
      subtitle={t("models.subtitle")}
      action={
        <Button size="sm" variant="ghost" onClick={() => void handleRefresh()}>
          <Icon name="refresh" size={14} />{t("common.refresh")}</Button>
      }
    >
      <div className="model-engine-status">
        <div>
          <div className="field__label">{t("models.engineStatus")}</div>
          <div className="model-engine-status__value">
            {asrStatus ? asrStatus.state.replace("_", " ") : "Checking…"}
            {asrStatus?.activeBackend ? ` · ${asrStatus.activeBackend.toUpperCase()}` : ""}
            {modelLoadedName ? ` · ${modelLoadedName}` : " · no model loaded"}
          </div>
          <div className="field__hint">
            {t("models.preference", { preference: settings.inference.backend })} ·{" "}
            {asrStatus?.cudaRuntimeAvailable
              ? t("models.cudaAvailable")
              : t("models.cudaUnavailable")}
            {" · "}
            {t("recognitionLanguage.label")}:{" "}
            {recognitionLanguageDisplayName(settings.recognitionLanguage, t)}
            {captureActive ? ` · ${t("models.captureActiveLock")}` : ""}
          </div>
        </div>
        {loadedModelId && (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void handleUnload()}
            loading={busyKey === "unload"}
            disabled={asrBusy || captureActive}
          >{t("models.unloadModel")}</Button>
        )}
      </div>

      {loadedModelId && asrStatus && !asrStatus.activeBackend && (
        <div className="notice notice--soft compact-notice">
          <Icon name="alert" size={15} />
          <span>{t("models.engineNoBackend")}</span>
        </div>
      )}

      {notice && (
        <div className="notice notice--good compact-notice" role="status">
          <Icon name="check" size={15} />
          <span>{notice}</span>
        </div>
      )}
      {error && (
        <div className="notice notice--danger compact-notice" role="alert">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      )}

      <div className="model-list">
        {models.models.filter(model => !visibleIds || visibleIds.includes(model.id)).map((model) => {
          const download = downloads[model.id];
          const downloading = downloadActive(download?.phase);
          const verification = verifications[model.id];
          const accepted = licenseAccepted(model);
          const isLoaded = loadedModelId === model.id;
          const isTranslation = model.kind === "translation";
          const isActiveForLanguage = activeModelId === model.id;
          const otherLoaded = loadedModelId !== null && !isLoaded;
          const isCorrupt = model.status === "corrupt";
          const isSizeMismatch = model.status === "size_mismatch";
          const hasTranslationPath = isTranslation && model.path !== null;
          const engineLoading =
            asrStatus !== null &&
            ["loading_runtime", "loading_model"].includes(asrStatus.state);
          const activeBlocked = captureActive || asrBusy;
          const loadBusy = busyKey === `load:${model.id}`;
          const removeBusy = busyKey === `remove:${model.id}`;
          const verifyBusy = busyKey === `verify:${model.id}` || verification?.state === "verifying";
          const progressPercent =
            download?.percent ??
            (download?.totalBytes && download.totalBytes > 0
              ? (download.downloadedBytes / download.totalBytes) * 100
              : null);
          return (
            <div
              className={`model-card${isLoaded ? " model-card--loaded" : ""}${
                focusModelId === model.id ? " model-card--focused" : ""
              }`}
              key={model.id}
              data-model-id={model.id}
            >
              <div className="model-card__head">
                <div>
                  <div className="model-card__name">{model.name}</div>
                  <div className="model-card__id mono">{model.id}</div>
                  <div className="model-card__meta">
                    {model.architecture} · {model.quantization} · {formatBytes(model.sizeBytes)} ·{" "}
                    {model.runtime}
                  </div>
                </div>
                <div className="model-card__pills">
                  <StatusPill tone={model.installed ? "good" : isCorrupt ? "danger" : isSizeMismatch ? "warn" : "muted"}>
                    {model.installed
                      ? t("models.installed")
                      : isCorrupt
                        ? t("models.corrupt")
                        : isSizeMismatch
                          ? t("models.sizeMismatch")
                          : t("models.notDownloaded")}
                  </StatusPill>
                  {isLoaded && (
                    <StatusPill tone="accent">
                      {t("models.loaded")}
                      {asrStatus?.activeBackend ? ` · ${asrStatus.activeBackend.toUpperCase()}` : ""}
                    </StatusPill>
                  )}
                  {isActiveForLanguage && (
                    <StatusPill tone="good" dot={false}>
                      {t("models.activeForLanguage")}
                    </StatusPill>
                  )}
                  <StatusPill tone={model.inferenceSupported ? "good" : "warn"} dot={false}>
                    {isTranslation
                      ? t("models.translationSupported")
                      : model.inferenceSupported
                        ? t("models.inferenceSupported")
                        : t("models.inferenceNotImplemented")}
                  </StatusPill>
                </div>
              </div>

              <p className="model-card__notes">{model.notes}</p>
              <div className="model-card__compat">
                <Icon name={model.inferenceSupported ? "check" : "alert"} size={14} />
                <span>{model.compatibilityNote}</span>
              </div>

              <div className="model-card__facts">
                <span>
                  <strong>{t("models.role")}</strong> {model.role}
                </span>
                <span>
                  <strong>{t("settings.recognition.streaming")}</strong> {model.streaming ? t("models.native") : t("models.offlineOnly")}
                </span>
                <span>
                  <strong>{t("models.languages")}</strong>{" "}
                  {model.languages
                    .map((code) => `${recognitionLanguageDisplayName(code, t)} (${code})`)
                    .join(", ")}
                </span>
                <span>
                  <strong>{t("settings.recognition.license")}</strong> {model.license}{" "}
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => void handleOpenLicense(model)}
                  >{t("models.viewLicense")}</button>
                </span>
              </div>
              <div className="model-card__hash mono" title={model.sha256}>
                SHA-256: {model.sha256}
              </div>
              {model.path && (
                <div className="model-card__path mono" title={model.path}>
                  File: {model.path}
                </div>
              )}
              {(isSizeMismatch || isCorrupt) && (
                <div className="notice notice--soft compact-notice">
                  <Icon name="alert" size={15} />
                  <span>
                    {isCorrupt
                      ? t("models.corruptNotice")
                      : isTranslation
                        ? t("models.translationSizeMismatchNotice", {
                            size: formatBytes(model.sizeBytes),
                          })
                        : `File size does not match the expected ${formatBytes(model.sizeBytes)}. Verify or remove and download again.`}
                  </span>
                </div>
              )}

              {!accepted && (
                <div className="model-card__license-gate">
                  <span>
                    <Icon name="shield" size={14} /> Review and accept the {model.license} before
                    downloading this model.
                  </span>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => void handleAcceptLicense(model)}
                    loading={busyKey === `license:${model.id}`}
                  >{t("models.acceptLicense")}</Button>
                </div>
              )}

              {download && (
                <div className={`download-status download-status--${download.phase}`}>
                  <div className="download-status__head">
                    <span>
                      <strong>{downloadPhaseLabel(download.phase)}</strong>
                      {download.sourceLabel ? ` · ${download.sourceLabel}` : ""}
                    </span>
                    {progressPercent !== null && downloadActive(download.phase) && (
                      <span>{Math.round(progressPercent)}%</span>
                    )}
                  </div>
                  {downloadActive(download.phase) && (
                    <div className="download-progress" aria-label={t("models.downloadProgressAria")}>
                      <div
                        className="download-progress__fill"
                        style={{ width: `${Math.max(0, Math.min(100, progressPercent ?? 0))}%` }}
                      />
                    </div>
                  )}
                  <div className="download-status__meta">
                    <span>
                      {formatBytes(download.downloadedBytes)}
                      {download.totalBytes ? ` / ${formatBytes(download.totalBytes)}` : ""}
                      {download.bytesPerSecond
                        ? ` · ${formatBytes(download.bytesPerSecond)}/s`
                        : ""}
                    </span>
                    <span>{download.message}</span>
                  </div>
                  {download.errorCode && (
                    <div className="shortcut-row__error" role="alert">
                      <Icon name="alert" size={13} /> {download.errorCode}
                    </div>
                  )}
                </div>
              )}

              {verification && (
                <div
                  className={`verification-result${
                    verification.state === "done" && verification.result.valid
                      ? " verification-result--good"
                      : verification.state === "verifying"
                        ? ""
                        : " verification-result--bad"
                  }`}
                >
                  {verification.state === "verifying" && (
                    <span>{t("models.verifyingHash")}</span>
                  )}
                  {verification.state === "failed" && (
                    <span>
                      <Icon name="alert" size={13} /> Verification failed: {verification.message}
                    </span>
                  )}
                  {verification.state === "done" && (
                    <span>
                      <Icon
                        name={verification.result.valid ? "check" : "alert"}
                        size={13}
                      />{" "}
                      {verification.result.valid ? t("models.checksumVerified") : t("models.checksumMismatch")} —{" "}
                      {verification.result.message}
                      {verification.result.actualSha256 && (
                        <span className="mono"> ({verification.result.actualSha256.slice(0, 16)}…)</span>
                      )}
                    </span>
                  )}
                </div>
              )}

              {confirmRemoveId === model.id && (
                <div className="model-card__confirm" role="alertdialog" aria-label={t("models.confirmRemovalAria")}>
                  <span>
                    {t("models.removeIntro")} <strong>{model.filename}</strong> ({formatBytes(model.sizeBytes)})?
                    This cannot be undone; you can download it again later.
                  </span>
                  <div className="inline-actions">
                    <Button
                      size="sm"
                      variant="danger"
                      loading={removeBusy}
                      onClick={() => void handleRemove(model)}
                    >{t("dialogs.removeModel.confirmButton")}</Button>
                    <Button size="sm" variant="ghost" onClick={() => setConfirmRemoveId(null)}>{t("common.cancel")}</Button>
                  </div>
                </div>
              )}

              <div className="model-card__actions">
                {downloading ? (
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={() => void handleCancelDownload(model)}
                    loading={busyKey === `cancel:${model.id}`}
                    disabled={download?.phase !== "downloading"}
                  >{t("models.cancelDownload")}</Button>
                ) : isTranslation ? (
                  <>
                    {!model.installed && !hasTranslationPath && (
                      <Button
                        size="sm"
                        variant="primary"
                        onClick={() => void handleDownload(model)}
                        loading={busyKey === `download:${model.id}`}
                        disabled={!accepted || busyKey !== null}
                      >
                        {download && (download.phase === "failed" || download.phase === "cancelled")
                          ? t("models.retryDownload")
                          : t("models.download")}
                      </Button>
                    )}
                    {(model.installed || hasTranslationPath) && (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => void handleVerify(model)}
                        loading={verifyBusy}
                        disabled={busyKey !== null && !verifyBusy}
                      >{t("models.verify")}</Button>
                    )}
                    {hasTranslationPath && (
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => {
                          setConfirmRemoveId(model.id);
                          setError(null);
                        }}
                        disabled={downloading || busyKey !== null}
                      >{t("models.remove")}</Button>
                    )}
                  </>
                ) : !model.installed ? (
                  <Button
                    size="sm"
                    variant="primary"
                    onClick={() => void handleDownload(model)}
                    loading={busyKey === `download:${model.id}`}
                    disabled={!accepted || busyKey !== null}
                  >
                    {download && (download.phase === "failed" || download.phase === "cancelled")
                      ? t("models.retryDownload")
                      : t("models.download")}
                  </Button>
                ) : (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => void handleVerify(model)}
                    loading={verifyBusy}
                    disabled={busyKey !== null && !verifyBusy}
                  >{t("models.verify")}</Button>
                )}

                {!isTranslation && model.installed && (
                  <>
                    {isLoaded ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => void handleUnload()}
                        loading={busyKey === "unload"}
                        disabled={asrBusy || captureActive}
                      >{t("models.unload")}</Button>
                    ) : (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => void handleLoad(model)}
                        loading={loadBusy}
                        disabled={
                          !model.inferenceSupported ||
                          activeBlocked ||
                          engineLoading ||
                          !accepted ||
                          busyKey !== null
                        }
                        title={
                          !model.inferenceSupported
                            ? t("models.loadDisabledNotSupported")
                            : activeBlocked
                              ? t("models.lockTitle")
                              : undefined
                        }
                      >
                        {model.inferenceSupported ? t("models.loadModel") : t("models.inferenceNotImplemented")}
                      </Button>
                    )}
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setConfirmRemoveId(model.id);
                        setError(null);
                      }}
                      disabled={isLoaded || activeBlocked || downloading || busyKey !== null}
                      title={
                        isLoaded
                          ? t("models.removeDisabledHint")
                          : activeBlocked
                            ? t("models.stopRemoveTitle")
                            : undefined
                      }
                    >{t("models.remove")}</Button>
                  </>
                )}
              </div>
              {isActiveForLanguage && (
                <div className="field__hint">{t("models.activeForLanguageHint")}</div>
              )}
              {otherLoaded && (
                <div className="field__hint">{t("models.otherLoaded")}</div>
              )}
            </div>
          );
        })}
      </div>

      <div className="field__hint">
        {t("models.directoryPrefix")} <span className="mono">{models.modelsDir}</span>.{" "}
        {t("models.engineNoteSuffix")}
      </div>
    </SectionCard>
  );
}
