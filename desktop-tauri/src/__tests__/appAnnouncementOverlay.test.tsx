import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  AppAnnouncementBanner,
  AppAnnouncementModal,
  type AppAnnouncementInfo,
} from "../components/AppAnnouncementOverlay";

const SAMPLE_ANNOUNCEMENT: AppAnnouncementInfo = {
  active: true,
  reason: "ok",
  id: "2026-12-31-proxy-first",
  display: "banner",
  level: "info",
  title: "默认网络模式调整为「代理优先」",
  body: "开代理使用时请保持固定节点，以获得稳定的阅读数据同步。",
  topicId: 3328943,
  actionText: "查看说明",
};

describe("AppAnnouncementOverlay", () => {
  let host: HTMLDivElement;
  let root: Root;

  beforeEach(() => {
    (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });

  it("renders banner announcement and dispatches openTopic + dismiss callbacks", async () => {
    const onOpenTopic = vi.fn();
    const onDismiss = vi.fn();
    await act(async () => {
      root.render(
        <AppAnnouncementBanner
          info={SAMPLE_ANNOUNCEMENT}
          onOpenTopic={onOpenTopic}
          onDismiss={onDismiss}
        />
      );
    });

    expect(host.textContent).toContain("默认网络模式调整为「代理优先」");
    const actionBtn = [...host.querySelectorAll("button")].find((b) =>
      b.textContent?.includes("查看说明")
    );
    expect(actionBtn).toBeDefined();
    await act(async () => {
      actionBtn!.click();
    });
    expect(onOpenTopic).toHaveBeenCalledWith(3328943, "默认网络模式调整为「代理优先」");

    const closeBtn = host.querySelector('button[aria-label="关闭公告"]') as HTMLButtonElement | null;
    expect(closeBtn).not.toBeNull();
    await act(async () => {
      closeBtn!.click();
    });
    expect(onDismiss).toHaveBeenCalledWith("2026-12-31-proxy-first");
  });

  it("portals modal announcement to document.body and dismisses on acknowledge", async () => {
    const onOpenTopic = vi.fn();
    const onDismiss = vi.fn();
    await act(async () => {
      root.render(
        <AppAnnouncementModal
          info={{ ...SAMPLE_ANNOUNCEMENT, display: "modal", level: "warning" }}
          onOpenTopic={onOpenTopic}
          onDismiss={onDismiss}
        />
      );
    });

    const dialog = document.body.querySelector('[role="dialog"]');
    expect(dialog).not.toBeNull();
    expect(dialog?.parentElement).toBe(document.body);
    const okBtn = [...document.body.querySelectorAll("button")].find(
      (b) => b.textContent === "知道了"
    );
    expect(okBtn).toBeDefined();
    await act(async () => {
      okBtn!.click();
    });
    expect(onDismiss).toHaveBeenCalledWith("2026-12-31-proxy-first");
  });
});
