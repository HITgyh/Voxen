import type { IconName } from "../components/Icon";

export type PageId = "dashboard" | "transcription" | "history" | "settings";

export interface PageMeta {
  id: PageId;
  icon: IconName;
  labelKey: string;
  titleKey: string;
  descriptionKey: string;
  eyebrowKey: string;
}

export const PAGES: PageMeta[] = [
  {
    id: "dashboard",
    labelKey: "navigation.dashboard.label",
    titleKey: "navigation.dashboard.label",
    eyebrowKey: "navigation.dashboard.eyebrow",
    descriptionKey: "navigation.dashboard.description",
    icon: "dashboard",
  },
  {
    id: "transcription",
    labelKey: "navigation.transcription.label",
    eyebrowKey: "navigation.transcription.eyebrow",
    titleKey: "navigation.transcription.label",
    descriptionKey: "navigation.transcription.description",
    icon: "live",
  },
  {
    id: "history",
    labelKey: "navigation.history.label",
    eyebrowKey: "navigation.history.eyebrow",
    titleKey: "navigation.history.label",
    descriptionKey: "navigation.history.description",
    icon: "history",
  },
  {
    id: "settings",
    labelKey: "navigation.settings.label",
    eyebrowKey: "navigation.settings.eyebrow",
    titleKey: "navigation.settings.label",
    descriptionKey: "navigation.settings.description",
    icon: "settings",
  },
];

export function pageMeta(id: PageId): PageMeta {
  return PAGES.find((page) => page.id === id) ?? PAGES[0];
}
