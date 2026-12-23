import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { localizeBackendError } from "../i18n/errors";
import { isActive } from "../services/liveControls";
import { listMicrophones, startMicrophone, toAppError, type CaptureStatus, type Microphone } from "../services/tauri";

// Selection and consent live only in the current main window. No startup, tray or shortcut path.
export function useMicrophone(version: string | undefined, status: CaptureStatus | null, busy: boolean) {
  const { t } = useTranslation();
  const available = !!version && /^\d+\.\d+\.\d+-beta\.\d+$/.test(version);
  const [mode, setMode] = useState(false);
  const [inputs, setInputs] = useState<Microphone[]>([]);
  const [id, setId] = useState("");
  const [consent, setConsent] = useState(false);
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState("");
  const revision = useRef(0);
  const running = !!status && isActive(status.state);
  const active = running ? status.microphone : null;
  const enabled = available && (running ? !!active : mode);
  const device = active ?? inputs.find(m => m.id === id && m.available);
  const locked = running || pending || busy;
  const ready = !!device && consent && !pending;
  const test = status?.scope === "microphone_test";
  const failure = status?.lastError;
  useEffect(() => {
    if (status?.scope === "microphone" && status.finishedAtMs != null) setConsent(false);
  }, [status?.scope, status?.finishedAtMs]);
  useEffect(() => {
    if (failure?.code.startsWith("mic_")) {
      setConsent(false);
      setInputs([]);
    }
  }, [failure?.atMs, failure?.code]);

  async function refresh() {
    const request = ++revision.current;
    setPending(true);
    setMessage("");
    setConsent(false);
    try {
      const devices = await listMicrophones();
      if (request !== revision.current) return;
      setInputs(devices);
      // Resolve the default exactly once. Never replace a missing choice on refresh.
      setId(previous => previous || devices.find(m => m.available && m.isDefault)?.id || "");
    } catch (cause) {
      setInputs([]);
      setMessage(toAppError(cause).message);
    } finally {
      if (request === revision.current) setPending(false);
    }
  }

  async function testLevel() {
    if (locked || !ready) return;
    setPending(true);
    setMessage("");
    try {
      await startMicrophone(id, true);
    } catch (cause) {
      const error = toAppError(cause);
      setMessage(localizeBackendError(error.code, error.message));
    } finally {
      setPending(false);
    }
  }

  const controls = available && <div className="mic-controls">
    <div className="mic-row">
      <select aria-label={t("mic.input")} disabled={locked} value={enabled ? "mic" : "application"}
        onChange={e => {
          const next = e.target.value === "mic";
          setMode(next);
          setConsent(false);
          if (next) void refresh();
        }}>
        <option value="application">{t("mic.app")}</option>
        <option value="mic">{t("mic.label")} · Beta</option>
      </select>
      {enabled && !running && <button type="button" disabled={locked} onClick={() => void refresh()}>{t("live.simple.refresh")}</button>}
    </div>
    {enabled && (active ? <strong role="status">🎙 {t(test ? "mic.testing" : "mic.using")} · {active.name}</strong> : <>
      <select aria-label={t("mic.label")} disabled={locked} value={device?.id ?? ""}
        onChange={e => { setId(e.target.value); setConsent(false); setMessage(""); }}>
        <option value="">{t("mic.choose")}</option>
        {inputs.map(m => <option key={m.id} value={m.id} disabled={!m.available}>
          {m.name}{m.isDefault ? " · " + t("mic.default") : ""}{m.available ? "" : " · " + t("mic.disabled")}
        </option>)}
      </select>
      {!pending && !device && <small role="status">{t("mic.missing")}</small>}
      <label><input type="checkbox" checked={consent} disabled={locked || !device}
        onChange={e => setConsent(e.target.checked)} /> {t("mic.confirm")}</label>
      <button type="button" disabled={!ready || locked} onClick={() => void testLevel()}>{t("mic.test")}</button>
      {message && <small role="alert">{message}</small>}
    </>)}
  </div>;
  return { controls, enabled, ready, test, id: enabled && ready ? id : undefined };
}
