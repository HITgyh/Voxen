import type { ApplicationSource, CaptureMetrics, CaptureState, CaptureStatus } from "./tauri";

export const isActive = (state: CaptureState) =>
  ["starting", "capturing", "stopping", "device_changed", "reconnecting", "resuming", "reconnected"].includes(state);

export function meterValue(metrics: CaptureMetrics | null) {
  const level = Math.max(0, metrics?.peakLevel ?? 0);
  const percent = Math.round(Math.min(100, Math.max(0, (60 + 20 * Math.log10(level || 1e-6)) * 100 / 60)));
  const label = metrics?.asrQueueDepth ? "processing" : metrics?.vad?.speechActive
    ? "speech" : percent ? "sound" : "quiet";
  return { percent, label };
}

// Store only executable names. Recent entries never select a new process.
const recentKey = "voxen.recentSources";
function recentNames(): string[] {
  try {
    const list = JSON.parse(localStorage.getItem(recentKey) ?? "[]");
    return Array.isArray(list) ? list.filter(item => typeof item === "string").slice(0, 5) : [];
  } catch { return []; }
}
export function remember(source: ApplicationSource) {
  const names = recentNames().filter(name => name !== source.processName);
  try { localStorage.setItem(recentKey, JSON.stringify([source.processName, ...names].slice(0, 5))); }
  catch { /* Optional on restricted WebViews. */ }
}
export function recentRank(source: ApplicationSource) {
  const index = recentNames().indexOf(source.processName);
  return index < 0 ? 5 : index;
}
export function orderRecent(sources: ApplicationSource[]) {
  const names = recentNames();
  const rank = (s: ApplicationSource) => names.includes(s.processName) ? names.indexOf(s.processName) : 5;
  return [...sources].sort((a,b) => rank(a) - rank(b));
}

export function acceptStatus(previous: CaptureStatus | null, next: CaptureStatus) {
  if (!previous || !(previous.sessionId ?? previous.streamId)) return true;
  const incoming = next.sessionId ?? next.streamId;
  if (!incoming) return false;
  if ((previous.sessionId ?? previous.streamId) !== incoming) {
    return (next.startedAtMs ?? 0) > (previous.startedAtMs ?? 0) ||
      (next.startedAtMs === previous.startedAtMs && next.finishedAtMs == null);
  }
  if (previous.finishedAtMs != null && next.finishedAtMs == null) return false;
  return next.updatedAtMs >= previous.updatedAtMs;
}

// Rebase an unsaved form on external updates (tray, window geometry, model license).
export function rebaseDraft<T>(base: T, draft: T, incoming: T): T {
  if (Object.is(base, draft)) return incoming;
  if (Array.isArray(draft)) return JSON.stringify(base) === JSON.stringify(draft) ? incoming : draft;
  if (!base || !draft || !incoming || typeof draft !== "object" ||
      typeof base !== "object" || typeof incoming !== "object") return draft;
  const result = {...incoming};
  for (const key of Object.keys(draft) as (keyof T)[]) {
    result[key] = rebaseDraft(base[key], draft[key], incoming[key]);
  }
  return result;
}
