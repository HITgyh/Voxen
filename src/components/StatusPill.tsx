import type { ReactNode } from "react";

export type PillTone = "neutral" | "good" | "warn" | "accent" | "muted" | "danger";

interface StatusPillProps {
  tone?: PillTone;
  children: ReactNode;
  dot?: boolean;
  className?: string;
}

export function StatusPill({ tone = "neutral", children, dot = true, className = "" }: StatusPillProps) {
  return (
    <span className={`pill pill--${tone} ${className}`.trim()}>
      {dot && <span className="pill__dot" aria-hidden="true" />}
      {children}
    </span>
  );
}
