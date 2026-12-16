import type { AppSettings, ModelInfo } from "./tauri";

export type RecognitionLanguage =
  | "en"
  | "zh-CN"
  | "ja"
  | "de"
  | "pt"
  | "fr"
  | "es"
  | "ko";

/**
 * Manual recognition-language setting values accepted by the backend. These
 * are independent from the interface locale (`en-US` / `zh-CN`). Automatic
 * language detection is not part of the product.
 */
export const RECOGNITION_LANGUAGE_CODES: RecognitionLanguage[] = [
  "en",
  "zh-CN",
  "ja",
  "de",
  "pt",
  "fr",
  "es",
  "ko",
];

export const DEFAULT_RECOGNITION_LANGUAGE: RecognitionLanguage = "en";

export const ENGLISH_MODEL_ID = "nemotron-streaming-en-0.6b-q8_0";
export const MULTILINGUAL_MODEL_ID = "nemotron-3.5-asr-streaming-0.6b-q8_0";

export function normalizeRecognitionLanguage(value: unknown): RecognitionLanguage {
  const raw = typeof value === "string" ? value.trim() : "";
  return (RECOGNITION_LANGUAGE_CODES as string[]).includes(raw)
    ? (raw as RecognitionLanguage)
    : DEFAULT_RECOGNITION_LANGUAGE;
}

/**
 * Manual English uses the existing English model; the other seven manual
 * languages use Nemotron 3.5. Unknown/legacy values safely fall back to English.
 */
export function routedModelId(language: unknown): string {
  return normalizeRecognitionLanguage(language) === "en" ? ENGLISH_MODEL_ID : MULTILINGUAL_MODEL_ID;
}

/** Key under the `recognitionLanguage` i18n namespace for localized option labels. */
export function recognitionLanguageLabelKey(language: string): string {
  return `recognitionLanguage.${language}`;
}

export function isKnownRecognitionLanguage(language: string | null | undefined): boolean {
  return Boolean(language && (RECOGNITION_LANGUAGE_CODES as string[]).includes(language));
}

/**
 * Localized display label for a stored manual recognition language. Unknown
 * historical values are shown verbatim rather than guessed.
 */
export function recognitionLanguageDisplayName(
  code: string | null | undefined,
  t: (key: string) => string,
): string {
  if (!code) return "—";
  if (isKnownRecognitionLanguage(code)) {
    return t(recognitionLanguageLabelKey(code));
  }
  return code;
}

/**
 * License acceptance for the NVIDIA Open Model License family. The legacy
 * `modelNoticeAccepted` flag only covers the original English model id; every
 * newer model requires its own id in `acceptedModelIds`.
 */
export function isModelLicenseAccepted(model: ModelInfo, settings: AppSettings): boolean {
  if (!model.license.includes("NVIDIA Open Model License")) return true;
  return (
    settings.onboarding.acceptedModelIds.includes(model.id) ||
    (model.id === ENGLISH_MODEL_ID && settings.onboarding.modelNoticeAccepted)
  );
}

/** The model currently routed by the persisted recognition language. */
export function routedModelForSettings(
  models: { models: ModelInfo[] } | null | undefined,
  recognitionLanguage: unknown,
): ModelInfo | undefined {
  const target = routedModelId(recognitionLanguage);
  return models?.models.find((model) => model.id === target);
}
