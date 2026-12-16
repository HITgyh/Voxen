import i18n from "./index";

/**
 * Map structured backend error codes to localized messages. Known codes use the
 * localized errors.<code> entry; unknown errors use a localized generic message
 * while preserving the technical detail.
 */
export function localizeBackendError(code: string, technicalMessage?: string): string {
  const key = `errors.${code}`;
  if (i18n.exists(key)) {
    return i18n.t(key);
  }
  const generic = i18n.t("errors.unknown");
  const detail = technicalMessage?.trim();
  if (!detail) return generic;
  if (code && code !== "backend_error" && code !== "unknown_error") {
    return `${generic} (${code}: ${detail})`;
  }
  return `${generic}: ${detail}`;
}
