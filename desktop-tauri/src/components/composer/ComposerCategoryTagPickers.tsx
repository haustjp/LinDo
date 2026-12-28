// @contract
// Owned state:    none (pure controlled category & tag picker panels for Desktop ComposerModal)
// Inputs/Events:  ComposerCategoryPickerPanel, ComposerTagPickerPanel
// Forbidden:      direct network I/O or mutating global drafts
// Log tag:        [desktop.composer.pickers]
// Targeted test:  cd desktop-tauri && npx vitest run src/__tests__/pendingReviewAndApproval.test.ts

import React, { useMemo, useRef, useState } from "react";
import type { CategoryMeta, TagChoiceOption, TagChoiceResult } from "../../lib/types";
import { formatCompactCount, resolveCategoryVisual } from "../../lib/palette";
import { isImeComposingEvent } from "../../lib/imeGuard";
import { forumRecoveryAction } from "../../lib/verificationStatus";
import {
  LinDoIcons,
  resolveOfficialCategoryVisual,
  resolveOfficialTagVisual,
} from "../LinDoIcons";

export const ComposerCategoryPickerPanel = React.memo<{
  postableTopCategories: CategoryMeta[];
  getPostableSubsForParent: (parentId: number) => CategoryMeta[];
  categoryId: number;
  focusedParentId: number;
  onFocusParent: (parentId: number) => void;
  onConfirmCategory: (categoryId: number) => void;
  onClose: () => void;
}>(function ComposerCategoryPickerPanel({
  postableTopCategories,
  getPostableSubsForParent,
  categoryId,
  focusedParentId,
  onFocusParent,
  onConfirmCategory,
  onClose,
}) {
  const focusedParent = useMemo(
    () =>
      postableTopCategories.find((c) => c.id === focusedParentId) ??
      postableTopCategories[0] ??
      null,
    [postableTopCategories, focusedParentId]
  );

  const focusedSubCategories = useMemo(
    () => (focusedParent ? getPostableSubsForParent(focusedParent.id) : []),
    [focusedParent, getPostableSubsForParent]
  );

  const categoryRows = useMemo(() => {
    const rows: CategoryMeta[][] = [];
    for (let i = 0; i < postableTopCategories.length; i += 3) {
      rows.push(postableTopCategories.slice(i, i + 3));
    }
    return rows;
  }, [postableTopCategories]);

  return (
    <div
      className="lindo-hairline-b shrink-0 px-5 py-3"
      style={{ backgroundColor: "var(--subtle-surface)" }}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="text-[14px] font-bold" style={{ color: "var(--ink-primary)" }}>
            选择发布版块
          </span>
          <span className="truncate text-[12px]" style={{ color: "var(--ink-tertiary)" }}>
            点击版块即选定，含子版块可先预览等级
          </span>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="lindo-interactive shrink-0 rounded-full px-3 py-1 text-[12px] font-semibold"
          style={{
            backgroundColor: "var(--tonal-pill)",
            color: "var(--ink-primary)",
          }}
        >
          完成
        </button>
      </div>

      <div className="lindo-divider" />

      {/* 二级子版块 / 信任等级单行内联选择条（仅预览，点选后才真正确认切换版块） */}
      {focusedParent && focusedSubCategories.length > 0 && (
        <>
          <div className="no-scrollbar flex items-center gap-2 overflow-x-auto py-2">
            <span
              className="shrink-0 text-[12px] font-medium"
              style={{ color: "var(--ink-secondary)" }}
            >
              {focusedParent.name}：
            </span>
            <button
              type="button"
              onClick={() => onConfirmCategory(focusedParent.id)}
              className="lindo-interactive flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[12px] font-medium"
              style={{
                backgroundColor:
                  categoryId === focusedParent.id
                    ? "color-mix(in srgb, var(--brand-gold) 14%, transparent)"
                    : "var(--card-surface)",
                border:
                  categoryId === focusedParent.id
                    ? "0.5px solid color-mix(in srgb, var(--brand-gold) 55%, transparent)"
                    : "0.5px solid var(--hairline)",
                color:
                  categoryId === focusedParent.id
                    ? "var(--active-chip-text)"
                    : "var(--ink-primary)",
              }}
            >
              {focusedParent.readRestricted && <LinDoIcons.FaLock size={10} />}
              <span>主版块</span>
              {categoryId === focusedParent.id && <LinDoIcons.Check size={12} />}
            </button>

            {focusedSubCategories.map((sub) => {
              const subSelected = categoryId === sub.id;
              return (
                <button
                  key={sub.id}
                  type="button"
                  onClick={() => onConfirmCategory(sub.id)}
                  className="lindo-interactive flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[12px] font-medium"
                  style={{
                    backgroundColor: subSelected
                      ? "color-mix(in srgb, var(--brand-gold) 14%, transparent)"
                      : "var(--card-surface)",
                    border: subSelected
                      ? "0.5px solid color-mix(in srgb, var(--brand-gold) 55%, transparent)"
                      : "0.5px solid var(--hairline)",
                    color: subSelected ? "var(--active-chip-text)" : "var(--ink-primary)",
                  }}
                >
                  {(sub.readRestricted || sub.trustLevel != null) && (
                    <LinDoIcons.FaLock size={10} />
                  )}
                  <span>{sub.subLabel || sub.name}</span>
                  {subSelected && <LinDoIcons.Check size={12} />}
                </button>
              );
            })}
          </div>
          <div className="lindo-divider" />
        </>
      )}

      {/* 3 列 Bento 网格 + 0.5px 精细分隔线 */}
      <div
        className="mt-2 max-h-[248px] rounded-xl overflow-hidden lindo-scroll"
        style={{
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
        }}
      >
        {categoryRows.map((row, rowIdx) => (
          <React.Fragment key={rowIdx}>
            <div className="grid grid-cols-3">
              {row.map((cat, colIdx) => {
                const subs = getPostableSubsForParent(cat.id);
                const activeSub = subs.find((s) => s.id === categoryId);
                const selected = categoryId === cat.id || Boolean(activeSub);
                const focused = subs.length > 0 && focusedParentId === cat.id;
                const cv = resolveCategoryVisual(cat.name, cat.colorHex);
                const offVis = resolveOfficialCategoryVisual(
                  cat.name,
                  cv.dotColor,
                  undefined,
                  cat.readRestricted
                );
                const CatIcon = offVis.Icon;
                const lvs = subs
                  .map((s) => s.trustLevel)
                  .filter((n): n is number => typeof n === "number")
                  .sort((a, b) => a - b);
                const subHint =
                  lvs.length >= 2
                    ? `Lv${lvs[0]}–Lv${lvs[lvs.length - 1]}`
                    : subs.length > 0
                      ? subs.map((s) => s.subLabel || s.name).join("/")
                      : null;

                return (
                  <div key={cat.id} className="relative flex items-center min-w-0">
                    <button
                      type="button"
                      onClick={() => {
                        if (subs.length > 0 && focusedParentId !== cat.id) {
                          // Non-destructive preview: expand subcategories first without wiping selected tags
                          onFocusParent(cat.id);
                        } else {
                          onConfirmCategory(cat.id);
                        }
                      }}
                      className="lindo-interactive flex h-[44px] w-full min-w-0 items-center justify-between gap-2 overflow-hidden px-3.5 text-left"
                      style={{
                        backgroundColor: selected
                          ? "color-mix(in srgb, var(--brand-gold) 10%, transparent)"
                          : focused
                            ? "color-mix(in srgb, var(--ink-primary) 5%, transparent)"
                            : "transparent",
                      }}
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        <CatIcon size={12.5} className="shrink-0" style={{ color: offVis.color }} />
                        {cat.readRestricted && (
                          <LinDoIcons.FaLock
                            size={10}
                            className="shrink-0"
                            style={{ color: "var(--ink-tertiary)" }}
                          />
                        )}
                        <span
                          className="truncate text-[13.5px] font-medium"
                          style={{
                            color: selected ? "var(--active-chip-text)" : "var(--ink-primary)",
                          }}
                        >
                          {cat.name}
                        </span>
                      </span>

                      {activeSub ? (
                        <span
                          className="flex shrink-0 items-center gap-0.5 text-[11px] font-bold"
                          style={{ color: "var(--active-chip-text)" }}
                        >
                          {activeSub.readRestricted && <LinDoIcons.FaLock size={9} />}
                          <span>{activeSub.subLabel || activeSub.name}</span>
                        </span>
                      ) : subHint ? (
                        <span
                          className="shrink-0 text-[10.8px]"
                          style={{
                            color:
                              selected || focused
                                ? "var(--active-chip-text)"
                                : "var(--ink-tertiary)",
                          }}
                        >
                          {subHint}
                        </span>
                      ) : categoryId === cat.id ? (
                        <LinDoIcons.Check
                          size={14}
                          className="shrink-0"
                          style={{ color: "var(--active-chip-text)" }}
                        />
                      ) : null}
                    </button>
                    {colIdx < 2 && (
                      <span
                        className="h-5 w-[0.5px] shrink-0"
                        style={{ backgroundColor: "var(--hairline)" }}
                      />
                    )}
                  </div>
                );
              })}
            </div>
            {rowIdx < categoryRows.length - 1 && <div className="lindo-divider" />}
          </React.Fragment>
        ))}
      </div>
    </div>
  );
});

export const ComposerTagPickerPanel = React.memo<{
  tags: string[];
  maxTags: number;
  tagChoices: TagChoiceResult;
  mergedTagOptions: TagChoiceOption[];
  cleanTagQuery: string;
  canCreateNewTag: boolean;
  tagsLoading: boolean;
  tagsRefreshing: boolean;
  tagsError: string | null;
  tagInputProps: React.InputHTMLAttributes<HTMLInputElement>;
  tagInputValue: string;
  onClearQuery: () => void;
  onToggleTag: (opt: TagChoiceOption) => void;
  onCreateTag: (name: string) => void;
  onRemoveTag: (name: string) => void;
  onClearAllTags: () => void;
  onRetry: () => void;
  onTriggerVerify: (opts?: { forceRefresh?: boolean }) => void;
  onDone: () => void;
}>(function ComposerTagPickerPanel({
  tags,
  maxTags,
  tagChoices,
  mergedTagOptions,
  cleanTagQuery,
  canCreateNewTag,
  tagsLoading,
  tagsRefreshing,
  tagsError,
  tagInputProps,
  tagInputValue,
  onClearQuery,
  onToggleTag,
  onCreateTag,
  onRemoveTag,
  onClearAllTags,
  onRetry,
  onTriggerVerify,
  onDone,
}) {
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const [disabledFeedback, setDisabledFeedback] = useState<string | null>(null);

  const handleSelectOption = (opt: TagChoiceOption, checked: boolean) => {
    setDisabledFeedback(null);
    if (!checked && opt.disabled) {
      setDisabledFeedback(opt.reason || `当前不可选择「${opt.name}」`);
      return;
    }
    if (!checked && tags.length >= maxTags) {
      setDisabledFeedback(`最多可选 ${maxTags} 个标签`);
      return;
    }
    onToggleTag(opt);
    // Xiaohongshu/Toutiao ergonomics: clear search after picking a searched tag so user can keep picking seamlessly
    if (!checked && cleanTagQuery.length > 0) {
      onClearQuery();
      requestAnimationFrame(() => searchInputRef.current?.focus());
    }
  };

  return (
    <div
      className="lindo-hairline-b shrink-0 px-5 py-3 flex flex-col"
      style={{ backgroundColor: "var(--subtle-surface)" }}
    >
      {/* 顶部栏：清晰计数 + 规则徽章 + 明确「完成」主按钮（告别令人犹豫的 ×） */}
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2 text-[13px]">
          <span className="shrink-0 text-[14px] font-bold" style={{ color: "var(--ink-primary)" }}>
            选择话题标签
          </span>
          <span className="shrink-0 tabular-nums" style={{ color: "var(--ink-secondary)" }}>
            已选 {tags.length}/{maxTags}
          </span>
          {tagsRefreshing && (
            <span className="shrink-0 text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
              · 同步规则中…
            </span>
          )}
          {(tagChoices.forbiddenMessage || tagChoices.requiredGroup) && (
            <span className="truncate font-medium" style={{ color: "var(--brand-gold)" }}>
              · {tagChoices.forbiddenMessage || `需选标签组：${tagChoices.requiredGroup}`}
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onDone}
          className="lindo-interactive shrink-0 rounded-full px-3.5 py-1 text-[12px] font-semibold"
          style={{
            backgroundColor: "var(--publish-btn-bg)",
            color: "var(--publish-btn-fg)",
          }}
        >
          完成
        </button>
      </div>

      {/* 固定已选标签托盘（搜索时也不消失 + 一键清空） */}
      {tags.length > 0 && (
        <div className="mb-2 flex items-center justify-between gap-2">
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
            {tags.map((tg) => {
              const tVis = resolveOfficialTagVisual(tg);
              const TagIcon = tVis ? tVis.Icon : LinDoIcons.FaTag;
              return (
                <button
                  key={tg}
                  type="button"
                  onClick={() => {
                    setDisabledFeedback(null);
                    onRemoveTag(tg);
                  }}
                  className="lindo-interactive inline-flex max-w-full items-center gap-1 rounded-full px-2.5 py-1 text-[12px] font-semibold"
                  style={{
                    backgroundColor: "color-mix(in srgb, var(--brand-gold) 14%, transparent)",
                    border: "0.5px solid color-mix(in srgb, var(--brand-gold) 45%, transparent)",
                    color: "var(--brand-gold)",
                  }}
                >
                  <TagIcon
                    size={10.5}
                    className="shrink-0"
                    style={{ color: tVis ? tVis.color : "var(--brand-gold)" }}
                  />
                  <span className="truncate">{tg}</span>
                  <LinDoIcons.Close size={10.5} className="shrink-0 opacity-80" />
                </button>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() => {
              setDisabledFeedback(null);
              onClearAllTags();
            }}
            className="lindo-interactive shrink-0 rounded-md px-2 py-1 text-[12px] font-medium"
            style={{ color: "var(--ink-secondary)" }}
          >
            清空
          </button>
        </div>
      )}

      {/* 小红书式 `#` 搜索框 */}
      <div
        className="mb-2.5 flex h-[36px] items-center gap-2 rounded-lg px-3"
        style={{
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
        }}
      >
        <span
          className="shrink-0 text-[14px] font-bold select-none"
          style={{ color: "var(--brand-gold)" }}
        >
          #
        </span>
        <input
          ref={searchInputRef}
          type="text"
          {...tagInputProps}
          onKeyDown={(e) => {
            tagInputProps.onKeyDown?.(e);
            if (e.key === "Escape" && !isImeComposingEvent(e)) {
              e.stopPropagation();
              onDone();
            }
          }}
          placeholder="搜索标签，选中后可继续连选…"
          className="flex-1 bg-transparent text-[13px] outline-none"
          style={{ color: "var(--ink-primary)" }}
        />
        {tagInputValue && (
          <button
            type="button"
            aria-label="清空搜索"
            onClick={() => {
              onClearQuery();
              searchInputRef.current?.focus();
            }}
            className="rounded-full p-0.5 opacity-70 hover:opacity-100 cursor-pointer"
          >
            <LinDoIcons.Close size={12.5} style={{ color: "var(--ink-tertiary)" }} />
          </button>
        )}
      </div>

      {disabledFeedback && (
        <div
          role="status"
          className="mb-2 flex items-center justify-between gap-2 rounded-lg px-3 py-1.5 text-[12px]"
          style={{
            backgroundColor: "var(--error-bg)",
            color: "var(--error-fg)",
          }}
        >
          <span>{disabledFeedback}</span>
          <button
            type="button"
            onClick={() => setDisabledFeedback(null)}
            className="shrink-0 opacity-75 hover:opacity-100 cursor-pointer"
          >
            <LinDoIcons.Close size={12} />
          </button>
        </div>
      )}

      {/* 流式标签胶囊云（无切选闪白 + 清晰互斥置灰提示） */}
      <div
        className="max-h-[216px] rounded-xl overflow-y-auto p-3 lindo-scroll"
        style={{
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
        }}
      >
        {tagsLoading && mergedTagOptions.length === 0 ? (
          <div
            className="py-7 text-center text-[12.5px]"
            style={{ color: "var(--ink-secondary)" }}
          >
            正在加载当前版块可用标签...
          </div>
        ) : tagsError && mergedTagOptions.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-6 text-center">
            <span className="text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
              {tagsError}
            </span>
            <button
              type="button"
              onClick={() => {
                if (forumRecoveryAction(tagsError)) onTriggerVerify({ forceRefresh: true });
                else onRetry();
              }}
              className="inline-flex items-center gap-1 rounded-full px-3.5 py-1 text-[12px] font-semibold cursor-pointer"
              style={{
                backgroundColor: "var(--publish-btn-bg)",
                color: "var(--publish-btn-fg)",
              }}
            >
              <LinDoIcons.Refresh size={12.5} />
              <span>{forumRecoveryAction(tagsError) ?? "重试"}</span>
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-2.5">
            {canCreateNewTag && (
              <button
                type="button"
                onClick={() => {
                  setDisabledFeedback(null);
                  onCreateTag(cleanTagQuery.slice(0, 20));
                  onClearQuery();
                  requestAnimationFrame(() => searchInputRef.current?.focus());
                }}
                className="lindo-interactive flex h-[38px] w-full items-center gap-2 rounded-lg px-3 text-left text-[13px] font-semibold"
                style={{
                  backgroundColor: "color-mix(in srgb, var(--brand-gold) 10%, transparent)",
                  color: "var(--brand-gold)",
                }}
              >
                <LinDoIcons.Plus size={14} className="shrink-0" />
                <span className="truncate">创建新标签「#{cleanTagQuery.slice(0, 20)}」</span>
              </button>
            )}

            {mergedTagOptions.length === 0 && !canCreateNewTag ? (
              <div
                className="py-7 text-center text-[12.5px]"
                style={{ color: "var(--ink-tertiary)" }}
              >
                {cleanTagQuery
                  ? `未找到匹配「#${cleanTagQuery}」的可选标签`
                  : "当前版块暂无可选标签"}
              </div>
            ) : (
              <div className="flex flex-wrap gap-2">
                {mergedTagOptions.map((opt) => {
                  const checked = tags.some((t) => t.toLowerCase() === opt.name.toLowerCase());
                  const atLimit = !checked && tags.length >= maxTags;
                  const unavailable = !checked && (Boolean(opt.disabled) || atLimit);
                  const tVis = resolveOfficialTagVisual(opt.name);
                  const TagIcon = tVis ? tVis.Icon : LinDoIcons.FaTag;
                  return (
                    <button
                      key={opt.name}
                      type="button"
                      aria-pressed={checked}
                      aria-disabled={unavailable || undefined}
                      title={opt.reason || (atLimit ? `最多可选 ${maxTags} 个标签` : opt.name)}
                      onClick={() => handleSelectOption(opt, checked)}
                      className="lindo-interactive inline-flex max-w-full min-w-0 items-center gap-1.5 overflow-hidden rounded-full px-3 py-1.5 text-[12.5px] font-medium transition-colors"
                      style={{
                        opacity: unavailable ? 0.48 : 1,
                        backgroundColor: checked
                          ? "color-mix(in srgb, var(--brand-gold) 14%, transparent)"
                          : "var(--subtle-surface)",
                        border: checked
                          ? "0.5px solid color-mix(in srgb, var(--brand-gold) 55%, transparent)"
                          : "0.5px solid var(--hairline)",
                        color: checked ? "var(--brand-gold)" : "var(--ink-primary)",
                      }}
                    >
                      <TagIcon
                        size={11.5}
                        className="shrink-0"
                        style={{
                          color: checked
                            ? "var(--brand-gold)"
                            : tVis
                              ? tVis.color
                              : "var(--ink-tertiary)",
                        }}
                      />
                      <span className="truncate">{opt.name}</span>
                      {checked ? (
                        <LinDoIcons.Check
                          size={12.5}
                          className="shrink-0"
                          style={{ color: "var(--brand-gold)" }}
                        />
                      ) : opt.count > 0 ? (
                        <span
                          className="shrink-0 text-[10.8px] tabular-nums"
                          style={{ color: "var(--ink-tertiary)" }}
                        >
                          {formatCompactCount(opt.count)}
                        </span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
});
