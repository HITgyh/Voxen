import { useTranslation } from "react-i18next";
import { Button } from "../components/Button";
import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { useResolvedTheme } from "../hooks/useTheme";
import { useAppStore } from "../stores/AppStore";
import { AppShell } from "./AppShell";

export function App() {
  const { t } = useTranslation();
  const store = useAppStore();
  useResolvedTheme(store.settings?.theme ?? "system");

  if (store.loading && !store.appInfo) {
    return (
      <div className="center-stage">
        <div className="center-stage__panel">
          <Logo />
          <div className="center-stage__title">{t("app.loadingTitle")}</div>
          <p className="center-stage__copy">{t("app.loadingCopy")}</p>
          <div className="progress-track" aria-hidden="true">
            <span />
          </div>
        </div>
      </div>
    );
  }

  if (store.error || !store.settings || !store.appInfo) {
    return (
      <div className="center-stage">
        <div className="center-stage__panel center-stage__panel--error">
          <span className="center-stage__error-icon">
            <Icon name="alert" size={22} />
          </span>
          <div className="center-stage__title">{t("app.backendUnreachableTitle")}</div>
          <p className="center-stage__copy">
            {store.error?.message ?? t("app.backendUnreachableCopy")}
          </p>
          <Button variant="primary" onClick={() => void store.reload()}>
            {t("app.tryAgain")}
          </Button>
        </div>
      </div>
    );
  }

  return <AppShell />;
}
