import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { QuickPanelApp } from "../quick-panel/QuickPanelApp";
import { ModelManagerSection } from "../features/settings/ModelManagerSection";
import { useAppStore } from "../stores/AppStore";
import { listen } from "@tauri-apps/api/event";
import { routedModelId } from "../services/recognitionLanguages";
import { translationProblem, translationRouteForLanguage } from "../services/translation";
import { exitApplication, hideOverlay, toAppError, type CaptureStatus, type ExitRequestedPayload } from "../services/tauri";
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
    const stop = listen<CaptureStatus>("capture-status", ({ payload }) => {
      if (disposed || payload.finishedAtMs == null) return;
      void hideOverlay().catch(cause => console.warn("Could not hide subtitles", cause));
    });
    return () => { disposed = true; void stop.then(unlisten => unlisten()); };
  }, []);
  const [modelsOpen, setModelsOpen] = useState(false);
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
  const zh = store.settings?.language === "zh-CN";
  const openModels = () => setModelsOpen(true);
  if (confirmStop || exitError) return <main className="lite">
    <strong>Voxen Lite</strong>
    <p role="alert">{exitError || (zh ? "停止转录并退出？" : "Stop transcription and exit?")}</p>
    <button onClick={() => void exit(true)}>{zh ? "停止并退出" : "Stop and exit"}</button>
    <button onClick={() => { setConfirmStop(false); setExitError(""); }}>{zh ? "取消" : "Cancel"}</button>
  </main>;
  if (modelsOpen) return <main className="lite lite-models">
    <button onClick={() => { setModelsOpen(false); void store.reload(); }}>← Voxen Lite</button>
    {language && <ModelManagerSection
      visibleIds={[routedModelId(language), ...translationRouteForLanguage(language).modelIds]}
    />}
  </main>;

  return <main className="lite">
    <QuickPanelApp lite={{ models: store.models, openModels,
      render: ({ settings, controls, busy, save, active }) => <>
        {controls}
        <label className="lite-line">{t("translation.toggle")}
          <input type="checkbox" checked={settings.translationEnabled}
            disabled={busy || (!settings.translationEnabled && (!status?.available || status.recognitionLanguage !== settings.recognitionLanguage))}
            onChange={e => void save({ translationEnabled: e.target.checked })} />
        </label>
        {settings.translationEnabled && <div className="lite-modes">
          {(["original", "bilingual", "translation"] as const).map((mode, i) =>
            <button key={mode} disabled={busy} aria-pressed={settings.subtitleDisplayMode === mode}
              onClick={() => void save({ subtitleDisplayMode: mode })}>
              {t(["translation.modeOriginal", "translation.modeBilingual", "translation.modeTranslation"][i])}
            </button>)}
        </div>}
        {status && !status.available && <small>{settings.recognitionLanguage === "ko"
          ? (zh ? "韩语仅支持识别" : "Korean supports transcription only")
          : translationProblem(status, t)}</small>}
        <div className="lite-line">
          <button onClick={() => active ? setConfirmStop(true) : void exit(false)}>
            {zh ? "退出" : "Exit"}
          </button>
          <button onClick={openModels}>{zh ? "模型管理" : "Models"}</button>
          <button aria-expanded={preferences} onClick={() => setPreferences(!preferences)}>
            {zh ? "字幕设置" : "Preferences"}
          </button>
        </div>
        {preferences && <>
          <label className="lite-line">{zh ? "界面语言" : "Interface"}
            <select value={settings.language} disabled={busy}
              onChange={e => void save({ language: e.target.value as typeof settings.language })}>
              <option value="zh-CN">简体中文</option><option value="en-US">English</option>
            </select>
          </label>
          {(["alwaysOnTop", "clickThrough"] as const).map((key, i) =>
            <label key={key} className="lite-line">
              {(zh ? ["始终置顶", "鼠标穿透"] : ["Always on top", "Click through"])[i]}
              <input type="checkbox" checked={settings.subtitle[key]} disabled={busy}
                onChange={e => void save({ subtitle: { ...settings.subtitle, [key]: e.target.checked } })} />
            </label>)}
          <label className="lite-line">{zh ? "字号" : "Font size"} · {settings.subtitle.fontSize}px
            <input type="range" min="12" max="40" value={settings.subtitle.fontSize} disabled={busy}
              onChange={e => void save({ subtitle: { ...settings.subtitle, fontSize: +e.target.value } })} />
          </label>
        </>}
      </>
    }} />
  </main>;
}
