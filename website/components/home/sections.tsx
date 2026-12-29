import Link from "next/link";
import { BellRinging, BookOpenText, ChatsCircle, DeviceMobile, Palette, Sparkle } from "@phosphor-icons/react/ssr";
import { LindoEmblem, Wordmark } from "@/components/brand";
import { HeroBackdropWall } from "@/components/home/hero-wall";
import {
  IconArrowRight,
  IconDownload,
  IconLock,
  IconShieldCheck,
  IconSplitColumns,
} from "@/components/icons";
import { DeviceShowcase } from "@/components/showcase";
import { formatMiB, type ReleaseDownloads } from "@/lib/release";
import { SITE } from "@/lib/site";

export function Hero() {
  return (
    <section className="home-hero" aria-labelledby="home-title">
      <HeroBackdropWall />
      <div className="hero-inner">
        <div className="hero-header">
          <h1 id="home-title">
            <LindoEmblem size={68} className="hero-avatar" />
            <span>Lin<span className="brand-do">Do</span></span>
          </h1>

          <p className="hero-subtitle">LINUX DO 全端第三方客户端 · 直连顺畅，消息实时，全端顺手</p>
          <p className="hero-platforms">Android · macOS · Windows · Linux · HarmonyOS NEXT</p>

          <div className="hero-actions">
            <a href="#download" className="btn-primary">
              <IconDownload size={17} />
              下载 LinDo
            </a>
            <Link href="/docs/install" className="btn-secondary">
              安装与文档
              <IconArrowRight size={15} />
            </Link>
          </div>
        </div>

        <DeviceShowcase />
      </div>
    </section>
  );
}

export function Highlights({ release }: { release: ReleaseDownloads }) {
  const { android, macArm64 } = release.assets;
  return (
    <section id="highlights" className="home-wrap home-section" aria-labelledby="highlights-title">
      <div className="section-intro">
        <h2 id="highlights-title">核心体验</h2>
        <Link href="/docs/features" className="home-text-link">
          查看完整功能与设置
          <IconArrowRight size={15} />
        </Link>
      </div>

      <div className="home-features">
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <IconShieldCheck size={32} strokeWidth={1.6} />
          </span>
          <h3>内置 ECH 直连与强制直连</h3>
          <p>跨端共享 Rust Core 网络栈，内置 DoH 与 ECH 直连；遇代理共用 IP 反复验证时，一键「强制直连」绕过 TUN。</p>
          <Link href="/docs/verification" className="home-text-link mt-2">
            查看验证指南 <IconArrowRight size={15} />
          </Link>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <BellRinging size={32} weight="regular" />
          </span>
          <h3>消息中心实时推送</h3>
          <p>内置 MessageBus 长连接，通知、私信与聊天无需手动点开页面即可后台实时到达并弹出系统提醒，零 429 轮询压力。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <BookOpenText size={32} weight="regular" />
          </span>
          <h3>沉浸阅读与高效追帖</h3>
          <p>断点续读、TopicMap 导览、楼层胶囊跳转、纯本地「固定帖子」抽屉、链接直达及 Markdown / PDF 离线导出。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <IconSplitColumns size={32} strokeWidth={1.6} />
          </span>
          <h3>全形态自适应分栏</h3>
          <p>折叠屏合上单栏、展开与平板横屏左右并排可拖分隔线；桌面端支持多标签页与一键收起侧栏专注读帖。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <ChatsCircle size={32} weight="regular" />
          </span>
          <h3>聊天、私信与跨端登录</h3>
          <p>聊天内点头像直看人员卡片、纯净复制 @ID，拖放粘贴发图断盾可重试；支持二维码 / 口令跨设备一键登录。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <Palette size={32} weight="regular" />
          </span>
          <h3>多套徽标与办公伪装</h3>
          <p>默认启用全新双色品牌徽标，全端提供多款主题配色徽标与 4 款低调办公伪装图标，支持跟随系统深浅色切换。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <Sparkle size={32} weight="regular" />
          </span>
          <h3>轻快顺滑，零冗余打扰</h3>
          <p>浅深双色、多套主题、轻量模式与五档字号；无广告、无推广弹窗、无遥测 SDK，长帖表格与代码块流畅滚动。</p>
        </article>
        <article className="feature-card matte-card">
          <span className="feature-icon-raw" aria-hidden="true">
            <DeviceMobile size={32} weight="regular" />
          </span>
          <h3>鸿蒙 NEXT 原生适配</h3>
          <p>纯血 ArkTS / ArkUI 原生实现，已覆盖手机、折叠屏、平板与 PC/2in1，正通过华为 AppTest 持续邀请内测。</p>
          <a href="https://linux.do/t/topic/3374964" target="_blank" rel="noreferrer" className="home-text-link mt-2">
            前往预约名额 <IconArrowRight size={15} />
          </a>
        </article>
      </div>

      <div className="home-footprint matte-card">
        <div className="home-footprint-copy">
          <h3>统一 Rust 核心 · 全平台原生界面</h3>
          <p>
            三端共享 <code>lindo-core</code> 统一网络、验证与会话核心：Android 采用 Kotlin + Compose，桌面端（macOS / Windows / Linux）采用 Tauri 2 + Rust + React，鸿蒙 NEXT 采用原生 ArkTS / ArkUI。
          </p>
        </div>
        {(android || macArm64) && (
          <div className="footprint-stats">
            {android && (
              <div className="package-stat">
                <strong className="num">{formatMiB(android.bytes)}</strong>
                <span>Android arm64 APK</span>
              </div>
            )}
            {macArm64 && (
              <div className="package-stat">
                <strong className="num">{formatMiB(macArm64.bytes)}</strong>
                <span>macOS Apple Silicon DMG</span>
              </div>
            )}
          </div>
        )}
      </div>
    </section>
  );
}

export function SecuritySection() {
  return (
    <section id="security" className="home-wrap home-section home-section-compact" aria-labelledby="security-title">
      <div className="home-security matte-card">
        <div className="security-head">
          <span className="security-icon-raw" aria-hidden="true">
            <IconLock size={30} strokeWidth={1.6} />
          </span>
          <div>
            <h2 id="security-title">开源透明 · 隐私留在本地</h2>
            <p>登录凭证、阅读进度与本地草稿均保存在你的设备上，无自建中转后端与遥测 SDK，所有请求直连 LINUX DO。</p>
          </div>
        </div>
        <div className="security-actions">
          <Link href="/docs/security" className="home-text-link">
            网络与隐私
            <IconArrowRight size={15} />
          </Link>
          <a href={`${SITE.repo}/blob/main/.github/workflows/release.yml`} className="home-text-link">
            公开构建流程
            <IconArrowRight size={15} />
          </a>
        </div>
      </div>
    </section>
  );
}

export function SiteFooter() {
  return (
    <footer className="hairline-t">
      <div className="mx-auto flex max-w-[1120px] flex-col gap-5 px-5 py-9 sm:flex-row sm:items-center">
        <div className="flex items-center gap-3">
          <Link href="/" className="flex items-center gap-2" aria-label="LinDo 首页">
            <LindoEmblem size={24} />
            <Wordmark size={16} />
          </Link>
          <span className="text-[12.5px]" style={{ color: "var(--ink-3)" }}>
            LINUX DO 第三方客户端
          </span>
        </div>
        <nav
          className="flex flex-wrap gap-x-5 gap-y-2 text-[13.5px] sm:ml-auto"
          style={{ color: "var(--ink-2)" }}
          aria-label="页脚链接"
        >
          <Link href="/docs" className="transition-colors hover:text-[var(--ink-1)]">文档</Link>
          <Link href="/changelog" className="transition-colors hover:text-[var(--ink-1)]">更新日志</Link>
          <a href={SITE.issues} className="transition-colors hover:text-[var(--ink-1)]">反馈</a>
          <a href={SITE.repo} className="transition-colors hover:text-[var(--ink-1)]">GitHub</a>
          <a href={SITE.forum} className="community-friend"><span>友情链接</span> LINUX DO 社区 <IconArrowRight size={14} /></a>
        </nav>
      </div>
    </footer>
  );
}
