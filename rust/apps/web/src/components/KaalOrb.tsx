import { useId } from 'react';

export type OrbPhase = 'idle' | 'listening' | 'thinking' | 'speaking' | 'error';

/**
 * Lightweight SVG harmonic presence orb for KAAL.
 * Uses GPU-composited transforms and respects prefers-reduced-motion.
 */
export function KaalOrb({
  size = 64,
  phase = 'idle',
  level = 0,
  className = '',
}: {
  size?: number;
  phase?: OrbPhase;
  level?: number;
  className?: string;
}) {
  const uid = useId().replace(/:/g, '');
  const clamped = Math.max(0, Math.min(1, level));
  const scale = phase === 'listening' ? 1 + clamped * 0.24 : phase === 'speaking' ? 1.04 : 1;

  return (
    <div
      className={`kaal-orb kaal-orb-${phase} ${className}`}
      style={{
        width: size,
        height: size,
        transform: `scale(${scale.toFixed(3)})`,
      }}
      aria-hidden="true"
    >
      <svg
        width={size}
        height={size}
        viewBox="0 0 120 120"
        fill="none"
        className="kaal-orb-svg"
      >
        <defs>
          <radialGradient id={`core-${uid}`} cx="50%" cy="42%" r="55%">
            <stop offset="0%" stopColor="var(--orb-highlight)" stopOpacity="0.95" />
            <stop offset="48%" stopColor="var(--orb-primary)" stopOpacity="0.48" />
            <stop offset="100%" stopColor="var(--orb-secondary)" stopOpacity="0.06" />
          </radialGradient>
          <linearGradient id={`ring-${uid}`} x1="0" y1="0" x2="120" y2="120" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="var(--orb-primary)" stopOpacity="0.9" />
            <stop offset="50%" stopColor="var(--orb-secondary)" stopOpacity="0.7" />
            <stop offset="100%" stopColor="var(--orb-primary)" stopOpacity="0.15" />
          </linearGradient>
        </defs>

        {/* Outer slow harmonic ring */}
        <circle
          cx="60"
          cy="60"
          r="54"
          stroke={`url(#ring-${uid})`}
          strokeOpacity="0.32"
          strokeWidth="1"
          strokeDasharray="6 10"
          className="kaal-orb-spin-slow"
        />

        {/* Mid precision orbital arc */}
        <circle
          cx="60"
          cy="60"
          r="43"
          stroke={`url(#ring-${uid})`}
          strokeOpacity="0.62"
          strokeWidth="1.25"
          strokeDasharray="72 48 24 126"
          strokeLinecap="round"
          className="kaal-orb-spin"
        />

        {/* Inner counter-rotating arc */}
        <circle
          cx="60"
          cy="60"
          r="33"
          stroke="var(--orb-secondary)"
          strokeOpacity="0.48"
          strokeWidth="1"
          strokeDasharray="34 40"
          strokeLinecap="round"
          className="kaal-orb-spin-rev"
        />

        {/* Soft glowing core */}
        <circle cx="60" cy="60" r="26" fill={`url(#core-${uid})`} className="kaal-orb-core" />
        <circle
          cx="60"
          cy="60"
          r="26"
          stroke="var(--orb-highlight)"
          strokeOpacity="0.35"
          strokeWidth="0.75"
        />

        {/* Crisp center reticle */}
        <circle cx="60" cy="60" r="3" fill="var(--orb-highlight)" fillOpacity="0.92" />
      </svg>
    </div>
  );
}
