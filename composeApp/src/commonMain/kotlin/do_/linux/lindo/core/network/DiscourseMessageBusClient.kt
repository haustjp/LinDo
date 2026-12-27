package do_.linux.lindo.core.network

import do_.linux.lindo.core.connect.UserPresenceService
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArraySet
import kotlin.math.min

/**
 * Disciplined Discourse MessageBus live-sync client (Android / KMP parity with Desktop `messageBus.ts`).
 *
 * Design guarantees (single-track policy owned by Rust `crates/lindo-core` `BridgeEngine::poll_message_bus_isolated`):
 * - Dynamic discovery of `long_polling_base_url` + `X-Shared-Session-Key` from live Discourse HTML (zero blind probing).
 * - Dedicated single-flight long-poll lane in Rust Core: never blocks `nav_lock` or starves foreground/background lanes.
 * - Strictly isolated from `cf_authority`, `api_pacer`, `verify_coord`, and `stickyIp`: never triggers verify modals or 429 storms.
 * - Foreground-only on mobile to respect OS power constraints; instant 404 circuit-breaker & 3-hit CF suspension.
 */
class DiscourseMessageBusClient(
    private val pollTransport: suspend (clientId: String, cursors: Map<String, Long>) -> Pair<Int, String>?,
    private val isForegroundProvider: () -> Boolean = { UserPresenceService.isForeground },
    private val rateLimitRemainingMsProvider: () -> Long = { LinuxDoRepository.getTransientRateLimitRemainingMs() },
    private val shouldPauseProvider: () -> Boolean = {
        LinuxDoRepository.shouldPauseForSiteVerification("https://linux.do/message-bus/poll") ||
            NetworkPolicyEngine.verifyCoordinator.isActive()
    },
    private val initialDelayMs: Long = 4_500L,
    private val steadyIntervalMs: Long = 2_000L,
    private val backgroundSleepMs: Long = 18_000L,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO),
    private val initialEndpointUnsupported: Boolean = false
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    val clientId: String = generateMessageBusClientId()

    companion object {
        private const val CLIENT_ID_CHARS = "0123456789abcdefghijklmnopqrstuvwxyz"
        private const val MIN_LONG_POLL_GAP_MS = 1_500L

        internal fun generateMessageBusClientId(): String = buildString(32) {
            val rnd = kotlin.random.Random.Default
            repeat(32) {
                append(CLIENT_ID_CHARS[rnd.nextInt(CLIENT_ID_CHARS.length)])
            }
        }
    }

    private val handlers = ConcurrentHashMap<String, CopyOnWriteArraySet<(JsonElement?, Long) -> Unit>>()
    private val cursors = ConcurrentHashMap<String, Long>()
    private val lock = Any()

    @Volatile
    var isRunning: Boolean = false
        private set

    @Volatile
    private var inFlight: Boolean = false

    @Volatile
    var consecutiveFailures: Int = 0
        private set

    @Volatile
    var endpointUnsupported: Boolean = initialEndpointUnsupported
        private set

    @Volatile
    var suspended: Boolean = false
        private set

    @Volatile
    var liveConfirmed: Boolean = false
        private set

    @Volatile
    private var transientFailures = 0

    val topicFallbackNeeded: Boolean
        get() = !liveConfirmed || endpointUnsupported || suspended || transientFailures >= 2

    val isLiveConnected: Boolean
        get() = liveConfirmed && !endpointUnsupported && !suspended

    private var loopJob: Job? = null

    fun subscribe(
        channel: String,
        initialCursor: Long = -1L,
        handler: (data: JsonElement?, messageId: Long) -> Unit
    ): () -> Unit {
        val set = handlers.computeIfAbsent(channel) { CopyOnWriteArraySet() }
        cursors.putIfAbsent(channel, initialCursor)
        set.add(handler)
        if (!endpointUnsupported && !suspended) {
            ensureRunning()
        }
        return {
            val current = handlers[channel]
            current?.remove(handler)
            if (current != null && current.isEmpty()) {
                handlers.remove(channel, current)
                cursors.remove(channel)
            }
            if (handlers.isEmpty()) {
                stop()
            }
        }
    }

    fun activeChannels(): Set<String> = handlers.keys.toSet()

    fun cursorFor(channel: String): Long? = cursors[channel]

    fun onForegroundResumed() {
        synchronized(lock) {
            if (endpointUnsupported || suspended || !isRunning || handlers.isEmpty() || inFlight) return
            if (consecutiveFailures > 0) return
            loopJob?.cancel()
            loopJob = launchLoop(1_500L)
        }
    }

    /**
     * Re-arms a previously CF/transport-suspended MessageBus client after verification passes
     * or network route recovers (never overrides a confirmed 404 `endpointUnsupported` state).
     */
    fun onVerifiedOrRecovered() {
        synchronized(lock) {
            if (endpointUnsupported) return
            suspended = false
            consecutiveFailures = 0
            transientFailures = 0
            if (handlers.isNotEmpty()) {
                isRunning = true
                if (!inFlight) {
                    loopJob?.cancel()
                    loopJob = launchLoop(3_000L)
                }
            }
        }
    }

    fun resetForSession() {
        synchronized(lock) {
            isRunning = false
            loopJob?.cancel()
            loopJob = null
            endpointUnsupported = false
            suspended = false
            liveConfirmed = false
            consecutiveFailures = 0
            transientFailures = 0
            cursors.keys.forEach { ch -> cursors[ch] = -1L }
            if (handlers.isNotEmpty()) {
                isRunning = true
                loopJob = launchLoop(3_500L)
            }
        }
    }

    fun stop() {
        synchronized(lock) {
            isRunning = false
            loopJob?.cancel()
            loopJob = null
        }
    }

    fun resetForTest() {
        stop()
        handlers.clear()
        cursors.clear()
        consecutiveFailures = 0
        endpointUnsupported = false
        suspended = false
        liveConfirmed = false
        transientFailures = 0
        inFlight = false
    }

    private fun ensureRunning() {
        synchronized(lock) {
            if (endpointUnsupported || suspended || isRunning) return
            isRunning = true
            consecutiveFailures = 0
            loopJob?.cancel()
            loopJob = launchLoop(initialDelayMs)
        }
    }

    private fun launchLoop(firstDelayMs: Long): Job = scope.launch {
        var nextDelay = firstDelayMs.coerceAtLeast(200L)
        while (isActive && isRunning && !endpointUnsupported && !suspended && handlers.isNotEmpty()) {
            delay(nextDelay)
            if (!isActive || !isRunning || endpointUnsupported || suspended || handlers.isEmpty()) break
            nextDelay = pollOnceInternal().coerceAtLeast(MIN_LONG_POLL_GAP_MS)
        }
    }

    private fun dispatchMessageArray(arr: JsonArray) {
        for (elem in arr) {
            val obj = elem as? JsonObject ?: continue
            val ch = obj["channel"]?.jsonPrimitive?.contentOrNull?.takeIf { it.isNotBlank() } ?: continue
            val mid = obj["message_id"]?.jsonPrimitive?.longOrNull ?: -1L
            val data = obj["data"]
            if (ch == "/__status" && data is JsonObject) {
                for ((statusCh, statusVal) in data) {
                    val n = statusVal.jsonPrimitive.longOrNull
                    if (n != null && cursors.containsKey(statusCh)) {
                        cursors[statusCh] = n
                    }
                }
                continue
            }
            if (mid >= 0L && cursors.containsKey(ch)) {
                cursors[ch] = mid
            }
            if (ch.startsWith("/notification/") &&
                obj["lindoSuppressedEcho"]?.jsonPrimitive?.booleanOrNull == true
            ) {
                continue
            }
            handlers[ch]?.forEach { fn ->
                runCatching { fn(data, mid) }
            }
        }
    }

    /**
     * Executes a single disciplined MessageBus poll cycle and returns the computed next delay in ms.
     * Supports BOTH structured Rust Core `BridgeEngine::poll_message_bus_isolated` JSON objects
     * AND raw JSON arrays (for direct unit tests).
     */
    internal suspend fun pollOnceInternal(): Long {
        if (handlers.isEmpty() || endpointUnsupported || suspended) return steadyIntervalMs
        if (!isForegroundProvider() || shouldPauseProvider()) {
            return backgroundSleepMs
        }
        val globalRateLimitMs = rateLimitRemainingMsProvider()
        if (globalRateLimitMs > 0L) {
            return globalRateLimitMs.coerceIn(5_000L, 180_000L)
        }
        if (inFlight) return steadyIntervalMs
        inFlight = true
        try {
            val snapshot = LinkedHashMap<String, Long>()
            for ((ch, cur) in cursors) {
                if (handlers.containsKey(ch)) {
                    snapshot[ch] = cur
                }
            }
            if (snapshot.isEmpty()) return steadyIntervalMs

            val resp = pollTransport(clientId, snapshot)
            val status = resp?.first ?: 0
            val body = resp?.second.orEmpty()
            val trimmed = body.trimStart()
            if (status == 200 && trimmed.startsWith("{")) {
                val obj = runCatching { json.parseToJsonElement(trimmed) as? JsonObject }.getOrNull()
                if (obj != null) {
                    val unsupported = obj["unsupported"]?.jsonPrimitive?.booleanOrNull == true
                    val coreSuspended = obj["suspended"]?.jsonPrimitive?.booleanOrNull == true
                    val disabledReason = obj["disabledReason"]?.jsonPrimitive?.contentOrNull.orEmpty()
                    val deferred = obj["deferred"]?.jsonPrimitive?.booleanOrNull == true
                    val coreLive = obj["liveConfirmed"]?.jsonPrimitive?.booleanOrNull
                    val coreNextMs = obj["nextDelayMs"]?.jsonPrimitive?.longOrNull
                    if (unsupported) {
                        liveConfirmed = false
                        endpointUnsupported = true
                        stop()
                        return backgroundSleepMs
                    }
                    if (coreSuspended && disabledReason != "logged_out") {
                        liveConfirmed = false
                        suspended = true
                        stop()
                        return backgroundSleepMs
                    }
                    if (coreLive != null) {
                        liveConfirmed = coreLive
                    } else if (!deferred) {
                        liveConfirmed = true
                    }
                    val arr = obj["messages"] as? JsonArray
                    if (arr != null) {
                        if (!deferred) {
                            consecutiveFailures = 0
                            transientFailures = 0
                        }
                        dispatchMessageArray(arr)
                        return (coreNextMs ?: if (deferred) 12_000L else steadyIntervalMs)
                            .coerceAtLeast(MIN_LONG_POLL_GAP_MS)
                    }
                }
            }
            if (status == 200 && trimmed.startsWith("[")) {
                val parsed = runCatching { json.parseToJsonElement(trimmed) as? JsonArray }.getOrNull()
                if (parsed != null) {
                    liveConfirmed = true
                    consecutiveFailures = 0
                    transientFailures = 0
                    dispatchMessageArray(parsed)
                    return steadyIntervalMs
                }
            }
            if ((status == 404 || status == 405 || status == 410) && !looksLikeCloudflareChallenge(body)) {
                liveConfirmed = false
                endpointUnsupported = true
                stop()
                return backgroundSleepMs
            }
            liveConfirmed = false
            consecutiveFailures += 1
            transientFailures = if (status == 0 || status >= 500) transientFailures + 1 else 0
            val expFactor = 1L shl (consecutiveFailures - 1).coerceAtMost(4)
            return if (status == 429 || status == 403) {
                min(180_000L, 60_000L * expFactor)
            } else {
                min(90_000L, 20_000L * expFactor)
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Throwable) {
            liveConfirmed = false
            transientFailures += 1
            consecutiveFailures += 1
            return min(120_000L, 22_000L * consecutiveFailures)
        } finally {
            inFlight = false
        }
    }
}

val discourseMessageBus: DiscourseMessageBusClient by lazy {
    DiscourseMessageBusClient(
        pollTransport = { cid, cursors ->
            LinuxDoRepository.pollMessageBus(cid, cursors)
        },
        // Single-track Rust Core dynamically discovers `long_polling_base_url` + `X-Shared-Session-Key`
        // from real Discourse HTML and enforces instant 404 circuit-breaking & 3-hit CF isolation.
        initialEndpointUnsupported = false
    )
}
