import type { PillTone } from "../../components/StatusPill";
import i18n from "../../i18n";
import type { SessionStatus } from "../../services/tauri";

export function sessionStatusPresentation(status: SessionStatus): {
  label: string;
  tone: PillTone;
} {
  const labelFor = (key: string, fallback: string) =>
    i18n.t(`sessionStatus.${key}`, { defaultValue: fallback });
  switch (status) {
    case "created":
      return { label: labelFor("created", "Created"), tone: "muted" };
    case "recording":
      return { label: labelFor("recording", "Recording"), tone: "accent" };
    case "stopping":
      return { label: labelFor("stopping", "Stopping"), tone: "warn" };
    case "completed":
      return { label: labelFor("completed", "Completed"), tone: "good" };
    case "interrupted":
      return { label: labelFor("interrupted", "Interrupted"), tone: "warn" };
    case "failed":
      return { label: labelFor("failed", "Failed"), tone: "danger" };
    default:
      return { label: labelFor("unknown", "Unknown"), tone: "muted" };
  }
}

export function formatFullDateTime(ms: number | null | undefined): string {
  if (!ms) return "—";
  return new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).format(new Date(ms));
}

export function formatClockTimestamp(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "0:00.0";
  const totalSeconds = ms / 1000;
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = (totalSeconds % 60).toFixed(1).padStart(4, "0");
  if (hours > 0) return `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`;
  return `${minutes}:${seconds}`;
}

export function segmentWordCount(segment: {
  text: string;
  words: Array<unknown> | null;
}): number {
  if (segment.words && segment.words.length > 0) return segment.words.length;
  const trimmed = segment.text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}
