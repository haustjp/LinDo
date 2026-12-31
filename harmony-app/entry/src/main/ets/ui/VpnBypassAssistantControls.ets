// @contract
// Owned state:    none (stateless collapsible VPN/Proxy bypass assistant card driven by EchGatewayBridge)
// Inputs/Events:  VpnBypassAssistantCard, resolveHarmonyVpnBypassState
// Forbidden:      business network policy duplication (reads EchGatewayBridge snapshot only)
// Log tag:        [harmony.ui.vpn_bypass]
// Targeted test:  node scripts/test-harmony-typecheck.cjs

import { pasteboard } from '@kit.BasicServicesKit';
import { EchGatewayBridge, EchStatusSnapshot } from '../core/network/EchGatewayBridge';
import { HarmonyRustSync } from '../core/network/LindoCoreSyncDispatcher';
import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { LinDoIcon } from '../components/LinDoIcon';

export type VpnBypassRouteState = 'NO_VPN' | 'BYPASSED' | 'BLOCKED' | 'PROXY_MODE';

export const HARMONY_BUNDLE_NAME: string = 'do.linux.lindo';

export function resolveHarmonyVpnBypassState(snap: EchStatusSnapshot): VpnBypassRouteState {
  const argsJson: string =
    '{"vpnActive":' + (snap.vpnActive ? 'true' : 'false') +
    ',"vpnLockdownYielded":' + (snap.vpnLockdownYielded ? 'true' : 'false') +
    ',"modeIsForceDirect":' + (snap.mode === 'ech_force_direct' ? 'true' : 'false') +
    ',"echActive":' + (snap.active ? 'true' : 'false') +
    ',"echSupported":' + (snap.supported ? 'true' : 'false') + '}';
  const raw: string = HarmonyRustSync.callStr('ug_vpn_bypass_resolve_route_state', argsJson, 'NO_VPN');
  if (raw === 'BYPASSED' || raw === 'BLOCKED' || raw === 'PROXY_MODE' || raw === 'NO_VPN') {
    return raw;
  }
  return 'NO_VPN';
}

/**
 * 1:1 复刻 Android `VpnBypassAssistantCard`（可折叠 VPN / 代理绕过助手：实时状态徽标、重新检测、一键复制包名/规则）。
 */
@Component
export struct VpnBypassAssistantCard {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop enableAnimations: boolean = true;
  @Prop initialExpanded: boolean = false;
  onRecheck: (() => Promise<void>) | null = null;

  @State private expanded: boolean = false;
  @State private snapshot: EchStatusSnapshot = new EchStatusSnapshot();
  @State private rechecking: boolean = false;
  @State private feedback: string = '';
  @State private feedbackIsWarning: boolean = false;
  private feedbackTimerId: number = -1;
  private disposed: boolean = false;

  aboutToAppear(): void {
    this.disposed = false;
    this.expanded = this.initialExpanded;
    this.snapshot = EchGatewayBridge.cloneSnapshot();
  }

  aboutToDisappear(): void {
    this.disposed = true;
    this.clearFeedbackTimer();
  }

  private clearFeedbackTimer(): void {
    if (this.feedbackTimerId >= 0) {
      clearTimeout(this.feedbackTimerId);
      this.feedbackTimerId = -1;
    }
  }

  private showFeedback(msg: string, isWarning: boolean = false): void {
    if (this.disposed) {
      return;
    }
    this.clearFeedbackTimer();
    this.feedback = msg;
    this.feedbackIsWarning = isWarning;
    this.feedbackTimerId = setTimeout(() => {
      if (!this.disposed) {
        this.feedback = '';
        this.feedbackIsWarning = false;
      }
      this.feedbackTimerId = -1;
    }, 2500);
  }

  private copyText(text: string, okMsg: string): void {
    try {
      const data: pasteboard.PasteData = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
      pasteboard.getSystemPasteboard().setData(data).then(() => {
        if (!this.disposed) {
          this.showFeedback(okMsg, false);
        }
      }).catch(() => {
        if (!this.disposed) {
          this.showFeedback('复制失败，请稍后重试', true);
        }
      });
    } catch (_err) {
      this.showFeedback('复制失败，请稍后重试', true);
    }
  }

  private triggerRecheck(): void {
    if (this.rechecking) {
      return;
    }
    this.rechecking = true;
    const done = (): void => {
      if (this.disposed) {
        return;
      }
      EchGatewayBridge.refreshNativeStatus();
      this.snapshot = EchGatewayBridge.cloneSnapshot();
      const latest: VpnBypassRouteState = resolveHarmonyVpnBypassState(this.snapshot);
      if (latest === 'BYPASSED') {
        this.showFeedback('直连已生效', false);
      } else if (latest === 'BLOCKED') {
        this.showFeedback('仍被拦截，请在代理软件中放行后重连 VPN', true);
      } else {
        this.showFeedback('状态已更新', false);
      }
      this.rechecking = false;
    };
    const work: Promise<void> = this.onRecheck !== null
      ? this.onRecheck()
      : EchGatewayBridge.recheckVpnBypassRoute(1500).then(() => {});
    work.then(() => {
      done();
    }).catch(() => {
      done();
    });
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

  private routeState(): VpnBypassRouteState {
    return resolveHarmonyVpnBypassState(this.snapshot);
  }

  private badgeLabel(): string {
    const st: VpnBypassRouteState = this.routeState();
    if (st === 'BYPASSED') {
      return '已绕过';
    }
    if (st === 'BLOCKED') {
      return '需放行';
    }
    if (st === 'PROXY_MODE') {
      return '走代理';
    }
    return '';
  }

  private badgeTextColor(): string {
    const st: VpnBypassRouteState = this.routeState();
    if (st === 'BYPASSED') {
      return this.palette.onSuccessContainer;
    }
    if (st === 'BLOCKED') {
      return this.palette.accent;
    }
    return this.palette.inkTertiary;
  }

  private badgeBgColor(): string {
    const st: VpnBypassRouteState = this.routeState();
    if (st === 'BYPASSED') {
      return this.palette.successContainer;
    }
    if (st === 'BLOCKED') {
      return withHexAlpha(this.palette.accent, '24');
    }
    return this.palette.cardSurface;
  }

  private statusLine(): string {
    const st: VpnBypassRouteState = this.routeState();
    if (st === 'BYPASSED') {
      return '直连已生效，无需配置';
    }
    if (st === 'BLOCKED') {
      return '直连被拦截，按步骤放行后点「重新检测」';
    }
    if (st === 'PROXY_MODE') {
      return '当前走代理优先（推荐） · 如需物理直连可手动切至「内置直连」';
    }
    return '未开启 VPN · 包名 ' + HARMONY_BUNDLE_NAME;
  }

  private statusColor(): string {
    const st: VpnBypassRouteState = this.routeState();
    if (st === 'BYPASSED') {
      return this.palette.onSuccessContainer;
    }
    if (st === 'BLOCKED') {
      return this.palette.accent;
    }
    return this.palette.inkSecondary;
  }

  private cardRadius(): number {
    return this.palette.isLightweight ? 0 : 10;
  }

  private btnRadius(): number {
    return this.palette.isLightweight ? 0 : 8;
  }

  build() {
    Column({ space: 0 }) {
      Row({ space: 6 }) {
        LinDoIcon({ name: 'ShieldCheck', sizeVp: 14, color: this.palette.inkSecondary })
        Text('VPN / 代理绕过助手')
          .fontSize(12)
          .fontWeight(FontWeight.Medium)
          .fontColor(this.palette.inkPrimary)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .layoutWeight(1)

        if (this.badgeLabel().length > 0) {
          Text(this.badgeLabel())
            .fontSize(10)
            .fontWeight(600)
            .fontColor(this.badgeTextColor())
            .maxLines(1)
            .padding({ left: 6, right: 6, top: 2, bottom: 2 })
            .borderRadius(this.palette.isLightweight ? 0 : 6)
            .backgroundColor(this.badgeBgColor())
            .margin({ right: 4 })
        }

        Text(this.expanded ? '收起' : '展开')
          .fontSize(11)
          .fontColor(this.palette.inkTertiary)
      }
      .width('100%')
      .constraintSize({ minHeight: 38 })
      .padding({ left: 10, right: 10, top: 8, bottom: 8 })
      .alignItems(VerticalAlign.Center)
      .onClick(() => {
        this.expanded = !this.expanded;
        if (this.expanded) {
          EchGatewayBridge.refreshNativeStatus();
          this.snapshot = EchGatewayBridge.getSnapshot();
        }
      })

      if (this.expanded) {
        Column({ space: 8 }) {
          Divider().strokeWidth(0.5).color(this.palette.hairline)

          Column({ space: 8 }) {
            Row({ space: 8 }) {
              Text(this.statusLine())
                .fontSize(11.2)
                .lineHeight(16)
                .fontColor(this.statusColor())
                .layoutWeight(1)

              Text(this.rechecking ? '检测中…' : '重新检测')
                .fontSize(11)
                .fontWeight(FontWeight.Medium)
                .fontColor(this.palette.accent)
                .maxLines(1)
                .padding({ left: 6, right: 6, top: 4, bottom: 4 })
                .opacity(this.rechecking ? 0.55 : 1.0)
                .onClick(() => {
                  this.triggerRecheck();
                })
            }
            .width('100%')
            .alignItems(VerticalAlign.Center)

            if (this.feedback.length > 0) {
              Text(this.feedback)
                .fontSize(11)
                .fontColor(this.feedbackIsWarning ? this.palette.accent : this.palette.onSuccessContainer)
                .width('100%')
                .padding({ left: 8, right: 8, top: 5, bottom: 5 })
                .borderRadius(this.btnRadius())
                .backgroundColor(this.feedbackIsWarning
                  ? withHexAlpha(this.palette.accent, '24')
                  : this.palette.successContainer)
            }

            Row({ space: 8 }) {
              Row() {
                Text('复制包名')
                  .fontSize(12)
                  .fontWeight(FontWeight.Medium)
                  .fontColor(this.palette.inkPrimary)
              }
              .layoutWeight(1)
              .height(36)
              .justifyContent(FlexAlign.Center)
              .alignItems(VerticalAlign.Center)
              .borderRadius(this.btnRadius())
              .backgroundColor(this.palette.cardSurface)
              .border({ width: 0.5, color: this.palette.hairline })
              .onClick(() => {
                this.copyText(HARMONY_BUNDLE_NAME, '已复制包名：' + HARMONY_BUNDLE_NAME);
              })

              Row() {
                Text('复制规则')
                  .fontSize(12)
                  .fontWeight(FontWeight.Medium)
                  .fontColor(this.palette.inkPrimary)
              }
              .layoutWeight(1)
              .height(36)
              .justifyContent(FlexAlign.Center)
              .alignItems(VerticalAlign.Center)
              .borderRadius(this.btnRadius())
              .backgroundColor(this.palette.cardSurface)
              .border({ width: 0.5, color: this.palette.hairline })
              .onClick(() => {
                const rule: string = 'rules:\n  - PROCESS-NAME,' + HARMONY_BUNDLE_NAME + ',DIRECT';
                this.copyText(rule, '已复制分流规则');
              })
            }
            .width('100%')

            Text('可在代理软件的分应用代理（黑名单 / 绕过列表）中排除 Lindo，或在分流规则中为 linux.do 与 challenges.cloudflare.com 指定同一固定节点。')
              .fontSize(11)
              .lineHeight(16)
              .fontColor(this.palette.inkTertiary)
              .width('100%')
          }
          .width('100%')
          .padding({ left: 10, right: 10, bottom: 10 })
        }
        .width('100%')
        .transition(this.expandTransition())
      }
    }
    .width('100%')
    .margin({ top: 4 })
    .borderRadius(this.cardRadius())
    .backgroundColor(this.palette.subtleSurface)
    .border({ width: 0.5, color: this.palette.hairline })
  }
}
