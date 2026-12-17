import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { SegmentedControl } from "../../components/SegmentedControl";
import { StatusPill } from "../../components/StatusPill";
import { Toggle } from "../../components/Toggle";
import { formatBytes } from "../../services/format";
import {
  effectiveOverlaySize,
  overlaySurfaceStyle,
  overlayTextStyle,
  verticalJustify,
} from "../../services/subtitleStyle";
import {
  RECOGNITION_LANGUAGE_CODES,
  normalizeRecognitionLanguage,
  routedModelForSettings,
} from "../../services/recognitionLanguages";
import {
  isTranslationToggleDisabled,
  normalizeTranslationDisplayMode,
  translationRouteForLanguage,
} from "../../services/translation";
import {
  toAppError,
  type AppError,
  type AppSettings,
  type AudioMode,
  type BackendPreference,
  type SubtitleDisplayMode,
  type SubtitleTextAlign,
  type SubtitleVerticalAlign,
  type ThemePreference,
  type TranslationDisplayMode,
} from "../../services/tauri";
import i18n, { normalizeLanguage, type AppLanguage } from "../../i18n";
import { useAppStore } from "../../stores/AppStore";
import { AboutSection } from "./AboutSection";
import { ModelManagerSection } from "./ModelManagerSection";
import { ShortcutsSection } from "./ShortcutsSection";
import { StartupSection } from "./StartupSection";
import { VocabularySection } from "./VocabularySection";
import { useTranslation } from "react-i18next";

type Notice = { tone: "good" | "danger"; message: string } | null;

const FONT_OPTIONS = ["Segoe UI Variable", "Segoe UI", "Cascadia Code", "Consolas"];

const SECTIONS = [
  { id: "general", labelKey: "settings.section.general" },
  { id: "audio", labelKey: "settings.section.audio" },
  { id: "recognition", labelKey: "settings.section.recognition" },
  { id: "translation", labelKey: "settings.section.translation" },
  { id: "models", labelKey: "settings.section.models" },
  { id: "vocabulary", labelKey: "settings.section.vocabulary" },
  { id: "subtitles", labelKey: "settings.section.subtitles" },
  { id: "shortcuts", labelKey: "settings.section.shortcuts" },
  { id: "storage", labelKey: "settings.section.storage" },
  { id: "about", labelKey: "settings.section.about" },
] as const;

type SettingsSection = (typeof SECTIONS)[number]["id"];

export function SettingsPage() {
  const { t } = useTranslation();
  const store = useAppStore();
  const { settings, models, appInfo, storageInfo, backendStatus, translationStatus } =
    store;
  const [draft, setDraft] = useState<AppSettings | null>(settings);
  const [saving, setSaving] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [openingFolder, setOpeningFolder] = useState(false);
  const [notice, setNotice] = useState<Notice>(null);
  const [section, setSection] = useState<SettingsSection>("general");
  const [focusModelId, setFocusModelId] = useState<string | null>(null);

  useEffect(() => {
    // External updates (overlay controls/shortcuts, main-window geometry,
    // startup registry toggle) update only their own fields so unsaved edits
    // in other sections are not discarded.
    setDraft((prev) => {
      if (!settings) return settings;
      if (!prev) return settings;
      return {
        ...prev,
        recognitionLanguage: settings.recognitionLanguage,
        subtitle: settings.subtitle,
        window: settings.window,
        translationEnabled: settings.translationEnabled,
        subtitleDisplayMode: settings.subtitleDisplayMode,
        startup: { ...prev.startup, startWithWindows: settings.startup.startWithWindows },
      };
    });
  }, [settings]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenModel: (() => void) | null = null;
    void listen<string>("navigate-settings-section", (message) => {
      if (disposed) return;
      if (SECTIONS.some((item) => item.id === message.payload)) {
        setSection(message.payload as SettingsSection);
      }
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    void listen<string>("navigate-model-entry", (message) => {
      if (disposed) return;
      setFocusModelId(message.payload);
    }).then((stop) => {
      if (disposed) stop();
      else unlistenModel = stop;
    });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
      if (unlistenModel) unlistenModel();
    };
  }, []);

  // Temporarily suspend overlay click-through while overlay settings are being edited.
  useEffect(() => {
    void store.setOverlayEditing(true);
    return () => {
      void store.setOverlayEditing(false);
    };
  }, [store.setOverlayEditing]);

  if (!settings || !draft || !models || !appInfo || !storageInfo) return null;

  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  const selectedModel =
    routedModelForSettings(models, draft.recognitionLanguage) ?? models.models[0];

  function patch(next: Partial<AppSettings>) {
    setDraft((prev) => (prev ? { ...prev, ...next } : prev));
    setNotice(null);
  }

  function patchSubtitle(next: Partial<AppSettings["subtitle"]>) {
    setDraft((prev) =>
      prev ? { ...prev, subtitle: { ...prev.subtitle, ...next } } : prev,
    );
    setNotice(null);
  }

  function patchAudio(next: Partial<AppSettings["audio"]>) {
    setDraft((prev) => (prev ? { ...prev, audio: { ...prev.audio, ...next } } : prev));
    setNotice(null);
  }

  function patchVad(next: Partial<AppSettings["audio"]["vad"]>) {
    setDraft((prev) =>
      prev ? { ...prev, audio: { ...prev.audio, vad: { ...prev.audio.vad, ...next } } } : prev,
    );
    setNotice(null);
  }

  async function handleSave() {
    if (!draft) return;
    setSaving(true);
    setNotice(null);
    try {
      const saved = await store.saveSettings(draft);
      setDraft(saved);
      setNotice({ tone: "good", message: i18n.t("settings.saved") });
    } catch (cause) {
      const error: AppError = toAppError(cause);
      setNotice({ tone: "danger", message: `${error.message}` });
    } finally {
      setSaving(false);
    }
  }

  async function handleReset() {
    setResetting(true);
    setNotice(null);
    try {
      const defaults = await store.resetSettings();
      setDraft(defaults);
      setNotice({ tone: "good", message: i18n.t("settings.resetDone") });
    } catch (cause) {
      const error = toAppError(cause);
      setNotice({ tone: "danger", message: error.message });
    } finally {
      setResetting(false);
    }
  }

  async function handleOpenFolder() {
    setOpeningFolder(true);
    setNotice(null);
    try {
      await store.openDataDirectory();
    } catch (cause) {
      const error = toAppError(cause);
      setNotice({ tone: "danger", message: error.message });
    } finally {
      setOpeningFolder(false);
    }
  }

  const subtitle = draft.subtitle;

  return (
    <div className="settings-page">
      <div className="settings-toolbar card">
        <div className="settings-toolbar__text">
          <span className={`toolbar-dot${dirty ? " toolbar-dot--dirty" : ""}`} aria-hidden="true" />
          <div>
            <div className="settings-toolbar__title">
              {dirty ? t("settings.unsaved") : t("settings.upToDate")}
            </div>
            <div className="settings-toolbar__sub">
              {t("settings.storedLocally", { path: appInfo.configDir })}
            </div>
          </div>
        </div>
        <div className="settings-toolbar__actions">
          <Button variant="ghost" onClick={() => void handleReset()} loading={resetting}>{t("settings.resetDefaults")}</Button>
          <Button
            variant="primary"
            onClick={() => void handleSave()}
            loading={saving}
            disabled={!dirty}
          >
            <Icon name="check" size={15} />{t("settings.saveChanges")}</Button>
        </div>
      </div>

      {notice && (
        <div className={`notice ${notice.tone === "good" ? "notice--good" : "notice--danger"}`} role="status">
          <Icon name={notice.tone === "good" ? "check" : "alert"} size={15} />
          <span>{notice.message}</span>
        </div>
      )}

      <nav className="settings-sections" aria-label={t("settings.sectionsAria")}>
        {SECTIONS.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`settings-section-tab${
              section === item.id ? " settings-section-tab--active" : ""
            }`}
            aria-current={section === item.id ? "page" : undefined}
            onClick={() => setSection(item.id)}
          >
            {t(item.labelKey)}
          </button>
        ))}
      </nav>

      <div className="settings-grid settings-grid--single">
        <div className="settings-column">
          {section === "general" && (
            <>
          <SectionCard
            eyebrow={t("settings.appearance.eyebrow")}
            title={t("settings.theme.title")}
            subtitle={t("settings.theme.subtitle")}
          >
            <div className="field">
              <span className="field__label">{t("settings.theme.label")}</span>
              <SegmentedControl<ThemePreference>
                ariaLabel={t("settings.theme.label")}
                value={draft.theme}
                onChange={(theme) => patch({ theme })}
                options={[
                  { value: "system", label: t("settings.theme.system") },
                  { value: "dark", label: t("settings.theme.dark") },
                  { value: "light", label: t("settings.theme.light") },
                ]}
              />
              <span className="field__hint">{t("settings.theme.hint")}</span>
            </div>
          </SectionCard>

          <SectionCard
            eyebrow={t("settings.section.general")}
            title={t("settings.language.title")}
            subtitle={t("settings.language.subtitle")}
          >
            <div className="field">
              <span className="field__label">{t("settings.language.label")}</span>
              <SegmentedControl<AppLanguage>
                ariaLabel={t("settings.language.label")}
                value={normalizeLanguage(draft.language)}
                onChange={(language) => patch({ language })}
                options={[
                  { value: "en-US", label: "English" },
                  { value: "zh-CN", label: "简体中文" },
                ]}
              />
              <span className="field__hint">{t("settings.language.hint")}</span>
            </div>
            <div className="notice notice--soft compact-notice">
              <Icon name="check" size={15} />
              <span>
                {t("settings.language.applyHint")}
              </span>
            </div>
          </SectionCard>

          <StartupSection
            startup={draft.startup}
            onChange={(next) =>
              patch({ startup: { ...draft.startup, ...next } })
            }
          />
            </>
          )}

          {section === "recognition" && (
          <SectionCard
            eyebrow={t("navigation.transcription.eyebrow")}
            title={t("settings.recognition.title")}
            subtitle={t("settings.recognition.subtitle")}
          >
            <div className="field-row">
              <label className="field">
                <span className="field__label">{t("settings.recognition.language")}</span>
                <select
                  className="select"
                  value={normalizeRecognitionLanguage(draft.recognitionLanguage)}
                  onChange={(event) =>
                    patch({
                      recognitionLanguage: normalizeRecognitionLanguage(event.target.value),
                    })
                  }
                  aria-label={t("settings.recognition.language")}
                >
                  {RECOGNITION_LANGUAGE_CODES.map((code) => (
                    <option key={code} value={code}>
                      {t(`recognitionLanguage.${code}`)}
                    </option>
                  ))}
                </select>
                <span className="field__hint">{t("settings.recognition.languageHint")}</span>
              </label>

              <div className="field">
                <span className="field__label">{t("settings.recognition.routedModel")}</span>
                <div className="model-routed-value">{selectedModel?.name ?? "—"}</div>
                <span className="field__hint">{t("settings.recognition.modelHint")}</span>
              </div>
            </div>

            {selectedModel && selectedModel.id !== models.defaultModelId &&
              (!selectedModel.installed || !selectedModel.inferenceSupported) && (
                <div className="notice notice--soft compact-notice">
                  <Icon name="alert" size={15} />
                  <span>{t("settings.recognition.multilingualModelNote")}</span>
                </div>
              )}

            {selectedModel && (
              <div className="model-summary">
                <div className="model-summary__head">
                  <div>
                    <div className="model-summary__name">{selectedModel.name}</div>
                    <div className="model-summary__meta">
                      {selectedModel.architecture} · {selectedModel.quantization} ·{" "}
                      {formatBytes(selectedModel.sizeBytes)}
                    </div>
                  </div>
                  <StatusPill tone={selectedModel.installed ? "good" : "warn"}>
                    {selectedModel.installed
                      ? t("models.installed")
                      : selectedModel.status === "size_mismatch"
                        ? t("models.sizeMismatch")
                        : t("models.notDownloaded")}
                  </StatusPill>
                </div>
                <div className="model-summary__stats">
                  <span>
                    <strong>{t("settings.recognition.runtime")}</strong> {selectedModel.runtime}
                  </span>
                  <span>
                    <strong>{t("settings.recognition.license")}</strong> {selectedModel.license}
                  </span>
                  <span>
                    <strong>{t("settings.recognition.streaming")}</strong> {selectedModel.streaming ? t("settings.recognition.streamingNative") : t("settings.recognition.streamingOffline")}
                  </span>
                </div>
                <p className="model-summary__notes">{selectedModel.notes}</p>
              </div>
            )}

            <div className="field">
              <span className="field__label">{t("dashboard.inferenceBackend")}</span>
              <SegmentedControl<BackendPreference>
                ariaLabel={t("settings.recognition.backend")}
                value={draft.inference.backend}
                onChange={(backend) => patch({ inference: { ...draft.inference, backend } })}
                options={[
                  { value: "auto", label: t("settings.recognition.backendAuto") },
                  { value: "cuda", label: "CUDA" },
                  { value: "cpu", label: "CPU" },
                ]}
              />
              <span className="field__hint">
                {backendStatus?.cudaAvailable
                  ? t("settings.recognition.backendCudaHint", {
                      gpu: backendStatus.gpuName ?? "NVIDIA GPU",
                    })
                  : t("settings.recognition.backendCpuHint")}
              </span>
            </div>
          </SectionCard>
          )}

          {section === "translation" && (() => {
            const route = translationRouteForLanguage(draft.recognitionLanguage);
            const available = Boolean(translationStatus?.available);
            const toggleDisabled = isTranslationToggleDisabled(
              draft.translationEnabled,
              available,
            );
            const missingModels = [
              ...(translationStatus?.missingModels ?? []),
              ...(translationStatus?.corruptModels ?? []),
            ];
            return (
              <SectionCard
                eyebrow={t("settings.section.translation")}
                title={t("translation.settingsTitle")}
                subtitle={t("translation.settingsSubtitle")}
              >
                <Toggle
                  label={t("translation.toggle")}
                  description={t("translation.settingsToggleDesc")}
                  checked={draft.translationEnabled}
                  disabled={toggleDisabled}
                  onChange={(translationEnabled) => patch({ translationEnabled })}
                />
                <div className="field">
                  <span className="field__label">{t("translation.displayMode")}</span>
                  <SegmentedControl<TranslationDisplayMode>
                    ariaLabel={t("translation.displayMode")}
                    value={normalizeTranslationDisplayMode(draft.subtitleDisplayMode)}
                    onChange={(subtitleDisplayMode) => patch({ subtitleDisplayMode })}
                    options={[
                      { value: "original", label: t("translation.modeOriginal") },
                      { value: "bilingual", label: t("translation.modeBilingual") },
                      { value: "translation", label: t("translation.modeTranslation") },
                    ]}
                  />
                  <span className="field__hint">{t("translation.displayModeHint")}</span>
                </div>

                <div className="model-summary">
                  <div className="model-summary__head">
                    <div>
                      <div className="model-summary__name">
                        {t("translation.routeFor", {
                          language: t(`recognitionLanguage.${normalizeRecognitionLanguage(draft.recognitionLanguage)}`),
                        })}
                      </div>
                      <div className="model-summary__meta">
                        {route.supported ? route.label : t("translation.notAvailable")}
                        {route.passthrough ? ` · ${t("translation.passthroughHint")}` : ""}
                      </div>
                    </div>
                    <StatusPill tone={available ? "good" : route.supported ? "warn" : "muted"}>
                      {available
                        ? t("translation.ready")
                        : route.supported
                          ? t("translation.unavailable")
                          : t("translation.notAvailable")}
                    </StatusPill>
                  </div>
                  <div className="model-summary__stats">
                    <span>
                      <strong>{t("translation.backend")}</strong> CPU INT8 · 4 threads
                    </span>
                    {translationStatus?.runtimeVersion && (
                      <span>
                        <strong>{t("translation.runtime")}</strong>{" "}
                        {translationStatus.runtimeVersion}
                      </span>
                    )}
                  </div>
                  {!route.supported && (
                    <p className="model-summary__notes">
                      {t("translation.languageNotAvailable", {
                        language: t(`recognitionLanguage.${normalizeRecognitionLanguage(draft.recognitionLanguage)}`),
                      })}
                    </p>
                  )}
                  {route.supported && !route.passthrough && !available && (
                    <>
                      <p className="model-summary__notes">
                        {missingModels.length > 0
                          ? t("translation.missingModels", {
                              models: missingModels.join(", "),
                            })
                          : (translationStatus?.lastError?.message ??
                            t("translation.unavailableHint"))}
                      </p>
                      {missingModels.length > 0 && (
                        <div className="inline-actions">
                          {missingModels.map((modelId) => (
                            <Button
                              key={modelId}
                              size="sm"
                              variant="secondary"
                              onClick={() => {
                                setFocusModelId(modelId);
                                setSection("models");
                              }}
                            >
                              {t("translation.openModelEntry", { model: modelId })}
                            </Button>
                          ))}
                        </div>
                      )}
                    </>
                  )}
                  {route.supported && !route.passthrough && route.modelIds.length > 0 && (
                    <p className="model-summary__notes">
                      {t("translation.requiredModels")}{" "}
                      {route.modelIds.join(", ")}
                    </p>
                  )}
                </div>

                <div className="inline-actions">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      setFocusModelId(route.modelIds[0] ?? null);
                      setSection("models");
                    }}
                  >
                    {t("translation.openModelManager")}
                  </Button>
                </div>

                <div className="notice notice--soft">
                  <Icon name="shield" size={15} />
                  <span>{t("translation.settingsNotice")}</span>
                </div>
              </SectionCard>
            );
          })()}

          {section === "models" && (
            <ModelManagerSection focusModelId={focusModelId} />
          )}

          {section === "vocabulary" && (
            <VocabularySection
              correctionEnabled={draft.vocabulary.correctionEnabled}
              onCorrectionChange={(correctionEnabled) =>
                patch({ vocabulary: { correctionEnabled } })
              }
            />
          )}

          {section === "shortcuts" && (
            <ShortcutsSection
              shortcuts={draft.shortcuts}
              dirtyShortcuts={JSON.stringify(draft.shortcuts) !== JSON.stringify(settings.shortcuts)}
              onChange={(shortcuts) => patch({ shortcuts })}
            />
          )}

          {section === "about" && <AboutSection />}

          {section === "audio" && (
          <SectionCard
            eyebrow={t("settings.section.audio")}
            title={t("settings.audio.title")}
            subtitle={t("settings.audio.subtitle")}
          >
            <div className="field">
              <span className="field__label">{t("settings.audio.captureMode")}</span>
              <SegmentedControl<AudioMode>
                ariaLabel={t("settings.audio.captureModeAria")}
                value={draft.audio.mode}
                onChange={() =>
                  patchAudio({ mode: "application", deviceId: null, deviceName: null })
                }
                options={[{ value: "application", label: t("settings.audio.applicationMode") }]}
              />
              <span className="field__hint">{t("settings.audio.captureModeHint")}</span>
            </div>

            {draft.audio.mode !== "application" && (
              <div className="notice notice--danger compact-notice">
                <Icon name="alert" size={15} />
                <span>{t("settings.audio.unsupportedMode", { mode: draft.audio.mode })}</span>
              </div>
            )}

            <div className="source-detail">
              <div className="source-detail__row">
                <span>{t("settings.audio.confirmedApplication")}</span>
                <strong>{draft.audio.applicationName ?? t("settings.audio.noneConfirmed")}</strong>
              </div>
              <div className="source-detail__row">
                <span>{t("settings.audio.applicationIdentity")}</span>
                <strong className="mono">{draft.audio.applicationId ?? "—"}</strong>
              </div>
              <div className="source-detail__row">
                <span>{t("settings.audio.captureScope")}</span>
                <strong>{t("settings.audio.scopeValue")}</strong>
              </div>
            </div>
            <p className="action-hint">{t("settings.audio.sourceHint")}</p>

            <div className="settings-divider" />
            <div className="field-row">
              <label className="field">
                <span className="field__label">{t("settings.audio.vadThreshold")}</span>
                <div className="range-row">
                  <input
                    type="range"
                    min={0.05}
                    max={0.95}
                    step={0.01}
                    value={draft.audio.vad.threshold}
                    onChange={(event) => patchVad({ threshold: Number(event.target.value) })}
                    aria-label={t("settings.audio.vadThreshold")}
                  />
                  <span className="range-row__value">{draft.audio.vad.threshold.toFixed(2)}</span>
                </div>
              </label>
              <label className="field">
                <span className="field__label">{t("settings.audio.endpointSilence")}</span>
                <div className="range-row">
                  <input
                    type="range"
                    min={600}
                    max={800}
                    step={10}
                    value={draft.audio.vad.endpointSilenceMs}
                    onChange={(event) =>
                      patchVad({ endpointSilenceMs: Number(event.target.value) })
                    }
                    aria-label={t("settings.audio.endpointSilenceAria")}
                  />
                  <span className="range-row__value">{draft.audio.vad.endpointSilenceMs} ms</span>
                </div>
              </label>
            </div>

            <div className="field-row">
              <label className="field">
                <span className="field__label">{t("settings.audio.minSpeech")}</span>
                <input
                  className="input"
                  type="number"
                  min={32}
                  max={2000}
                  step={32}
                  value={draft.audio.vad.minSpeechMs}
                  onChange={(event) =>
                    patchVad({ minSpeechMs: Number(event.target.value) || 200 })
                  }
                />
              </label>
              <label className="field">
                <span className="field__label">{t("settings.audio.maxUtterance")}</span>
                <input
                  className="input"
                  type="number"
                  min={1000}
                  max={60000}
                  step={1000}
                  value={draft.audio.vad.maxSpeechMs}
                  onChange={(event) =>
                    patchVad({ maxSpeechMs: Number(event.target.value) || 25000 })
                  }
                />
              </label>
            </div>

            <div className="field-row">
              <label className="field">
                <span className="field__label">{t("settings.audio.preRoll")}</span>
                <input
                  className="input"
                  type="number"
                  min={0}
                  max={2000}
                  step={32}
                  value={draft.audio.vad.preRollMs}
                  onChange={(event) =>
                    patchVad({ preRollMs: Number(event.target.value) || 0 })
                  }
                />
              </label>
              <label className="field">
                <span className="field__label">{t("settings.audio.postRoll")}</span>
                <input
                  className="input"
                  type="number"
                  min={0}
                  max={2000}
                  step={32}
                  value={draft.audio.vad.postRollMs}
                  onChange={(event) =>
                    patchVad({ postRollMs: Number(event.target.value) || 0 })
                  }
                />
              </label>
            </div>
            <p className="action-hint">{t("settings.audio.vadHint")}</p>

            <div className="notice notice--soft">
              <Icon name="shield" size={15} />
              <span>{t("settings.audio.scopeNotice")}</span>
            </div>
          </SectionCard>
          )}
        </div>

        <div className="settings-column">
          {section === "subtitles" && (
          <SectionCard
            eyebrow={t("settings.overlay.eyebrow")}
            title={t("settings.overlay.title")}
            subtitle={t("settings.overlay.subtitle")}
          >
            {(() => {
              const previewSize = effectiveOverlaySize(subtitle);
              const previewHeight = Math.min(Math.max(previewSize.height, 140), 240);
              const overlay = store.overlay;
              return (
                <>
                  <div className="overlay-preview-frame">
                    <div
                      className="overlay-preview-surface"
                      style={{
                        ...overlaySurfaceStyle(subtitle),
                        minHeight: `${previewHeight}px`,
                        justifyContent: verticalJustify(subtitle.verticalAlign),
                      }}
                    >
                      {subtitle.displayMode === "captions" ? (
                        <>
                          {subtitle.showPrevious && (
                            <p
                              className="overlay-preview-line overlay-preview-line--previous"
                              style={overlayTextStyle(subtitle, {
                                clampLines: Math.min(2, subtitle.maxLines),
                              })}
                            >{t("settings.overlay.previewPrevious")}</p>
                          )}
                          <p
                            className="overlay-preview-line"
                            style={overlayTextStyle(subtitle, {
                              clampLines: subtitle.maxLines,
                            })}
                          >{t("settings.overlay.previewLatest")}</p>
                          <p
                            className="overlay-preview-line overlay-line--partial"
                            style={overlayTextStyle(subtitle, {
                              clampLines: subtitle.maxLines,
                            })}
                          >{t("settings.overlay.previewPartial")}</p>
                        </>
                      ) : (
                        <p
                          className="overlay-preview-line"
                          style={overlayTextStyle(subtitle, {
                            clampLines: subtitle.maxLines,
                          })}
                        >
                          {t("settings.overlay.previewTranscript")}
                        </p>
                      )}
                    </div>
                  </div>
                  <div className="field__hint subtitle-preview__caption">
                    Preview · effective window size {previewSize.width} × {previewSize.height} ·
                    mode {subtitle.displayMode === "captions" ? t("settings.overlay.modeCaptions") : t("settings.overlay.modeTranscript")}
                  </div>

                  {overlay?.clickThrough && (
                    <div className="notice notice--soft compact-notice">
                      <Icon name="alert" size={15} />
                      <span>
                        Click-through is ON in the saved settings. It is temporarily suspended
                        while you edit overlay settings so the overlay can still be moved and
                        controlled; leaving this page restores it.{" "}
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() =>
                            void store.updateOverlayPreferences({ clickThrough: false })
                          }
                        >{t("settings.overlay.turnOffClickThrough")}</Button>
                      </span>
                    </div>
                  )}

                  <div className="inline-actions">
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => void store.showOverlay()}
                    >{t("settings.overlay.showOverlay")}</Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => void store.hideOverlay()}
                      disabled={!overlay?.visible}
                    >{t("settings.overlay.hideOverlay")}</Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => void store.resetOverlayPosition()}
                    >{t("settings.overlay.resetPosition")}</Button>
                    <span className="action-hint">
                      {overlay?.visible ? t("settings.overlay.overlayVisible") : t("settings.overlay.overlayHidden")}
                      {overlay && overlay.x !== null && overlay.y !== null
                        ? ` · ${overlay.x}, ${overlay.y}`
                        : ""}
                    </span>
                  </div>

                  <div className="settings-divider" />
                  <div className="met-section-title">{t("settings.overlay.typography")}</div>
                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.fontFamily")}</span>
                      <select
                        className="select"
                        value={subtitle.fontFamily}
                        onChange={(event) => patchSubtitle({ fontFamily: event.target.value })}
                      >
                        {FONT_OPTIONS.map((font) => (
                          <option key={font} value={font}>
                            {font}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.fontWeight")}</span>
                      <select
                        className="select"
                        value={subtitle.fontWeight}
                        onChange={(event) =>
                          patchSubtitle({ fontWeight: Number(event.target.value) || 600 })
                        }
                      >
                        {[400, 500, 600, 700, 800].map((weight) => (
                          <option key={weight} value={weight}>
                            {weight}
                          </option>
                        ))}
                      </select>
                    </label>
                  </div>

                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.fontSize")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={12}
                          max={96}
                          value={subtitle.fontSize}
                          onChange={(event) =>
                            patchSubtitle({ fontSize: Number(event.target.value) || 18 })
                          }
                          aria-label={t("settings.overlay.fontSizeAria")}
                        />
                        <span className="range-row__value">{subtitle.fontSize} px</span>
                      </div>
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.lineSpacing")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={0.9}
                          max={2.5}
                          step={0.05}
                          value={subtitle.lineHeight}
                          onChange={(event) =>
                            patchSubtitle({ lineHeight: Number(event.target.value) || 1.35 })
                          }
                          aria-label={t("settings.overlay.lineSpacingAria")}
                        />
                        <span className="range-row__value">{subtitle.lineHeight.toFixed(2)}</span>
                      </div>
                    </label>
                  </div>

                  <div className="field-row">
                    <div className="field">
                      <span className="field__label">{t("settings.overlay.textAlign")}</span>
                      <SegmentedControl<SubtitleTextAlign>
                        ariaLabel={t("settings.overlay.textAlignAria")}
                        value={subtitle.textAlign}
                        onChange={(textAlign) => patchSubtitle({ textAlign })}
                        options={[
                          { value: "left", label: t("settings.overlay.alignLeft") },
                          { value: "center", label: t("settings.overlay.alignCenter") },
                          { value: "right", label: t("settings.overlay.alignRight") },
                        ]}
                      />
                    </div>
                    <div className="field">
                      <span className="field__label">{t("settings.overlay.verticalAlign")}</span>
                      <SegmentedControl<SubtitleVerticalAlign>
                        ariaLabel={t("settings.overlay.verticalAlignAria")}
                        value={subtitle.verticalAlign}
                        onChange={(verticalAlign) => patchSubtitle({ verticalAlign })}
                        options={[
                          { value: "top", label: t("settings.overlay.valignTop") },
                          { value: "center", label: t("settings.overlay.valignCenter") },
                          { value: "bottom", label: t("settings.overlay.valignBottom") },
                        ]}
                      />
                    </div>
                  </div>

                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.textColor")}</span>
                      <div className="color-row">
                        <input
                          type="color"
                          value={subtitle.fontColor}
                          onChange={(event) => patchSubtitle({ fontColor: event.target.value })}
                          aria-label={t("settings.overlay.textColorAria")}
                        />
                        <input
                          className="input input--hex mono"
                          value={subtitle.fontColor}
                          onChange={(event) => patchSubtitle({ fontColor: event.target.value })}
                          maxLength={7}
                          aria-label={t("settings.overlay.textColorHex")}
                        />
                      </div>
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.bgColor")}</span>
                      <div className="color-row">
                        <input
                          type="color"
                          value={subtitle.backgroundColor}
                          onChange={(event) =>
                            patchSubtitle({ backgroundColor: event.target.value })
                          }
                          aria-label={t("settings.overlay.bgColorAria")}
                        />
                        <input
                          className="input input--hex mono"
                          value={subtitle.backgroundColor}
                          onChange={(event) =>
                            patchSubtitle({ backgroundColor: event.target.value })
                          }
                          maxLength={7}
                          aria-label={t("settings.overlay.bgColorHex")}
                        />
                      </div>
                    </label>
                  </div>

                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.bgOpacity")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={0}
                          max={1}
                          step={0.01}
                          value={subtitle.backgroundOpacity}
                          onChange={(event) =>
                            patchSubtitle({ backgroundOpacity: Number(event.target.value) })
                          }
                          aria-label={t("settings.overlay.bgOpacityAria")}
                        />
                        <span className="range-row__value">
                          {Math.round(subtitle.backgroundOpacity * 100)}%
                        </span>
                      </div>
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.windowOpacity")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={0.1}
                          max={1}
                          step={0.01}
                          value={subtitle.windowOpacity}
                          onChange={(event) =>
                            patchSubtitle({ windowOpacity: Number(event.target.value) })
                          }
                          aria-label={t("settings.overlay.windowOpacityAria")}
                        />
                        <span className="range-row__value">
                          {Math.round(subtitle.windowOpacity * 100)}%
                        </span>
                      </div>
                    </label>
                  </div>

                  <div className="settings-divider" />
                  <div className="met-section-title">{t("settings.overlay.layout")}</div>
                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.windowWidth")}</span>
                      <input
                        className="input"
                        type="number"
                        min={360}
                        max={1600}
                        value={subtitle.width}
                        onChange={(event) =>
                          patchSubtitle({ width: Number(event.target.value) || 900 })
                        }
                      />
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.windowHeight")}</span>
                      <input
                        className="input"
                        type="number"
                        min={96}
                        max={600}
                        value={subtitle.height}
                        onChange={(event) =>
                          patchSubtitle({ height: Number(event.target.value) || 180 })
                        }
                      />
                    </label>
                  </div>

                  <div className="field-row">
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.padding")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={0}
                          max={64}
                          value={subtitle.padding}
                          onChange={(event) =>
                            patchSubtitle({ padding: Number(event.target.value) })
                          }
                          aria-label={t("settings.overlay.paddingAria")}
                        />
                        <span className="range-row__value">{subtitle.padding} px</span>
                      </div>
                    </label>
                    <label className="field">
                      <span className="field__label">{t("settings.overlay.radius")}</span>
                      <div className="range-row">
                        <input
                          type="range"
                          min={0}
                          max={48}
                          value={subtitle.borderRadius}
                          onChange={(event) =>
                            patchSubtitle({ borderRadius: Number(event.target.value) })
                          }
                          aria-label={t("settings.overlay.radiusAria")}
                        />
                        <span className="range-row__value">{subtitle.borderRadius} px</span>
                      </div>
                    </label>
                  </div>

                  <label className="field">
                    <span className="field__label">{t("settings.overlay.maxLines")}</span>
                    <div className="range-row">
                      <input
                        type="range"
                        min={1}
                        max={12}
                        value={subtitle.maxLines}
                        onChange={(event) =>
                          patchSubtitle({ maxLines: Number(event.target.value) || 5 })
                        }
                        aria-label={t("settings.overlay.maxLinesAria")}
                      />
                      <span className="range-row__value">{subtitle.maxLines}</span>
                    </div>
                    <span className="field__hint">{t("settings.overlay.maxLinesHint")}</span>
                  </label>

                  <div className="settings-divider" />
                  <div className="met-section-title">{t("settings.overlay.behavior")}</div>
                  <div className="field">
                    <span className="field__label">{t("settings.overlay.displayMode")}</span>
                    <SegmentedControl<SubtitleDisplayMode>
                      ariaLabel={t("settings.overlay.displayMode")}
                      value={subtitle.displayMode}
                      onChange={(displayMode) => patchSubtitle({ displayMode })}
                      options={[
                        { value: "captions", label: t("settings.overlay.modeCaptions") },
                        { value: "transcript", label: t("settings.overlay.modeTranscript") },
                      ]}
                    />
                  </div>

                  <Toggle
                    label={t("overlay.toolbar.showPrevious")}
                    description={t("settings.overlay.showPreviousDesc")}
                    checked={subtitle.showPrevious}
                    onChange={(showPrevious) => patchSubtitle({ showPrevious })}
                  />
                  <Toggle
                    label={t("overlay.toolbar.onTopTitle")}
                    description={t("settings.overlay.alwaysOnTopDesc")}
                    checked={subtitle.alwaysOnTop}
                    onChange={(alwaysOnTop) => patchSubtitle({ alwaysOnTop })}
                  />
                  <Toggle
                    label={t("overlay.toolbar.autoScrollTitle")}
                    description={t("settings.overlay.autoScrollDesc")}
                    checked={subtitle.autoScroll}
                    onChange={(autoScroll) => patchSubtitle({ autoScroll })}
                  />
                  <Toggle
                    label={t("overlay.toolbar.followTitle")}
                    description={t("settings.overlay.followLatestDesc")}
                    checked={subtitle.followLatest}
                    onChange={(followLatest) => patchSubtitle({ followLatest })}
                  />
                  <Toggle
                    label={t("settings.overlay.clickThrough")}
                    description={t("settings.overlay.clickThroughDesc")}
                    checked={subtitle.clickThrough}
                    onChange={(clickThrough) => patchSubtitle({ clickThrough })}
                  />
                  <div className="notice notice--soft">
                    <Icon name="spark" size={15} />
                    <span>{t("settings.overlay.blurNotice")}</span>
                  </div>
                </>
              );
            })()}
          </SectionCard>
          )}

          {section === "storage" && (
          <SectionCard
            eyebrow={t("settings.storage.eyebrow")}
            title={t("settings.storage.title")}
            subtitle={t("settings.storage.subtitle")}
          >
            <div className="path-list">
              <div className="path-row">
                <span>{t("settings.storage.dataDir")}</span>
                <code>{appInfo.dataDir}</code>
              </div>
              <div className="path-row">
                <span>{t("settings.storage.dbPath")}</span>
                <code>{appInfo.databasePath}</code>
              </div>
              <div className="path-row">
                <span>{t("settings.storage.modelDir")}</span>
                <code>{appInfo.modelsDir}</code>
              </div>
            </div>

            <div className="storage-stats">
              <span>
                <strong>{storageInfo.sessionCount}</strong> {t("settings.storage.sessionCountLabel")}
              </span>
              <span>
                <strong>{storageInfo.segmentCount}</strong> {t("settings.storage.segmentCountLabel")}
              </span>
              <span>
                <strong>{formatBytes(storageInfo.fileSizeBytes)}</strong> {t("settings.storage.onDiskLabel")}
              </span>
              <span>{t("settings.storage.schema")}<strong>v{storageInfo.schemaVersion}</strong>
              </span>
            </div>

            <div className="inline-actions">
              <Button variant="secondary" size="sm" onClick={() => void handleOpenFolder()} loading={openingFolder}>
                <Icon name="folder" size={15} />{t("settings.storage.openDataFolder")}</Button>
            </div>

            <div className="settings-divider" />

            <Toggle
              label={t("settings.storage.saveFinal")}
              description={t("settings.storage.saveFinalDesc")}
              checked={draft.storage.persistSessions}
              onChange={(persistSessions) =>
                patch({ storage: { ...draft.storage, persistSessions } })
              }
            />
            <label className="field field--compact">
              <span className="field__label">{t("settings.storage.historyLimit")}</span>
              <input
                className="input"
                type="number"
                min={10}
                max={1000}
                value={draft.storage.historyLimit}
                onChange={(event) =>
                  patch({
                    storage: {
                      ...draft.storage,
                      historyLimit: Number(event.target.value) || 200,
                    },
                  })
                }
              />
              <span className="field__hint">{t("settings.storage.historyLimitHint")}</span>
            </label>

          </SectionCard>
          )}
        </div>
      </div>
    </div>
  );
}
