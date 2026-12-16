import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import enUS from "./locales/en-US.json";
import zhCN from "./locales/zh-CN.json";

export type AppLanguage = "en-US" | "zh-CN";

export const SUPPORTED_LANGUAGES: Array<{ code: AppLanguage; label: string }> = [
  { code: "en-US", label: "English" },
  { code: "zh-CN", label: "简体中文" },
];

export const LANGUAGE_STORAGE_KEY = "voxen.interfaceLanguage";

export function normalizeLanguage(value: unknown): AppLanguage {
  const raw = typeof value === "string" ? value.trim() : "";
  if (raw === "zh-CN" || raw === "zh_CN" || raw === "zh") return "zh-CN";
  return "en-US";
}

function cachedLanguage(): AppLanguage {
  try {
    return normalizeLanguage(window.localStorage.getItem(LANGUAGE_STORAGE_KEY));
  } catch {
    return "en-US";
  }
}

const initialLanguage = cachedLanguage();

void i18n.use(initReactI18next).init({
  resources: {
    "en-US": { translation: enUS },
    "zh-CN": { translation: zhCN },
  },
  lng: initialLanguage,
  fallbackLng: "en-US",
  supportedLngs: ["en-US", "zh-CN"],
  interpolation: { escapeValue: false, prefix: "{", suffix: "}" },
  returnNull: false,
  initImmediate: false,
});

if (typeof document !== "undefined") {
  document.documentElement.lang = initialLanguage;
}

/** Apply the interface language immediately to i18next and the document. */
export function setInterfaceLanguage(value: unknown): AppLanguage {
  const next = normalizeLanguage(value);
  if (i18n.language !== next) {
    void i18n.changeLanguage(next);
  }
  try {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, next);
  } catch {
    // Storage may be unavailable in restricted contexts; backend settings remain authoritative.
  }
  if (typeof document !== "undefined") {
    document.documentElement.lang = next;
  }
  return next;
}

export function currentInterfaceLanguage(): AppLanguage {
  return normalizeLanguage(i18n.language);
}

export default i18n;
