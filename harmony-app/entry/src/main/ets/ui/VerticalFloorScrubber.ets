// @contract
// Owned state:    none (stateless right-side liquid-glass floor rail & edge vertical scrubber)
// Inputs/Events:  TopicVerticalGlassFloorRail, EdgeVerticalFloorScrubber, verticalScrubberFractionForFloor, floorForVerticalScrubberFraction
// Forbidden:      direct Discourse API calls or mutating TopicDetail
// Log tag:        [harmony.ui.floor_scrubber]
// Targeted test:  node scripts/test-harmony-regressions.cjs

import { inputMethod } from '@kit.IMEKit';
import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { APP_STORAGE_KEYBOARD_HEIGHT_VP } from './layout/LayoutMetrics';

export function verticalScrubberFractionForFloor(floor: number, totalFloors: number): number {
  const safeTotal: number = Math.max(1, Math.floor(totalFloors));
  if (safeTotal <= 1) {
    return 0;
  }
  const clampedFloor: number = Math.max(1, Math.min(safeTotal, Math.floor(floor)));
  return (clampedFloor - 1) / (safeTotal - 1);
}

export function floorForVerticalScrubberFraction(fraction: number, totalFloors: number): number {
  const safeTotal: number = Math.max(1, Math.floor(totalFloors));
  if (safeTotal <= 1) {
    return 1;
  }
  const safeFraction: number = Number.isFinite(fraction) ? Math.max(0, Math.min(1, fraction)) : 0;
  return Math.max(1, Math.min(safeTotal, 1 + Math.round(safeFraction * (safeTotal - 1))));
}

/**
 * 1:1 复刻 Android `TopicFloorNavigator.kt` 中的 `TopicVerticalGlassFloorRail`：
 * - 右侧 60vp 浮空液态玻璃滑轨，竖排显示可编辑楼层号（`current` / `/` / `total`）；
 * - 聚焦或修改数字后显现「前往」胶囊按钮，支持回车直跳；
 * - 多楼层话题在下方展示 168vp 竖向金色滑轨，拖拽实时浮出 `#N 楼` 预览气泡。
 */
@Component
export struct TopicVerticalGlassFloorRail {
  @Prop visible: boolean = false;
  @Prop @Watch('onFloorInputsChanged') currentFloor: number = 1;
  @Prop @Watch('onFloorInputsChanged') lastFloor: number = 1;
  @Prop topClearanceVp: number = 64;
  @Prop bottomClearanceVp: number = 96;
  @Prop endMarginVp: number = 12;
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop enableAnimations: boolean = true;

  onDismiss: () => void = () => {};
  onJump: (floor: number, exact: boolean) => void = () => {};

  @State private inputText: string = '1';
  @State private inputFocused: boolean = false;
  @State private inputDirty: boolean = false;
  @State private scrubFloor: number = 0;
  @State private trackHeightVp: number = 168;
  @StorageProp(APP_STORAGE_KEYBOARD_HEIGHT_VP) private keyboardHeightVp: number = 0;

  private readonly thumbSizeVp: number = 20;

  aboutToAppear(): void {
    this.syncInputWithCurrent();
  }

  private safeLastFloor(): number {
    return Math.max(1, Math.floor(this.lastFloor));
  }

  private safeCurrentFloor(): number {
    return Math.max(1, Math.min(this.safeLastFloor(), Math.floor(this.currentFloor)));
  }

  private onFloorInputsChanged(): void {
    if (!this.inputFocused && !this.inputDirty && this.scrubFloor <= 0) {
      this.syncInputWithCurrent();
    }
  }

  private syncInputWithCurrent(): void {
    this.inputText = this.safeCurrentFloor().toString();
  }

  private dismissKeyboard(): void {
    try {
      this.getUIContext().getFocusController().clearFocus();
    } catch (_err) {
      // ignore
    }
    try {
      inputMethod.getController().stopInputSession().catch(() => {});
    } catch (_err) {
      // ignore
    }
  }

  private parsedTypedFloor(): number {
    const clean: string = this.inputText.trim();
    if (!/^\d+$/.test(clean)) {
      return 0;
    }
    const parsed: number = Number(clean);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      return 0;
    }
    return Math.max(1, Math.min(this.safeLastFloor(), Math.floor(parsed)));
  }

  private commitTypedJump(): void {
    const target: number = this.parsedTypedFloor();
    if (target <= 0) {
      return;
    }
    this.inputDirty = false;
    this.inputFocused = false;
    this.dismissKeyboard();
    this.onJump(target, true);
    this.onDismiss();
  }

  private activeDisplayFloor(): number {
    if (this.scrubFloor > 0) {
      return this.scrubFloor;
    }
    const typed: number = this.parsedTypedFloor();
    if (typed > 0) {
      return typed;
    }
    return this.safeCurrentFloor();
  }

  private activeThumbOffsetY(): number {
    const frac: number = verticalScrubberFractionForFloor(this.activeDisplayFloor(), this.safeLastFloor());
    const usable: number = Math.max(1, this.trackHeightVp - this.thumbSizeVp);
    return Math.round(frac * usable);
  }

  private floorAtTrackY(localYVp: number): number {
    const usable: number = Math.max(1, this.trackHeightVp - this.thumbSizeVp);
    const frac: number = (localYVp - this.thumbSizeVp / 2) / usable;
    return floorForVerticalScrubberFraction(frac, this.safeLastFloor());
  }

  private inputFontSizeFp(): number {
    const len: number = this.inputText.length;
    if (len >= 5) {
      return 11;
    }
    if (len === 4) {
      return 12.5;
    }
    return 13.5;
  }

  private glassBg(): string {
    if (this.palette.isLightweight) {
      return this.palette.elevatedCardSurface;
    }
    return this.palette.isDark ? '#CC14171F' : '#D9FFFFFF';
  }

  private glassBorder(): string {
    if (this.palette.isLightweight) {
      return this.palette.hairline;
    }
    return this.palette.isDark ? '#3DFFFFFF' : '#260F172A';
  }

  private railTransition(): TransitionEffect {
    if (!this.enableAnimations || this.palette.isLightweight) {
      return TransitionEffect.IDENTITY.animation({ duration: 0 });
    }
    return TransitionEffect.OPACITY
      .combine(TransitionEffect.translate({ x: 24 }))
      .animation({ duration: 190, curve: Curve.FastOutSlowIn });
  }

  build() {
    if (this.visible) {
      Stack({ alignContent: Alignment.BottomEnd }) {
        Column()
          .width('100%')
          .height('100%')
          .backgroundColor(Color.Transparent)
          .onClick(() => {
            this.inputFocused = false;
            this.inputDirty = false;
            this.scrubFloor = 0;
            this.dismissKeyboard();
            this.onDismiss();
          })

        Row({ space: 8 }) {
          if (this.scrubFloor > 0) {
            Row() {
              Text('#' + this.scrubFloor.toString() + ' 楼')
                .fontSize(12)
                .fontWeight(FontWeight.Bold)
                .fontColor(this.palette.brandGold)
                .maxLines(1)
            }
            .padding({ left: 11, right: 11, top: 5, bottom: 5 })
            .borderRadius(this.palette.isLightweight ? 0 : 999)
            .backgroundColor(this.glassBg())
            .backgroundBlurStyle(this.palette.isLightweight ? BlurStyle.NONE : BlurStyle.Thin, {
              colorMode: this.palette.isDark ? ThemeColorMode.DARK : ThemeColorMode.LIGHT
            })
            .border({ width: 0.65, color: this.glassBorder() })
            .shadow({
              radius: this.palette.isLightweight ? 0 : 12,
              color: this.palette.isDark ? '#42000000' : '#140F172A',
              offsetX: 0,
              offsetY: 3
            })
          }

          Column({ space: 0 }) {
            TextInput({ text: this.inputText })
              .width('100%')
              .height(32)
              .type(InputType.Number)
              .enterKeyType(EnterKeyType.Go)
              .maxLength(8)
              .fontSize(this.inputFontSizeFp())
              .fontWeight(FontWeight.Bold)
              .fontColor(this.palette.inkPrimary)
              .caretColor(this.palette.brandGold)
              .textAlign(TextAlign.Center)
              .padding({ left: 2, right: 2, top: 0, bottom: 0 })
              .borderRadius(this.palette.isLightweight ? 0 : 10)
              .backgroundColor(withHexAlpha(this.palette.subtleSurface, this.inputFocused ? 'F2' : '8C'))
              .border({
                width: this.inputFocused ? 0.85 : 0.65,
                color: this.inputFocused ? this.palette.brandGold : this.palette.hairline
              })
              .accessibilityText('输入目标楼层号')
              .onFocus(() => {
                this.inputFocused = true;
              })
              .onBlur(() => {
                this.inputFocused = false;
              })
              .onChange((val: string) => {
                const digitsOnly: string = val.replace(/\D/g, '').slice(0, 8);
                this.inputText = digitsOnly;
                this.inputDirty = true;
              })
              .onSubmit(() => {
                this.commitTypedJump();
              })

            Column().height(3)

            Text('/')
              .fontSize(10.5)
              .lineHeight(12)
              .fontColor(this.palette.inkTertiary)
              .textAlign(TextAlign.Center)
              .maxLines(1)

            Text(this.safeLastFloor().toString())
              .fontSize(this.safeLastFloor() >= 10000 ? 10.5 : 11.5)
              .lineHeight(14)
              .fontWeight(600)
              .fontColor(this.palette.inkSecondary)
              .textAlign(TextAlign.Center)
              .maxLines(1)

            if (this.inputFocused || this.inputDirty) {
              Column().height(6)
              Row() {
                Text('前往')
                  .fontSize(12)
                  .fontWeight(FontWeight.Bold)
                  .fontColor(this.parsedTypedFloor() > 0 ? this.palette.brandGold : this.palette.inkTertiary)
                  .maxLines(1)
              }
              .width('100%')
              .height(28)
              .justifyContent(FlexAlign.Center)
              .alignItems(VerticalAlign.Center)
              .borderRadius(this.palette.isLightweight ? 0 : 14)
              .backgroundColor(
                this.parsedTypedFloor() > 0
                  ? withHexAlpha(this.palette.brandGold, '38')
                  : this.palette.subtleSurface
              )
              .border({
                width: 0.7,
                color: this.parsedTypedFloor() > 0
                  ? withHexAlpha(this.palette.brandGold, 'B8')
                  : this.palette.hairline
              })
              .onClick(() => {
                this.commitTypedJump();
              })
            }

            if (this.safeLastFloor() > 1) {
              Column().height(8)
              Column().width(22).height(0.5).backgroundColor(this.palette.hairline)
              Column().height(8)

              Stack({ alignContent: Alignment.Top }) {
                Column()
                  .width(5)
                  .height('100%')
                  .borderRadius(this.palette.isLightweight ? 0 : 2.5)
                  .backgroundColor(withHexAlpha(this.palette.inkTertiary, this.scrubFloor > 0 ? '4D' : '33'))

                Column()
                  .width(5)
                  .height(Math.max(0, this.activeThumbOffsetY() + this.thumbSizeVp / 2))
                  .borderRadius(this.palette.isLightweight ? 0 : 2.5)
                  .backgroundColor(withHexAlpha(this.palette.brandGold, 'D9'))

                Row()
                  .width(this.thumbSizeVp)
                  .height(this.thumbSizeVp)
                  .borderRadius(this.palette.isLightweight ? 0 : this.thumbSizeVp / 2)
                  .backgroundColor(this.palette.brandGold)
                  .border({ width: 1.5, color: withHexAlpha(this.palette.cardSurface, 'E6') })
                  .margin({ top: this.activeThumbOffsetY() })
              }
              .width(42)
              .height(168)
              .onSizeChange((_oldS: SizeOptions, newS: SizeOptions) => {
                const h: number = Number(newS.height);
                if (Number.isFinite(h) && h > 40) {
                  this.trackHeightVp = h;
                }
              })
              .onTouch((ev: TouchEvent) => {
                if (ev.touches.length === 0) {
                  return;
                }
                const localY: number = ev.touches[0].y;
                if (ev.type === TouchType.Down) {
                  this.dismissKeyboard();
                  this.inputFocused = false;
                  this.inputDirty = false;
                  const target: number = this.floorAtTrackY(localY);
                  this.scrubFloor = target;
                  this.inputText = target.toString();
                } else if (ev.type === TouchType.Move) {
                  const target: number = this.floorAtTrackY(localY);
                  this.scrubFloor = target;
                  this.inputText = target.toString();
                } else if (ev.type === TouchType.Up) {
                  const finalFloor: number = this.scrubFloor > 0 ? this.scrubFloor : this.floorAtTrackY(localY);
                  this.scrubFloor = 0;
                  this.onJump(finalFloor, finalFloor <= 1 || finalFloor >= this.safeLastFloor());
                } else if (ev.type === TouchType.Cancel) {
                  this.scrubFloor = 0;
                }
              })
            }
          }
          .width(60)
          .padding({ left: 7, right: 7, top: 12, bottom: 12 })
          .borderRadius(this.palette.isLightweight ? 0 : 30)
          .backgroundColor(this.glassBg())
          .backgroundBlurStyle(this.palette.isLightweight ? BlurStyle.NONE : BlurStyle.Thin, {
            colorMode: this.palette.isDark ? ThemeColorMode.DARK : ThemeColorMode.LIGHT
          })
          .border({ width: 0.65, color: this.glassBorder() })
          .shadow({
            radius: this.palette.isLightweight ? 0 : 14,
            color: this.palette.isDark ? '#52000000' : '#180F172A',
            offsetX: 0,
            offsetY: 4
          })
          .alignItems(HorizontalAlign.Center)
          .onClick(() => {
            // absorb taps on rail
          })
        }
        .alignItems(VerticalAlign.Center)
        .margin({
          top: this.topClearanceVp + 8,
          right: this.endMarginVp,
          bottom: this.keyboardHeightVp > 0 ? 16 : this.bottomClearanceVp
        })
        .transition(this.railTransition())
      }
      .width('100%')
      .height('100%')
    }
  }
}

/**
 * 1:1 复刻 Android `VerticalFloorScrubber`（受「右侧楼层滑轨」开关控制，`LD-200` 松手防闪回稳态）：
 * - 贴右侧边缘驻留 28vp 热区，平时呈轻盈细轨，按住拖曳时浮出 `#N / 总楼` 金色气泡；
 * - 松手后保持 `pendingReleaseFloor` 锚定 750ms（或待 `currentFloor` 收敛至目标附近），杜绝松手瞬间闪回 1 楼。
 */
@Component
export struct EdgeVerticalFloorScrubber {
  @Prop enabledScrubber: boolean = false;
  @Prop @Watch('onCurrentFloorChanged') currentFloor: number = 1;
  @Prop totalFloors: number = 1;
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop trackHeightVp: number = 220;

  onJump: (targetFloor: number) => void = () => {};

  @State private dragging: boolean = false;
  @State private dragFloor: number = 1;
  @State private pendingReleaseFloor: number = 0;
  @State private measuredTrackHeightVp: number = 220;
  private releaseHoldTimerId: number = -1;
  private readonly thumbHeightVp: number = 28;

  aboutToDisappear(): void {
    this.clearReleaseHoldTimer();
  }

  private clearReleaseHoldTimer(): void {
    if (this.releaseHoldTimerId >= 0) {
      clearTimeout(this.releaseHoldTimerId);
      this.releaseHoldTimerId = -1;
    }
  }

  private onCurrentFloorChanged(): void {
    if (this.pendingReleaseFloor > 0 && Math.abs(this.currentFloor - this.pendingReleaseFloor) <= 2) {
      this.pendingReleaseFloor = 0;
      this.clearReleaseHoldTimer();
    }
  }

  private safeTotal(): number {
    return Math.max(1, Math.floor(this.totalFloors));
  }

  private displayedFloor(): number {
    if (this.dragging) {
      return this.dragFloor;
    }
    if (this.pendingReleaseFloor > 0) {
      return this.pendingReleaseFloor;
    }
    return Math.max(1, Math.min(this.safeTotal(), Math.floor(this.currentFloor)));
  }

  private thumbTopVp(): number {
    const frac: number = verticalScrubberFractionForFloor(this.displayedFloor(), this.safeTotal());
    const usable: number = Math.max(1, this.measuredTrackHeightVp - this.thumbHeightVp);
    return Math.round(frac * usable);
  }

  private floorAtLocalY(localYVp: number): number {
    const usable: number = Math.max(1, this.measuredTrackHeightVp - this.thumbHeightVp);
    const frac: number = (localYVp - this.thumbHeightVp / 2) / usable;
    return floorForVerticalScrubberFraction(frac, this.safeTotal());
  }

  build() {
    if (this.enabledScrubber && this.safeTotal() > 1) {
      Row({ space: 6 }) {
        if (this.dragging) {
          Row() {
            Text('#' + this.dragFloor.toString() + ' / ' + this.safeTotal().toString() + ' 楼')
              .fontSize(12)
              .fontWeight(FontWeight.Bold)
              .fontColor(this.palette.brandGold)
              .maxLines(1)
          }
          .padding({ left: 10, right: 10, top: 5, bottom: 5 })
          .borderRadius(this.palette.isLightweight ? 0 : 999)
          .backgroundColor(this.palette.isLightweight ? this.palette.elevatedCardSurface : (this.palette.isDark ? '#CC14171F' : '#D9FFFFFF'))
          .backgroundBlurStyle(this.palette.isLightweight ? BlurStyle.NONE : BlurStyle.Thin, {
            colorMode: this.palette.isDark ? ThemeColorMode.DARK : ThemeColorMode.LIGHT
          })
          .border({ width: 0.65, color: withHexAlpha(this.palette.brandGold, '80') })
          .shadow({
            radius: this.palette.isLightweight ? 0 : 10,
            color: this.palette.isDark ? '#42000000' : '#140F172A',
            offsetX: 0,
            offsetY: 2
          })
        }

        Stack({ alignContent: Alignment.TopEnd }) {
          Column()
            .width(this.dragging ? 4 : 2.5)
            .height('100%')
            .margin({ right: 5 })
            .borderRadius(this.palette.isLightweight ? 0 : 2)
            .backgroundColor(withHexAlpha(this.palette.inkTertiary, this.dragging ? '45' : '24'))

          Column()
            .width(this.dragging ? 7 : 4.5)
            .height(this.thumbHeightVp)
            .margin({ top: this.thumbTopVp(), right: this.dragging ? 3.5 : 4 })
            .borderRadius(this.palette.isLightweight ? 0 : 4)
            .backgroundColor(
              this.dragging || this.pendingReleaseFloor > 0
                ? this.palette.brandGold
                : withHexAlpha(this.palette.brandGold, 'A6')
            )
        }
        .width(28)
        .height(this.trackHeightVp)
        .onSizeChange((_oldS: SizeOptions, newS: SizeOptions) => {
          const h: number = Number(newS.height);
          if (Number.isFinite(h) && h > 40) {
            this.measuredTrackHeightVp = h;
          }
        })
        .onTouch((ev: TouchEvent) => {
          if (ev.touches.length === 0) {
            return;
          }
          const y: number = ev.touches[0].y;
          if (ev.type === TouchType.Down) {
            this.clearReleaseHoldTimer();
            this.pendingReleaseFloor = 0;
            this.dragging = true;
            this.dragFloor = this.floorAtLocalY(y);
          } else if (ev.type === TouchType.Move) {
            if (this.dragging) {
              this.dragFloor = this.floorAtLocalY(y);
            }
          } else if (ev.type === TouchType.Up) {
            const target: number = this.dragging ? this.dragFloor : this.floorAtLocalY(y);
            this.dragging = false;
            this.pendingReleaseFloor = target;
            this.clearReleaseHoldTimer();
            this.releaseHoldTimerId = setTimeout(() => {
              this.releaseHoldTimerId = -1;
              this.pendingReleaseFloor = 0;
            }, 750);
            this.onJump(target);
          } else if (ev.type === TouchType.Cancel) {
            this.dragging = false;
          }
        })
      }
      .alignItems(VerticalAlign.Center)
      .margin({ right: 2 })
    }
  }
}
