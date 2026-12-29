// @contract
// Owned state:    HarmonyMessageBusClient (thin ArkTS loop delegating all long-poll policy & isolation to Rust lindo-core)
// Inputs/Events:  syncAccount, setForeground, onVerifiedOrRecovered, resetForSession, stop, isLiveConnected
// Forbidden:      duplicating CF backoff/circuit-breaker/URL validation policy in ArkTS (strictly owned by crates/lindo-core)
// Log tag:        [harmony.message_bus]
// Targeted test:  node scripts/test-harmony-regressions.cjs

import { DiscourseCallResult, LindoDiscourseClient } from './LindoDiscourseClient';

const MB_CLIENT_ID_CHARS: string = '0123456789abcdefghijklmnopqrstuvwxyz';
const MB_MIN_GAP_MS: number = 1500;
const MB_INITIAL_DELAY_MS: number = 4500;
const MB_POLL_RPC_TIMEOUT_MS: number = 36000;
const MB_USER_PRESENCE_IDLE_MS: number = 60000;

function generateHarmonyMessageBusClientId(): string {
  let out: string = '';
  for (let i: number = 0; i < 32; i++) {
    const idx: number = Math.floor(Math.random() * MB_CLIENT_ID_CHARS.length);
    out += MB_CLIENT_ID_CHARS.charAt(idx);
  }
  return out;
}

export interface HarmonyPushedNotificationMeta {
  id: number;
  read: boolean;
  actor: string;
  title: string;
  isPm: boolean;
}

export interface HarmonyMessageBusCallbacks {
  onNotificationEvent: (pushedPmUnread: number, pushedNotif?: HarmonyPushedNotificationMeta | null) => void;
  onChatEvent: () => void;
  canPollNow: () => boolean;
}

export class HarmonyMessageBusClient {
  private static instance: HarmonyMessageBusClient | null = null;

  static shared(): HarmonyMessageBusClient {
    if (HarmonyMessageBusClient.instance === null) {
      HarmonyMessageBusClient.instance = new HarmonyMessageBusClient();
    }
    return HarmonyMessageBusClient.instance;
  }

  private readonly clientId: string = generateHarmonyMessageBusClientId();
  private userId: number = 0;
  private foreground: boolean = true;
  private lastUserActivityAtMs: number = Date.now();
  private running: boolean = false;
  private inFlight: boolean = false;
  private endpointUnsupported: boolean = false;
  private suspended: boolean = false;
  private liveConfirmed: boolean = false;
  private timerId: number = -1;
  private cancelCurrentPoll: (() => void) | null = null;
  private cursors: Map<string, number> = new Map<string, number>();
  private callbacks: HarmonyMessageBusCallbacks | null = null;

  get isLiveConnected(): boolean {
    return this.liveConfirmed && !this.endpointUnsupported && !this.suspended;
  }

  getCursorForChannel(channel: string): number {
    const cur: number | undefined = this.cursors.get(channel);
    return cur !== undefined ? cur : -1;
  }

  bindCallbacks(callbacks: HarmonyMessageBusCallbacks | null): void {
    this.callbacks = callbacks;
  }

  markUserActivity(nowMs: number = Date.now()): void {
    if (this.foreground) {
      this.lastUserActivityAtMs = nowMs;
    }
  }

  private isUserPresent(nowMs: number = Date.now()): boolean {
    return this.foreground && (nowMs - this.lastUserActivityAtMs) < MB_USER_PRESENCE_IDLE_MS;
  }

  syncAccount(userId: number, foreground: boolean): void {
    const cleanUid: number = userId > 0 ? Math.floor(userId) : 0;
    this.foreground = foreground;
    if (foreground) {
      this.lastUserActivityAtMs = Date.now();
    }
    if (cleanUid <= 0) {
      this.resetForSession();
      return;
    }
    if (this.userId !== cleanUid) {
      this.resetForSession();
      this.userId = cleanUid;
      this.cursors.set('/notification/' + cleanUid.toString(), -1);
      this.cursors.set('/chat/user-tracking-state/' + cleanUid.toString(), -1);
      this.cursors.set('/chat/bulk-user-tracking-state/' + cleanUid.toString(), -1);
      this.cursors.set('/chat/new-channel', -1);
    }
    if (this.foreground && !this.endpointUnsupported && !this.suspended) {
      this.ensureRunning(MB_INITIAL_DELAY_MS);
    } else if (!this.foreground) {
      this.pauseLoop();
    }
  }

  /**
   * Synchronizes per-channel Direct Chat MessageBus cursors (`/chat/{channelId}/new-messages`
   * and tracking channels) from `DirectChatSnapshot.cursors` so incoming DMs in existing
   * conversations trigger real-time `onChatEvent()` notifications 1:1 with Desktop & Android.
   */
  syncChatChannelCursors(channelCursors: Map<string, number>): void {
    if (this.userId <= 0) {
      return;
    }
    const staleKeys: string[] = [];
    this.cursors.forEach((_cur: number, ch: string) => {
      if (ch.startsWith('/chat/') && ch.endsWith('/new-messages') && !channelCursors.has(ch)) {
        staleKeys.push(ch);
      }
    });
    for (let i: number = 0; i < staleKeys.length; i++) {
      this.cursors.delete(staleKeys[i]);
    }
    channelCursors.forEach((incomingCur: number, ch: string) => {
      if (!ch.startsWith('/chat/')) {
        return;
      }
      const cleanCur: number = Number.isFinite(incomingCur) && incomingCur >= 0 ? Math.floor(incomingCur) : -1;
      const existing: number | undefined = this.cursors.get(ch);
      if (existing === undefined) {
        this.cursors.set(ch, cleanCur);
      } else if (existing < 0 && cleanCur >= 0) {
        this.cursors.set(ch, cleanCur);
      }
    });
    if (this.foreground && !this.endpointUnsupported && !this.suspended) {
      this.ensureRunning(MB_MIN_GAP_MS);
    }
  }

  setForeground(active: boolean): void {
    this.foreground = active;
    if (!active) {
      this.pauseLoop();
      return;
    }
    this.lastUserActivityAtMs = Date.now();
    if (this.userId > 0 && !this.endpointUnsupported && !this.suspended) {
      this.ensureRunning(1500);
    }
  }

  onVerifiedOrRecovered(): void {
    if (this.endpointUnsupported) {
      return;
    }
    this.suspended = false;
    if (this.userId > 0 && this.foreground) {
      this.ensureRunning(3000);
    }
  }

  resetForSession(): void {
    this.pauseLoop();
    this.userId = 0;
    this.endpointUnsupported = false;
    this.suspended = false;
    this.liveConfirmed = false;
    this.cursors.clear();
  }

  stop(): void {
    this.pauseLoop();
  }

  private pauseLoop(): void {
    this.running = false;
    if (this.timerId >= 0) {
      clearTimeout(this.timerId);
      this.timerId = -1;
    }
    if (this.cancelCurrentPoll !== null) {
      const fn: () => void = this.cancelCurrentPoll;
      this.cancelCurrentPoll = null;
      fn();
    }
  }

  private ensureRunning(delayMs: number): void {
    if (this.running || this.userId <= 0 || !this.foreground || this.endpointUnsupported || this.suspended) {
      return;
    }
    this.running = true;
    this.scheduleNext(delayMs);
  }

  private scheduleNext(delayMs: number): void {
    if (!this.running || !this.foreground || this.endpointUnsupported || this.suspended || this.userId <= 0) {
      return;
    }
    if (this.timerId >= 0) {
      clearTimeout(this.timerId);
      this.timerId = -1;
    }
    const clamped: number = Math.max(MB_MIN_GAP_MS, Math.min(180000, Math.round(delayMs)));
    this.timerId = setTimeout(() => {
      this.timerId = -1;
      this.pollOnce();
    }, clamped);
  }

  private pollOnce(): void {
    if (
      !this.running ||
      this.inFlight ||
      !this.foreground ||
      this.endpointUnsupported ||
      this.suspended ||
      this.userId <= 0
    ) {
      return;
    }
    if (this.callbacks !== null && !this.callbacks.canPollNow()) {
      this.scheduleNext(10000);
      return;
    }
    const channelsObj: Record<string, Object> = {};
    let channelCount: number = 0;
    this.cursors.forEach((cur: number, ch: string) => {
      channelsObj[ch] = cur;
      channelCount += 1;
    });
    if (channelCount === 0) {
      this.scheduleNext(10000);
      return;
    }

    const activeUid: number = this.userId;
    const params: Record<string, Object> = {};
    params['clientId'] = this.clientId;
    params['channels'] = channelsObj;
    params['foreground'] = this.isUserPresent();
    const rpcArgs: Record<string, Object> = {};
    rpcArgs['op'] = 'poll_message_bus';
    rpcArgs['params'] = params;

    this.inFlight = true;
    LindoDiscourseClient.invokeCoreAsync(
      'discourse_call',
      rpcArgs,
      MB_POLL_RPC_TIMEOUT_MS,
      true,
      false,
      (cancelFn: () => void) => {
        this.cancelCurrentPoll = cancelFn;
      }
    ).then((res: DiscourseCallResult) => {
      this.cancelCurrentPoll = null;
      this.inFlight = false;
      if (!this.running || this.userId !== activeUid) {
        return;
      }
      if (!res.ok || res.data === null || typeof res.data !== 'object') {
        this.liveConfirmed = false;
        this.scheduleNext(20000);
        return;
      }
      const dataRec: Record<string, Object> = res.data as Record<string, Object>;
      if (dataRec['unsupported'] === true) {
        this.liveConfirmed = false;
        this.endpointUnsupported = true;
        this.pauseLoop();
        return;
      }
      const disabledReason: string = typeof dataRec['disabledReason'] === 'string'
        ? (dataRec['disabledReason'] as string)
        : '';
      if (dataRec['suspended'] === true && disabledReason !== 'logged_out') {
        this.liveConfirmed = false;
        this.suspended = true;
        this.pauseLoop();
        return;
      }
      if (typeof dataRec['liveConfirmed'] === 'boolean') {
        this.liveConfirmed = dataRec['liveConfirmed'] as boolean;
      }
      const rawMessages: Object | undefined = dataRec['messages'];
      let notifyTriggered: boolean = false;
      let pushedPmUnread: number = -1;
      let pushedNotif: HarmonyPushedNotificationMeta | null = null;
      let chatTriggered: boolean = false;
      if (Array.isArray(rawMessages)) {
        const list: Object[] = rawMessages as Object[];
        for (let i: number = 0; i < list.length; i++) {
          const item: Object = list[i];
          if (item === null || typeof item !== 'object') {
            continue;
          }
          const msgRec: Record<string, Object> = item as Record<string, Object>;
          const ch: string = typeof msgRec['channel'] === 'string' ? (msgRec['channel'] as string) : '';
          if (ch.length === 0) {
            continue;
          }
          const midRaw: Object | undefined = msgRec['message_id'];
          const mid: number = typeof midRaw === 'number' ? Math.floor(midRaw) : -1;
          if (ch === '/__status') {
            const statusObj: Object | undefined = msgRec['data'];
            if (statusObj !== null && typeof statusObj === 'object') {
              const statusRec: Record<string, Object> = statusObj as Record<string, Object>;
              const keys: string[] = Object.keys(statusRec);
              for (let k: number = 0; k < keys.length; k++) {
                const keyName: string = keys[k];
                const val: Object | undefined = statusRec[keyName];
                if (typeof val === 'number' && val >= 0 && this.cursors.has(keyName)) {
                  this.cursors.set(keyName, Math.floor(val));
                }
              }
            }
            continue;
          }
          if (mid >= 0 && this.cursors.has(ch)) {
            this.cursors.set(ch, mid);
          }
          if (ch.startsWith('/notification/')) {
            if (msgRec['lindoSuppressedEcho'] !== true) {
              notifyTriggered = true;
              const payloadObj: Object | undefined = msgRec['data'];
              if (payloadObj !== null && typeof payloadObj === 'object') {
                const payloadRec: Record<string, Object> = payloadObj as Record<string, Object>;
                const pmRaw: Object | undefined = payloadRec['unread_private_messages'];
                if (typeof pmRaw === 'number' && Number.isFinite(pmRaw) && pmRaw >= 0) {
                  pushedPmUnread = Math.floor(pmRaw);
                }
                const lastObj: Object | undefined = payloadRec['last_notification'];
                if (lastObj !== null && typeof lastObj === 'object') {
                  const lastRec: Record<string, Object> = lastObj as Record<string, Object>;
                  const nestedObj: Object | undefined = lastRec['notification'];
                  const rowRec: Record<string, Object> =
                    nestedObj !== null && typeof nestedObj === 'object'
                      ? (nestedObj as Record<string, Object>)
                      : lastRec;
                  const nIdRaw: Object | undefined = rowRec['id'];
                  const nId: number = typeof nIdRaw === 'number' && Number.isFinite(nIdRaw) ? Math.floor(nIdRaw) : 0;
                  if (nId > 0) {
                    const isRead: boolean = rowRec['read'] === true;
                    const nTypeRaw: Object | undefined = rowRec['notification_type'];
                    const nType: number = typeof nTypeRaw === 'number' ? Math.floor(nTypeRaw) : 0;
                    const isPm: boolean =
                      rowRec['is_private_message'] === true ||
                      rowRec['topic_archetype'] === 'private_message' ||
                      nType === 6 ||
                      nType === 7;
                    const dObj: Object | undefined = rowRec['data'];
                    const dRec: Record<string, Object> | null =
                      dObj !== null && typeof dObj === 'object' ? (dObj as Record<string, Object>) : null;
                    let actor: string = '';
                    if (dRec !== null && typeof dRec['display_username'] === 'string') {
                      actor = (dRec['display_username'] as string).trim();
                    } else if (dRec !== null && typeof dRec['original_username'] === 'string') {
                      actor = (dRec['original_username'] as string).trim();
                    } else if (typeof rowRec['acting_user_name'] === 'string') {
                      actor = (rowRec['acting_user_name'] as string).trim();
                    }
                    let rawTitle: string = '';
                    if (dRec !== null && typeof dRec['topic_title'] === 'string') {
                      rawTitle = dRec['topic_title'] as string;
                    } else if (typeof rowRec['fancy_title'] === 'string') {
                      rawTitle = rowRec['fancy_title'] as string;
                    }
                    const cleanTitle: string = rawTitle
                      .replace(/<[^>]+>/g, '')
                      .replace(/&quot;|&#34;/g, '"')
                      .replace(/&apos;|&#39;|&#x27;/gi, '\'')
                      .replace(/&lt;/g, '<')
                      .replace(/&gt;/g, '>')
                      .replace(/&amp;/g, '&')
                      .trim();
                    if (pushedNotif === null || nId >= pushedNotif.id) {
                      pushedNotif = {
                        id: nId,
                        read: isRead,
                        actor: actor,
                        title: cleanTitle,
                        isPm: isPm
                      };
                    }
                  }
                }
              }
            }
          } else if (ch.startsWith('/chat/')) {
            chatTriggered = true;
          }
        }
      }
      if (this.callbacks !== null) {
        if (notifyTriggered) {
          this.callbacks.onNotificationEvent(pushedPmUnread, pushedNotif);
        }
        if (chatTriggered) {
          this.callbacks.onChatEvent();
        }
      }
      const nextRaw: Object | undefined = dataRec['nextDelayMs'];
      const nextDelay: number = typeof nextRaw === 'number' && nextRaw > 0 ? nextRaw : 3000;
      this.scheduleNext(nextDelay);
    }).catch(() => {
      this.cancelCurrentPoll = null;
      this.inFlight = false;
      this.liveConfirmed = false;
      if (this.running && this.userId === activeUid) {
        this.scheduleNext(20000);
      }
    });
  }
}
