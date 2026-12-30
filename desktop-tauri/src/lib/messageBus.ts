/**
 * Disciplined Discourse MessageBus live-sync client for real-time notifications,
 * active topic new-reply alerts, and chat updates.
 *
 * Design guarantees (single-track policy owned by `crates/lindo-core` `BridgeEngine::poll_message_bus_isolated`):
 * - Dynamic discovery of `long_polling_base_url` + `X-Shared-Session-Key` from live Discourse HTML (zero blind probing).
 * - Dedicated single-flight long-poll lane in Rust Core: never blocks `nav_lock` or starves foreground/background lanes.
 * - Strictly isolated from `cf_authority`, `api_pacer`, `verify_coord`, and `stickyIp`: never triggers verify modals or 429 storms.
 * - Instant circuit-breaker on non-challenge 404/405/410 and 3-hit CF suspension, seamlessly falling back to adaptive polling.
 * - Supports calm hidden-window long-polling on Desktop so OS notifications still fire when minimized/covered.
 */
import { recordDiagBreadcrumb } from "./diagnostics";
import { DiscourseClientError, LindoDiscourseClient } from "./LindoDiscourseClient";

export interface MessageBusEvent {
  channel: string;
  messageId: number;
  data: any;
}

type ChannelHandler = (data: any, messageId: number) => void;

const MESSAGE_BUS_ID_CHARS = "0123456789abcdefghijklmnopqrstuvwxyz";
const MIN_LONG_POLL_GAP_MS = 1_500;
// Align with official Discourse `message-bus-client.js` (`backgroundCallbackInterval = 60000`):
// while the window is hidden, disable long-polling (`?dlp=t`) and poll calmly every 60s.
const HIDDEN_SHORT_POLL_INTERVAL_MS = 60_000;
// Align with official Discourse `user-presence.js`: only mark `Discourse-Present: true`
// while the window is visible AND the user actively interacted within the last 60s.
const USER_PRESENCE_IDLE_MS = 60_000;

export function generateMessageBusClientId(): string {
  const bytes = new Uint8Array(32);
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < 32; i += 1) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  let out = "";
  for (let i = 0; i < 32; i += 1) {
    out += MESSAGE_BUS_ID_CHARS[bytes[i] % MESSAGE_BUS_ID_CHARS.length];
  }
  return out;
}

export class DiscourseMessageBusClient {
  private clientId: string;
  private readonly handlers = new Map<string, Set<ChannelHandler>>();
  private readonly cursors = new Map<string, number>();
  private running = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private inFlight = false;
  private sessionGen = 0;
  private consecutiveFailures = 0;
  private endpointUnsupported: boolean;
  private suspended = false;
  private liveConfirmed = false;
  private transientFailures = 0;
  private visibilityListenerBound = false;
  private lastUserActivityAtMs = Date.now();

  get topicFallbackNeeded(): boolean {
    return (
      !this.liveConfirmed ||
      this.endpointUnsupported ||
      this.suspended ||
      this.transientFailures >= 2
    );
  }

  get isLiveConnected(): boolean {
    return this.liveConfirmed && !this.endpointUnsupported && !this.suspended;
  }

  constructor(options?: { initialEndpointUnsupported?: boolean }) {
    this.clientId = generateMessageBusClientId();
    this.endpointUnsupported = Boolean(options?.initialEndpointUnsupported);
  }

  private isUserPresent(nowMs = Date.now()): boolean {
    if (typeof document !== "undefined" && document.hidden) return false;
    return nowMs - this.lastUserActivityAtMs < USER_PRESENCE_IDLE_MS;
  }

  private bindVisibility(): void {
    if (this.visibilityListenerBound || typeof document === "undefined") return;
    this.visibilityListenerBound = true;
    const markActive = () => {
      this.lastUserActivityAtMs = Date.now();
    };
    if (typeof window !== "undefined") {
      window.addEventListener("pointerdown", markActive, { passive: true });
      window.addEventListener("keydown", markActive, { passive: true });
      window.addEventListener("wheel", markActive, { passive: true });
      window.addEventListener("touchstart", markActive, { passive: true });
      window.addEventListener("focus", markActive, { passive: true });
    }
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) {
        markActive();
      }
      if (
        !document.hidden &&
        !this.endpointUnsupported &&
        !this.suspended &&
        this.running &&
        !this.inFlight &&
        this.consecutiveFailures === 0
      ) {
        this.scheduleNext(1_500);
      }
    });
  }

  /**
   * Re-arms a previously CF/transport-suspended MessageBus client after verification passes
   * or network route recovers (never overrides a confirmed 404 `endpointUnsupported` state).
   */
  public onVerifiedOrRecovered(): void {
    if (this.endpointUnsupported) return;
    this.suspended = false;
    this.consecutiveFailures = 0;
    this.transientFailures = 0;
    if (this.handlers.size > 0) {
      if (!this.running) {
        this.ensureRunning(3_000);
      } else if (!this.inFlight) {
        this.scheduleNext(3_000);
      }
    }
  }

  /**
   * Resets per-session MessageBus state on login/account switch so the new session can re-discover cleanly
   * with a fresh clientId and generation guard (stale in-flight polls from the previous account are ignored).
   */
  public resetForSession(): void {
    this.stop();
    this.sessionGen += 1;
    this.inFlight = false;
    this.clientId = generateMessageBusClientId();
    this.endpointUnsupported = false;
    this.suspended = false;
    this.liveConfirmed = false;
    this.consecutiveFailures = 0;
    this.transientFailures = 0;
    this.cursors.forEach((_, ch) => this.cursors.set(ch, -1));
    if (this.handlers.size > 0) {
      this.ensureRunning(3_500);
    }
  }

  public getChannelCursor(channel: string): number | undefined {
    return this.cursors.get(channel);
  }

  public subscribe(channel: string, handler: ChannelHandler, initialCursor = -1): () => void {
    let set = this.handlers.get(channel);
    if (!set) {
      set = new Set();
      this.handlers.set(channel, set);
      this.cursors.set(channel, initialCursor);
    }
    set.add(handler);
    if (!this.endpointUnsupported && !this.suspended) {
      this.ensureRunning();
    }
    return () => {
      const cur = this.handlers.get(channel);
      if (!cur) return;
      cur.delete(handler);
      if (cur.size === 0) {
        this.handlers.delete(channel);
        this.cursors.delete(channel);
      }
      if (this.handlers.size === 0) {
        this.stop();
      }
    };
  }

  private ensureRunning(initialDelayMs = 4_500): void {
    this.bindVisibility();
    if (this.endpointUnsupported || this.suspended || this.running) return;
    this.running = true;
    this.consecutiveFailures = 0;
    this.scheduleNext(initialDelayMs);
  }

  public stop(): void {
    this.running = false;
    this.sessionGen += 1;
    if (this.timer) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }

  private scheduleNext(delayMs: number): void {
    if (!this.running || this.endpointUnsupported || this.suspended) return;
    if (this.timer) clearTimeout(this.timer);
    const clamped = Math.max(MIN_LONG_POLL_GAP_MS, Math.round(delayMs));
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.pollOnce();
    }, clamped);
  }

  private async pollOnce(): Promise<void> {
    if (!this.running || this.inFlight || this.handlers.size === 0 || this.endpointUnsupported || this.suspended) {
      return;
    }
    const isHidden = typeof document !== "undefined" && document.hidden;

    const gen = this.sessionGen;
    this.inFlight = true;
    try {
      const form: Record<string, string> = {};
      for (const [ch, cursor] of this.cursors.entries()) {
        form[ch] = String(cursor);
      }
      const res = await LindoDiscourseClient.pollMessageBus({
        clientId: this.clientId,
        channels: form,
        foreground: this.isUserPresent(),
        disableLongPolling: isHidden,
      });

      // Discard stale responses after stop()/resetForSession() so previous accounts never pollute new state.
      if (gen !== this.sessionGen) {
        return;
      }

      if (res?.unsupported) {
        this.liveConfirmed = false;
        this.endpointUnsupported = true;
        this.stop();
        return;
      }
      if (res?.suspended && res?.disabledReason !== "logged_out") {
        this.liveConfirmed = false;
        this.suspended = true;
        this.stop();
        return;
      }

      if (typeof res?.liveConfirmed === "boolean") {
        this.liveConfirmed = res.liveConfirmed;
      }

      const parsed = res?.messages;
      if (Array.isArray(parsed)) {
        if (!res?.deferred) {
          this.consecutiveFailures = 0;
          this.transientFailures = 0;
          if (typeof res?.liveConfirmed !== "boolean") {
            this.liveConfirmed = true;
          }
        }
        for (const msg of parsed as any[]) {
          const ch = String(msg?.channel || "");
          const mid = Number(msg?.message_id ?? -1);
          if (!ch) continue;
          if (ch === "/__status" && msg?.data && typeof msg.data === "object") {
            for (const [statusCh, statusId] of Object.entries(msg.data)) {
              const n = Number(statusId);
              if (this.cursors.has(statusCh) && Number.isSafeInteger(n) && n >= 0) {
                this.cursors.set(statusCh, n);
              }
            }
            continue;
          }
          if (Number.isSafeInteger(mid) && mid >= 0 && this.cursors.has(ch)) {
            this.cursors.set(ch, mid);
          }
          if (ch.startsWith("/notification/") && msg?.lindoSuppressedEcho === true) {
            recordDiagBreadcrumb("MessageBus", `suppressed echo#${mid}`);
            continue;
          }
          const subs = this.handlers.get(ch);
          if (subs) {
            for (const fn of subs) {
              try {
                fn(msg.data, mid);
              } catch {
                // isolate subscriber exceptions
              }
            }
          }
        }
        const coreNext = typeof res?.nextDelayMs === "number" && res.nextDelayMs > 0
          ? res.nextDelayMs
          : (res?.deferred ? 12_000 : 2_000);
        const hiddenNow = typeof document !== "undefined" && document.hidden;
        const nextDelay = isHidden || hiddenNow
          ? Math.max(coreNext, HIDDEN_SHORT_POLL_INTERVAL_MS)
          : coreNext;
        this.scheduleNext(nextDelay);
        return;
      }

      this.liveConfirmed = false;
      this.consecutiveFailures += 1;
      this.transientFailures += 1;
      this.scheduleNext(Math.min(90_000, 18_000 * this.consecutiveFailures));
    } catch (err) {
      if (gen !== this.sessionGen) {
        return;
      }
      this.liveConfirmed = false;
      if (err instanceof DiscourseClientError) {
        const challengeSignature = /just a moment|cf-challenge|cf_chl_opt|challenge-platform|turnstile|attention required/i.test(
          `${err.discourseError?.rawError || ""} ${err.message || ""}`
        );
        if ((err.status === 404 || err.status === 405 || err.status === 410) && !err.isChallenge && !challengeSignature) {
          this.endpointUnsupported = true;
          this.stop();
          return;
        }
        this.consecutiveFailures += 1;
        this.transientFailures = err.status === 0 || err.status >= 500 ? this.transientFailures + 1 : 0;
        const backoff =
          err.status === 429 || err.status === 403 || err.isChallenge
            ? Math.min(180_000, 60_000 * this.consecutiveFailures)
            : Math.min(90_000, 20_000 * this.consecutiveFailures);
        this.scheduleNext(backoff);
      } else {
        this.transientFailures += 1;
        this.consecutiveFailures += 1;
        this.scheduleNext(Math.min(120_000, 22_000 * this.consecutiveFailures));
      }
    } finally {
      if (gen === this.sessionGen) {
        this.inFlight = false;
      }
    }
  }
}

// Single-track Rust Core dynamically discovers `long_polling_base_url` + `X-Shared-Session-Key`
// from real Discourse HTML and enforces instant 404 circuit-breaking & 3-hit CF isolation.
export const discourseMessageBus = new DiscourseMessageBusClient();
