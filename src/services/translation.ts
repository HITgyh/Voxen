import type { TranslationDisplayMode, TranslationEvent } from "./tauri";
import type { RecognitionLanguage } from "./recognitionLanguages";

export const TRANSLATION_DISPLAY_MODES: TranslationDisplayMode[] = [
  "original",
  "bilingual",
  "translation",
];

export function normalizeTranslationDisplayMode(value: unknown): TranslationDisplayMode {
  return (TRANSLATION_DISPLAY_MODES as string[]).includes(String(value))
    ? (value as TranslationDisplayMode)
    : "bilingual";
}

/**
 * Missing/invalid models disable enabling translation, while an already-enabled
 * toggle remains operable so the user can always turn translation off.
 */
export function isTranslationToggleDisabled(
  enabled: boolean,
  available: boolean,
): boolean {
  return !available && !enabled;
}

export interface TranslationRouteInfo {
  supported: boolean;
  passthrough: boolean;
  modelIds: string[];
  label: string;
}

/**
 * Fixed, explicit translation routes. Korean has no supported route and is
 * never advertised as translated; Simplified Chinese is passthrough.
 */
export function translationRouteForLanguage(language: unknown): TranslationRouteInfo {
  const code = String(language ?? "") as RecognitionLanguage;
  switch (code) {
    case "en":
      return { supported: true, passthrough: false, modelIds: ["opus-mt-en-zh"], label: "en → zh" };
    case "zh-CN":
      return { supported: true, passthrough: true, modelIds: [], label: "zh passthrough" };
    case "ja":
      return {
        supported: true,
        passthrough: false,
        modelIds: ["opus-mt-ja-en", "opus-mt-en-zh"],
        label: "ja → en → zh",
      };
    case "de":
      return {
        supported: true,
        passthrough: false,
        modelIds: ["opus-mt-de-ZH"],
        label: "de → zh",
      };
    case "pt":
      return {
        supported: true,
        passthrough: false,
        modelIds: ["opus-mt-ROMANCE-en", "opus-mt-en-zh"],
        label: "pt → en → zh",
      };
    case "fr":
      return {
        supported: true,
        passthrough: false,
        modelIds: ["opus-mt-fr-en", "opus-mt-en-zh"],
        label: "fr → en → zh",
      };
    case "es":
      return {
        supported: true,
        passthrough: false,
        modelIds: ["opus-tatoeba-es-zh"],
        label: "es → zh",
      };
    case "ko":
    default:
      return { supported: false, passthrough: false, modelIds: [], label: "not available" };
  }
}

export interface TranslationTextState {
  original: string;
  translated: string | null;
  lines: string[];
}

/**
 * Pure presentation selection for the three subtitle display modes.
 * Translation is additive: original transcript text is always preserved.
 */
export function segmentDisplayTexts(
  original: string,
  translation: Pick<TranslationEvent, "status" | "translatedText"> & Partial<Pick<TranslationEvent, "isFinal">> | undefined,
  translationEnabled: boolean,
  mode: TranslationDisplayMode,
  isFinal = true,
): TranslationTextState {
  if (!translationEnabled) {
    return { original, translated: null, lines: [original] };
  }
  const translated =
    translation &&
    (translation.isFinal ?? true) === isFinal &&
    translation.status === "completed" &&
    translation.translatedText?.trim()
      ? translation.translatedText.trim()
      : null;
  if (!translated) {
    return { original, translated: null, lines: [original] };
  }
  switch (normalizeTranslationDisplayMode(mode)) {
    case "original":
      return { original, translated, lines: [original] };
    case "translation":
      return { original, translated, lines: [translated] };
    case "bilingual":
    default:
      return {
        original,
        translated,
        lines: translated === original ? [original] : [original, translated],
      };
  }
}

export function acceptsTranslation(
  state: {
    translations: Record<string, TranslationEvent>;
    partial: { segmentId: string; text: string } | null;
    finals: { segmentId: string }[];
  },
  event: TranslationEvent,
): boolean {
  const previous = state.translations[event.segmentId];
  if (previous?.isFinal) return false;
  if (event.isFinal) return state.finals.some((line) => line.segmentId === event.segmentId);
  return state.partial?.segmentId === event.segmentId &&
    state.partial.text.trim() === event.originalText.trim() &&
    (!previous || event.revisionId > previous.revisionId);
}

// Live views keep a recent window. Full transcripts remain in History.
export function appendFinal<T extends { segmentId: string; segmentIndex: number }>(
  state: { finals: T[]; translations: Record<string, TranslationEvent> },
  event: T,
  limit: number,
) {
  const finals = [...state.finals, event];
  if (finals.length > 1 && finals[finals.length - 2].segmentIndex > event.segmentIndex) {
    finals.sort((a, b) => a.segmentIndex - b.segmentIndex);
  }
  if (finals.length <= limit) return { finals, translations: state.translations };
  const translations = { ...state.translations };
  for (const old of finals.splice(0, finals.length - limit)) delete translations[old.segmentId];
  return { finals, translations };
}

export function translationProblem(status: Pick<import("./tauri").TranslationStatus,
  "runtimeAvailable" | "corruptModels" | "missingModels" | "lastError">,
  t: (key: string, vars?: { models: string }) => string,
) {
  const messages: string[] = [];
  if (!status.runtimeAvailable) messages.push(t("translation.runtimeMissing"));
  if (status.corruptModels.length) messages.push(t("translation.corruptModels", {models: status.corruptModels.join(", ")}));
  if (status.missingModels.length) messages.push(t("translation.missingModels", {models: status.missingModels.join(", ")}));
  return messages.join(" ") || status.lastError?.message || t("translation.unavailableHint");
}
