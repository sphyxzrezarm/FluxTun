import type { JSX, SVGProps } from "react";
import { hasFlag } from "country-flag-icons";
import * as FlagIcons from "country-flag-icons/react/1x1";
import { Globe } from "lucide-react";

import { isoCountryCode } from "../lib/format";

type FlagComponent = (props: SVGProps<SVGSVGElement>) => JSX.Element;

const flags = FlagIcons as Record<string, FlagComponent>;

const BADGE =
  "relative block shrink-0 w-9 h-9 rounded-xl overflow-hidden border border-white/10 shadow-sm";

const COMPACT =
  "relative block shrink-0 w-4 h-4 rounded-sm overflow-hidden border border-white/10";

const FLAG_SVG = "absolute inset-0 block h-full w-full";

type CountryFlagProps = {
  code: string;
  className?: string;
  compact?: boolean;
};

export function CountryFlag({ code, className, compact = false }: CountryFlagProps) {
  const iso = isoCountryCode(code);
  const shell = [compact ? COMPACT : BADGE, className].filter(Boolean).join(" ");

  if (iso === "EU") {
    return (
      <span className={shell} aria-hidden>
        <EuFlag className={FLAG_SVG} preserveAspectRatio="xMidYMid slice" />
      </span>
    );
  }

  if (iso && hasFlag(iso)) {
    const Flag = flags[iso];
    return (
      <span className={shell} aria-label={iso}>
        <Flag className={FLAG_SVG} preserveAspectRatio="xMidYMid slice" aria-hidden />
      </span>
    );
  }

  return (
    <span className={[shell, "country-flag-fallback text-[var(--muted)]"].join(" ")} aria-hidden>
      <Globe className={compact ? "absolute inset-0 m-auto h-3 w-3" : "absolute inset-0 m-auto h-5 w-5"} strokeWidth={1.8} />
    </span>
  );
}

/** Official EU flag: blue square field with twelve gold stars in a circle. */
function EuFlag(props: SVGProps<SVGSVGElement>) {
  const stars = Array.from({ length: 12 }, (_, index) => {
    const angle = (index * 30 - 90) * (Math.PI / 180);
    const cx = 0.5 + Math.cos(angle) * 0.28;
    const cy = 0.5 + Math.sin(angle) * 0.28;
    return <circle key={index} cx={cx} cy={cy} r={0.035} fill="#FFCC00" />;
  });
  return (
    <svg viewBox="0 0 1 1" xmlns="http://www.w3.org/2000/svg" {...props}>
      <rect width="1" height="1" fill="#003399" />
      {stars}
    </svg>
  );
}