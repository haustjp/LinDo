// @contract
// Owned state:    none (stateless dedicated private message row mirroring Android PrivateMailbox.kt)
// Inputs/Events:  PrivateMessageRow
// Forbidden:      direct network or storage writes
// Log tag:        [harmony.ui.pm_row]
// Targeted test:  node scripts/test-harmony-typecheck.cjs

import { formatRelativeTime, TopicSummary, TopicUser } from '../core/model/LinuxDoModels';
import { DEFAULT_LIGHT_PALETTE, LinDoPalette } from '../core/theme/LinDoPalette';
import { LinDoIcon } from '../components/LinDoIcon';
import { SmartAvatar } from './components/SmartAvatarAndBadges';

/**
 * 1:1 复刻 Android `PrivateMailbox.kt` 中的 `PrivateMessageRow`：
 * - 展示对方联系人头像与姓名（群私信显示 `"$contactName 等 N 人"`），而非简单复用主帖 TopicRow；
 * - 未读红点 + 2 行标题 + `"N 条 · time"` + 右侧无框归档 / 移回收件箱图标按钮。
 */
@Component
export struct PrivateMessageRow {
  @Prop message: TopicSummary = new TopicSummary();
  @Prop ownerUsername: string = '';
  @Prop palette: LinDoPalette = DEFAULT_LIGHT_PALETTE;
  @Prop fontScale: number = 1.0;
  @Prop selected: boolean = false;
  @Prop archived: boolean = false;
  @Prop showMoveAction: boolean = true;
  @Prop isVisitedRead: boolean = false;

  onOpen: () => void = () => {};
  onMove: () => void = () => {};

  private otherRecipients(): TopicUser[] {
    const ownerLower: string = this.ownerUsername.trim().toLowerCase();
    const opLower: string = this.message.originalPoster.username.trim().toLowerCase();
    if (ownerLower.length > 0 && opLower === ownerLower && this.message.participantAvatars.length > 0) {
      const seen: Set<string> = new Set<string>();
      const out: TopicUser[] = [];
      for (let i = 0; i < this.message.participantAvatars.length; i++) {
        const u: TopicUser = this.message.participantAvatars[i];
        const uLower: string = u.username.trim().toLowerCase();
        if (uLower.length > 0 && uLower !== ownerLower && !seen.has(uLower)) {
          seen.add(uLower);
          out.push(u);
        }
      }
      return out;
    }
    return [];
  }

  private primaryContact(): TopicUser {
    const others: TopicUser[] = this.otherRecipients();
    if (others.length > 0) {
      return others[0];
    }
    return this.message.originalPoster;
  }

  private contactLabel(): string {
    const contact: TopicUser = this.primaryContact();
    const baseName: string = contact.name.trim().length > 0
      ? contact.name.trim()
      : (contact.username.trim().length > 0 ? '@' + contact.username.trim() : '站内私信');
    const others: TopicUser[] = this.otherRecipients();
    if (others.length > 1) {
      return baseName + ' 等 ' + others.length.toString() + ' 人';
    }
    return baseName;
  }

  private isUnread(): boolean {
    if (this.isVisitedRead) {
      return false;
    }
    return this.message.unseen || this.message.unreadPosts > 0;
  }

  private metaSuffix(): string {
    const parts: string[] = [];
    if (this.message.postsCount > 1) {
      parts.push(this.message.postsCount.toString() + ' 条');
    }
    if (this.message.lastPostedAtIso.trim().length > 0) {
      parts.push(formatRelativeTime(this.message.lastPostedAtIso));
    }
    return parts.join(' · ');
  }

  build() {
    Row({ space: 0 }) {
      Row({ space: 11 }) {
        SmartAvatar({
          avatarTemplate: this.primaryContact().avatarTemplate,
          animatedAvatar: this.primaryContact().animatedAvatar,
          motionEnabled: false,
          username: this.primaryContact().username,
          primaryGroupName: this.primaryContact().primaryGroupName,
          flairUrl: this.primaryContact().flairUrl,
          sizeVp: 38,
          palette: this.palette
        })

        Column({ space: 4 }) {
          Row({ space: 6 }) {
            if (this.isUnread()) {
              Row()
                .width(7)
                .height(7)
                .borderRadius(this.palette.isLightweight ? 0 : 3.5)
                .backgroundColor('#EF4444')
            }
            Text(this.message.title)
              .layoutWeight(1)
              .fontSize(15 * this.fontScale)
              .lineHeight(20 * this.fontScale)
              .fontWeight(this.isUnread() ? FontWeight.Bold : FontWeight.Medium)
              .fontColor(this.palette.inkPrimary)
              .maxLines(2)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .alignItems(VerticalAlign.Center)

          Row({ space: 8 }) {
            Text(this.contactLabel())
              .layoutWeight(1)
              .fontSize(12.5 * this.fontScale)
              .fontColor(this.palette.inkSecondary)
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })

            if (this.metaSuffix().length > 0) {
              Text(this.metaSuffix())
                .fontSize(12 * this.fontScale)
                .fontColor(this.palette.inkTertiary)
                .maxLines(1)
            }
          }
          .width('100%')
          .alignItems(VerticalAlign.Center)
        }
        .layoutWeight(1)
        .alignItems(HorizontalAlign.Start)
      }
      .layoutWeight(1)
      .padding({ left: 16, right: this.showMoveAction ? 4 : 16, top: 12, bottom: 12 })
      .alignItems(VerticalAlign.Center)
      .id('pm_open_' + this.message.id.toString())
      .onClick(() => {
        this.onOpen();
      })

      if (this.showMoveAction) {
        Stack({ alignContent: Alignment.Center }) {
          LinDoIcon({
            name: this.archived ? 'Inbox' : 'Archive',
            sizeVp: 19,
            color: this.palette.inkSecondary
          })
        }
        .width(44)
        .height(44)
        .margin({ right: 4 })
        .id('pm_row_move_' + this.message.id.toString())
        .accessibilityText(this.archived ? '移回收件箱' : '归档私信')
        .onClick(() => {
          this.onMove();
        })
      }
    }
    .width('100%')
    .alignItems(VerticalAlign.Center)
    .backgroundColor(this.selected ? this.palette.subtleSurface : Color.Transparent)
  }
}
