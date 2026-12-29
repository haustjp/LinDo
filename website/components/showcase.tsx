"use client";

import { useRef, useState } from "react";
import { IconMoon, IconSun } from "@/components/icons";
import { originFromEvent, useThemeSwitch } from "@/components/theme";
import { APP_SCREENSHOTS, ThemeScreenshot, type ScreenshotKey } from "@/components/theme-screenshot";

type DeviceSpec = {
  id: ScreenshotKey;
  label: string;
  caption: string;
  detail: string;
  highlights?: readonly string[];
};

const DEVICES: readonly DeviceSpec[] = [
  {
    id: "desktop",
    label: "桌面端",
    caption: "macOS / Windows / Linux · Tauri 2 原生双栏工作台",
    detail: "列表与正文并排浏览，支持多标签页、一键沉浸阅读与实时消息推送。",
  },
  {
    id: "phone",
    label: "手机",
    caption: "Android & 鸿蒙 NEXT · 单手顺滑阅读",
    detail: "为竖屏通勤阅读量身调校的排版层级与手势体验。",
    highlights: [
      "底部液态胶囊快速定位楼层与返回 #1 楼",
      "消息中心 MessageBus 长连接后台实时推送",
      "聊天头像直达名片，长按引用或复制 @ID",
    ],
  },
  {
    id: "fold",
    label: "折叠屏",
    caption: "展开内屏 · 自适应左右分栏",
    detail: "外屏轻便单栏，展开后自然呈现列表与正文双栏，拖动中间分隔线自由调节比例。",
  },
  {
    id: "tablet",
    label: "平板",
    caption: "横屏宽画幅 · 桌面级信息效率",
    detail: "大屏并排刷帖、查图与回复，兼顾高信息密度与舒适留白。",
  },
];

export function DeviceShowcase() {
  const { isDark, mounted, set } = useThemeSwitch();
  const [selected, setSelected] = useState<ScreenshotKey>("desktop");
  const [lightboxDevice, setLightboxDevice] = useState<ScreenshotKey>("desktop");
  const dialog = useRef<HTMLDialogElement>(null);

  const current = DEVICES.find((d) => d.id === selected) ?? DEVICES[0];
  const currentShot = APP_SCREENSHOTS[current.id];

  const openLightbox = (device: ScreenshotKey) => {
    setLightboxDevice(device);
    dialog.current?.showModal();
  };

  return (
    <div id="screens" className="hero-stage">
      <div className="stage-controls">
        <div className="stage-device-tabs" role="tablist" aria-label="各端界面">
          {DEVICES.map(({ id, label }) => {
            const active = selected === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                aria-controls={`stage-panel-${id}`}
                id={`stage-tab-${id}`}
                className="stage-device-tab"
                data-active={active ? "true" : undefined}
                onClick={() => setSelected(id)}
              >
                {label}
              </button>
            );
          })}
        </div>

        <div className="stage-theme-switch" role="group" aria-label="切换预览主题">
          <button
            type="button"
            className="stage-theme-btn stage-theme-light"
            disabled={!mounted}
            aria-pressed={mounted ? !isDark : undefined}
            onClick={(e) => set("light", originFromEvent(e))}
          >
            <IconSun size={13} />
            浅色
          </button>
          <button
            type="button"
            className="stage-theme-btn stage-theme-dark"
            disabled={!mounted}
            aria-pressed={mounted ? isDark : undefined}
            onClick={(e) => set("dark", originFromEvent(e))}
          >
            <IconMoon size={13} />
            深色
          </button>
        </div>
      </div>

      <div
        id={`stage-panel-${current.id}`}
        role="tabpanel"
        aria-labelledby={`stage-tab-${current.id}`}
        className="stage-canvas"
        data-device={current.id}
      >
        {current.id === "phone" ? (
          <div className="stage-phone-layout">
            <button
              type="button"
              className="stage-shot-trigger stage-shot-phone"
              aria-label={`放大${current.label}截图`}
              aria-haspopup="dialog"
              onClick={() => openLightbox("phone")}
            >
              <ThemeScreenshot shot={currentShot} />
            </button>
            <div className="stage-phone-notes">
              <p className="stage-kicker">{current.caption}</p>
              <p className="stage-lead">{current.detail}</p>
              {current.highlights && (
                <ul className="stage-bullets">
                  {current.highlights.map((item) => (
                    <li key={item}>{item}</li>
                  ))}
                </ul>
              )}
              <button
                type="button"
                className="stage-zoom-hint"
                onClick={() => openLightbox("phone")}
              >
                点击查看完整大图
              </button>
            </div>
          </div>
        ) : (
          <div className="stage-single-wrap" data-device={current.id}>
            <button
              type="button"
              className="stage-shot-trigger"
              aria-label={`放大${current.label}截图`}
              aria-haspopup="dialog"
              onClick={() => openLightbox(current.id)}
            >
              <ThemeScreenshot shot={currentShot} />
            </button>
            <div className="stage-caption-row">
              <p className="stage-caption-title">{current.caption}</p>
              <p className="stage-caption-desc">{current.detail}</p>
            </div>
          </div>
        )}
      </div>

      <dialog
        ref={dialog}
        className="shot-lightbox"
        aria-label="界面大图"
        onClick={(e) => {
          if (e.target === e.currentTarget) dialog.current?.close();
        }}
      >
        <div className="shot-lightbox-inner">
          <div className="shot-lightbox-bar">
            <div className="shot-lightbox-tabs" role="group" aria-label="选择设备">
              {DEVICES.map(({ id, label }) => (
                <button
                  key={id}
                  type="button"
                  aria-pressed={lightboxDevice === id}
                  onClick={() => setLightboxDevice(id)}
                >
                  {label}
                </button>
              ))}
            </div>
            <button
              type="button"
              className="shot-lightbox-close"
              onClick={() => dialog.current?.close()}
            >
              关闭
            </button>
          </div>
          <div className="shot-lightbox-frame">
            <ThemeScreenshot shot={APP_SCREENSHOTS[lightboxDevice]} />
          </div>
        </div>
      </dialog>
    </div>
  );
}
