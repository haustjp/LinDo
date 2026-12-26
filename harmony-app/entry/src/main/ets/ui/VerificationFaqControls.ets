// @contract
// Owned state:    none (stateless collapsible 5-item login/verification FAQ card & modal sheet)
// Inputs/Events:  VERIFICATION_FAQ_ITEMS, VerificationFaqCollapsibleCard, VerificationFaqSheetDialog
// Forbidden:      network calls or storage writes
// Log tag:        [harmony.ui.verify_faq]
// Targeted test:  node scripts/test-harmony-typecheck.cjs

import { LinDoCopy } from '../core/copy/LinDoCopy';
import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { HARMONY_LIST_FLING_SPEED_LIMIT, HARMONY_LIST_FRICTION } from './layout/LayoutMetrics';
import { LinDoIcon } from '../components/LinDoIcon';

export class VerificationFaqItem {
  question: string;
  answer: string;

  constructor(question: string, answer: string) {
    this.question = question;
    this.answer = answer;
  }
}

export const VERIFICATION_FAQ_ITEMS: VerificationFaqItem[] = [
  new VerificationFaqItem(
    '用 Lindo 需要开梯子/代理吗？',
    '不用，国内网络推荐直接裸连。Lindo 内置了免代理直连通道（DoH + ECH），使用自己的宽带/5G 独享 IP，比共用代理节点更稳、更少弹验证。'
  ),
  new VerificationFaqItem(
    '验证框一直转圈刷不出来，或浏览器点完“允许”回 Lindo 还是登不上？',
    '当前代理的“分流规则”把 L 站和验证码拆到了不同线路。任选一种即可解决：① 点弹窗里的「切换内置直连」，让 Lindo 自动绕开代理直连；② 若仍想走代理，把代理软件从“规则模式”临时切到「全局模式（Global）」，过完验证即可。'
  ),
  new VerificationFaqItem(
    '刚过完验证，刷几下又弹验证或提示请求频繁（429）？',
    '说明当前代理节点共用人数太多，或开启了“自动测速换节点”（中途变 IP 会让刚过的验证失效）。建议切到「内部默认」，或固定一个干净单节点。'
  ),
  new VerificationFaqItem(
    '验证界面字体异常或勾选框显示小圆点怎么办？',
    '部分系统自定义字体或深色反色会影响验证码渲染：① 先切到「内部默认」（干净 IP 大多免弹验证直接进站）；② 若仍需验证，尝试暂时恢复系统默认字体后重试。'
  ),
  new VerificationFaqItem(
    '校园网 / 公司内网直连也连不上怎么办？',
    '部分内网屏蔽了公共加密 DNS（223.5.5.5 / 1.12.12.12），可先切换手机热点完成登录。'
  )
];

/**
 * 1:1 复刻 Android `VerificationFaqCollapsibleCard`（可折叠 5 条登录与验证常见问题）。
 */
@Component
export struct VerificationFaqCollapsibleCard {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop enableAnimations: boolean = true;
  @Prop initialExpanded: boolean = false;

  @State private expanded: boolean = false;

  aboutToAppear(): void {
    this.expanded = this.initialExpanded;
  }

  private expandTransition(): TransitionEffect {
    if (!this.enableAnimations || this.palette.isLightweight) {
      return TransitionEffect.IDENTITY.animation({ duration: 0 });
    }
    return TransitionEffect.asymmetric(
      TransitionEffect.OPACITY.combine(TransitionEffect.translate({ y: -6 }))
        .animation({ duration: 170, curve: Curve.EaseOut }),
      TransitionEffect.OPACITY.combine(TransitionEffect.translate({ y: -4 }))
        .animation({ duration: 120, curve: Curve.EaseIn })
    ).combine(TransitionEffect.IDENTITY);
  }

  build() {
    Column({ space: 0 }) {
      Row({ space: 6 }) {
        LinDoIcon({ name: 'InfoCircle', sizeVp: 14, color: this.palette.inkSecondary })
        Text('登录与验证常见问题')
          .fontSize(12)
          .fontWeight(FontWeight.Medium)
          .fontColor(this.palette.inkPrimary)
          .layoutWeight(1)
        Text(this.expanded ? '收起' : '展开')
          .fontSize(11.5)
          .fontColor(this.palette.inkTertiary)
      }
      .width('100%')
      .constraintSize({ minHeight: 38 })
      .padding({ left: 10, right: 10, top: 8, bottom: 8 })
      .alignItems(VerticalAlign.Center)
      .onClick(() => {
        this.expanded = !this.expanded;
      })

      if (this.expanded) {
        Column({ space: 10 }) {
          Divider().strokeWidth(0.5).color(this.palette.hairline)
          ForEach(VERIFICATION_FAQ_ITEMS, (item: VerificationFaqItem, idx: number) => {
            Column({ space: 3 }) {
              Text((idx + 1).toString() + '. ' + item.question)
                .fontSize(12.2)
                .lineHeight(17)
                .fontWeight(600)
                .fontColor(this.palette.inkPrimary)
                .width('100%')
              Text(item.answer)
                .fontSize(11.8)
                .lineHeight(17)
                .fontColor(this.palette.inkSecondary)
                .width('100%')
              if (idx < VERIFICATION_FAQ_ITEMS.length - 1) {
                Divider()
                  .strokeWidth(0.5)
                  .color(withHexAlpha(this.palette.hairline, 'B2'))
                  .margin({ top: 7 })
              }
            }
            .width('100%')
            .alignItems(HorizontalAlign.Start)
          }, (item: VerificationFaqItem) => item.question)
        }
        .width('100%')
        .padding({ left: 10, right: 10, bottom: 10 })
        .transition(this.expandTransition())
      }
    }
    .width('100%')
    .margin({ top: 4 })
    .borderRadius(this.palette.isLightweight ? 0 : 10)
    .backgroundColor(this.palette.subtleSurface)
    .border({ width: 0.5, color: this.palette.hairline })
  }
}

/**
 * 1:1 复刻 Android `VerificationFaqSheetDialog`（登录/验证弹窗顶栏 `(i)` 触发的常见问题弹窗）。
 */
@Component
export struct VerificationFaqSheetDialog {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop enableAnimations: boolean = true;
  onDismiss: () => void = () => {};

  build() {
    Stack({ alignContent: Alignment.Center }) {
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor('#66000000')
        .onClick(() => {
          this.onDismiss();
        })

      Column({ space: 0 }) {
        Row({ space: 8 }) {
          LinDoIcon({ name: 'InfoCircle', sizeVp: 16, color: this.palette.brandGold })
          Text('登录与验证常见问题')
            .fontSize(14)
            .fontWeight(600)
            .fontColor(this.palette.inkPrimary)
            .layoutWeight(1)
          Stack({ alignContent: Alignment.Center }) {
            LinDoIcon({ name: 'Close', sizeVp: 17, color: this.palette.inkSecondary })
          }
          .width(44)
          .height(44)
          .accessibilityText(LinDoCopy.CLOSE)
          .onClick(() => {
            this.onDismiss();
          })
        }
        .width('100%')
        .constraintSize({ minHeight: 46 })
        .padding({ left: 16, right: 4 })
        .alignItems(VerticalAlign.Center)

        Divider().strokeWidth(0.5).color(this.palette.hairline)

        Scroll() {
          Column({ space: 10 }) {
            ForEach(VERIFICATION_FAQ_ITEMS, (item: VerificationFaqItem, idx: number) => {
              Column({ space: 3 }) {
                Text((idx + 1).toString() + '. ' + item.question)
                  .fontSize(12.2)
                  .lineHeight(17)
                  .fontWeight(600)
                  .fontColor(this.palette.inkPrimary)
                  .width('100%')
                Text(item.answer)
                  .fontSize(11.8)
                  .lineHeight(17)
                  .fontColor(this.palette.inkSecondary)
                  .width('100%')
                if (idx < VERIFICATION_FAQ_ITEMS.length - 1) {
                  Divider()
                    .strokeWidth(0.5)
                    .color(withHexAlpha(this.palette.hairline, 'B2'))
                    .margin({ top: 7 })
                }
              }
              .width('100%')
              .alignItems(HorizontalAlign.Start)
            }, (item: VerificationFaqItem) => item.question)
          }
          .width('100%')
          .padding({ left: 16, right: 16, top: 12, bottom: 14 })
        }
        .constraintSize({ maxHeight: 440 })
        .friction(HARMONY_LIST_FRICTION)
        .flingSpeedLimit(HARMONY_LIST_FLING_SPEED_LIMIT)
        .edgeEffect(EdgeEffect.Spring)
      }
      .width('92%')
      .constraintSize({ maxWidth: 420 })
      .borderRadius(this.palette.isLightweight ? 0 : 16)
      .backgroundColor(this.palette.elevatedCardSurface)
      .border({ width: 0.5, color: this.palette.hairline })
      .shadow({ radius: 18, color: '#33000000', offsetX: 0, offsetY: 6 })
    }
    .width('100%')
    .height('100%')
  }
}
