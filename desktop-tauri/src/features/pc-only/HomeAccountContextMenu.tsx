import React, { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { LinDoIcons } from "../../components/LinDoIcons";
import { isImeComposingEvent } from "../../lib/imeGuard";

export type HomeAccountMenuAction = "add" | "switch";

export interface HomeAccountMenuPos {
  x: number;
  y: number;
}

export function clampHomeAccountMenuPos(clientX: number, clientY: number): HomeAccountMenuPos {
  return {
    x: Math.max(8, Math.min(clientX, window.innerWidth - 196)),
    y: Math.max(8, Math.min(clientY, window.innerHeight - 116)),
  };
}

/**
 * PC-only: 左侧导航栏「首页」图标右键快捷账号菜单。
 * 依赖桌面鼠标右键与键盘 Esc 交互，移动端不适用。
 */
export const HomeAccountContextMenu: React.FC<{
  pos: HomeAccountMenuPos | null;
  canSwitchAccount: boolean;
  collapsed?: boolean;
  onAction: (action: HomeAccountMenuAction) => void;
  onClose: () => void;
}> = ({ pos, canSwitchAccount, collapsed = false, onAction, onClose }) => {
  const menuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (collapsed && pos) {
      onClose();
    }
  }, [collapsed, pos, onClose]);

  useEffect(() => {
    if (!pos) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (isImeComposingEvent(e)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    const onMouseDown = (e: MouseEvent) => {
      if (menuRef.current?.contains(e.target as Node)) return;
      onClose();
    };
    const onBlur = () => onClose();
    const onResize = () => onClose();
    window.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", onResize);
    };
  }, [pos, onClose]);

  if (!pos || typeof document === "undefined") return null;

  const items: Array<{ action: HomeAccountMenuAction; label: string; icon: React.ReactNode }> =
    canSwitchAccount
      ? [
          { action: "add", label: "新增账号", icon: <LinDoIcons.UserPlus size={16} /> },
          { action: "switch", label: "切换账号", icon: <LinDoIcons.Users size={16} /> },
        ]
      : [{ action: "switch", label: "登录 LINUX DO", icon: <LinDoIcons.UserPlus size={16} /> }];

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      aria-label="账号快捷菜单"
      className="fixed z-[90] w-[188px] rounded-xl p-1.5 shadow-2xl"
      style={{
        left: pos.x,
        top: pos.y,
        backgroundColor: "var(--card-surface)",
        border: "0.5px solid var(--hairline)",
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item) => (
        <button
          key={item.action}
          type="button"
          role="menuitem"
          className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13.5px] font-medium cursor-pointer"
          style={{ color: "var(--ink-primary)" }}
          onClick={() => {
            onClose();
            onAction(item.action);
          }}
        >
          <span style={{ color: "var(--ink-secondary)" }}>{item.icon}</span>
          {item.label}
        </button>
      ))}
    </div>,
    document.body
  );
};
