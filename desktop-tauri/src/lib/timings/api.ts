// @contract
// Owned state:    desktopScreenTrack (canonical ScreenTrackController instance)
// Inputs/Events:  sendTopicTimingsBatch, pauseAndDropPendingTimings, resumeTimingsAfterVerify, flushTopicTimingsNow
// Forbidden:      bypassing ScreenTrackController challenge isolation
// Log tag:        [desktop.timings]
// Targeted test:  cd desktop-tauri && npx vitest run src/__tests__/cpuOptimization.test.ts

import { LindoDiscourseClient } from "../LindoDiscourseClient";
import { recordConfirmedTopicFloorForNotifications } from "../notifications/api";
import { registerAccountCleanupListener } from "../session/desktopSessionContext";
import {
ScreenTrackController,
type TimingBatchPayload,
type TimingSendOutcome,
} from "../screenTrack";

const DROP_COOLDOWN_STEPS_MS = [120_000, 240_000, 300_000] as const;
const DROP_COOLDOWN_IDLE_RESET_MS = 10 * 60 * 1000;
const MAX_DROP_COOLDOWN_MS = 10 * 60 * 1000;
let dropCooldownStreak = 0;
let lastDropCooldownAtMs = 0;
const cooldownResetListeners = new Set<() => void>();

export function registerTimingsCooldownResetListener(listener: () => void): () => void {
  cooldownResetListeners.add(listener);
  return () => {
    cooldownResetListeners.delete(listener);
  };
}

function notifyTimingsCooldownResetListeners(): void {
  for (const listener of Array.from(cooldownResetListeners)) {
    try {
      listener();
    } catch {
      // ignore listener cleanup errors
    }
  }
}

function resetDropCooldown(): void {
  dropCooldownStreak = 0;
  lastDropCooldownAtMs = 0;
}

function nextDropCooldownMs(nowMs = Date.now(), minMs = 0): number {
  if (
    lastDropCooldownAtMs <= 0 ||
    nowMs < lastDropCooldownAtMs ||
    nowMs - lastDropCooldownAtMs > DROP_COOLDOWN_IDLE_RESET_MS
  ) {
    dropCooldownStreak = 0;
  }
  const idx = Math.min(dropCooldownStreak, DROP_COOLDOWN_STEPS_MS.length - 1);
  dropCooldownStreak += 1;
  lastDropCooldownAtMs = nowMs;
  const clampedMinMs = Number.isFinite(minMs)
    ? Math.min(Math.max(0, minMs), MAX_DROP_COOLDOWN_MS)
    : 0;
  return Math.max(DROP_COOLDOWN_STEPS_MS[idx], clampedMinMs);
}

export async function sendTopicTimingsBatch(
  batch: TimingBatchPayload
): Promise<TimingSendOutcome> {
  const timings: Record<string, number> = {};
  let validCount = 0;
  for (const [k, ms] of Object.entries(batch.timings)) {
    if (Number(k) > 0 && Number.isFinite(ms) && ms > 0) {
      timings[String(k)] = Math.max(100, Math.round(ms));
      validCount += 1;
    }
  }
  if (batch.topicId <= 0 || validCount === 0) return "ok";

  try {
    const res = await LindoDiscourseClient.sendTopicTimings({
      topicId: batch.topicId,
      topicTimeMs: Math.max(100, Math.round(batch.topicTimeMs)),
      timings,
      isPresent: batch.isPresent,
    });
    if (res.ok) {
      resetDropCooldown();
      return "ok";
    }
    const local = Boolean(res.localCooldown || res.locallyDeferred);
    if (local && !res.isUnauthenticated) {
      return { deferMs: Math.max(5_000, res.retryAfterMs ?? 15_000), local: true };
    }
    if (res.isUnauthenticated || res.status === 401 || res.status === 404) {
      return "drop";
    }
    // Core-confirmed transient failures (e.g. non-challenge BAD CSRF 403/422 or 5xx): allow bounded retry.
    if (res.transientError && !res.isChallenge && res.status !== 429) {
      return "retryable";
    }
    // Drop cleanly on Cloudflare challenges or HTTP 429 rate-limits without hoarding,
    // advancing an in-memory cooldown (120s -> 240s -> 300s) so dropped batches never hammer the endpoint.
    if (res.isChallenge || res.status === 429) {
      const deferMs = nextDropCooldownMs(Date.now(), res.retryAfterMs ?? 0);
      return { deferMs, local: false };
    }
    // Non-challenge, non-transient business 403 (e.g. restricted single topic):
    // drop only this batch without advancing global session cooldown for healthy topics.
    if (res.status === 403) {
      return "drop";
    }
    return "retryable";
  } catch {
    return "retryable";
  }
}

export const desktopScreenTrack = new ScreenTrackController({
  sendBatch: sendTopicTimingsBatch,
  minSendIntervalMs: 15_000,
  postVerifyQuietMs: 20_000,
  startupQuietMs: 15_000,
  onConfirmed: (topicId, maxPostNum) => {
    recordConfirmedTopicFloorForNotifications(topicId, maxPostNum);
  },
});

registerAccountCleanupListener((username) => {
  resetDropCooldown();
  desktopScreenTrack.clearPersistedAccount(username ?? desktopScreenTrack.getAccountScope());
});

/**
 * Cloudflare 验证期间暂停发送并丢弃内存中的待发阅读时长批次，不落盘、不囤积重放。
 */
export function pauseAndDropPendingTimings(): void {
  desktopScreenTrack.pauseAndDropPending();
}

export function resumeTimingsAfterVerify(options?: { clearCooldown?: boolean }): void {
  const clearCooldown = options?.clearCooldown !== false;
  if (clearCooldown) {
    resetDropCooldown();
    desktopScreenTrack.resumeAfterVerify(undefined, { clearCooldown: true });
    notifyTimingsCooldownResetListeners();
  } else {
    desktopScreenTrack.resumeAfterVerify(undefined, { clearCooldown: false });
  }
}

export function clearTimingsCooldownOnRouteChange(): void {
  resetDropCooldown();
  desktopScreenTrack.clearSendBlock();
  notifyTimingsCooldownResetListeners();
}

export async function flushTopicTimingsNow(): Promise<void> {
  await desktopScreenTrack.flushNow();
}

/* ==================== 5. 社区通知中心 (1:1 对齐 fetchUserNotifications & parseNotificationItemsFromRoot) ==================== */

