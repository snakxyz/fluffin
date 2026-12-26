// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { memo } from "react";
import { cx } from "./ui";

const F = [[3, 2, 3, 12], [7, 2, 6.5, 3], [7, 6.5, 4.5, 3]] as const;
export function Mark({ size = 16, className, busy }: { size?: number; className?: string; busy?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden className={className}>
      {F.map(([x, y, w, h], i) => <rect key={i} x={x} y={y} width={w} height={h} rx={0.7} className={i === 2 ? "fill-accent" : "fill-text"} style={{ transformOrigin: "50% 100%", transformBox: "fill-box", ...(busy && { animation: "voice 0.9s ease-in-out infinite", animationDelay: `${i * 110 - 900}ms` }) }} />)}
    </svg>
  );
}

function hash(s: string) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  h ^= h >>> 13;
  return Math.imul(h, 0x5bd1e995) >>> 0;
}
export const Glyph = memo(function Glyph({ seed, size = 36, quiet }: { seed: string; size?: number; quiet?: boolean }) {
  const h = hash(seed.toLowerCase());
  const lead = h % 5;
  return (
    <span className="inline-flex shrink-0 items-center justify-center " style={{ width: size, height: size }} aria-hidden>
      <svg width={size * 0.8} height={size * 0.8} viewBox="0 0 20 20">
        {[0, 1, 2, 3, 4].map((i) => {
          const len = quiet ? 3 : 5 + ((h >>> (i * 4 + 3)) % 8) * 1.7;
          return <rect key={i} x={1.3 + i * 3.7} y={10 - len / 2} width={2.6} height={len} rx={1.1} className={i === lead && !quiet ? "fill-text" : "fill-used"} />;
        })}
      </svg>
    </span>
  );
});

export function Pulse({ size = 16, className }: { size?: number; className?: string }) {
  return (
    <span aria-hidden className={cx("inline-flex shrink-0 items-center justify-between", className)} style={{ width: size, height: size }}>
      {[0, 1, 2, 3, 4].map((i) => <span key={i} className="h-full w-[13%] rounded-full bg-current" style={{ animation: "voice 1s ease-in-out infinite", animationDelay: `${i * 90 - 1000}ms` }} />)}
    </span>
  );
}
