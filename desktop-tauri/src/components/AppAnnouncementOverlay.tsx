import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LinDoIcons } from "./LinDoIcons";

export interface AppAnnouncementInfo {
  active: boolean;
  reason: string;
  id: string;
  display: "modal" | "banner" | string;
  level: "info" | "warning" | string;
  title: string;
  body: string;
  topicId: number;
  actionText: string;
}

const FOCUS_REFRESH_COOLDOWN_MS = 60_000;

export function useAppAnnouncement(ready: boolean) {
  const [announcement, setAnnouncement] = useState<AppAnnouncementInfo | null>(null);
  const inFlightRef = useRef(false);
  const lastFetchAtRef = useRef(0);
  const dismissedIdsRef = useRef<Set<string>>(new Set());

  const refreshAnnouncement = useCallback(async (force = false) => {
    if (inFlightRef.current) return;
    const now = Date.now();
    if (!force && lastFetchAtRef.current > 0 && now - lastFetchAtRef.current < FOCUS_REFRESH_COOLDOWN_MS) {
      return;
    }
    inFlightRef.current = true;
    try {
      const res = await invoke<AppAnnouncementInfo>("fetch_app_announcement", { force });
      lastFetchAtRef.current = Date.now();
      if (res && res.active && res.id && !dismissedIdsRef.current.has(res.id.trim())) {
        setAnnouncement(res);
      } else {
        // Live revocation: if remote announcement was toggled to `enabled: false` or expired, hide immediately.
        setAnnouncement(null);
      }
    } catch {
      // Stamp cooldown on offline / transient network failure so foreground switches don't hammer timeouts.
      lastFetchAtRef.current = Date.now();
    } finally {
      inFlightRef.current = false;
    }
  }, []);

  const dismissAnnouncement = useCallback(async (id: string) => {
    const clean = id.trim();
    if (clean) {
      dismissedIdsRef.current.add(clean);
    }
    setAnnouncement((prev) => (prev && prev.id === clean ? null : prev));
    if (!clean) return;
    try {
      await invoke<boolean>("dismiss_app_announcement", { id: clean });
    } catch {
      // Ignore persistence error after optimistic UI hide.
    }
  }, []);

  useEffect(() => {
    if (!ready) return;
    const startupTimer = window.setTimeout(() => {
      void refreshAnnouncement(true);
    }, 1_200);

    const onForeground = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      void refreshAnnouncement(false);
    };
    const onManualTrigger = () => {
      void refreshAnnouncement(true);
    };
    document.addEventListener("visibilitychange", onForeground);
    window.addEventListener("focus", onForeground);
    window.addEventListener("online", onForeground);
    window.addEventListener("lindo:refresh-announcement", onManualTrigger);

    let unsubTauriFocus: (() => void) | null = null;
    let disposed = false;
    void listen<boolean>("lindo://window-focus", (ev) => {
      if (ev.payload === true) {
        void refreshAnnouncement(false);
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unsubTauriFocus = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      window.clearTimeout(startupTimer);
      document.removeEventListener("visibilitychange", onForeground);
      window.removeEventListener("focus", onForeground);
      window.removeEventListener("online", onForeground);
      window.removeEventListener("lindo:refresh-announcement", onManualTrigger);
      unsubTauriFocus?.();
    };
  }, [ready, refreshAnnouncement]);

  return { announcement, refreshAnnouncement, dismissAnnouncement };
}

export function AppAnnouncementBanner({
  info,
  onOpenTopic,
  onDismiss,
}: {
  info: AppAnnouncementInfo;
  onOpenTopic: (topicId: number, title: string) => void;
  onDismiss: (id: string) => void;
}) {
  const isWarning = info.level === "warning";
  const accentColor = isWarning ? "#D97706" : "var(--active-chip-text)";
  return (
    <div
      role="region"
      aria-label="应用公告"
      className="mx-3 mb-1.5 mt-1 flex items-start gap-2 rounded-xl px-3.5 py-2.5"
      style={{
        backgroundColor: isWarning ? "rgba(217, 119, 6, 0.09)" : "var(--subtle-surface)",
        border: isWarning
          ? "0.5px solid rgba(217, 119, 6, 0.30)"
          : "0.5px solid var(--hairline)",
      }}
    >
      <div className="min-w-0 flex-1">
        <div
          className="text-[12.5px] font-semibold leading-snug"
          style={{ color: "var(--ink-primary)" }}
        >
          {info.title}
        </div>
        <div
          className="mt-0.5 whitespace-pre-line text-[11.8px] leading-relaxed"
          style={{ color: "var(--ink-secondary)" }}
        >
          {info.body}
        </div>
        {info.topicId > 0 && (
          <button
            type="button"
            onClick={() => onOpenTopic(info.topicId, info.title)}
            className="mt-1.5 inline-flex items-center gap-1 text-[11.8px] font-semibold cursor-pointer hover:opacity-85"
            style={{ color: accentColor }}
          >
            <span>{info.actionText || "查看详情"}</span>
            <LinDoIcons.ChevronRight size={12} />
          </button>
        )}
      </div>
      <button
        type="button"
        aria-label="关闭公告"
        title="不再显示此条公告"
        onClick={() => onDismiss(info.id)}
        className="-mr-1 -mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg cursor-pointer transition-opacity hover:opacity-80"
        style={{ color: "var(--ink-tertiary)" }}
      >
        <LinDoIcons.Close size={15} />
      </button>
    </div>
  );
}

export function AppAnnouncementModal({
  info,
  onOpenTopic,
  onDismiss,
}: {
  info: AppAnnouncementInfo;
  onOpenTopic: (topicId: number, title: string) => void;
  onDismiss: (id: string) => void;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onDismiss(info.id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [info.id, onDismiss]);

  if (typeof document === "undefined") return null;

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={info.title}
      className="fixed inset-0 z-[190] flex items-center justify-center p-4"
      style={{
        backgroundColor: "rgba(0, 0, 0, 0.45)",
        backdropFilter: "blur(3px)",
      }}
      onClick={() => onDismiss(info.id)}
    >
      <div
        className="w-full max-w-[420px] rounded-2xl p-5 shadow-2xl"
        style={{
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
          color: "var(--ink-primary)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-3">
          <h3 className="min-w-0 flex-1 text-[16px] font-bold leading-snug">
            {info.title}
          </h3>
          <button
            type="button"
            aria-label="关闭公告弹窗"
            onClick={() => onDismiss(info.id)}
            className="-mr-1.5 -mt-1 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg cursor-pointer transition-opacity hover:opacity-80"
            style={{ color: "var(--ink-tertiary)" }}
          >
            <LinDoIcons.Close size={16} />
          </button>
        </div>

        <div
          className="mt-3 max-h-[280px] overflow-y-auto whitespace-pre-line text-[13.2px] leading-relaxed"
          style={{ color: "var(--ink-secondary)" }}
        >
          {info.body}
        </div>

        <div className="mt-5 flex items-center justify-end gap-2.5">
          {info.topicId > 0 && (
            <button
              type="button"
              onClick={() => {
                onDismiss(info.id);
                onOpenTopic(info.topicId, info.title);
              }}
              className="rounded-xl px-3.5 py-2 text-[13px] font-semibold cursor-pointer transition-opacity hover:opacity-85"
              style={{
                backgroundColor: "var(--subtle-surface)",
                border: "0.5px solid var(--hairline)",
                color: "var(--ink-primary)",
              }}
            >
              {info.actionText || "查看详情"}
            </button>
          )}
          <button
            type="button"
            onClick={() => onDismiss(info.id)}
            className="rounded-xl px-4 py-2 text-[13px] font-semibold cursor-pointer transition-opacity hover:opacity-90"
            style={{
              backgroundColor: "var(--publish-btn-bg)",
              color: "var(--publish-btn-fg)",
            }}
          >
            知道了
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
}
