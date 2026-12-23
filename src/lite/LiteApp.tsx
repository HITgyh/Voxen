import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Toggle } from "../components/Toggle";
import { QuickPanelApp } from "../quick-panel/QuickPanelApp";
import { ModelManagerSection } from "../features/settings/ModelManagerSection";
import { useAppStore } from "../stores/AppStore";
import { listen } from "@tauri-apps/api/event";
import { routedModelId } from "../services/recognitionLanguages";
import { translationProblem, translationRouteForLanguage } from "../services/translation";
import { exitApplication, hideOverlay, toAppError, type CaptureStatus, type ExitRequestedPayload } from "../services/tauri";
import { getShortcutStatus, type ShortcutSettings, type ShortcutStatusResponse } from "../services/tauri";
import { acceptStatus, isActive } from "../services/liveControls";
import { CaptionPreset, SilenceDelay } from "../components/LiveControls";
import { ShortcutsSection } from "../features/settings/ShortcutsSection";
import "./lite.css";

export default function LiteApp() {
  const { t } = useTranslation();
  const store = useAppStore();
  const exiting = useRef(false);
  const [exitError, setExitError] = useState("");
  const [confirmStop, setConfirmStop] = useState(false);
  async function exit(stop: boolean) {
    if (exiting.current) return;
    exiting.current = true;
    setExitError("");
    try {
      await exitApplication(stop);
    } catch (cause) {
      exiting.current = false;
      const error = toAppError(cause);
      if (error.code === "session_active") setConfirmStop(true);
      else setExitError(error.message);
    }
  }
  useEffect(() => {
    let disposed = false;
    const stop = listen<ExitRequestedPayload>("exit-requested", ({ payload }) => {
      if (disposed || exiting.current) return;
      if (payload.activeSession) setConfirmStop(true);
      else void exit(false);
    });
    return () => { disposed = true; void stop.then(unlisten => unlisten()); };
  }, []);
  // The Lite root stays mounted in the tray and while managing models.
  useEffect(() => {
    let disposed = false;
    let current: CaptureStatus | null = null;
    const stop = listen<CaptureStatus>("capture-status", ({ payload }) => {
      if (disposed || !acceptStatus(current, payload)) return;
      current = payload;
      if (isActive(payload.state)) setModelsOpen(false);
      if (!payload.sessionId || payload.finishedAtMs == null) return;
      void hideOverlay().catch(cause => console.warn("Could not hide subtitles", cause));
    });
    return () => { disposed = true; void stop.then(unlisten => unlisten()); };
  }, []);
  const [modelsOpen, setModelsOpen] = useState(false);
  const [keys, setKeys] = useState<ShortcutSettings | null>(null);
  const [conflicts, setConflicts] = useState("");
  useEffect(() => {
    let disposed = false;
    const update = (s: ShortcutStatusResponse) => {
      if (!disposed) setConflicts(s.shortcuts.filter(k => k.error).map(k => k.shortcut).join(", "));
    };
    void getShortcutStatus().then(update).catch(() => {});
    const listener = listen<ShortcutStatusResponse>("shortcut-status", e => update(e.payload));
    return () => { disposed = true; void listener.then(fn => fn()); };
  }, []);
  const [preferences, setPreferences] = useState(false);
  const { translationStatus: status, refreshTranslationStatus } = store;
  const language = store.settings?.recognitionLanguage;
  useEffect(() => {
    void refreshTranslationStatus();
  }, [language, refreshTranslationStatus]);
  useEffect(() => {
    const stop = listen<string>("navigate-page", ({ payload }) => {
      if (payload === "settings") {
        setModelsOpen(false);
        setPreferences(true);
      }
    });
    return () => { void stop.then(unlisten => unlisten()); };
  }, []);

  const scrollArea = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const area = scrollArea.current;
    if (area) area.scrollTop = preferences ? area.scrollHeight : 0;
  }, [preferences, modelsOpen]);
  const openModels = () => setModelsOpen(true);
  if (confirmStop || exitError) return <main className="lite">
    <strong>{store.appInfo?.name ?? "Voxen Lite"}</strong>
    <p role="alert">{exitError || (t("lite.stopConfirm"))}</p>
    <button onClick={() => void exit(true)}>{t("lite.stopExit")}</button>
    <button onClick={() => { setConfirmStop(false); setExitError(""); }}>{t("lite.cancel")}</button>
  </main>;
  if (modelsOpen) return <main className="lite lite-models">
    <button onClick={() => { setModelsOpen(false); void store.reload(); }}>← {store.appInfo?.name ?? "Voxen Lite"}</button>
    {language && <ModelManagerSection
      visibleIds={[routedModelId(language), ...translationRouteForLanguage(language).modelIds]}
    />}
  </main>;

  return <main className="lite lite-home">
    <QuickPanelApp lite={{ version: store.appInfo?.version, models: store.models, openModels,
      render: ({ settings, controls, actions, busy, save, active }) => <>
        <div ref={scrollArea} className="lite-scroll">
        {controls}
        {conflicts && <small role="status">{t("lite.conflicts", { keys: conflicts })}</small>}
        <Toggle label={t("translation.toggle")} checked={settings.translationEnabled}
          disabled={busy || (!settings.translationEnabled && (!status?.available || status.recognitionLanguage !== settings.recognitionLanguage))}
          onChange={translationEnabled => void save({ translationEnabled })} />
        {settings.translationEnabled && <div className="lite-modes">
          {(["original", "bilingual", "translation"] as const).map((mode, i) =>
            <button key={mode} disabled={busy} aria-pressed={settings.subtitleDisplayMode === mode}
              onClick={() => void save({ subtitleDisplayMode: mode })}>
              {t(["translation.modeOriginal", "translation.modeBilingual", "translation.modeTranslation"][i])}
            </button>)}
        </div>}
        {status && !status.available && <small>{settings.recognitionLanguage === "ko"
          ? (t("lite.korean"))
          : translationProblem(status, t)}</small>}
        {preferences && <>
          <label className="lite-line">{t("lite.interface")}
            <select value={settings.language} disabled={busy}
              onChange={e => void save({ language: e.target.value as typeof settings.language })}>
              <option value="zh-CN">简体中文</option><option value="en-US">English</option>
            </select>
          </label>
          <label className="lite-line">{t("settings.theme.title")}
            <select value={settings.theme} disabled={busy}
              onChange={e => void save({theme: e.target.value as typeof settings.theme})}>
              {["system","dark","light"].map(theme => <option key={theme} value={theme}>{t("settings.theme." + theme)}</option>)}
            </select>
          </label>
          <CaptionPreset disabled={busy} onApply={patch => void save({subtitle:{...settings.subtitle,...patch}})} />
          <SilenceDelay value={settings.subtitle.hideAfterSeconds} disabled={busy}
            onChange={hideAfterSeconds => void save({subtitle: {...settings.subtitle, hideAfterSeconds}})} />
          {(["alwaysOnTop", "clickThrough"] as const).map((key, i) =>
            <label key={key} className="lite-line">
              {t(i === 0 ? "lite.top" : "lite.click")}
              <input type="checkbox" checked={settings.subtitle[key]} disabled={busy}
                onChange={e => void save({ subtitle: { ...settings.subtitle, [key]: e.target.checked } })} />
            </label>)}
          <label className="lite-line">{t("lite.size")} · {settings.subtitle.fontSize}px
            <input type="range" min="12" max="40" value={settings.subtitle.fontSize} disabled={busy}
              onChange={e => void save({ subtitle: { ...settings.subtitle, fontSize: +e.target.value } })} />
          </label>
          <details><summary>{t("lite.keys")}</summary>
            <ShortcutsSection shortcuts={keys ?? settings.shortcuts} dirtyShortcuts={!!keys && JSON.stringify(keys) !== JSON.stringify(settings.shortcuts)} onChange={setKeys} />
            <button disabled={!keys || busy} onClick={() => keys && void save({shortcuts: keys}).then(ok => { if (ok) setKeys(null); })}>{t("lite.save")}</button>
          </details>
        </>}
        </div>
        <footer className="lite-actions">
        <div className="lite-line lite-tools">
          <button className="lite-exit" onClick={() => active ? setConfirmStop(true) : void exit(false)}>
            {t("lite.exit")}
          </button>
          <button disabled={active || busy} onClick={openModels}>{t("lite.models")}</button>
          <button aria-expanded={preferences} onClick={() => setPreferences(!preferences)}>
            {t("lite.preferences")}
          </button>
        </div>
          {actions}
        </footer>
      </>
    }} />
  </main>;
}
