interface LogoProps {
  compact?: boolean;
}

export function Logo({ compact = false }: LogoProps) {
  return (
    <div className={`logo${compact ? " logo--compact" : ""}`}>
      <span className="logo__mark" aria-hidden="true">
        <svg viewBox="0 0 48 48" width="34" height="34">
          <defs>
            <linearGradient id="voxen-mark" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0" stopColor="#ffbd5c" />
              <stop offset="1" stopColor="#ee8a20" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="13" fill="#141925" />
          <rect
            x="1.5"
            y="1.5"
            width="45"
            height="45"
            rx="11.5"
            fill="none"
            stroke="rgba(255,255,255,0.1)"
            strokeWidth="1.5"
          />
          <g fill="url(#voxen-mark)">
            <rect x="10" y="20" width="3.2" height="8" rx="1.6" />
            <rect x="15.4" y="16" width="3.2" height="16" rx="1.6" />
            <rect x="20.8" y="12" width="3.2" height="24" rx="1.6" />
            <rect x="26.2" y="15" width="3.2" height="18" rx="1.6" />
            <rect x="31.6" y="10" width="3.2" height="28" rx="1.6" />
            <rect x="37" y="17" width="3.2" height="14" rx="1.6" />
          </g>
          <circle cx="41" cy="11" r="2.2" fill="#5ad1c8" />
        </svg>
      </span>
      {!compact && (
        <span className="logo__text">
          <span className="logo__name">Voxen</span>
          <span className="logo__tag">Listen locally.</span>
        </span>
      )}
    </div>
  );
}
