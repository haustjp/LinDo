// @contract
// Owned state:    measured container width, wheel/drag pan & horizontal edge-fade state for 2-row badge strip
// Inputs/Events:  ProfileBadgesTwoRow (badges, onInspectBadge, onOpenAll)
// Forbidden:      Tauri IPC calls, global singletons
// Log tag:        [desktop.profile.badges_two_row]
// Targeted test:  scripts/fast-verify.sh --desktop-ts-only

import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { LinDoIcons } from "../../components/LinDoIcons";
import type { GrantedBadge } from "../../lib/types";
import { OfficialBadgeIcon } from "../sharedUi";

function estimateBadgeChipWidthPx(name: string, count = 1, fontScale = 1): number {
  let textPx = 0;
  for (let i = 0; i < name.length; i++) {
    const code = name.charCodeAt(i);
    if (code > 255) textPx += 11.5;
    else if (code >= 65 && code <= 90) textPx += 7.8;
    else textPx += 6.6;
  }
  const countExtra = count > 1 ? (`×${count}`.length * 6.8 + 4) : 0;
  return Math.ceil((textPx + countExtra) * Math.max(1, fontScale) + 36);
}

export interface TwoRowBadgeLayout {
  row0: GrantedBadge[];
  row1: GrantedBadge[];
  totalInRow0: boolean;
  overflows: boolean;
  totalPillWidthPx: number;
}

/**
 * Packs earned badges into strictly <= 2 rows:
 * - If all badges + total pill fit statically in <= 2 rows within `containerWidthPx`, keep them static (no scroll/fade)
 *   with `[全部 N 枚 >]` inline right after the last badge.
 * - If more badges exist than fit in 2 static rows, include ALL badges across 2 width-balanced horizontal rows
 *   (filling the initial viewport of Row 0 then Row 1 in natural reading order, then greedily balancing remaining
 *   badges across both rows) while `[全部 N 枚 >]` docks cleanly at bottom-right with trailing clearance on Row 1.
 */
export function splitTwoRowBadgesWithPeek(
  badges: GrantedBadge[],
  containerWidthPx: number,
  totalCount: number,
  fontScale = 1
): TwoRowBadgeLayout {
  const scale = Math.max(1, fontScale);
  const totalLabel = totalCount > 0 ? `全部 ${totalCount} 枚` : "徽章";
  const totalPillW = Math.ceil(totalLabel.length * 10.2 * scale + 32);
  if (badges.length === 0) {
    return { row0: [], row1: [], totalInRow0: true, overflows: false, totalPillWidthPx: totalPillW };
  }
  const maxWidth = Math.max(220, containerWidthPx);
  const gap = 6;
  const widths = badges.map((b) =>
    Math.min(maxWidth, estimateBadgeChipWidthPx(b.name || "", b.count ?? 1, scale))
  );

  // 1. Check whether everything fits statically within <= 2 rows.
  const sRow0: GrantedBadge[] = [];
  const sRow1: GrantedBadge[] = [];
  let sRow0W = 0;
  let sRow1W = 0;
  let idx = 0;
  while (idx < badges.length) {
    const w = widths[idx];
    const nextW = sRow0.length === 0 ? w : sRow0W + gap + w;
    if (sRow0.length === 0 || nextW <= maxWidth) {
      sRow0.push(badges[idx]);
      sRow0W = nextW;
      idx += 1;
    } else {
      break;
    }
  }
  if (idx >= badges.length) {
    const withTotal = sRow0.length === 0 ? totalPillW : sRow0W + gap + totalPillW;
    return {
      row0: sRow0,
      row1: [],
      totalInRow0: withTotal <= maxWidth,
      overflows: false,
      totalPillWidthPx: totalPillW,
    };
  }
  while (idx < badges.length) {
    const w = widths[idx];
    const nextW = sRow1.length === 0 ? w : sRow1W + gap + w;
    if (nextW + gap + totalPillW <= maxWidth) {
      sRow1.push(badges[idx]);
      sRow1W = nextW;
      idx += 1;
    } else {
      break;
    }
  }
  if (idx >= badges.length) {
    return {
      row0: sRow0,
      row1: sRow1,
      totalInRow0: false,
      overflows: false,
      totalPillWidthPx: totalPillW,
    };
  }

  // 2. Overflow mode: fill initial viewport of Row 0 then Row 1 in natural order, then balance ALL remaining badges.
  const row0: GrantedBadge[] = [];
  const row1: GrantedBadge[] = [];
  let row0W = 0;
  let row1W = 0;
  let pIdx = 0;
  while (pIdx < badges.length) {
    const w = widths[pIdx];
    row0W = row0.length === 0 ? w : row0W + gap + w;
    row0.push(badges[pIdx]);
    pIdx += 1;
    if (row0W > maxWidth) break;
  }
  while (pIdx < badges.length) {
    const w = widths[pIdx];
    row1W = row1.length === 0 ? w : row1W + gap + w;
    row1.push(badges[pIdx]);
    pIdx += 1;
    if (row1W + gap + totalPillW > maxWidth) break;
  }
  while (pIdx < badges.length) {
    const w = widths[pIdx];
    if (row0W <= row1W + gap + totalPillW) {
      row0W = row0.length === 0 ? w : row0W + gap + w;
      row0.push(badges[pIdx]);
    } else {
      row1W = row1.length === 0 ? w : row1W + gap + w;
      row1.push(badges[pIdx]);
    }
    pIdx += 1;
  }
  return {
    row0,
    row1,
    totalInRow0: false,
    overflows: true,
    totalPillWidthPx: totalPillW,
  };
}

export function pickTwoRowBadges(
  badges: GrantedBadge[],
  containerWidthPx: number,
  totalCount: number,
  fontScale = 1
): GrantedBadge[] {
  const layout = splitTwoRowBadgesWithPeek(badges, containerWidthPx, totalCount, fontScale);
  return [...layout.row0, ...layout.row1];
}

function readMetaFontScale(): number {
  if (typeof document === "undefined" || typeof getComputedStyle === "undefined") return 1;
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--font-scale-meta").trim();
  const parsed = Number.parseFloat(raw);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
}

const BADGE_SKELETON_ROW0_WIDTHS = [46, 38, 62, 50, 52, 44, 54, 48];
const BADGE_SKELETON_ROW1_WIDTHS = [58, 96, 52, 60, 38, 52, 64];

export const ProfileBadgesTwoRow: React.FC<{
  badges: GrantedBadge[];
  loading?: boolean;
  enableAnimations?: boolean;
  onInspectBadge?: (badge: GrantedBadge) => void;
  onOpenAll: () => void;
}> = ({ badges, loading = false, enableAnimations: _enableAnimations = false, onInspectBadge, onOpenAll }) => {
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const dockedAllRef = useRef<HTMLDivElement | null>(null);
  const suppressClickRef = useRef(false);
  const [containerWidth, setContainerWidth] = useState<number>(560);
  const [dockedPillWidth, setDockedPillWidth] = useState<number>(0);
  const [fontScale, setFontScale] = useState<number>(() => readMetaFontScale());
  const [measured, setMeasured] = useState(false);
  const [canScrollLeft, setCanScrollLeft] = useState(false);
  const [canScrollRight, setCanScrollRight] = useState(false);
  const [isDragging, setIsDragging] = useState(false);

  const totalCount = badges.length;
  const layout = useMemo(
    () => splitTwoRowBadgesWithPeek(badges, containerWidth, totalCount, fontScale),
    [badges, containerWidth, totalCount, fontScale]
  );

  const syncScrollFades = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    if (el.clientWidth > 0) {
      setMeasured(true);
    }
    if (dockedAllRef.current && dockedAllRef.current.offsetWidth > 0) {
      setDockedPillWidth(dockedAllRef.current.offsetWidth);
    }
    const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth);
    setCanScrollLeft(el.scrollLeft > 2);
    setCanScrollRight(maxScroll > 2 && el.scrollLeft < maxScroll - 2);
  }, []);

  useLayoutEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const syncMetrics = () => {
      const w = el.clientWidth;
      if (w > 0) setContainerWidth(w);
      setFontScale(readMetaFontScale());
      syncScrollFades();
    };
    syncMetrics();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(syncMetrics);
    observer.observe(el);
    return () => observer.disconnect();
  }, [badges, syncScrollFades]);

  useLayoutEffect(() => {
    syncScrollFades();
  }, [layout, dockedPillWidth, syncScrollFades]);

  // Translate Desktop vertical mouse wheel (deltaY) into horizontal badge-strip scroll when scrollable.
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) return;
      const maxScroll = el.scrollWidth - el.clientWidth;
      if (maxScroll <= 2) return;
      const unitScale = e.deltaMode === 1 ? 20 : e.deltaMode === 2 ? Math.max(120, el.clientWidth * 0.85) : 1;
      const dx = e.deltaX * unitScale;
      const dy = e.deltaY * unitScale;
      // Only intercept predominantly vertical mouse-wheel ticks; native horizontal trackpad pan handles deltaX smoothly.
      if (Math.abs(dy) <= Math.abs(dx) || Math.abs(dy) < 0.5) return;
      const canConsumeRight = dy > 0 && el.scrollLeft < maxScroll - 1;
      const canConsumeLeft = dy < 0 && el.scrollLeft > 1;
      if (!canConsumeRight && !canConsumeLeft) return;
      e.preventDefault();
      el.scrollLeft = Math.min(maxScroll, Math.max(0, el.scrollLeft + dy));
      syncScrollFades();
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [loading, badges.length, syncScrollFades]);

  const dragCleanupRef = useRef<(() => void) | null>(null);
  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  const handleMouseDown = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
      suppressClickRef.current = false;
      const el = scrollerRef.current;
      if (!el || el.scrollWidth - el.clientWidth <= 2) return;
      const startX = e.clientX;
      const startScrollLeft = el.scrollLeft;
      let dragged = false;
      let suppressTimer: number | null = null;
      let captureHandler: ((clickEv: MouseEvent) => void) | null = null;

      const clearAll = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        if (captureHandler) {
          window.removeEventListener("click", captureHandler, true);
          captureHandler = null;
        }
        if (suppressTimer !== null) {
          window.clearTimeout(suppressTimer);
          suppressTimer = null;
        }
        suppressClickRef.current = false;
        if (dragCleanupRef.current === clearAll) {
          dragCleanupRef.current = null;
        }
      };

      const onMove = (ev: MouseEvent) => {
        const dx = ev.clientX - startX;
        if (!dragged && Math.abs(dx) > 5) {
          dragged = true;
          suppressClickRef.current = true;
          setIsDragging(true);
        }
        if (dragged) {
          ev.preventDefault();
          el.scrollLeft = startScrollLeft - dx;
          syncScrollFades();
        }
      };

      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        if (dragged) {
          setIsDragging(false);
          const clearSuppress = () => {
            clearAll();
          };
          captureHandler = (clickEv: MouseEvent) => {
            clickEv.preventDefault();
            clickEv.stopPropagation();
            clearSuppress();
          };
          window.addEventListener("click", captureHandler, true);
          suppressTimer = window.setTimeout(clearSuppress, 0);
        } else {
          clearAll();
        }
      };

      dragCleanupRef.current = clearAll;
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [syncScrollFades]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      const el = scrollerRef.current;
      if (!el || el.scrollWidth - el.clientWidth <= 2) return;
      if (e.key === "ArrowRight") {
        e.preventDefault();
        el.scrollBy({ left: 180, behavior: "smooth" });
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        el.scrollBy({ left: -180, behavior: "smooth" });
      }
    },
    []
  );

  const renderBadgeButton = (badge: GrantedBadge) => (
    <button
      key={badge.id}
      type="button"
      onClick={(e) => {
        if (suppressClickRef.current) {
          e.preventDefault();
          e.stopPropagation();
          return;
        }
        if (onInspectBadge) onInspectBadge(badge);
        else onOpenAll();
      }}
      className="lindo-interactive inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[6px] px-2 py-1.5 text-[11.5px] font-medium cursor-pointer"
      style={{
        backgroundColor: "var(--subtle-surface)",
        border: "0.5px solid var(--hairline)",
        color: "var(--ink-primary)",
      }}
    >
      <span className="inline-flex shrink-0 items-center">
        <OfficialBadgeIcon badge={badge} size={13} />
      </span>
      <span className="max-w-[180px] truncate">{badge.name}</span>
    </button>
  );

  const totalButton = (
    <button
      type="button"
      data-testid="profile-badges-all-btn"
      onClick={(e) => {
        if (suppressClickRef.current) {
          e.preventDefault();
          e.stopPropagation();
          return;
        }
        onOpenAll();
      }}
      className="lindo-interactive inline-flex shrink-0 items-center gap-0.5 whitespace-nowrap rounded-[6px] px-2 py-1.5 text-[11.5px] font-semibold cursor-pointer"
      style={{
        backgroundColor: "var(--subtle-surface)",
        border: "0.5px solid var(--hairline)",
        color: "var(--ink-secondary)",
      }}
    >
      <span>{totalCount > 0 ? `全部 ${totalCount} 枚` : "徽章"}</span>
      <LinDoIcons.ChevronRight size={12} />
    </button>
  );

  if (loading && badges.length === 0) {
    // Two-Tier Motion: loading skeletons are functional loading animations and animate by default
    // (CSS automatically disables `.lindo-shimmer::after` under `html.lindo-theme-lightweight` and `prefers-reduced-motion: reduce`).
    const shimmerCls = "lindo-shimmer";
    const renderSkeletonRow = (widths: number[], rowKey: string) => (
      <div className="flex flex-nowrap items-center gap-1.5">
        {widths.map((barW, idx) => (
          <div
            key={`${rowKey}-${idx}`}
            aria-hidden="true"
            className={`inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[6px] px-2 py-1.5 text-[11.5px] font-medium ${shimmerCls}`}
            style={{
              backgroundColor: "var(--subtle-surface)",
              border: "0.5px solid var(--hairline)",
            }}
          >
            <span
              className="inline-block h-[13px] w-[13px] shrink-0 rounded-full"
              style={{ backgroundColor: "color-mix(in srgb, var(--ink-primary) 11%, transparent)" }}
            />
            <span
              className="inline-block h-[10px] rounded-[4px]"
              style={{
                width: `${barW}px`,
                backgroundColor: "color-mix(in srgb, var(--ink-primary) 10%, transparent)",
              }}
            />
            <span className="inline-block w-0 overflow-hidden select-none opacity-0" aria-hidden="true">
              {"\u00A0"}
            </span>
          </div>
        ))}
      </div>
    );
    return (
      <div
        data-testid="profile-badges-skeleton"
        aria-busy="true"
        aria-label="正在加载徽章"
        className="relative mt-4 overflow-hidden"
      >
        <div className="flex w-max min-w-full flex-col gap-2">
          {renderSkeletonRow(BADGE_SKELETON_ROW0_WIDTHS, "r0")}
          {renderSkeletonRow(BADGE_SKELETON_ROW1_WIDTHS, "r1")}
        </div>
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 right-0 w-9"
          style={{
            background:
              "linear-gradient(to right, color-mix(in srgb, var(--card-surface) 0%, transparent), color-mix(in srgb, var(--card-surface) 78%, transparent) 58%, var(--card-surface))",
          }}
        />
      </div>
    );
  }

  const showRightEdge = measured ? canScrollRight : (canScrollRight || (layout.overflows && !canScrollLeft));
  const row1DockReservePx = layout.overflows
    ? Math.max(layout.totalPillWidthPx, dockedPillWidth) + 8
    : 0;

  return (
    <div data-testid="profile-badges-two-row" className="relative mt-4">
      <div
        ref={scrollerRef}
        onScroll={syncScrollFades}
        onMouseDown={handleMouseDown}
        onKeyDown={handleKeyDown}
        className={`overflow-x-auto no-scrollbar ${isDragging ? "cursor-grabbing select-none" : ""}`}
      >
        <div className="flex w-max min-w-full flex-col gap-2">
          <div className="flex flex-nowrap items-center gap-1.5">
            {layout.row0.map(renderBadgeButton)}
            {!layout.overflows && layout.totalInRow0 ? totalButton : null}
          </div>
          {!layout.totalInRow0 ? (
            <div className="flex flex-nowrap items-center gap-1.5">
              {layout.row1.map(renderBadgeButton)}
              {layout.overflows ? (
                <span
                  aria-hidden="true"
                  className="inline-block shrink-0"
                  style={{ width: `${row1DockReservePx}px` }}
                />
              ) : (
                totalButton
              )}
            </div>
          ) : null}
        </div>
      </div>

      {layout.overflows ? (
        <div className="pointer-events-none absolute right-0 bottom-0 flex items-center">
          {showRightEdge ? (
            <span
              aria-hidden="true"
              className="inline-block h-full min-h-[28px] w-7"
              style={{
                background:
                  "linear-gradient(to right, color-mix(in srgb, var(--card-surface) 0%, transparent), color-mix(in srgb, var(--card-surface) 84%, transparent) 62%, var(--card-surface))",
              }}
            />
          ) : null}
          <div
            ref={dockedAllRef}
            className="pointer-events-auto pl-1"
            style={{ backgroundColor: "var(--card-surface)" }}
          >
            {totalButton}
          </div>
        </div>
      ) : null}

      {canScrollLeft ? (
        <div
          aria-hidden="true"
          data-testid="profile-badges-left-fade"
          className="pointer-events-none absolute inset-y-0 left-0 w-6"
          style={{
            background:
              "linear-gradient(to right, var(--card-surface), color-mix(in srgb, var(--card-surface) 72%, transparent) 55%, color-mix(in srgb, var(--card-surface) 0%, transparent))",
          }}
        />
      ) : null}

      {showRightEdge ? (
        <div
          aria-hidden="true"
          data-testid="profile-badges-right-fade"
          className={`pointer-events-none absolute top-0 right-0 w-9 ${layout.overflows ? "h-[30px]" : "inset-y-0"}`}
          style={{
            background:
              "linear-gradient(to right, color-mix(in srgb, var(--card-surface) 0%, transparent), color-mix(in srgb, var(--card-surface) 78%, transparent) 58%, var(--card-surface))",
          }}
        />
      ) : null}
    </div>
  );
};
