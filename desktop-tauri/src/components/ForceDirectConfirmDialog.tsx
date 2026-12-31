import React, { useEffect } from "react";
import { createPortal } from "react-dom";
import type { EchRoutingModePref } from "../lib/types";
import { useUiVisualMode } from "../lib/uiVisualMode";
import { LinDoIcons } from "./LinDoIcons";

export const FORCE_DIRECT_WARNING_TITLE = "切换内置直连提示（不推荐）";
export const FORCE_DIRECT_WARNING_MESSAGE =
  "不推荐使用内置直连模式。为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证。如必须切换使用，请配合直连和代理自行切换配合使用。";
export const FORCE_DIRECT_INLINE_NOTICE =
  "不推荐：为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证；如必须使用，请配合直连和代理自行切换配合使用。";

export interface ForceDirectConfirmDialogProps {
  open: boolean;
  currentMode?: EchRoutingModePref | string;
  onCancel: () => void;
  onConfirm: () => void;
}

export const ForceDirectConfirmDialog: React.FC<ForceDirectConfirmDialogProps> = ({
  open,
  currentMode,
  onCancel,
  onConfirm,
}) => {
  const { lightweight } = useUiVisualMode();

  useEffect(() => {
    if (!open || typeof window === "undefined") return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, onCancel]);

  if (!open || typeof document === "undefined") return null;

  const cancelLabel = currentMode === "smart_auto" ? "保持代理优先" : "保持当前模式";

  return createPortal(
    <div
      role="presentation"
      data-testid="force-direct-confirm-backdrop"
      onClick={onCancel}
      className="fixed inset-0 z-[200] flex items-center justify-center p-4"
      style={{
        backgroundColor: "rgba(15, 23, 42, 0.52)",
        backdropFilter: lightweight ? "none" : "blur(4px)",
        WebkitBackdropFilter: lightweight ? "none" : "blur(4px)",
      }}
    >
      <div
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="force-direct-confirm-title"
        aria-describedby="force-direct-confirm-desc"
        data-testid="force-direct-confirm-dialog"
        onClick={(e) => e.stopPropagation()}
        className={`w-full max-w-[390px] p-5 shadow-2xl ${lightweight ? "rounded-[8px]" : "rounded-2xl"}`}
        style={{
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
          color: "var(--ink-primary)",
        }}
      >
        <div className="flex items-start gap-2.5">
          <span
            className="mt-0.5 inline-flex shrink-0 items-center"
            style={{ color: "#D97706" }}
          >
            <LinDoIcons.AlertTriangle size={18} />
          </span>
          <div className="min-w-0 flex-1">
            <h3
              id="force-direct-confirm-title"
              className="text-[14.5px] font-semibold leading-snug"
              style={{ color: "var(--ink-primary)" }}
            >
              {FORCE_DIRECT_WARNING_TITLE}
            </h3>
            <p
              id="force-direct-confirm-desc"
              className="mt-2 text-[12.5px] leading-relaxed"
              style={{ color: "var(--ink-secondary)" }}
            >
              {FORCE_DIRECT_WARNING_MESSAGE}
            </p>
          </div>
        </div>
        <div className="mt-4 flex items-center justify-end gap-2">
          <button
            type="button"
            data-testid="force-direct-confirm-accept"
            onClick={onConfirm}
            className="lindo-interactive min-w-0 overflow-hidden rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium cursor-pointer"
            style={{
              backgroundColor: "var(--subtle-surface)",
              border: "0.5px solid var(--hairline)",
              color: "var(--ink-secondary)",
            }}
          >
            <span className="truncate">仍要切换直连</span>
          </button>
          <button
            type="button"
            autoFocus
            data-testid="force-direct-confirm-cancel"
            onClick={onCancel}
            className="lindo-interactive min-w-0 overflow-hidden rounded-[8px] px-3.5 py-1.5 text-[12.5px] font-semibold cursor-pointer"
            style={{
              backgroundColor: "var(--active-chip-bg)",
              color: "var(--active-chip-text)",
            }}
          >
            <span className="truncate">{cancelLabel}</span>
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
};

export const ForceDirectInlineNotice: React.FC = () => (
  <div
    role="note"
    data-testid="force-direct-inline-notice"
    className="mt-2 flex items-start gap-2 rounded-[10px] px-3 py-2 text-[11.5px] leading-relaxed"
    style={{
      backgroundColor: "color-mix(in srgb, #F59E0B 11%, var(--subtle-surface))",
      border: "0.5px solid color-mix(in srgb, #F59E0B 38%, var(--hairline))",
      color: "var(--ink-secondary)",
    }}
  >
    <span className="mt-0.5 inline-flex shrink-0" style={{ color: "#D97706" }}>
      <LinDoIcons.AlertTriangle size={14} />
    </span>
    <span className="min-w-0 flex-1">{FORCE_DIRECT_INLINE_NOTICE}</span>
  </div>
);
