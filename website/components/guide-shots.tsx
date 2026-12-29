import { assetPath } from "@/lib/site";

const desktop = [
  ["desktop-split", "分栏模式：左侧话题列表与右侧阅读正文并排浏览"],
  ["desktop-feed", "收起阅读栏：宽画幅专注浏览动态与频道列表"],
  ["desktop-reader", "沉浸阅读：收起侧栏专注阅读长帖与楼中楼"],
] as const;

const android = [
  ["android-feed", "首页动态 · 按分类与标签筛选"],
  ["android-discover", "发现频道 · 热门与社区直达"],
] as const;

export function GuideShots({ mobile = false }: { mobile?: boolean }) {
  if (mobile) {
    return (
      <div
        className="mt-6 grid grid-cols-1 gap-6 sm:grid-cols-2"
        style={{ maxWidth: 560, marginInline: "auto" }}
      >
        {android.map(([id, caption]) => {
          const url = assetPath(`/shots/v1.1.62/${id}.jpg?v=20261229-pro`);
          return (
            <figure key={id} className="m-0">
              <a
                href={url}
                target="_blank"
                rel="noopener noreferrer"
                aria-label={`查看原图，${caption}`}
                className="block overflow-hidden rounded-2xl border border-[var(--hairline-strong)] shadow-sm transition-transform duration-150 hover:-translate-y-0.5"
              >
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img
                  src={url}
                  width={591}
                  height={1280}
                  className="block h-auto w-full"
                  loading="lazy"
                  alt={caption}
                />
              </a>
              <figcaption className="mt-2.5 text-center text-sm" style={{ color: "var(--ink-2)" }}>
                {caption}
              </figcaption>
            </figure>
          );
        })}
      </div>
    );
  }

  return (
    <div className="mt-6 flex flex-col gap-8">
      {desktop.map(([id, caption]) => {
        const url = assetPath(`/shots/v1.1.62/${id}.jpg?v=20261229-pro`);
        return (
          <figure key={id} className="m-0">
            <a
              href={url}
              target="_blank"
              rel="noopener noreferrer"
              aria-label={`查看原图，${caption}`}
              className="block overflow-hidden rounded-xl border border-[var(--hairline-strong)] shadow-sm transition-transform duration-150 hover:-translate-y-0.5"
            >
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img
                src={url}
                width={1280}
                height={847}
                className="block h-auto w-full"
                loading="lazy"
                alt={caption}
              />
            </a>
            <figcaption className="mt-2.5 text-center text-sm" style={{ color: "var(--ink-2)" }}>
              {caption}
            </figcaption>
          </figure>
        );
      })}
    </div>
  );
}
