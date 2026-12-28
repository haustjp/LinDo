// @contract
// Owned state:    none (thin Tauri IPC adapter for Core LocalNotificationPolicyState & OS notification delivery)
// Inputs/Events:  evaluateAndNotifyMessages, resetLocalNotificationState, takePendingOpenMessagesTab
// Forbidden:      duplicating unread delta/cooldown/baseline logic in TypeScript
// Log tag:        [desktop.local_notify]
// Targeted test:  cd desktop-tauri && npx vitest run src/__tests__/notificationUnreadSync.test.ts

import { invoke } from "@tauri-apps/api/core";

export type LocalNotificationRouteTab = "notifications" | "pm" | "chat";

export interface LocalNotificationObservationInput {
  owner: string;
  notifications: number;
  privateMessages: number;
  chatUnread: number;
  appInForeground: boolean;
  activeSurface: "messages_notifications" | "messages_pm" | "messages_chat" | "other";
  enabled?: boolean;
  forumReady?: boolean;
  chatReady?: boolean;
  latestNotificationId?: number;
  latestActor?: string;
  latestTitle?: string;
  fromLivePush?: boolean;
}

export interface LocalNotificationDecisionResult {
  shouldNotify: boolean;
  title: string;
  body: string;
  routeTab: LocalNotificationRouteTab | "";
  totalDelta: number;
  reason: string;
  badgeCount?: number;
  clearAllDelivered?: boolean;
  clearDeliveredSlots?: LocalNotificationRouteTab[];
}

export function normalizeLocalNotificationRouteTab(raw: unknown): LocalNotificationRouteTab {
  const clean = String(raw ?? "").trim().toLowerCase();
  return clean === "pm" || clean === "chat" ? clean : "notifications";
}

export async function evaluateAndNotifyMessages(
  obs: LocalNotificationObservationInput
): Promise<LocalNotificationDecisionResult | null> {
  try {
    return await invoke<LocalNotificationDecisionResult>("evaluate_and_notify_messages", {
      payload: {
        owner: obs.owner,
        notifications: Math.max(0, Math.floor(obs.notifications)),
        privateMessages: Math.max(0, Math.floor(obs.privateMessages)),
        chatUnread: Math.max(0, Math.floor(obs.chatUnread)),
        appInForeground: obs.appInForeground,
        activeSurface: obs.activeSurface,
        enabled: obs.enabled !== false,
        forumReady: obs.forumReady !== false,
        chatReady: obs.chatReady !== false,
        latestNotificationId: obs.latestNotificationId ?? 0,
        latestActor: obs.latestActor ?? "",
        latestTitle: obs.latestTitle ?? "",
        fromLivePush: obs.fromLivePush === true,
      },
    });
  } catch {
    return null;
  }
}

export async function resetLocalNotificationState(): Promise<void> {
  try {
    await invoke("reset_local_notification_state");
  } catch {
    // ignore in non-Tauri test environments
  }
}

export async function takePendingOpenMessagesTab(): Promise<LocalNotificationRouteTab | null> {
  try {
    const raw = await invoke<string | null>("take_pending_open_messages_tab");
    if (!raw || typeof raw !== "string" || !raw.trim()) return null;
    return normalizeLocalNotificationRouteTab(raw);
  } catch {
    return null;
  }
}
