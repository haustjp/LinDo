import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { handleTitlebarMouseDown } from "../lib/bootstrap";
import { isImeComposingEvent, matchesShortcutKey } from "../lib/imeGuard";
import type { TopicSummary } from "../lib/types";
import { LinDoIcons } from "./LinDoIcons";
import { TopicTitleText, resolvePlainTopicTitle } from "./TopicTitleText";

export function OpenTopicBar({
  topics,
  activeId,
  onSelect,
  onRefresh,
  onRemove,
  onRemoveOthers,
  onRemoveAll,
  onToggleBookmark,
  isBookmarked,
  onExport,
  onPrint,
  blocked = false,
  topEdge = false,
}: {
  blocked?: boolean;
  topEdge?: boolean;
  topics: TopicSummary[];
  activeId?: number;
  onSelect: (topic: TopicSummary) => void;
  onRefresh?: (topic: TopicSummary) => void;
  onRemove: (id: number) => void;
  onRemoveOthers?: (keepTopic: TopicSummary) => void;
  onRemoveAll?: () => void;
  onToggleBookmark?: (topic: TopicSummary) => void;
  isBookmarked?: (topic: TopicSummary) => boolean;
  onExport?: (topic: TopicSummary) => void;
  onPrint?: (topic: TopicSummary) => void;
}) {
  const selected = useRef<HTMLDivElement>(null);
  const viewport = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const shell = useRef<HTMLElement>(null);
  const [overflow, setOverflow] = useState(false);
  const [edges, setEdges] = useState({ left: false, right: false });
  const [tabMenu, setTabMenu] = useState<{ topic: TopicSummary; x: number; y: number } | null>(null);
  const tabMenuRef = useRef<HTMLDivElement>(null);
  const hasTopics = topics.length > 0;
  const activeInBar = topics.some(topic => topic.id === activeId);

  useEffect(() => {
    if ((blocked || topics.length === 0) && tabMenu) {
      setTabMenu(null);
    }
  }, [blocked, topics.length, tabMenu]);

  useEffect(() => {
    if (!tabMenu) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (isImeComposingEvent(e)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setTabMenu(null);
      }
    };
    const onMouseDown = (e: MouseEvent) => {
      if (tabMenuRef.current?.contains(e.target as Node)) return;
      setTabMenu(null);
    };
    const closeMenu = () => setTabMenu(null);
    window.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("blur", closeMenu);
    window.addEventListener("resize", closeMenu);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("blur", closeMenu);
      window.removeEventListener("resize", closeMenu);
    };
  }, [tabMenu]);

  useLayoutEffect(() => {
    const view = viewport.current, row = track.current, nav = shell.current;
    if (!view || !row || !nav) return;
    let scrollRafId = 0;
    const measure = () => {
      setOverflow(row.offsetWidth > view.clientWidth + 1);
      const left = view.scrollLeft > 1;
      const right = view.scrollLeft + view.clientWidth < view.scrollWidth - 1;
      setEdges(old => old.left === left && old.right === right ? old : { left, right });
    };
    const onScroll = () => {
      if (scrollRafId !== 0) return;
      scrollRafId = requestAnimationFrame(() => {
        scrollRafId = 0;
        measure();
      });
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    [view, row, nav].forEach(node => observer?.observe(node));
    view.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      if (scrollRafId !== 0) cancelAnimationFrame(scrollRafId);
      observer?.disconnect();
      view.removeEventListener("scroll", onScroll);
    };
  }, [hasTopics, overflow, topics]);

  useLayoutEffect(() => {
    if (!selected.current || !viewport.current) return;
    const tab = selected.current.getBoundingClientRect();
    const bar = viewport.current.getBoundingClientRect();
    if (tab.left < bar.left) viewport.current.scrollLeft += tab.left - bar.left - 4;
    else if (tab.right > bar.right) viewport.current.scrollLeft += tab.right - bar.right + 4;
  }, [activeId, activeInBar, overflow]);

  useEffect(() => {
    const view = viewport.current;
    if (!view || !overflow) return;
    const wheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.shiftKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY)) return;
      const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? view.clientWidth : 1;
      const before = view.scrollLeft;
      view.scrollLeft += event.deltaY * unit;
      if (view.scrollLeft !== before) event.preventDefault();
    };
    view.addEventListener("wheel", wheel, { passive: false });
    return () => view.removeEventListener("wheel", wheel);
  }, [overflow, hasTopics]);

  const mac = document.documentElement.dataset.platform === "macos";
  useLayoutEffect(() => {
    if (!activeInBar || activeId === undefined) return;
    const hasVisibleModalDialog = (): boolean => {
      const nodes = document.querySelectorAll('dialog[open],[aria-modal="true"]');
      for (const node of nodes) {
        if (!(node instanceof HTMLElement)) return true;
        if (node.hidden || node.getAttribute("aria-hidden") === "true") continue;
        if (node.style.display === "none") continue;
        return true;
      }
      return false;
    };
    const close = (e: Event) => {
      if (e.defaultPrevented) return;
      const key = e instanceof KeyboardEvent ? e : null;
      if (key && (!matchesShortcutKey(key, "w", "KeyW") || key.shiftKey || key.altKey ||
          (mac ? !key.metaKey || key.ctrlKey : !key.ctrlKey || key.metaKey))) return;
      const editable = 'input,textarea,select,[contenteditable="true"],[role="textbox"]';
      if (blocked || (key && (key.repeat || isImeComposingEvent(key))) ||
          (e.target instanceof Element && e.target.closest(editable)) ||
          document.activeElement?.closest(editable) ||
          hasVisibleModalDialog()) return;
      e.preventDefault();
      onRemove(activeId);
    };
    window.addEventListener("keydown", close);
    window.addEventListener("lindo:close-tab", close);
    return () => {
      window.removeEventListener("keydown", close);
      window.removeEventListener("lindo:close-tab", close);
    };
  }, [activeId, activeInBar, onRemove, blocked, mac]);

  const page = (direction: number) => {
    const view = viewport.current;
    if (view) view.scrollBy({ left: direction * view.clientWidth * 0.8, behavior: "auto" });
  };
  if (!hasTopics) return null;
  return <nav
    ref={shell}
    aria-label="打开的帖子"
    onMouseDown={topEdge ? handleTitlebarMouseDown : undefined}
    className={`lindo-topic-tabs${topEdge ? " lindo-win-top-edge lindo-open-topics-topbar-inset" : ""}`}
  >
    <div ref={viewport} className="lindo-tab-viewport no-scrollbar">
      <div ref={track} className="lindo-tab-track">
        {topics.map(topic => {
          const active = activeId === topic.id;
          return <div key={topic.id} ref={active ? selected : undefined} data-active={active}
            className="lindo-no-drag lindo-topic-tab lindo-glass-pill"
            onContextMenu={!blocked ? (e) => {
              e.preventDefault();
              e.stopPropagation();
              setTabMenu({
                topic,
                x: Math.max(8, Math.min(e.clientX, window.innerWidth - 184)),
                y: Math.max(8, Math.min(e.clientY, window.innerHeight - 260)),
              });
            } : undefined}>
            <button type="button" aria-current={active ? "page" : undefined} title={resolvePlainTopicTitle(topic.title, topic.fancyTitle)}
              className="lindo-tab-title" onClick={() => { if (!active) onSelect(topic); }}><TopicTitleText title={topic.title} fancyTitle={topic.fancyTitle} /></button>
            <button type="button" aria-label={`关闭帖子：${topic.title}`} title={active ? `关闭帖子（${mac ? "⌘W" : "Ctrl+W"}）` : "关闭帖子"} className="lindo-tab-close"
              aria-keyshortcuts={active ? (mac ? "Meta+W" : "Control+W") : undefined}
              onClick={() => onRemove(topic.id)}><LinDoIcons.Close size={15} /></button>
          </div>;
        })}
      </div>
    </div>
    {overflow && <div className="lindo-no-drag lindo-tab-arrows">
      <button type="button" aria-label="向左滚动帖子" disabled={!edges.left} onClick={() => page(-1)}><LinDoIcons.ChevronLeft size={16} /></button>
      <button type="button" aria-label="向右滚动帖子" disabled={!edges.right} onClick={() => page(1)}><LinDoIcons.ChevronRight size={16} /></button>
    </div>}
    {onRemoveAll && topics.length >= 2 && (
      <button
        type="button"
        data-testid="open-topics-close-all"
        aria-label="关闭全部打开的帖子"
        title="关闭全部打开的帖子"
        onClick={onRemoveAll}
        className="lindo-no-drag lindo-interactive mr-2 ml-1 inline-flex h-7 shrink-0 items-center rounded-full px-2.5 text-[11.5px] font-medium whitespace-nowrap w-max cursor-pointer"
        style={{
          backgroundColor: "var(--subtle-surface)",
          border: "0.5px solid var(--hairline)",
          color: "var(--ink-secondary)",
        }}
      >
        关闭全部
      </button>
    )}
    {tabMenu && typeof document !== "undefined" && createPortal(
      <div
        ref={tabMenuRef}
        role="menu"
        aria-label="帖子标签菜单"
        className="fixed z-[95] w-[176px] rounded-xl p-1.5 shadow-2xl"
        style={{
          left: tabMenu.x,
          top: tabMenu.y,
          backgroundColor: "var(--card-surface)",
          border: "0.5px solid var(--hairline)",
        }}
        onContextMenu={(e) => e.preventDefault()}
      >
        {onRefresh && (
          <button
            type="button"
            role="menuitem"
            className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
            style={{ color: "var(--ink-primary)" }}
            onClick={() => {
              const target = tabMenu.topic;
              setTabMenu(null);
              onRefresh(target);
            }}
          >
            <span style={{ color: "var(--ink-secondary)" }}><LinDoIcons.Refresh size={15} /></span>
            刷新
          </button>
        )}
        <button
          type="button"
          role="menuitem"
          className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
          style={{ color: "var(--ink-primary)" }}
          onClick={() => {
            const target = tabMenu.topic;
            setTabMenu(null);
            onRemove(target.id);
          }}
        >
          <span style={{ color: "var(--ink-secondary)" }}><LinDoIcons.Close size={15} /></span>
          关闭当前
        </button>
        {onRemoveOthers && topics.length > 1 && (
          <button
            type="button"
            role="menuitem"
            className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
            style={{ color: "var(--ink-primary)" }}
            onClick={() => {
              const target = tabMenu.topic;
              setTabMenu(null);
              onRemoveOthers(target);
            }}
          >
            <span style={{ color: "var(--ink-secondary)" }}><LinDoIcons.Layers size={15} /></span>
            关闭其他
          </button>
        )}
        {onToggleBookmark && (() => {
          const bookmarked = isBookmarked ? isBookmarked(tabMenu.topic) : Boolean(tabMenu.topic.bookmarked);
          return (
            <button
              type="button"
              role="menuitem"
              className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
              style={{ color: "var(--ink-primary)" }}
              onClick={() => {
                const target = tabMenu.topic;
                setTabMenu(null);
                onToggleBookmark(target);
              }}
            >
              <span style={{ color: bookmarked ? "var(--brand-gold)" : "var(--ink-secondary)" }}>
                <LinDoIcons.Bookmark size={15} />
              </span>
              {bookmarked ? "取消收藏" : "收藏帖子"}
            </button>
          );
        })()}
        {onExport && (
          <button
            type="button"
            role="menuitem"
            className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
            style={{ color: "var(--ink-primary)" }}
            onClick={() => {
              const target = tabMenu.topic;
              setTabMenu(null);
              onExport(target);
            }}
          >
            <span style={{ color: "var(--ink-secondary)" }}><LinDoIcons.Download size={15} /></span>
            导出保存
          </button>
        )}
        {onPrint && (
          <button
            type="button"
            role="menuitem"
            className="lindo-interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium cursor-pointer"
            style={{ color: "var(--ink-primary)" }}
            onClick={() => {
              const target = tabMenu.topic;
              setTabMenu(null);
              onPrint(target);
            }}
          >
            <span style={{ color: "var(--ink-secondary)" }}><LinDoIcons.FileText size={15} /></span>
            打印
          </button>
        )}
      </div>,
      document.body
    )}
  </nav>;
}
