import React, { useId } from "react";
import { useLindoTheme } from "./LindoThemeProvider";
import { cn } from "../utils/cn";

export type LindoBrandVariant = "auto" | "amber" | "ceramic" | "sunset" | "champagne";
export type LindoBrandMarkStyle = "emblem" | "lin";

export interface LindoBrandMarkProps {
  size?: number;
  variant?: LindoBrandVariant;
  /**
   * Brand artwork style:
   * - `"emblem"` (default): Brand v5 「书页托光」 (Open Book + Glowing Candle + Coffee Cup)
   * - `"lin"`: Preserved Brand v4 「Lin · 光感字标」
   */
  mark?: LindoBrandMarkStyle;
  showWordmark?: boolean;
  className?: string;
}

interface BrandPlateColors {
  readonly light: boolean;
  readonly bg: readonly [string, string, string];
  readonly main: readonly [string, string];
  readonly gold0: string;
  readonly gold1: string;
  readonly gold2: string;
  readonly gold3: string;
  readonly bloom: string;
}

const BRAND_PLATES: Record<Exclude<LindoBrandVariant, "auto">, BrandPlateColors> = {
  amber: {
    light: false,
    bg: ["#1A1F2B", "#0E1118", "#07090D"],
    main: ["#FFFFFF", "#DDE5F3"],
    gold0: "#FFFDF2",
    gold1: "#FFE282",
    gold2: "#FFB038",
    gold3: "#EB7216",
    bloom: "#FFB340",
  },
  ceramic: {
    light: true,
    bg: ["#FFFFFF", "#F8FAFD", "#EBF0F7"],
    main: ["#141821", "#293040"],
    gold0: "#FFF5C4",
    gold1: "#FFB83B",
    gold2: "#F28418",
    gold3: "#D65A0A",
    bloom: "#FFAA33",
  },
  sunset: {
    light: false,
    bg: ["#201830", "#120F1E", "#090811"],
    main: ["#FFFFFF", "#E8E6F5"],
    gold0: "#FFF6E8",
    gold1: "#FFD166",
    gold2: "#FF8456",
    gold3: "#E04E78",
    bloom: "#FF8A5C",
  },
  champagne: {
    light: false,
    bg: ["#191C22", "#0E1014", "#08090C"],
    main: ["#FFFFFF", "#E5EAF2"],
    gold0: "#FFFFFF",
    gold1: "#FFF0B8",
    gold2: "#F2C453",
    gold3: "#D69724",
    bloom: "#F2C453",
  },
};

/**
 * Brand v5 「书页托光」 (default, `mark="emblem"`) & preserved Brand v4 「Lin」 (`mark="lin"`):
 * - Dark default: `amber` (朝阳琥珀)
 * - Light default: `ceramic` (曦白琉璃)
 * Home navigation tab must use linear Home icon; keep BrandMark strictly in the top brand slot.
 */
export function LindoBrandMark({
  size = 28,
  variant = "auto",
  mark = "emblem",
  showWordmark = false,
  className,
}: LindoBrandMarkProps): React.ReactElement {
  const { mode } = useLindoTheme();
  const uid = useId().replace(/:/g, "");
  const resolved: Exclude<LindoBrandVariant, "auto"> =
    variant === "auto" ? (mode === "dark" ? "amber" : "ceramic") : variant;
  const plate = BRAND_PLATES[resolved];

  return (
    <span className={cn("inline-flex items-center gap-2 select-none", className)}>
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width={size}
        height={size}
        viewBox="0 0 100 100"
        aria-label="Lindo"
        role="img"
        className="shrink-0"
      >
        <defs>
          <linearGradient id={`${uid}_bg`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={plate.bg[0]} />
            <stop offset="56%" stopColor={plate.bg[1]} />
            <stop offset="100%" stopColor={plate.bg[2]} />
          </linearGradient>
          <radialGradient id={`${uid}_bloom`} cx="35%" cy="30%" r="64%">
            <stop offset="0%" stopColor={plate.bloom} stopOpacity={plate.light ? 0.30 : 0.48} />
            <stop offset="38%" stopColor={plate.bloom} stopOpacity={plate.light ? 0.10 : 0.16} />
            <stop offset="100%" stopColor={plate.bloom} stopOpacity={0} />
          </radialGradient>
          <radialGradient id={`${uid}_halo`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor={plate.gold1} stopOpacity={plate.light ? 0.38 : 0.55} />
            <stop offset="100%" stopColor={plate.gold2} stopOpacity={0} />
          </radialGradient>
          <linearGradient id={`${uid}_main`} x1="0" y1="0" x2="0.25" y2="1">
            <stop offset="0%" stopColor={plate.main[0]} />
            <stop offset="100%" stopColor={plate.main[1]} />
          </linearGradient>
          <linearGradient id={`${uid}_gold`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={plate.gold1} />
            <stop offset="50%" stopColor={plate.gold2} />
            <stop offset="100%" stopColor={plate.gold3} />
          </linearGradient>
          <radialGradient id={`${uid}_orb`} cx="46%" cy="62%" r="65%">
            <stop offset="0%" stopColor={plate.gold0} />
            <stop offset="46%" stopColor={plate.gold1} />
            <stop offset="100%" stopColor={plate.gold2} />
          </radialGradient>
          <linearGradient id={`${uid}_sheen`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#FFFFFF" stopOpacity={plate.light ? 0.55 : 0.09} />
            <stop offset="34%" stopColor="#FFFFFF" stopOpacity={0} />
          </linearGradient>
          <clipPath id={`${uid}_cp`}>
            <rect x="0" y="0" width="100" height="100" rx="22.5" />
          </clipPath>
          {mark === "lin" && (
            <mask id={`${uid}_mk`}>
              <rect width="100" height="100" fill="#FFFFFF" />
              <path
                d="M52.8 46.2 C52.8 45.1 53.7 44.2 54.8 44.2 H59.6 C60.7 44.2 61.6 45.1 61.6 46.2 V49.6 C64.2 45.8 68.4 43.4 73.6 43.4 C81.6 43.4 87.2 49.0 87.2 57.8 V76.2 C87.2 77.3 86.3 78.2 85.2 78.2 H80.6 C79.5 78.2 78.6 77.3 78.6 76.2 V58.4 C78.6 53.6 75.8 50.8 71.6 50.8 C66.8 50.8 63.2 54.2 61.6 59.0 V76.2 C61.6 77.3 60.7 78.2 59.6 78.2 H54.8 C53.7 78.2 52.8 77.3 52.8 76.2 Z"
                fill="#000000"
                stroke="#000000"
                strokeWidth="3.4"
                strokeLinejoin="round"
              />
            </mask>
          )}
        </defs>
        <g clipPath={`url(#${uid}_cp)`}>
          <rect width="100" height="100" fill={`url(#${uid}_bg)`} />
          <rect width="100" height="100" fill={`url(#${uid}_bloom)`} />
          {mark === "lin" ? (
            <g transform="translate(50 50) scale(0.86) translate(-50 -50)">
              <path
                d="M12.6 24 C12.6 22.9 13.5 22 14.6 22 H19.2 C20.3 22 21.2 22.9 21.2 24 V67.8 C21.2 69.0 22.2 70.0 23.4 70.0 H40.0 C41.1 70.0 42.0 70.9 42.0 72.0 V76.2 C42.0 77.3 41.1 78.2 40.0 78.2 H14.8 C13.6 78.2 12.6 77.2 12.6 76.0 Z"
                fill={`url(#${uid}_main)`}
              />
              <path
                d="M47.6 41.6 C47.6 40.4 48.5 39.5 49.7 39.5 H54.0 C55.1 39.5 56.0 40.4 56.0 41.5 V44.5 C59.0 40.2 63.8 37.6 69.8 37.6 C78.6 37.6 84.4 43.6 84.8 53.0 V75.8 C84.8 77.0 83.9 78.0 82.7 78.0 H79.0 V54.0 C79.0 48.6 75.0 45.2 69.2 45.2 C63.2 45.2 58.6 49.0 56.0 54.4 V76.0 C56.0 77.2 55.1 78.2 53.9 78.2 H49.7 C48.5 78.2 47.6 77.2 47.6 76.0 Z"
                fill={`url(#${uid}_gold)`}
                opacity="0.95"
                mask={`url(#${uid}_mk)`}
              />
              <path
                d="M52.8 46.2 C52.8 45.1 53.7 44.2 54.8 44.2 H59.6 C60.7 44.2 61.6 45.1 61.6 46.2 V49.6 C64.2 45.8 68.4 43.4 73.6 43.4 C81.6 43.4 87.2 49.0 87.2 57.8 V76.2 C87.2 77.3 86.3 78.2 85.2 78.2 H80.6 C79.5 78.2 78.6 77.3 78.6 76.2 V58.4 C78.6 53.6 75.8 50.8 71.6 50.8 C66.8 50.8 63.2 54.2 61.6 59.0 V76.2 C61.6 77.3 60.7 78.2 59.6 78.2 H54.8 C53.7 78.2 52.8 77.3 52.8 76.2 Z"
                fill={`url(#${uid}_main)`}
              />
              <path
                d="M34.3 42.2 C36.564 42.2 38.4 44.036 38.4 46.3 V60.9 C38.4 63.164 36.564 65.0 34.3 65.0 C32.036 65.0 30.2 63.164 30.2 60.9 V46.3 C30.2 44.036 32.036 42.2 34.3 42.2 Z"
                fill={`url(#${uid}_gold)`}
              />
              <path
                d="M34.3 21.9 A6.1 6.1 0 1 0 34.3 34.1 A6.1 6.1 0 1 0 34.3 21.9 Z"
                fill={`url(#${uid}_orb)`}
              />
              <circle cx="33.1" cy="26.5" r="1.65" fill="#FFFFFF" opacity={plate.light ? 0.55 : 0.65} />
            </g>
          ) : (
            <>
              <circle cx="35" cy="29.5" r="17" fill={`url(#${uid}_halo)`} />
              {/* Candle (i) */}
              <rect x="30.7" y="40.5" width="8.6" height="21.0" rx="3.4" fill={`url(#${uid}_main)`} />
              <rect x="30.7" y="40.5" width="8.6" height="5.2" rx="2.6" fill={`url(#${uid}_gold)`} opacity="0.92" />
              <path
                d="M35.0 16.5 C35.0 16.5 41.8 25.4 41.8 30.8 C41.8 34.6 38.8 37.6 35.0 37.6 C31.2 37.6 28.2 34.6 28.2 30.8 C28.2 25.4 35.0 16.5 35.0 16.5 Z"
                fill={`url(#${uid}_orb)`}
              />
              <path
                d="M35.0 25.0 C35.0 25.0 37.9 29.1 37.9 31.5 C37.9 33.1 36.6 34.4 35.0 34.4 C33.4 34.4 32.1 33.1 32.1 31.5 C32.1 29.1 35.0 25.0 35.0 25.0 Z"
                fill={plate.gold0}
                opacity="0.95"
              />
              {/* Coffee Cup (n) */}
              <path
                d="M51.3 42.4 H67.3 C68.6 42.4 69.6 43.4 69.6 44.7 V53.0 C69.6 57.8 65.7 61.5 60.9 61.5 H57.7 C52.9 61.5 49.0 57.8 49.0 53.0 V44.7 C49.0 43.4 50.0 42.4 51.3 42.4 Z"
                fill={`url(#${uid}_main)`}
              />
              <path
                d="M69.3 45.8 H72.0 C74.7 45.8 76.8 47.8 76.8 50.4 C76.8 53.0 74.7 55.0 72.0 55.0 H69.0"
                fill="none"
                stroke={`url(#${uid}_main)`}
                strokeWidth="3.9"
                strokeLinecap="round"
              />
              <rect x="53.0" y="45.9" width="12.6" height="3.1" rx="1.55" fill={`url(#${uid}_gold)`} />
              <path
                d="M56.2 37.4 C56.2 34.5 60.0 34.0 60.0 30.8"
                fill="none"
                stroke={`url(#${uid}_gold)`}
                strokeWidth="2.6"
                strokeLinecap="round"
                opacity="0.90"
              />
              <path
                d="M63.2 38.0 C63.2 35.8 65.8 35.4 65.8 33.0"
                fill="none"
                stroke={`url(#${uid}_gold)`}
                strokeWidth="2.1"
                strokeLinecap="round"
                opacity="0.52"
              />
              {/* Open Book (L) */}
              <path
                d="M16.2 68.4 C25.4 64.6 38.6 65.0 48.5 70.6 V80.0 C38.6 74.8 25.6 74.4 17.6 77.4 C16.5 77.8 15.3 77.0 15.3 75.8 V69.8 C15.3 69.2 15.6 68.6 16.2 68.4 Z"
                fill={`url(#${uid}_main)`}
              />
              <path
                d="M83.8 68.4 C74.6 64.6 61.4 65.0 51.5 70.6 V80.0 C61.4 74.8 74.4 74.4 82.4 77.4 C83.5 77.8 84.7 77.0 84.7 75.8 V69.8 C84.7 69.2 84.4 68.6 83.8 68.4 Z"
                fill={`url(#${uid}_gold)`}
              />
            </>
          )}
          <rect width="100" height="100" fill={`url(#${uid}_sheen)`} />
          <rect
            x="0.6"
            y="0.6"
            width="98.8"
            height="98.8"
            rx="21.9"
            fill="none"
            stroke={plate.light ? "rgba(17,20,28,0.09)" : "rgba(255,255,255,0.11)"}
            strokeWidth="1"
          />
        </g>
      </svg>
      {showWordmark && (
        <span
          className="font-semibold tracking-tight leading-none"
          style={{ fontSize: Math.max(15, Math.round(size * 0.68)) }}
        >
          <span style={{ color: "var(--lindo-ink-primary)" }}>Lin</span>
          <span style={{ color: "var(--lindo-logo-do)" }}>Do</span>
        </span>
      )}
    </span>
  );
}
