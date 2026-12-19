import { useEffect, useRef, useState } from "react";
import packageJson from "../../package.json";
import { listen } from "@tauri-apps/api/event";
import { Button } from "../components/Button";
import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { StatusPill } from "../components/StatusPill";
import { useAppStore } from "../stores/AppStore";
import { DashboardPage } from "../features/dashboard/DashboardPage";
import { HistoryPage } from "../features/history/HistoryPage";
import { SettingsPage } from "../features/settings/SettingsPage";
import { LivePage } from "../features/transcription/LivePage";
import {
  exitApplication,
  requestExit,
  openSettingsSection,
  showQuickPanel,
  toAppError,
  type AppNotice,
  type ExitRequestedPayload,
} from "../services/tauri";
import { PAGES, pageMeta, type PageId } from "./routes";
import { useTranslation } from "react-i18next";

function renderPage(page: PageId) {
  switch (page) {
    case "dashboard":
      return <DashboardPage />;
    case "transcription":
      return <LivePage />;
    case "history":
      return <HistoryPage />;
    case "settings":
      return <SettingsPage />;
  }
}

export function AppShell() {
  const { t } = useTranslation();
  const store = useAppStore();
  const [exitRequested, setExitRequested] = useState<ExitRequestedPayload | null>(null);
  const [exitError, setExitError] = useState<string | null>(null);
  const exitInProgress = useRef(false);
  const [exiting, setExiting] = useState(false);
  const [notice, setNotice] = useState<AppNotice | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlistenNavigate: (() => void) | null = null;
    let unlistenExit: (() => void) | null = null;
    let unlistenNotice: (() => void) | null = null;
    let noticeTimer: number | null = null;
    void (async () => {
      const stopNavigate = await listen<string>("navigate-page", (message) => {
        if (disposed) return;
        if (PAGES.some((page) => page.id === message.payload)) {
          store.setPage(message.payload as PageId);
        }
      });
      const stopExit = await listen<ExitRequestedPayload>("exit-requested", (message) => {
        if (disposed || exitInProgress.current) return;
        setExitError(null);
        setExitRequested(message.payload);
        if (!message.payload.activeSession) void handleConfirmExit(false);
      });
      const stopNotice = await listen<AppNotice>("app-notice", (message) => {
        if (disposed) return;
        setNotice(message.payload);
        if (noticeTimer !== null) window.clearTimeout(noticeTimer);
        if (message.payload.tone !== "danger") {
          noticeTimer = window.setTimeout(() => setNotice(null), 4500);
        }
      });
      if (disposed) {
        stopNavigate();
        stopExit();
        stopNotice();
      } else {
        unlistenNavigate = stopNavigate;
        unlistenExit = stopExit;
        unlistenNotice = stopNotice;
      }
    })();
    return () => {
      disposed = true;
      if (noticeTimer !== null) window.clearTimeout(noticeTimer);
      if (unlistenNavigate) unlistenNavigate();
      if (unlistenExit) unlistenExit();
      if (unlistenNotice) unlistenNotice();
    };
  }, [store.setPage]);

  async function handleRequestExit() {
    setExitError(null);
    try {
      await requestExit();
    } catch (cause) {
      setExitError(toAppError(cause).message);
    }
  }

  async function handleConfirmExit(stopSession = true) {
    if (exitInProgress.current) return;
    exitInProgress.current = true;
    setExiting(true);
    setExitError(null);
    try {
      await exitApplication(stopSession);
    } catch (cause) {
      const error = toAppError(cause);
      setExitError(error.code === "translation_flush_timeout"
        ? t("dialogs.exit.translationTimeout")
        : error.code === "exit_save_failed" ? t("dialogs.exit.saveFailed") : error.message);
      exitInProgress.current = false;
      setExiting(false);
    }
  }

  const meta = pageMeta(store.page);
  const version = store.appInfo?.version ?? packageJson.version;
  const env = store.environment;
  const gpu = env?.gpus[0];
  const hardwareLabel = gpu
    ? `${gpu.name.replace("NVIDIA GeForce ", "")} · ${Math.round(gpu.memoryBytes / 1024 ** 3)} GB`
    : env
      ? t("navigation.cpuInference")
      : t("navigation.hardwareDetecting");

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="sidebar__brand">
          <Logo />
        </div>

        <div className="sidebar__label">{t("navigation.dashboard.eyebrow")}</div>
        <nav className="sidebar__nav" aria-label={t("navigation.primary")}>
          {PAGES.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`nav-item${store.page === item.id ? " nav-item--active" : ""}`}
              aria-current={store.page === item.id ? "page" : undefined}
              onClick={() => store.setPage(item.id)}
            >
              <Icon name={item.icon} size={18} />
              <span>{t(item.labelKey)}</span>
            </button>
          ))}
          <button type="button" className="nav-item"
            onClick={() => void openSettingsSection("models").catch(cause =>
              setNotice({tone:"danger", message:toAppError(cause).message}))}>
            <Icon name="settings" size={18} />
            <span>{t("settings.section.models")}</span>
          </button>
        </nav>

        <div className="sidebar__spacer" />

        <div className="local-card">
          <span className="local-card__icon">
            <Icon name="shield" size={17} />
          </span>
          <div>
            <div className="local-card__title">{t("navigation.localByDesign")}</div>
            <div className="local-card__copy">{t("navigation.localByDesignCopy")}</div>
          </div>
        </div>

        <Button
          variant="secondary"
          size="sm"
          className="sidebar-quick-btn"
          onClick={() => void showQuickPanel().catch((cause) => setNotice({ tone: "danger", message: toAppError(cause).message }))}
        >
          <Icon name="monitor" size={15} />
          {t("navigation.quickPanel")}
        </Button>

        <Button
          variant="ghost"
          size="sm"
          className="sidebar-exit-btn"
          onClick={() => void handleRequestExit()}
        >
          {t("navigation.exitVoxen")}
        </Button>

        <div className="sidebar__footer">
          <span>{t("shell.windowsHardware", { hardware: hardwareLabel })}</span>
          <span>{t("shell.version", { version })}</span>
        </div>
      </aside>

      <div className="workspace">
        <header className="topbar">
          <div className="topbar__heading">
            <div className="eyebrow">{t(meta.eyebrowKey)}</div>
            <h1>{t(meta.titleKey)}</h1>
            <p>{t(meta.descriptionKey)}</p>
          </div>
          <div className="topbar__meta">
            <StatusPill tone="good" className="topbar__pill">
              {t("shell.localOnly")}
            </StatusPill>
            {env && (
              <StatusPill tone={env.cudaDeviceDetected ? "accent" : "muted"} dot={false}>
                {env.cudaDeviceDetected ? t("shell.cudaDetected") : t("shell.cpuFallback")}
              </StatusPill>
            )}
          </div>
        </header>

        {notice && (
          <div
            className={`app-notice app-notice--${notice.tone}`}
            role={notice.tone === "danger" ? "alert" : "status"}
          >
            <Icon name={notice.tone === "danger" ? "alert" : "check"} size={16} />
            <span>{notice.message}</span>
            <button
              type="button"
              className="app-notice__close"
              aria-label={t("dialogs.notifications.dismiss")}
              onClick={() => setNotice(null)}
            >
              ×
            </button>
          </div>
        )}

        {store.overlay?.clickThrough && (
          <div className="overlay-clickthrough-banner" role="status">
            <span>
              <strong>{t("navigation.overlayClickThroughOn")}</strong>{" "}
              {t("navigation.overlayClickThroughCopy")}{" "}
              {store.overlay.editing
                ? t("navigation.overlayClickThroughEditing")
                : t("navigation.overlayClickThroughLocked")}
            </span>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void store.updateOverlayPreferences({ clickThrough: false })}
            >
              {t("navigation.restoreOverlayInteraction")}
            </Button>
          </div>
        )}

        <main className="page" key={store.page}>
          {renderPage(store.page)}
        </main>
      </div>

      {exitRequested && (
        <div className="app-exit-overlay" role="presentation">
          <div
            className="app-exit-dialog"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="exit-dialog-title"
          >
            <div className="eyebrow">{t("dialogs.exit.eyebrow")}</div>
            <div className="app-exit-dialog__title" id="exit-dialog-title">
              {exiting ? t("dialogs.exit.saving") : exitError ? t("dialogs.exit.pending") : t("dialogs.exit.activeTitle")}
            </div>
            {!exiting && !exitError && <p className="app-exit-dialog__copy">{t("dialogs.exit.activeCopy")}</p>}
            {exitError && (
              <div className="notice notice--danger compact-notice" role="alert">
                <Icon name="alert" size={15} />
                <span>{exitError}</span>
              </div>
            )}
            <div className="inline-actions">
              <Button
                variant="danger"
                onClick={() => void handleConfirmExit()}
                loading={exiting}
              >
                {t("dialogs.exit.stopAndExit")}
              </Button>
              <Button
                variant="secondary"
                onClick={() => {
                  setExitRequested(null);
                  setExitError(null);
                }}
                disabled={exiting}
              >
                {t("dialogs.exit.cancel")}
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
