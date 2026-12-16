import { friendlyApplicationName } from "./applicationNames";
import type { ApplicationSource } from "./tauri";

/** Sources returned by the existing backend enumeration that can be captured. */
export function selectableApplicationSources(
  sources: ApplicationSource[] | null | undefined,
): ApplicationSource[] {
  return (sources ?? []).filter((source) => source.captureSupported);
}

export function findApplicationSource(
  sources: ApplicationSource[] | null | undefined,
  applicationId: string | null | undefined,
): ApplicationSource | null {
  if (!applicationId) return null;
  return (sources ?? []).find((source) => source.applicationId === applicationId) ?? null;
}

export function isSavedApplicationValid(
  sources: ApplicationSource[] | null | undefined,
  savedApplicationId: string | null | undefined,
): boolean {
  const saved = findApplicationSource(sources, savedApplicationId);
  return Boolean(saved?.captureSupported);
}

/**
 * Default-selection rule: only used when no application identity has ever been
 * saved. A previously saved but unavailable source is never replaced by this.
 */
export function firstAvailableApplication(
  sources: ApplicationSource[] | null | undefined,
): ApplicationSource | null {
  return selectableApplicationSources(sources)[0] ?? null;
}

/** Small local badge fallback because the Windows enumeration API exposes no icon bitmap. */
export function applicationBadgeText(
  source: ApplicationSource | string | null | undefined,
): string {
  const name = friendlyApplicationName(source).trim();
  if (!name) return "?";
  const words = name.split(/\s+/).filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ""}${words[1][0] ?? ""}`.toUpperCase();
  }
  return name.slice(0, 2).toUpperCase();
}
