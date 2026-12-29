/**
 * 克制沉静的建筑感氛围光场背景：
 * 取代旧版 28 格旋转斜切截图幕墙，减少首屏视觉噪音，让品牌徽标与产品主视觉自然聚焦。
 */
export function HeroBackdropWall() {
  return (
    <div className="hero-ambient" aria-hidden="true">
      <div className="hero-ambient-glow" />
      <div className="hero-ambient-grid" />
    </div>
  );
}
