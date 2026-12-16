import { useEffect, useState } from "react";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import { Toggle } from "../../components/Toggle";
import {
  getStartupStatus,
  setStartWithWindows,
  toAppError,
  type AppSettings,
  type StartupStatus,
} from "../../services/tauri";
import { useAppStore } from "../../stores/AppStore";
import { useTranslation } from "react-i18next";

interface StartupSectionProps {
  startup: AppSettings["startup"];
  onChange: (next: Partial<AppSettings["startup"]>) => void;
}

export function StartupSection({ startup, onChange }: StartupSectionProps) {
  const { t } = useTranslation();
  const store = useAppStore();
  const [status, setStatus] = useState<StartupStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function refreshStatus() {
    try {
      setStatus(await getStartupStatus());
    } catch (cause) {
      setError(toAppError(cause).message);
    }
  }

  useEffect(() => {
    void refreshStatus();
  }, []);

  async function handleToggleStartWithWindows(enabled: boolean) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const next = await setStartWithWindows(enabled);
      setStatus(next);
      await store.refreshSettings();
      setNotice(
        enabled ? t("settings.startup.enabledNotice") : t("settings.startup.disabledNotice"),
      );
    } catch (cause) {
      setError(toAppError(cause).message);
      void refreshStatus();
    } finally {
      setBusy(false);
    }
  }

  return (
    <SectionCard
      eyebrow={t("settings.startup.eyebrow")}
      title={t("settings.startup.title")}
      subtitle={t("settings.startup.subtitle")}
      action={
        <Button size="sm" variant="ghost" onClick={() => void refreshStatus()} disabled={busy}>
          <Icon name="refresh" size={14} />{t("common.refresh")}</Button>
      }
    >
      <Toggle
        label={t("settings.startup.startWithWindows")}
        description={t("settings.startup.startWithWindowsDesc")}
        checked={status?.registered ?? startup.startWithWindows}
        onChange={(checked) => void handleToggleStartWithWindows(checked)}
        disabled={busy}
      />

      <div className={`source-detail${status && status.registered && !status.matchesCurrentExecutable ? " source-detail--warn" : ""}`}>
        <div className="source-detail__row">
          <span>{t("settings.startup.statusLabel")}</span>
          <strong>
            {status === null
              ? t("settings.startup.statusChecking")
              : status.registered
                ? status.matchesCurrentExecutable
                  ? t("settings.startup.statusCurrent")
                  : t("settings.startup.statusDifferent")
                : t("settings.startup.statusNot")}
          </strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.startup.registryValue")}</span>
          <strong className="mono">
            {status?.registryPath ?? "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"}\\{status?.valueName ?? "Voxen"}
          </strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.startup.currentExe")}</span>
          <strong className="mono">{status?.executablePath ?? "…"}</strong>
        </div>
      </div>

      {status && status.registered && !status.matchesCurrentExecutable && (
        <div className="notice notice--soft compact-notice">
          <Icon name="alert" size={15} />
          <span>{t("settings.startup.mismatch")}</span>
        </div>
      )}

      <div className="settings-divider" />

      <Toggle
        label={t("settings.startup.startMinimized")}
        description={t("settings.startup.startMinimizedDesc")}
        checked={startup.startMinimized}
        onChange={(startMinimized) => onChange({ startMinimized })}
      />
      <Toggle
        label={t("settings.startup.restoreOverlay")}
        description={t("settings.startup.restoreOverlayDesc")}
        checked={startup.restoreOverlay}
        onChange={(restoreOverlay) => onChange({ restoreOverlay })}
      />

      <div className="notice notice--soft">
        <Icon name="monitor" size={15} />
        <span>{t("settings.startup.notice")}</span>
      </div>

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
      {status && (
        <div className="inline-actions">
          <StatusPill tone={status.registered && status.matchesCurrentExecutable ? "good" : "muted"}>
            {status.registered ? t("settings.startup.entryPresent") : t("settings.startup.entryAbsent")}
          </StatusPill>
          <span className="action-hint">{t("settings.startup.toggleHint")}</span>
        </div>
      )}
    </SectionCard>
  );
}
