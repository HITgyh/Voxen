import { StrictMode, lazy, Suspense } from "react";
import { createRoot } from "react-dom/client";
import "./i18n";

import { getIdentifier } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";

import { AppStoreProvider } from "./stores/AppStore";
import "./styles/tokens.css";
import "./styles/global.css";
import "./styles/components.css";
import "./styles/pages.css";
import "./styles/phase2.css";
import "./styles/phase3.css";
import "./styles/phase4.css";
import "./styles/phase5.css";
import "./styles/phase6.css";
import "./styles/phase7.css";
import "./styles/phase8.css";

const Root = lazy(async () => {
  if (isTauri() && ["com.voxen.lite", "com.voxen.lite.beta"].includes(await getIdentifier())) return import("./lite/LiteApp");
  return { default: (await import("./app/App")).App };
});

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <AppStoreProvider>
      <Suspense fallback={null}><Root /></Suspense>
    </AppStoreProvider>
  </StrictMode>,
);
