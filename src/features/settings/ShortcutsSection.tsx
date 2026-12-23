import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { useAppStore } from "../../stores/AppStore";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import {
  getShortcutStatus,
  type ShortcutAction,
  type ShortcutSettings,
  type ShortcutStatus,
  type ShortcutStatusResponse,
} from "../../services/tauri";

interface ShortcutsSectionProps {
  shortcuts: ShortcutSettings;
  onChange: (next: ShortcutSettings) => void;
  dirtyShortcuts: boolean;
}

const FIELDS: Array<{
  action: ShortcutAction;
  key: keyof ShortcutSettings;
  labelKey: string;
  descriptionKey: string;
}> = [
  {
    action: "startStop",
    key: "startStop",
    labelKey: "settings.shortcuts.startStop",
    descriptionKey: "settings.shortcuts.startStopDesc",
  },
  {
    action: "toggleOverlay",
    key: "toggleOverlay",
    labelKey: "settings.shortcuts.toggleOverlay",
    descriptionKey: "settings.shortcuts.toggleOverlayDesc",
  },
  {
    action: "showMain",
    key: "showMain",
    labelKey: "settings.shortcuts.showMain",
    descriptionKey: "settings.shortcuts.showMainDesc",
  },
  {
    action: "toggleFollow",
    key: "toggleFollow",
    labelKey: "settings.shortcuts.toggleFollow",
    descriptionKey: "settings.shortcuts.toggleFollowDesc",
  },
];

const DEFAULT_SHORTCUTS: ShortcutSettings = {
  startStop: "Ctrl+Shift+R",
  toggleOverlay: "Ctrl+Shift+O",
  showMain: "Ctrl+Shift+V",
  toggleFollow: "Ctrl+Shift+P",
};

export function ShortcutsSection({ shortcuts, onChange, dirtyShortcuts }: ShortcutsSectionProps) {
  const { appInfo } = useAppStore();
  const { t } = useTranslation();
  const [status, setStatus] = useState<ShortcutStatusResponse | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void getShortcutStatus()
      .then((next) => {
        if (!disposed) setStatus(next);
      })
      .catch((cause) => {
        if (!disposed) setLoadError(String((cause as { message?: string })?.message ?? cause));
      });
    void (async () => {
      const stop = await listen<ShortcutStatusResponse>("shortcut-status", (message) => {
        if (!disposed) setStatus(message.payload);
      });
      if (disposed) stop();
      else unlisten = stop;
    })();
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  function statusFor(action: ShortcutAction): ShortcutStatus | undefined {
    return status?.shortcuts.find((item) => item.action === action);
  }

  function localizeShortcutError(error: string, shortcut: string): string {
    if (error.startsWith("Invalid shortcut:")) {
      return t("settings.shortcuts.errorInvalid", {
        detail: error.slice("Invalid shortcut:".length).trim(),
      });
    }
    if (error.startsWith("Conflicts with")) {
      return t("settings.shortcuts.errorConflict");
    }
    if (error.startsWith("Could not register")) {
      return t("settings.shortcuts.errorRegister", { shortcut: shortcut || "—" });
    }
    return error;
  }

  return (
    <SectionCard
      eyebrow={t("settings.section.shortcuts")}
      title={t("settings.shortcuts.title")}
      subtitle={t("settings.shortcuts.subtitle")}
    >
      <div className="shortcut-list">
        {FIELDS.map((field) => {
          const value = shortcuts[field.key];
          const current = statusFor(field.action);
          const pending = dirtyShortcuts || (current?.shortcut ?? "") !== value.trim();
          let pill: { tone: "good" | "warn" | "danger" | "muted"; label: string };
          if (pending) {
            pill = { tone: "muted", label: t("settings.shortcuts.saveToApply") };
          } else if (!current || !current.enabled) {
            pill = { tone: "muted", label: t("settings.shortcuts.disabled") };
          } else if (current.registered) {
            pill = { tone: "good", label: t("settings.shortcuts.active") };
          } else {
            pill = { tone: "danger", label: t("settings.shortcuts.notRegistered") };
          }
          return (
            <div className="shortcut-row" key={field.key}>
              <div className="shortcut-row__text">
                <label className="field__label" htmlFor={`shortcut-${field.key}`}>
                  {t(field.labelKey)}
                </label>
                <span className="field__hint">{t(field.descriptionKey)}</span>
                {current?.error && !pending && (
                  <span className="shortcut-row__error" role="alert">
                    <Icon name="alert" size={13} /> {localizeShortcutError(current.error, current.shortcut)}
                  </span>
                )}
              </div>
              <div className="shortcut-row__control">
                <input
                  id={`shortcut-${field.key}`}
                  className="input mono shortcut-input"
                  value={value}
                  placeholder={t("settings.shortcuts.placeholder")}
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(event) =>
                    onChange({ ...shortcuts, [field.key]: event.target.value })
                  }
                  aria-label={`${t(field.labelKey)} — ${t("settings.section.shortcuts")}`}
                />
                <StatusPill tone={pill.tone}>{pill.label}</StatusPill>
              </div>
            </div>
          );
        })}
      </div>

      <div className="inline-actions">
        <Button
          size="sm"
          variant="secondary"
          disabled={!appInfo}
          onClick={() => onChange(appInfo?.name === "Voxen" ? { ...DEFAULT_SHORTCUTS } : {
            startStop: "", toggleOverlay: "", showMain: "", toggleFollow: "",
          })}
        >{t("settings.shortcuts.restoreDefaults")}</Button>
        <span className="action-hint">
          {t("settings.shortcuts.backend", { backend: status?.backend ?? "Win32 RegisterHotKey (MOD_NOREPEAT)" })}
        </span>
      </div>

      <div className="notice notice--soft">
        <Icon name="settings" size={15} />
        <span>{t("settings.shortcuts.notice")}</span>
      </div>

      {loadError && (
        <div className="notice notice--danger compact-notice" role="alert">
          <Icon name="alert" size={15} />
          <span>{loadError}</span>
        </div>
      )}
    </SectionCard>
  );
}
