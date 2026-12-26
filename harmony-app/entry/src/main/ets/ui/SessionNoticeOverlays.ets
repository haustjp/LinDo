// @contract
// Owned state:    none (stateless floating session/verify/reading-sync/toast pills mirroring Android RootDialogsAndShells)
// Inputs/Events:  VerifyAttentionFloatingPill, ReadingSyncVerifyFloatingPill, SessionExpiredBannerPill, LinDoBottomToastPill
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
 * 1:1 复刻 Android `ReadingSyncVerifyPill`（金点 + 阅读计数受阻 · 去验证 › + 独立 31vp 圆形 × 忽略钮，适配 IME 与宽屏/阅读器左对齐）。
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
        Text('阅读计数受阻 · 去验证')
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
      .accessibilityText('忽略阅读计数提示')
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

/**
 * 1:1 复刻 Android 底部居中轻胶囊提示（subtle `cardSurface` + `hairline`）。
 */
@Component
export struct LinDoBottomToastPill {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop message: string = '';
  @Prop bottomOffsetVp: number = 96;

  build() {
    if (this.message.length > 0) {
      Row() {
        Text(this.message)
          .fontSize(13)
          .fontColor(this.palette.inkPrimary)
          .maxLines(2)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .padding({ left: 16, right: 16, top: 9, bottom: 9 })
      .borderRadius(this.palette.isLightweight ? 0 : 999)
      .backgroundColor(this.palette.cardSurface)
      .border({ width: 0.6, color: this.palette.hairline })
      .shadow({ radius: 10, color: this.palette.isDark ? '#66000000' : '#26000000', offsetX: 0, offsetY: 3 })
      .margin({ left: 20, right: 20, bottom: Math.max(14, this.bottomOffsetVp) })
    }
  }
}
