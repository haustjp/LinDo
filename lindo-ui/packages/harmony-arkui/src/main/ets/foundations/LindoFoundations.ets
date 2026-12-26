// Lindo UI HarmonyOS NEXT — L0 Foundations (LindoIcon, LindoBrandMark, LindoDivider)
import { LengthMetricsUnit } from '@kit.ArkUI';
import {
  LindoIconPathSpec,
  LindoIconVectorSpec
} from '../tokens/LindoIcons';
import {
  findLindoBrandTheme,
  LindoBrandThemeSpec,
  LindoMetrics
} from '../tokens/LindoTokens';
import { LindoBrandMarkStyle, LindoBrandVariant, LindoIconRegistry } from './LindoExtensibility';
import { lindoChromeFp, LindoThemeState } from './LindoTheme';

export { LindoBrandMarkStyle, LindoBrandVariant };

/**
 * LD-ICON: 24x24 linear round-cap vector icon renderer (157 built-in + custom registered icons).
 * Strictly uses `LengthMetricsUnit.PX` + `Path2D(..., PX)` scaled by `wPx / viewBoxW`
 * to eliminate HarmonyOS px/vp mismatch shrinking.
 */
@Component
export struct LindoIcon {
  @Consume('lindoTheme') @Watch('redraw') theme: LindoThemeState;
  @Prop @Watch('redraw') name: string = 'Home';
  @Prop sizeVp: number = 20;
  @Prop @Watch('redraw') color: string = '';

  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings, LengthMetricsUnit.PX);
  private canvasReady: boolean = false;
  private iconChangeListener: () => void = () => {
    this.redraw();
  };
  private static pathCache: Map<string, Path2D> = new Map<string, Path2D>();

  aboutToAppear(): void {
    LindoIconRegistry.subscribe(this.iconChangeListener);
  }

  aboutToDisappear(): void {
    LindoIconRegistry.unsubscribe(this.iconChangeListener);
  }

  private static getOrCreatePath(d: string): Path2D {
    const cached: Path2D | undefined = LindoIcon.pathCache.get(d);
    if (cached !== undefined) {
      return cached;
    }
    const created: Path2D = new Path2D(d, LengthMetricsUnit.PX);
    if (LindoIcon.pathCache.size < 640) {
      LindoIcon.pathCache.set(d, created);
    }
    return created;
  }

  private fallbackToPx(vp: number): number {
    try {
      return this.getUIContext().vp2px(vp);
    } catch (_err) {
      return vp * 3;
    }
  }

  private resolveTint(): string {
    if (this.color.length > 0) {
      return this.color;
    }
    return this.theme.palette.surface.inkPrimary;
  }

  private redraw(): void {
    if (!this.canvasReady) {
      return;
    }
    const size: number = this.sizeVp > 0 ? this.sizeVp : 20;
    const wPx: number = this.ctx.width > 0 ? this.ctx.width : this.fallbackToPx(size);
    const hPx: number = this.ctx.height > 0 ? this.ctx.height : this.fallbackToPx(size);
    this.ctx.clearRect(0, 0, wPx, hPx);

    const spec: LindoIconVectorSpec | undefined = LindoIconRegistry.resolve(this.name);
    if (spec === undefined || spec.viewBoxW <= 0 || spec.viewBoxH <= 0) {
      return;
    }
    const scaleX: number = wPx / spec.viewBoxW;
    const scaleY: number = hPx / spec.viewBoxH;
    const tint: string = this.resolveTint();

    for (let i: number = 0; i < spec.paths.length; i++) {
      const p: LindoIconPathSpec = spec.paths[i];
      const path2d: Path2D = LindoIcon.getOrCreatePath(p.d);
      this.ctx.save();
      this.ctx.scale(scaleX, scaleY);
      if (p.tx !== 0 || p.ty !== 0) {
        this.ctx.translate(p.tx, p.ty);
      }
      if (p.hasFill) {
        this.ctx.globalAlpha = p.fillOpacity;
        this.ctx.fillStyle = tint;
        this.ctx.fill(path2d, p.evenOdd ? 'evenodd' : 'nonzero');
      }
      if (p.hasStroke) {
        this.ctx.globalAlpha = 1.0;
        this.ctx.strokeStyle = tint;
        this.ctx.lineWidth = p.strokeWidth > 0 ? p.strokeWidth : 1.85;
        this.ctx.lineCap = 'round';
        this.ctx.lineJoin = 'round';
        this.ctx.stroke(path2d);
      }
      this.ctx.restore();
    }
  }

  build() {
    Canvas(this.ctx)
      .width(this.sizeVp)
      .height(this.sizeVp)
      .hitTestBehavior(HitTestMode.None)
      .onReady(() => {
        this.canvasReady = true;
        this.redraw();
      })
      .onAreaChange(() => {
        if (this.canvasReady) {
          this.redraw();
        }
      })
  }
}

interface BrandMarkColors {
  readonly bgTop: string;
  readonly bgBottom: string;
  readonly border: string;
  readonly glyph: string;
  readonly glow: string;
  readonly goldTop: string;
  readonly goldBottom: string;
  readonly flameCore: string;
  readonly dot: string;
}

function resolveBrandMarkColors(variant: LindoBrandVariant, isDark: boolean): BrandMarkColors {
  const resolved: LindoBrandVariant = variant === 'auto'
    ? (isDark ? 'amber_dawn' : 'ivory_glass')
    : variant;
  switch (resolved) {
    case 'ivory_glass':
      return {
        bgTop: '#FFFFFF',
        bgBottom: '#EBF0F7',
        border: '#1711141C',
        glyph: '#141821',
        glow: '#4DFFAA33',
        goldTop: '#FFB83B',
        goldBottom: '#D65A0A',
        flameCore: '#FFF5C4',
        dot: '#F28418'
      };
    case 'sunset_gold':
      return {
        bgTop: '#201830',
        bgBottom: '#090811',
        border: '#1CFFFFFF',
        glyph: '#FFFFFF',
        glow: '#7AFF8A5C',
        goldTop: '#FFD166',
        goldBottom: '#E04E78',
        flameCore: '#FFF6E8',
        dot: '#FF8456'
      };
    case 'champagne_gold':
    case 'obsidian_gold':
      return {
        bgTop: '#191C22',
        bgBottom: '#08090C',
        border: '#1CFFFFFF',
        glyph: '#FFFFFF',
        glow: '#7AF2C453',
        goldTop: '#FFF0B8',
        goldBottom: '#D69724',
        flameCore: '#FFFFFF',
        dot: '#F2C453'
      };
    case 'midnight_cobalt':
      return {
        bgTop: '#172136',
        bgBottom: '#0C1220',
        border: '#3360A5FA',
        glyph: '#EFF6FF',
        glow: '#4D60A5FA',
        goldTop: '#93C5FD',
        goldBottom: '#3B82F6',
        flameCore: '#EFF6FF',
        dot: '#60A5FA'
      };
    case 'amber_dawn':
    default:
      return {
        bgTop: '#1A1F2B',
        bgBottom: '#07090D',
        border: '#1CFFFFFF',
        glyph: '#FFFFFF',
        glow: '#7AFFB340',
        goldTop: '#FFE282',
        goldBottom: '#EB7216',
        flameCore: '#FFFDF2',
        dot: '#FFB038'
      };
  }
}

/**
 * LD-BRAND: Brand v5 "书页托光" (default `markStyle='emblem'`) & preserved Brand v4 "Lin" (`markStyle='lin'`) vector emblem + optional wordmark.
 * Defaults to Amber Dawn in Dark Mode and Ivory Glass in Light Mode.
 */
@Component
export struct LindoBrandMark {
  @Consume('lindoTheme') @Watch('redraw') theme: LindoThemeState;
  @Prop @Watch('redraw') variant: LindoBrandVariant = 'auto';
  @Prop @Watch('redraw') markStyle: LindoBrandMarkStyle = 'emblem';
  @Prop sizeVp: number = 28;
  @Prop showWordmark: boolean = false;

  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings, LengthMetricsUnit.PX);
  private canvasReady: boolean = false;

  private fallbackToPx(vp: number): number {
    try {
      return this.getUIContext().vp2px(vp);
    } catch (_err) {
      return vp * 3;
    }
  }

  private fillRoundRect(x: number, y: number, w: number, h: number, r: number): void {
    const cr: number = Math.min(r, w / 2, h / 2);
    this.ctx.beginPath();
    this.ctx.moveTo(x + cr, y);
    this.ctx.lineTo(x + w - cr, y);
    this.ctx.quadraticCurveTo(x + w, y, x + w, y + cr);
    this.ctx.lineTo(x + w, y + h - cr);
    this.ctx.quadraticCurveTo(x + w, y + h, x + w - cr, y + h);
    this.ctx.lineTo(x + cr, y + h);
    this.ctx.quadraticCurveTo(x, y + h, x, y + h - cr);
    this.ctx.lineTo(x, y + cr);
    this.ctx.quadraticCurveTo(x, y, x + cr, y);
    this.ctx.closePath();
    this.ctx.fill();
  }

  private redraw(): void {
    if (!this.canvasReady) {
      return;
    }
    const size: number = this.sizeVp > 0 ? this.sizeVp : 28;
    const wPx: number = this.ctx.width > 0 ? this.ctx.width : this.fallbackToPx(size);
    const hPx: number = this.ctx.height > 0 ? this.ctx.height : this.fallbackToPx(size);
    this.ctx.clearRect(0, 0, wPx, hPx);

    const colors: BrandMarkColors = resolveBrandMarkColors(this.variant, this.theme.palette.isDark);
    const s: number = wPx / 100;

    this.ctx.save();
    // Rounded squircle tile background
    const r: number = 22.5 * s;
    this.ctx.beginPath();
    this.ctx.moveTo(r, 0);
    this.ctx.lineTo(wPx - r, 0);
    this.ctx.quadraticCurveTo(wPx, 0, wPx, r);
    this.ctx.lineTo(wPx, hPx - r);
    this.ctx.quadraticCurveTo(wPx, hPx, wPx - r, hPx);
    this.ctx.lineTo(r, hPx);
    this.ctx.quadraticCurveTo(0, hPx, 0, hPx - r);
    this.ctx.lineTo(0, r);
    this.ctx.quadraticCurveTo(0, 0, r, 0);
    this.ctx.closePath();

    const grad: CanvasGradient = this.ctx.createLinearGradient(0, 0, wPx, hPx);
    grad.addColorStop(0, colors.bgTop);
    grad.addColorStop(1, colors.bgBottom);
    this.ctx.fillStyle = grad;
    this.ctx.fill();

    const glowCenterX: number = this.markStyle === 'lin' ? 47 * s : 35 * s;
    const glowCenterY: number = this.markStyle === 'lin' ? 28 * s : 30 * s;
    const glowRadius: number = this.markStyle === 'lin' ? 36 * s : 64 * s;
    const glowGrad: CanvasGradient = this.ctx.createRadialGradient(
      glowCenterX,
      glowCenterY,
      2 * s,
      glowCenterX,
      glowCenterY,
      glowRadius
    );
    glowGrad.addColorStop(0, colors.glow);
    glowGrad.addColorStop(1, 'rgba(0, 0, 0, 0)');
    this.ctx.fillStyle = glowGrad;
    this.ctx.fill();

    this.ctx.strokeStyle = colors.border;
    this.ctx.lineWidth = Math.max(1, 1.8 * s);
    this.ctx.stroke();

    const goldGrad: CanvasGradient = this.ctx.createLinearGradient(25 * s, 16 * s, 85 * s, 82 * s);
    goldGrad.addColorStop(0, colors.goldTop);
    goldGrad.addColorStop(0.5, colors.dot);
    goldGrad.addColorStop(1, colors.goldBottom);

    if (this.markStyle === 'lin') {
      // Preserved Brand v4 "Lin" geometry
      this.ctx.strokeStyle = colors.glyph;
      this.ctx.lineCap = 'round';
      this.ctx.lineJoin = 'round';
      this.ctx.lineWidth = 7.2 * s;

      this.ctx.beginPath();
      this.ctx.moveTo(22 * s, 28 * s);
      this.ctx.lineTo(22 * s, 72 * s);
      this.ctx.lineTo(39 * s, 72 * s);
      this.ctx.stroke();

      this.ctx.beginPath();
      this.ctx.moveTo(47 * s, 44 * s);
      this.ctx.lineTo(47 * s, 72 * s);
      this.ctx.stroke();

      this.ctx.beginPath();
      this.ctx.moveTo(58 * s, 72 * s);
      this.ctx.lineTo(58 * s, 50 * s);
      this.ctx.quadraticCurveTo(58 * s, 42 * s, 68 * s, 42 * s);
      this.ctx.quadraticCurveTo(78 * s, 42 * s, 78 * s, 52 * s);
      this.ctx.lineTo(78 * s, 72 * s);
      this.ctx.stroke();

      this.ctx.fillStyle = colors.dot;
      this.ctx.beginPath();
      this.ctx.arc(47 * s, 29 * s, 5.2 * s, 0, Math.PI * 2);
      this.ctx.fill();
    } else {
      // Brand v5 "书页托光": Candle (i) + Coffee Cup (n) + Open Book (L)
      this.ctx.fillStyle = colors.glyph;
      this.fillRoundRect(30.7 * s, 40.5 * s, 8.6 * s, 21.0 * s, 3.4 * s);
      this.ctx.fillStyle = goldGrad;
      this.fillRoundRect(30.7 * s, 40.5 * s, 8.6 * s, 5.2 * s, 2.6 * s);

      this.ctx.fillStyle = goldGrad;
      this.ctx.beginPath();
      this.ctx.moveTo(35.0 * s, 16.5 * s);
      this.ctx.bezierCurveTo(35.0 * s, 16.5 * s, 41.8 * s, 25.4 * s, 41.8 * s, 30.8 * s);
      this.ctx.bezierCurveTo(41.8 * s, 34.6 * s, 38.8 * s, 37.6 * s, 35.0 * s, 37.6 * s);
      this.ctx.bezierCurveTo(31.2 * s, 37.6 * s, 28.2 * s, 34.6 * s, 28.2 * s, 30.8 * s);
      this.ctx.bezierCurveTo(28.2 * s, 25.4 * s, 35.0 * s, 16.5 * s, 35.0 * s, 16.5 * s);
      this.ctx.closePath();
      this.ctx.fill();

      this.ctx.fillStyle = colors.flameCore;
      this.ctx.beginPath();
      this.ctx.moveTo(35.0 * s, 25.0 * s);
      this.ctx.bezierCurveTo(35.0 * s, 25.0 * s, 37.9 * s, 29.1 * s, 37.9 * s, 31.5 * s);
      this.ctx.bezierCurveTo(37.9 * s, 33.1 * s, 36.6 * s, 34.4 * s, 35.0 * s, 34.4 * s);
      this.ctx.bezierCurveTo(33.4 * s, 34.4 * s, 32.1 * s, 33.1 * s, 32.1 * s, 31.5 * s);
      this.ctx.bezierCurveTo(32.1 * s, 29.1 * s, 35.0 * s, 25.0 * s, 35.0 * s, 25.0 * s);
      this.ctx.closePath();
      this.ctx.fill();

      this.ctx.fillStyle = colors.glyph;
      this.ctx.beginPath();
      this.ctx.moveTo(51.3 * s, 42.4 * s);
      this.ctx.lineTo(67.3 * s, 42.4 * s);
      this.ctx.bezierCurveTo(68.6 * s, 42.4 * s, 69.6 * s, 43.4 * s, 69.6 * s, 44.7 * s);
      this.ctx.lineTo(69.6 * s, 53.0 * s);
      this.ctx.bezierCurveTo(69.6 * s, 57.8 * s, 65.7 * s, 61.5 * s, 60.9 * s, 61.5 * s);
      this.ctx.lineTo(57.7 * s, 61.5 * s);
      this.ctx.bezierCurveTo(52.9 * s, 61.5 * s, 49.0 * s, 57.8 * s, 49.0 * s, 53.0 * s);
      this.ctx.lineTo(49.0 * s, 44.7 * s);
      this.ctx.bezierCurveTo(49.0 * s, 43.4 * s, 50.0 * s, 42.4 * s, 51.3 * s, 42.4 * s);
      this.ctx.closePath();
      this.ctx.fill();

      this.ctx.strokeStyle = colors.glyph;
      this.ctx.lineCap = 'round';
      this.ctx.lineWidth = 3.9 * s;
      this.ctx.beginPath();
      this.ctx.moveTo(69.3 * s, 45.8 * s);
      this.ctx.lineTo(72.0 * s, 45.8 * s);
      this.ctx.bezierCurveTo(74.7 * s, 45.8 * s, 76.8 * s, 47.8 * s, 76.8 * s, 50.4 * s);
      this.ctx.bezierCurveTo(76.8 * s, 53.0 * s, 74.7 * s, 55.0 * s, 72.0 * s, 55.0 * s);
      this.ctx.lineTo(69.0 * s, 55.0 * s);
      this.ctx.stroke();

      this.ctx.fillStyle = goldGrad;
      this.fillRoundRect(53.0 * s, 45.9 * s, 12.6 * s, 3.1 * s, 1.55 * s);

      this.ctx.strokeStyle = goldGrad;
      this.ctx.lineCap = 'round';
      this.ctx.lineWidth = 2.6 * s;
      this.ctx.globalAlpha = 0.90;
      this.ctx.beginPath();
      this.ctx.moveTo(56.2 * s, 37.4 * s);
      this.ctx.bezierCurveTo(56.2 * s, 34.5 * s, 60.0 * s, 34.0 * s, 60.0 * s, 30.8 * s);
      this.ctx.stroke();

      this.ctx.lineWidth = 2.1 * s;
      this.ctx.globalAlpha = 0.52;
      this.ctx.beginPath();
      this.ctx.moveTo(63.2 * s, 38.0 * s);
      this.ctx.bezierCurveTo(63.2 * s, 35.8 * s, 65.8 * s, 35.4 * s, 65.8 * s, 33.0 * s);
      this.ctx.stroke();
      this.ctx.globalAlpha = 1.0;

      this.ctx.fillStyle = colors.glyph;
      this.ctx.beginPath();
      this.ctx.moveTo(16.2 * s, 68.4 * s);
      this.ctx.bezierCurveTo(25.4 * s, 64.6 * s, 38.6 * s, 65.0 * s, 48.5 * s, 70.6 * s);
      this.ctx.lineTo(48.5 * s, 80.0 * s);
      this.ctx.bezierCurveTo(38.6 * s, 74.8 * s, 25.6 * s, 74.4 * s, 17.6 * s, 77.4 * s);
      this.ctx.bezierCurveTo(16.5 * s, 77.8 * s, 15.3 * s, 77.0 * s, 15.3 * s, 75.8 * s);
      this.ctx.lineTo(15.3 * s, 69.8 * s);
      this.ctx.bezierCurveTo(15.3 * s, 69.2 * s, 15.6 * s, 68.6 * s, 16.2 * s, 68.4 * s);
      this.ctx.closePath();
      this.ctx.fill();

      this.ctx.fillStyle = goldGrad;
      this.ctx.beginPath();
      this.ctx.moveTo(83.8 * s, 68.4 * s);
      this.ctx.bezierCurveTo(74.6 * s, 64.6 * s, 61.4 * s, 65.0 * s, 51.5 * s, 70.6 * s);
      this.ctx.lineTo(51.5 * s, 80.0 * s);
      this.ctx.bezierCurveTo(61.4 * s, 74.8 * s, 74.4 * s, 74.4 * s, 82.4 * s, 77.4 * s);
      this.ctx.bezierCurveTo(83.5 * s, 77.8 * s, 84.7 * s, 77.0 * s, 84.7 * s, 75.8 * s);
      this.ctx.lineTo(84.7 * s, 69.8 * s);
      this.ctx.bezierCurveTo(84.7 * s, 69.2 * s, 84.4 * s, 68.6 * s, 83.8 * s, 68.4 * s);
      this.ctx.closePath();
      this.ctx.fill();
    }

    this.ctx.restore();
  }

  private getLogoDoColor(): string {
    if (this.theme.palette.logoDo.length > 0) {
      return this.theme.palette.logoDo;
    }
    const spec: LindoBrandThemeSpec = findLindoBrandTheme(this.theme.palette.brandTheme);
    return spec.logoDo;
  }

  build() {
    Row({ space: 8 }) {
      Canvas(this.ctx)
        .width(this.sizeVp)
        .height(this.sizeVp)
        .hitTestBehavior(HitTestMode.None)
        .onReady(() => {
          this.canvasReady = true;
          this.redraw();
        })
        .onAreaChange(() => {
          if (this.canvasReady) {
            this.redraw();
          }
        })

      if (this.showWordmark) {
        Row({ space: 0 }) {
          Text('Lin')
            .fontSize(lindoChromeFp(Math.max(15, this.sizeVp * 0.62), this.theme))
            .fontWeight(FontWeight.Bold)
            .fontColor(this.theme.palette.surface.inkPrimary)
            .maxLines(1)
          Text('do')
            .fontSize(lindoChromeFp(Math.max(15, this.sizeVp * 0.62), this.theme))
            .fontWeight(FontWeight.Bold)
            .fontColor(this.getLogoDoColor())
            .maxLines(1)
        }
      }
    }
    .alignItems(VerticalAlign.Center)
  }
}

export type LindoDividerOrientation = 'horizontal' | 'vertical';

/**
 * LD-DIVIDER: 0.5vp hairline separator replacing heavy borders and nested cards.
 */
@Component
export struct LindoDivider {
  @Consume('lindoTheme') theme: LindoThemeState;
  @Prop orientation: LindoDividerOrientation = 'horizontal';
  @Prop soft: boolean = false;
  @Prop insetStartVp: number = 0;
  @Prop insetEndVp: number = 0;
  @Prop lengthVp: number = 0;

  build() {
    if (this.orientation === 'vertical') {
      Column()
        .width(LindoMetrics.HAIRLINE)
        .height(this.lengthVp > 0 ? this.lengthVp : '100%')
        .margin({ top: this.insetStartVp, bottom: this.insetEndVp })
        .backgroundColor(this.soft ? this.theme.palette.surface.hairlineSoft : this.theme.palette.surface.hairline)
    } else {
      Row() {
        Row()
          .width('100%')
          .height(LindoMetrics.HAIRLINE)
          .backgroundColor(this.soft ? this.theme.palette.surface.hairlineSoft : this.theme.palette.surface.hairline)
      }
      .width('100%')
      .padding({ left: this.insetStartVp, right: this.insetEndVp })
    }
  }
}
