package do_.linux.lindo

import do_.linux.lindo.ech.EchGatewayManager
import do_.linux.lindo.ech.EchGatewayManager.RuntimeBindErrnoDisposition
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

class AndroidVerifyHostAndBindRecoveryTest {

    private fun newTestWebViewHost(): AndroidLindoWebViewHost {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        return AndroidLindoWebViewHost(
            scope = scope,
            getApiWebView = { null },
            ensureApiWebView = { null },
            getCookieManager = { error("CookieManager unused in host state contract test") },
            runOnCookieIo = { block -> block() },
            runWithNavLock = { block -> block() },
            openExternalBrowser = {},
            onParkWebViewInTinyHost = {},
            onPersistEncryptedSession = {}
        )
    }

    @Test
    fun postTurnstileHttp200OriginProbeCleanUnlocksMainFrameChallengeWithoutClobberingChallenge404() {
        val host = newTestWebViewHost()

        // 1. Initial topic navigation hits HTTP 403 Cloudflare Turnstile interactive challenge.
        host.notePageStarted("https://linux.do/t/3438630")
        val challengeEpoch = host.currentNavEpoch()
        host.noteMainFrameNavigation("https://linux.do/t/3438630", httpStatus = 403, isCfChallenge = true)
        host.noteModalChallengeDetected(interactive = true)
        assertTrue(host.mainFrameChallenge)
        assertTrue(host.interactiveRequired)
        assertEquals(403, host.mainFrameStatus)

        // 2. User ticks Turnstile checkbox -> WebView reloads https://linux.do/t/3438630 with HTTP 200.
        // Android WebViewClient does NOT invoke onReceivedHttpError for HTTP 200 (`mainFrameStatus == 0`).
        host.notePageStarted("https://linux.do/t/3438630")
        val solvedEpoch = host.currentNavEpoch()
        assertNotEquals(challengeEpoch, solvedEpoch)
        assertEquals(0, host.mainFrameStatus)

        // Even if an early transitional check saw challenge title before `#data-preloaded` rendered,
        // once `onPageFinished` probes `#data-preloaded, header.d-header` -> `"ok"`, `noteOriginProbeClean`
        // MUST clear `mainFrameChallenge` & `interactiveRequired` and promote `mainFrameStatus = 200`
        // so Rust's verify loop never wedges in `"main_frame_blocked"` waiting for manual close!
        host.noteModalChallengeDetected(interactive = false)
        assertTrue(host.mainFrameChallenge)
        host.noteOriginProbeClean("https://linux.do/t/3438630")
        assertEquals(200, host.mainFrameStatus)
        assertFalse(host.mainFrameChallenge)
        assertFalse(host.interactiveRequired)
        assertFalse(host.origin404)
        assertTrue(host.originCommitted)
        assertFalse(host.loading)

        // 3. Conversely, when `/challenge` finishes Turnstile and lands on Discourse's 404 `/challenge`
        // document (`origin404 == true, mainFrameStatus == 404`), `noteOriginProbeClean` MUST preserve
        // `404` + `origin404 == true` so Rust enters `HoldMaskAndSettleClearanceInPlace`.
        host.notePageStarted("https://linux.do/challenge")
        host.noteMainFrameNavigation("https://linux.do/challenge", httpStatus = 404, isCfChallenge = false)
        assertTrue(host.origin404)
        host.noteOriginProbeClean("https://linux.do/challenge")
        assertEquals(404, host.mainFrameStatus)
        assertTrue(host.origin404)
        assertFalse(host.mainFrameChallenge)
    }

    @Test
    fun dozeWakeTransientEnonet64RetriesBeforeTemporaryYieldWhileLockdownEpermYieldsImmediately() {
        // Waking from long Android Doze sleep briefly returns ENONET (64) or ENETUNREACH (101)
        // from netd before UID idle firewall rules lift: attempts 1..2 retry without killing ECH,
        // and attempt 3+ yields only temporarily (15s TTL).
        assertEquals(
            RuntimeBindErrnoDisposition.RETRY_TRANSIENT,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 64, consecutiveTransientHits = 1)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.RETRY_TRANSIENT,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 64, consecutiveTransientHits = 2)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.YIELD_TEMPORARY,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 64, consecutiveTransientHits = 3)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.RETRY_TRANSIENT,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 101, consecutiveTransientHits = 1)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.YIELD_TEMPORARY,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 101, consecutiveTransientHits = 3)
        )

        // True OS VPN Lockdown ("Block connections without VPN") returns EPERM (1) / EACCES (13):
        // yields immediately on first hit so traffic falls back cleanly without stalling.
        assertEquals(
            RuntimeBindErrnoDisposition.YIELD_LOCKDOWN,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 1, consecutiveTransientHits = 0)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.YIELD_LOCKDOWN,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 13, consecutiveTransientHits = 0)
        )
        assertEquals(
            RuntimeBindErrnoDisposition.IGNORE,
            EchGatewayManager.classifyRuntimeBindErrno(errno = 0, consecutiveTransientHits = 0)
        )
    }
}
