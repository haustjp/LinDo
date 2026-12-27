// @contract
// Owned state:    none (stateless edge-snapping draggable floating refresh FAB; persists edge/ratio via callback)
// Inputs/Events:  LinDoFloatingRefreshButton, clampFloatingRefreshYRatio, resolveFloatingRefreshPosition, snapFloatingRefreshDrag
// Forbidden:      business network state or direct storage writes
// Log tag:        [harmony.ui.floating_refresh]
// Targeted test:  node scripts/test-harmony-regressions.cjs

import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { RefreshActionIcon } from './RefreshActionIcon';

export const FLOATING_REFRESH_DEFAULT_Y_RATIO: number = 0.82;
export const FLOATING_REFRESH_MIN_Y_RATIO: number = 0.08;
export const FLOATING_REFRESH_MAX_Y_RATIO: number = 0.92;

export class FloatingRefreshPositionVp {
  x: number;
  y: number;

  constructor(x: number, y: number) {
    this.x = x;
    this.y = y;
  }
}

export class FloatingRefreshSnapResult {
  onRight: boolean;
  yRatio: number;

  constructor(onRight: boolean, yRatio: number) {
    this.onRight = onRight;
    this.yRatio = yRatio;
  }
}

export function clampFloatingRefreshYRatio(raw: number): number {
  if (!Number.isFinite(raw)) {
    return FLOATING_REFRESH_DEFAULT_Y_RATIO;
  }
  return Math.max(FLOATING_REFRESH_MIN_Y_RATIO, Math.min(FLOATING_REFRESH_MAX_Y_RATIO, raw));
}

export function resolveFloatingRefreshPosition(
  containerWidthVp: number,
  containerHeightVp: number,
  buttonSizeVp: number,
  onRight: boolean,
  yRatio: number,
  leftInsetVp: number,
  rightInsetVp: number,
  topInsetVp: number,
  bottomInsetVp: number
): FloatingRefreshPositionVp {
  const minX: number = Math.max(0, leftInsetVp);
  const maxX: number = Math.max(minX, containerWidthVp - rightInsetVp - buttonSizeVp);
  const x: number = onRight ? maxX : minX;

  const minY: number = Math.max(0, topInsetVp);
  const maxY: number = Math.max(minY, containerHeightVp - bottomInsetVp - buttonSizeVp);
  const ratio: number = clampFloatingRefreshYRatio(yRatio);
  const y: number = minY + ratio * (maxY - minY);
  return new FloatingRefreshPositionVp(x, y);
}

export function snapFloatingRefreshDrag(
  x: number,
  y: number,
  containerWidthVp: number,
  containerHeightVp: number,
  buttonSizeVp: number,
  leftInsetVp: number,
  rightInsetVp: number,
  topInsetVp: number,
  bottomInsetVp: number
): FloatingRefreshSnapResult {
  const minX: number = Math.max(0, leftInsetVp);
  const maxX: number = Math.max(minX, containerWidthVp - rightInsetVp - buttonSizeVp);
  const playableMidX: number = minX + (maxX - minX + buttonSizeVp) / 2;
  const centerX: number = x + buttonSizeVp / 2;
  const onRight: boolean = centerX >= playableMidX;

  const minY: number = Math.max(0, topInsetVp);
  const maxY: number = Math.max(minY, containerHeightVp - bottomInsetVp - buttonSizeVp);
  const spanY: number = maxY - minY;
  const rawRatio: number = spanY > 0.5 ? (y - minY) / spanY : FLOATING_REFRESH_DEFAULT_Y_RATIO;
  return new FloatingRefreshSnapResult(onRight, clampFloatingRefreshYRatio(rawRatio));
}

/**
 * 1:1 复刻 Android `LinDoFloatingRefreshButton`（44vp 磨砂玻璃球，支持自由拖拽并吸附左/右边缘，松手持久化位置）。
 */
@Component
export struct LinDoFloatingRefreshButton {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop @Watch('syncResting') containerWidthVp: number = 390;
  @Prop @Watch('syncResting') containerHeightVp: number = 844;
  @Prop @Watch('syncResting') leftInsetVp: number = 12;
  @Prop @Watch('syncResting') rightInsetVp: number = 12;
  @Prop @Watch('syncResting') topInsetVp: number = 88;
  @Prop @Watch('syncResting') bottomInsetVp: number = 120;
  @Prop @Watch('syncResting') onRight: boolean = true;
  @Prop @Watch('syncResting') yRatio: number = FLOATING_REFRESH_DEFAULT_Y_RATIO;
  @Prop isRefreshing: boolean = false;
  @Prop failed: boolean = false;
  @Prop @Watch('syncResting') buttonSizeVp: number = 44;
  @Prop targetLabel: string = '刷新当前页面';
  @Prop enableAnimations: boolean = true;

  onRefresh: () => void = () => {};
  onPositionChange: (onRight: boolean, yRatio: number) => void = () => {};

  @State private posX: number = 334;
  @State private posY: number = 560;
  @State private isDragging: boolean = false;
  private dragStartX: number = 0;
  private dragStartY: number = 0;
  private snapAnimUntilMs: number = 0;
  private lastDragEndMs: number = 0;

  aboutToAppear(): void {
    this.syncResting();
  }

  private restingPos(): FloatingRefreshPositionVp {
    return resolveFloatingRefreshPosition(
      this.containerWidthVp,
      this.containerHeightVp,
      this.buttonSizeVp,
      this.onRight,
      this.yRatio,
      this.leftInsetVp,
      this.rightInsetVp,
      this.topInsetVp,
      this.bottomInsetVp
    );
  }

  private syncResting(): void {
    if (this.isDragging || Date.now() < this.snapAnimUntilMs) {
      return;
    }
    const rest: FloatingRefreshPositionVp = this.restingPos();
    this.posX = rest.x;
    this.posY = rest.y;
  }

  private safeAnimateSnap(nextX: number, nextY: number): void {
    if (!this.enableAnimations || this.palette.isLightweight) {
      this.snapAnimUntilMs = 0;
      this.posX = nextX;
      this.posY = nextY;
      return;
    }
    this.snapAnimUntilMs = Date.now() + 260;
    try {
      this.getUIContext().animateTo({ duration: 240, curve: Curve.FastOutSlowIn }, () => {
        this.posX = nextX;
        this.posY = nextY;
      });
    } catch (_err) {
      this.snapAnimUntilMs = 0;
      this.posX = nextX;
      this.posY = nextY;
    }
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      Stack({ alignContent: Alignment.Center }) {
        RefreshActionIcon({
          palette: this.palette,
          sizeVp: 20,
          loading: this.isRefreshing,
          failed: this.failed,
          animate: this.enableAnimations
        })
      }
      .width(this.buttonSizeVp)
      .height(this.buttonSizeVp)
      .borderRadius(this.palette.isLightweight ? 0 : this.buttonSizeVp / 2)
      .backgroundColor(this.palette.isLightweight
        ? this.palette.cardSurface
        : withHexAlpha(this.palette.elevatedCardSurface, this.palette.isDark ? 'D9' : 'E6'))
      .backgroundBlurStyle(this.palette.isLightweight ? BlurStyle.NONE : BlurStyle.Thin)
      .border({
        width: this.palette.isLightweight ? 1 : 0.6,
        color: this.failed ? this.palette.dangerText : this.palette.hairline
      })
      .shadow(this.palette.isLightweight ? {
        radius: 0,
        color: Color.Transparent,
        offsetX: 0,
        offsetY: 0
      } : {
        radius: 14,
        color: this.palette.isDark ? '#59000000' : '#26000000',
        offsetX: 0,
        offsetY: 4
      })
      .scale({ x: this.isDragging ? 1.06 : 1.0, y: this.isDragging ? 1.06 : 1.0 })
      .position({ x: this.posX, y: this.posY })
      .accessibilityText(this.targetLabel)
      .onClick(() => {
        if (!this.isDragging && Date.now() - this.lastDragEndMs >= 180) {
          this.onRefresh();
        }
      })
      .gesture(
        PanGesture({ fingers: 1, direction: PanDirection.All, distance: 6 })
          .onActionStart(() => {
            this.snapAnimUntilMs = 0;
            this.dragStartX = this.posX;
            this.dragStartY = this.posY;
            this.isDragging = true;
          })
          .onActionUpdate((event: GestureEvent) => {
            const minX: number = Math.max(0, this.leftInsetVp);
            const maxX: number = Math.max(minX, this.containerWidthVp - this.rightInsetVp - this.buttonSizeVp);
            const minY: number = Math.max(0, this.topInsetVp);
            const maxY: number = Math.max(minY, this.containerHeightVp - this.bottomInsetVp - this.buttonSizeVp);
            this.posX = Math.max(minX, Math.min(maxX, this.dragStartX + event.offsetX));
            this.posY = Math.max(minY, Math.min(maxY, this.dragStartY + event.offsetY));
          })
          .onActionEnd(() => {
            const snapped: FloatingRefreshSnapResult = snapFloatingRefreshDrag(
              this.posX,
              this.posY,
              this.containerWidthVp,
              this.containerHeightVp,
              this.buttonSizeVp,
              this.leftInsetVp,
              this.rightInsetVp,
              this.topInsetVp,
              this.bottomInsetVp
            );
            const target: FloatingRefreshPositionVp = resolveFloatingRefreshPosition(
              this.containerWidthVp,
              this.containerHeightVp,
              this.buttonSizeVp,
              snapped.onRight,
              snapped.yRatio,
              this.leftInsetVp,
              this.rightInsetVp,
              this.topInsetVp,
              this.bottomInsetVp
            );
            this.isDragging = false;
            this.lastDragEndMs = Date.now();
            this.safeAnimateSnap(target.x, target.y);
            this.onPositionChange(snapped.onRight, snapped.yRatio);
          })
          .onActionCancel(() => {
            this.isDragging = false;
            this.lastDragEndMs = Date.now();
            const rest: FloatingRefreshPositionVp = this.restingPos();
            this.safeAnimateSnap(rest.x, rest.y);
          })
      )
    }
    .width('100%')
    .height('100%')
    .hitTestBehavior(HitTestMode.Transparent)
  }
}
