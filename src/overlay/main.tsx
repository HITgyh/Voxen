import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../i18n";
import { OverlayApp } from "./OverlayApp";
import "../styles/phase5.css";
import "../styles/phase7.css";
import "../styles/phase8.css";

createRoot(document.getElementById("overlay-root") as HTMLElement).render(
  <StrictMode>
    <OverlayApp />
  </StrictMode>,
);
