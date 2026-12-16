import type { ReactNode } from "react";

interface SectionCardProps {
  title?: string;
  subtitle?: string;
  eyebrow?: string;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function SectionCard({
  title,
  subtitle,
  eyebrow,
  action,
  children,
  className = "",
}: SectionCardProps) {
  const hasHeader = title || subtitle || eyebrow || action;
  return (
    <section className={`card ${className}`.trim()}>
      {hasHeader && (
        <header className="card__header">
          <div>
            {eyebrow && <div className="eyebrow">{eyebrow}</div>}
            {title && <h2 className="card__title">{title}</h2>}
            {subtitle && <p className="card__subtitle">{subtitle}</p>}
          </div>
          {action && <div className="card__action">{action}</div>}
        </header>
      )}
      <div className="card__body">{children}</div>
    </section>
  );
}
