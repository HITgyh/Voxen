import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../i18n";
import "../styles/tokens.css";
import "../styles/phase7.css";
import "../styles/phase8.css";
import { QuickPanelApp } from "./QuickPanelApp";

createRoot(document.getElementById("quick-panel-root") as HTMLElement).render(
  <StrictMode>
    <QuickPanelApp />
  </StrictMode>,
);
