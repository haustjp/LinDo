import { UIContext } from '@kit.ArkUI';
import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { LinDoIcon } from '../components/LinDoIcon';

export const FORCE_DIRECT_WARNING_TITLE: string = '切换内置直连提示（不推荐）';
export const FORCE_DIRECT_WARNING_MESSAGE: string =
  '不推荐使用内置直连模式。为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证。如必须切换使用，请配合直连和代理自行切换配合使用。';
export const FORCE_DIRECT_INLINE_NOTICE: string =
  '不推荐：为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证；如必须使用，请配合直连和代理自行切换配合使用。';

export function showForceDirectSwitchConfirm(
  uiContext: UIContext,
  currentMode: string,
  onConfirm: () => void
): void {
  const cancelLabel: string = currentMode === 'smart_auto' ? '保持代理优先' : '保持当前模式';
  let settled: boolean = false;
  try {
    uiContext.showAlertDialog({
      title: FORCE_DIRECT_WARNING_TITLE,
      message: FORCE_DIRECT_WARNING_MESSAGE,
      autoCancel: true,
      primaryButton: {
        value: cancelLabel,
        action: () => {
          settled = true;
        }
      },
      secondaryButton: {
        value: '仍要切换直连',
        action: () => {
          if (!settled) {
            settled = true;
            onConfirm();
          }
        }
      },
      cancel: () => {
        settled = true;
      }
    });
  } catch (_err) {
    onConfirm();
  }
}

@Component
export struct ForceDirectInlineNotice {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;

  build() {
    Row({ space: 7 }) {
      LinDoIcon({ name: 'AlertTriangle', sizeVp: 14, color: '#D97706' })
      Text(FORCE_DIRECT_INLINE_NOTICE)
        .fontSize(11.5)
        .lineHeight(16.5)
        .fontColor(this.palette.inkSecondary)
        .layoutWeight(1)
    }
    .width('100%')
    .padding({ left: 10, right: 10, top: 8, bottom: 8 })
    .borderRadius(this.palette.isLightweight ? 0 : 10)
    .backgroundColor(withHexAlpha('#F59E0B', this.palette.isDark ? '24' : '1A'))
    .border({ width: 0.5, color: withHexAlpha('#F59E0B', '61') })
    .alignItems(VerticalAlign.Top)
  }
}
