"use client";

import clsx from "clsx";
import { assetPath } from "@/lib/site";

/**
 * LinDo 默认品牌徽标（Brand v5 Emblem：暖焰烛火 · 咖啡杯 · 摊开书页）。
 * 由 CSS `.dark` 在首帧直接切换瓷白（浅色）与曜黑琥珀（深色），零水合闪烁。
 */
export function LindoEmblem({
  size = 32,
  className,
}: {
  size?: number;
  className?: string;
}) {
  return (
    <span
      className={clsx("relative inline-block shrink-0 select-none", className)}
      style={{ width: size, height: size }}
    >
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src={assetPath("/brand/emblem-ceramic.svg")}
        alt=""
        width={size}
        height={size}
        className="block h-full w-full dark:hidden"
        draggable={false}
      />
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src={assetPath("/brand/emblem-amber.svg")}
        alt=""
        width={size}
        height={size}
        className="hidden h-full w-full dark:block"
        draggable={false}
      />
    </span>
  );
}

/** 兼容旧引用的导出别名，统一渲染新默认品牌徽标 */
export const LingduHead = LindoEmblem;

export function Wordmark({ size = 20, className }: { size?: number; className?: string }) {
  return (
    <span className={clsx("font-semibold tracking-tight", className)} style={{ fontSize: size, lineHeight: 1 }}>
      Lin<span style={{ color: "var(--logo-do)" }}>Do</span>
    </span>
  );
}
