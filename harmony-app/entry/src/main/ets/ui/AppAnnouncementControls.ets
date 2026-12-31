import { DEFAULT_LIGHT_PALETTE, LinDoPalette, withHexAlpha } from '../core/theme/LinDoPalette';
import { AppAnnouncementInfo } from '../core/update/AppUpdateManager';
import { LinDoIcon } from '../components/LinDoIcon';

@Component
export struct AppAnnouncementBannerCard {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop info: AppAnnouncementInfo = new AppAnnouncementInfo();
  onOpenTopic: (topicId: number) => void = () => {};
  onDismiss: (id: string) => void = () => {};

  build() {
    Row({ space: 6 }) {
      Column({ space: 3 }) {
        Text(this.info.title)
          .fontSize(13)
          .fontWeight(FontWeight.Medium)
          .lineHeight(18)
          .fontColor(this.palette.inkPrimary)

        Text(this.info.body)
          .fontSize(12)
          .lineHeight(17)
          .fontColor(this.palette.inkSecondary)

        if (this.info.topicId > 0) {
          Row({ space: 3 }) {
            Text(this.info.actionText.length > 0 ? this.info.actionText : '查看详情')
              .fontSize(12)
              .fontWeight(FontWeight.Medium)
              .fontColor(this.info.level === 'warning' ? '#D97706' : this.palette.accent)
            LinDoIcon({
              name: 'ChevronRight',
              sizeVp: 13,
              color: this.info.level === 'warning' ? '#D97706' : this.palette.accent
            })
          }
          .padding({ top: 3, bottom: 3 })
          .onClick(() => {
            this.onOpenTopic(this.info.topicId);
          })
        }
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)

      Stack({ alignContent: Alignment.Top }) {
        LinDoIcon({
          name: 'Close',
          sizeVp: 16,
          color: this.palette.inkTertiary
        })
      }
      .width(44)
      .height(44)
      .padding({ top: 1 })
      .onClick(() => {
        this.onDismiss(this.info.id);
      })
    }
    .width('100%')
    .padding({ left: 13, right: 2, top: 9, bottom: 9 })
    .borderRadius(this.palette.isLightweight ? 0 : 12)
    .backgroundColor(
      this.info.level === 'warning'
        ? withHexAlpha('#F59E0B', this.palette.isDark ? '22' : '16')
        : this.palette.subtleSurface
    )
    .border({
      width: 0.5,
      color: this.info.level === 'warning' ? withHexAlpha('#F59E0B', '58') : this.palette.hairline
    })
    .alignItems(VerticalAlign.Top)
  }
}

@Component
export struct AppAnnouncementModalDialog {
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop info: AppAnnouncementInfo = new AppAnnouncementInfo();
  onOpenTopic: (topicId: number) => void = () => {};
  onDismiss: (id: string) => void = () => {};

  build() {
    Stack({ alignContent: Alignment.Center }) {
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor('#73000000')
        .onClick(() => {
          this.onDismiss(this.info.id);
        })

      Column({ space: 14 }) {
        Row({ space: 8 }) {
          Text(this.info.title)
            .fontSize(16)
            .lineHeight(22)
            .fontWeight(FontWeight.Bold)
            .fontColor(this.palette.inkPrimary)
            .layoutWeight(1)
            .maxLines(2)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Stack({ alignContent: Alignment.Top }) {
            LinDoIcon({
              name: 'Close',
              sizeVp: 17,
              color: this.palette.inkTertiary
            })
          }
          .width(44)
          .height(44)
          .padding({ top: 3 })
          .onClick(() => {
            this.onDismiss(this.info.id);
          })
        }
        .width('100%')
        .alignItems(VerticalAlign.Top)

        Scroll() {
          Text(this.info.body)
            .fontSize(13.5)
            .lineHeight(20)
            .fontColor(this.palette.inkSecondary)
            .width('100%')
        }
        .constraintSize({ maxHeight: 280 })
        .width('100%')

        Row({ space: 10 }) {
          Blank()
          if (this.info.topicId > 0) {
            Button(this.info.actionText.length > 0 ? this.info.actionText : '查看详情')
              .type(ButtonType.Normal)
              .height(38)
              .borderRadius(10)
              .fontSize(13)
              .fontWeight(FontWeight.Medium)
              .fontColor(this.palette.inkPrimary)
              .backgroundColor(this.palette.subtleSurface)
              .border({ width: 0.5, color: this.palette.hairline })
              .padding({ left: 14, right: 14 })
              .onClick(() => {
                this.onDismiss(this.info.id);
                this.onOpenTopic(this.info.topicId);
              })
          }
          Button('知道了')
            .type(ButtonType.Normal)
            .height(38)
            .borderRadius(10)
            .fontSize(13)
            .fontWeight(FontWeight.Medium)
            .fontColor(this.palette.publishBtnContent)
            .backgroundColor(this.palette.publishBtnBg)
            .padding({ left: 16, right: 16 })
            .onClick(() => {
              this.onDismiss(this.info.id);
            })
        }
        .width('100%')
      }
      .width('88%')
      .constraintSize({ maxWidth: 420 })
      .padding({ left: 20, right: 14, top: 14, bottom: 18 })
      .borderRadius(this.palette.isLightweight ? 0 : 18)
      .backgroundColor(this.palette.cardSurface)
      .border({ width: 0.5, color: this.palette.hairline })
      .onClick(() => {
        // Consume taps on the card body so they never click through onto the dismiss backdrop.
      })
    }
    .width('100%')
    .height('100%')
  }
}
