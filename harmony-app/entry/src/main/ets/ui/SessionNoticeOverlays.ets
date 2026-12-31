// @contract
// Owned state:    none (stateless floating session/verify/toast pills mirroring Android RootDialogsAndShells)
// Inputs/Events:  VerifyAttentionFloatingPill, SessionExpiredBannerPill, LinDoBottomToastPill
// Forbidden:      direct network mutation or storage I/O
// Log tag:        [harmony.ui.session_notices]
// Targeted test:  node scripts/test-harmony-typecheck.cjs

import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { LinDoIcon } from '../components/LinDoIcon';

/**
 * 1:1 复刻 Android `LinDoSessionNoticesOverlay` 中的 `verify_attention` 悬浮胶囊（需安全确认 › + 快捷刷新圆钮）。
 */
@Component
export struct VerifyAttentionFloatingPill {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop label: string = '需安全确认';
  @Prop showQuickRefresh: boolean = true;
  @Prop alignStart: boolean = false;
  @Prop bottomOffsetVp: number = 96;
  onVerify: () => void = () => {};
  onQuickRefresh: () => void = () => {};

  build() {
    Row({ space: 6 }) {
      Row({ space: 7 }) {
        Row()
          .width(7)
          .height(7)
          .borderRadius(3.5)
          .backgroundColor(this.palette.brandGold)
        Text(this.label.length > 0 ? this.label : '需安全确认')
          .fontSize(12)
          .fontWeight(FontWeight.Medium)
          .fontColor(this.palette.inkPrimary)
          .maxLines(1)
        LinDoIcon({ name: 'ChevronRight', sizeVp: 13, color: this.palette.inkTertiary })
      }
      .padding({ left: 13, right: 13, top: 8, bottom: 8 })
      .borderRadius(this.palette.isLightweight ? 0 : 999)
      .backgroundColor(withHexAlpha(this.palette.cardSurface, 'F0'))
      .border({ width: 0.5, color: this.palette.hairline })
      .shadow({ radius: 10, color: this.palette.isDark ? '#59000000' : '#26000000', offsetX: 0, offsetY: 3 })
      .alignItems(VerticalAlign.Center)
      .onClick(() => {
        this.onVerify();
      })

      if (this.showQuickRefresh) {
        Stack({ alignContent: Alignment.Center }) {
          LinDoIcon({ name: 'Refresh', sizeVp: 14, color: this.palette.inkSecondary })
        }
        .width(34)
        .height(34)
        .borderRadius(this.palette.isLightweight ? 0 : 17)
        .backgroundColor(withHexAlpha(this.palette.cardSurface, 'F0'))
        .border({ width: 0.5, color: this.palette.hairline })
        .shadow({ radius: 10, color: this.palette.isDark ? '#59000000' : '#26000000', offsetX: 0, offsetY: 3 })
        .accessibilityText('直接刷新重试')
        .onClick(() => {
          this.onQuickRefresh();
        })
      }
    }
    .alignItems(VerticalAlign.Center)
    .margin({
      left: this.alignStart ? 14 : 0,
      right: this.alignStart ? 0 : 16,
      bottom: Math.max(14, this.bottomOffsetVp)
    })
  }
}

/**
 * 1:1 对齐 Android/Desktop `ReadingSyncVerifyPill`：阅读进度同步连续 3 次收到真实 CF 403 质询后展示的
 * 非侵入可关闭手动验证胶囊（金点 + 阅读进度同步需验证 · 去验证 › + × 忽略钮）。
 */
@Component
export struct ReadingSyncVerifyFloatingPill {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop alignStart: boolean = false;
  @Prop bottomOffsetVp: number = 96;
  onVerify: () => void = () => {};
  onDismiss: () => void = () => {};

  build() {
    Row({ space: 6 }) {
      Row({ space: 7 }) {
        Row()
          .width(7)
          .height(7)
          .borderRadius(3.5)
          .backgroundColor(this.palette.brandGold)
        Text('阅读进度同步需验证 · 去验证')
          .fontSize(12)
          .fontWeight(FontWeight.Medium)
          .fontColor(this.palette.inkPrimary)
          .maxLines(1)
        LinDoIcon({ name: 'ChevronRight', sizeVp: 13, color: this.palette.inkTertiary })
      }
      .padding({ left: 13, right: 13, top: 8, bottom: 8 })
      .borderRadius(this.palette.isLightweight ? 0 : 999)
      .backgroundColor(withHexAlpha(this.palette.cardSurface, 'F0'))
      .border({ width: 0.5, color: this.palette.hairline })
      .shadow({ radius: 10, color: this.palette.isDark ? '#59000000' : '#26000000', offsetX: 0, offsetY: 3 })
      .alignItems(VerticalAlign.Center)
      .onClick(() => {
        this.onVerify();
      })

      Stack({ alignContent: Alignment.Center }) {
        LinDoIcon({ name: 'Close', sizeVp: 14, color: this.palette.inkSecondary })
      }
      .width(34)
      .height(34)
      .borderRadius(this.palette.isLightweight ? 0 : 17)
      .backgroundColor(withHexAlpha(this.palette.cardSurface, 'F0'))
      .border({ width: 0.5, color: this.palette.hairline })
      .shadow({ radius: 10, color: this.palette.isDark ? '#59000000' : '#26000000', offsetX: 0, offsetY: 3 })
      .accessibilityText('忽略阅读进度同步验证提示')
      .onClick(() => {
        this.onDismiss();
      })
    }
    .alignItems(VerticalAlign.Center)
    .margin({
      left: this.alignStart ? 14 : 0,
      right: this.alignStart ? 0 : 16,
      bottom: Math.max(14, this.bottomOffsetVp)
    })
  }
}

/**
 * 1:1 复刻 Android `LinDoSessionNoticesOverlay` 底部常驻「登录已过期 · 重新登录 | ×」胶囊。
 */
@Component
export struct SessionExpiredBannerPill {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop bottomOffsetVp: number = 96;
  onRelogin: () => void = () => {};
  onDismiss: () => void = () => {};

  build() {
    Row({ space: 0 }) {
      Text('登录已过期')
        .fontSize(13)
        .fontColor(this.palette.inkSecondary)
        .maxLines(1)

      Row() {
        Text('重新登录')
          .fontSize(13)
          .fontWeight(600)
          .fontColor(this.palette.brandGold)
          .maxLines(1)
      }
      .height(36)
      .padding({ left: 10, right: 10 })
      .margin({ left: 6 })
      .borderRadius(this.palette.isLightweight ? 0 : 18)
      .alignItems(VerticalAlign.Center)
      .onClick(() => {
        this.onRelogin();
      })

      Divider()
        .vertical(true)
        .height(16)
        .strokeWidth(0.5)
        .color(this.palette.hairline)
        .margin({ left: 2 })

      Stack({ alignContent: Alignment.Center }) {
        LinDoIcon({ name: 'Close', sizeVp: 14, color: this.palette.inkTertiary })
      }
      .width(36)
      .height(36)
      .borderRadius(this.palette.isLightweight ? 0 : 18)
      .accessibilityText('关闭登录已过期提示')
      .onClick(() => {
        this.onDismiss();
      })
    }
    .height(44)
    .padding({ left: 16, right: 4 })
    .borderRadius(this.palette.isLightweight ? 0 : 22)
    .backgroundColor(this.palette.isDark ? this.palette.subtleSurface : this.palette.cardSurface)
    .border({ width: 0.5, color: this.palette.hairline })
    .shadow({ radius: 10, color: this.palette.isDark ? '#66000000' : '#1F000000', offsetX: 0, offsetY: 3 })
    .alignItems(VerticalAlign.Center)
    .margin({ left: 20, right: 20, bottom: Math.max(14, this.bottomOffsetVp) })
  }
}

export function isPositiveLinDoToast(message: string): boolean {
  const clean: string = message.trim();
  if (
    clean.includes('失败') ||
    clean.includes('未成功') ||
    clean.includes('未能') ||
    clean.includes('无法') ||
    clean.includes('错误')
  ) {
    return false;
  }
  return clean.startsWith('已复制') ||
    clean.startsWith('已保存') ||
    clean.startsWith('已导出') ||
    clean.startsWith('已清理') ||
    clean.startsWith('已切换') ||
    clean.includes('已恢复') ||
    clean.includes('已刷新') ||
    clean.includes('成功');
}

/**
 * 三端统一高对比悬浮轻胶囊提示（深炭/抬升石墨底 + 细微高光描边 + 正向无框对勾图标，绝不与白底/深色卡片同色融底）。
 */
@Component
export struct LinDoBottomToastPill {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop message: string = '';
  @Prop bottomOffsetVp: number = 28;

  private resolveToastSurfaceColor(): string {
    if (this.palette.isLightweight) {
      return this.palette.isDark ? '#2C3342' : '#222733';
    }
    return this.palette.isDark ? '#F22A313F' : '#EB1D222C';
  }

  private resolveToastBorderColor(): string {
    return this.palette.isDark ? '#2EFFFFFF' : '#1FFFFFFF';
  }

  private resolveToastTextColor(): string {
    return this.palette.isDark ? '#F4F6FA' : '#F8FAFC';
  }

  build() {
    if (this.message.length > 0) {
      Row({ space: 7 }) {
        if (isPositiveLinDoToast(this.message)) {
          LinDoIcon({
            name: 'Check',
            sizeVp: 14,
            color: '#34D399'
          })
        }
        Text(this.message)
          .fontSize(13)
          .fontWeight(FontWeight.Medium)
          .lineHeight(18)
          .fontColor(this.resolveToastTextColor())
          .maxLines(2)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .flexShrink(1)
      }
      .alignItems(VerticalAlign.Center)
      .padding({ left: 15, right: 15, top: 8.5, bottom: 8.5 })
      .constraintSize({ maxWidth: 360 })
      .borderRadius(this.palette.isLightweight ? 4 : 999)
      .backgroundColor(this.resolveToastSurfaceColor())
      .border({ width: this.palette.isLightweight ? 1 : 0.6, color: this.resolveToastBorderColor() })
      .shadow(this.palette.isLightweight
        ? { radius: 0, color: '#00000000', offsetX: 0, offsetY: 0 }
        : { radius: 18, color: this.palette.isDark ? '#75000000' : '#330F172A', offsetX: 0, offsetY: 6 })
      .margin({ left: 20, right: 20, bottom: Math.max(16, this.bottomOffsetVp) })
    }
  }
}
