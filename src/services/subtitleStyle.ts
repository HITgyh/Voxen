import type { CSSProperties } from "react";
import type { SubtitleSettings, SubtitleTextAlign, SubtitleVerticalAlign } from "./tauri";

export const OVERLAY_MIN_WIDTH = 360;
export const OVERLAY_MIN_HEIGHT = 96;

export function hexToRgba(hex: string, alpha: number): string {
  const match = /^#([0-9a-f]{6})$/i.exec(hex);
  if (!match) return `rgba(11, 13, 18, ${alpha})`;
  const value = parseInt(match[1], 16);
  const r = (value >> 16) & 255;
  const g = (value >> 8) & 255;
  const b = value & 255;
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function effectiveOverlaySize(subtitle: Pick<SubtitleSettings, "width" | "height">): {
  width: number;
  height: number;
} {
  return {
    width: Math.min(Math.max(subtitle.width, OVERLAY_MIN_WIDTH), 1600),
    height: Math.min(Math.max(subtitle.height, OVERLAY_MIN_HEIGHT), 600),
  };
}

export function overlaySurfaceStyle(subtitle: SubtitleSettings): CSSProperties {
  return {
    backgroundColor: hexToRgba(subtitle.backgroundColor, subtitle.backgroundOpacity),
    color: subtitle.fontColor,
    fontFamily: `"${subtitle.fontFamily}", "Segoe UI", sans-serif`,
    fontSize: `${subtitle.fontSize}px`,
    fontWeight: subtitle.fontWeight,
    textAlign: subtitle.textAlign,
    lineHeight: subtitle.lineHeight,
    padding: `${subtitle.padding}px`,
    borderRadius: `${subtitle.borderRadius}px`,
    opacity: subtitle.windowOpacity,
  };
}

export function overlayTextStyle(
  subtitle: SubtitleSettings,
  options: { clampLines?: number } = {},
): CSSProperties {
  const style: CSSProperties = {
    fontFamily: `"${subtitle.fontFamily}", "Segoe UI", sans-serif`,
    fontSize: `${subtitle.fontSize}px`,
    fontWeight: subtitle.fontWeight,
    color: subtitle.fontColor,
    textAlign: subtitle.textAlign,
    lineHeight: subtitle.lineHeight,
  };
  if (options.clampLines && options.clampLines > 0) {
    style.display = "-webkit-box";
    style.WebkitLineClamp = options.clampLines;
    style.WebkitBoxOrient = "vertical";
    style.overflow = "hidden";
  }
  return style;
}

export function verticalJustify(
  align: SubtitleVerticalAlign,
): CSSProperties["justifyContent"] {
  switch (align) {
    case "top":
      return "flex-start";
    case "center":
      return "center";
    case "bottom":
    default:
      return "flex-end";
  }
}

export function textAlignValue(align: SubtitleTextAlign): CSSProperties["textAlign"] {
  return align;
}
