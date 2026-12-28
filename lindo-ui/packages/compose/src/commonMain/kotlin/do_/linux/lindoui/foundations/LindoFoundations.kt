package do_.linux.lindoui.foundations

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import do_.linux.lindoui.tokens.LindoBrandTheme
import do_.linux.lindoui.tokens.LindoIcons
import do_.linux.lindoui.tokens.LindoTokens

/** Canonical vector icon renderer (`LD-ICON`) accepting a typed `ImageVector`. */
@Composable
fun LindoIcon(
    imageVector: ImageVector,
    contentDescription: String? = null,
    size: Dp = 16.dp,
    tint: Color = LocalContentColor.current,
    modifier: Modifier = Modifier,
) {
    Icon(
        imageVector = imageVector,
        contentDescription = contentDescription,
        tint = tint,
        modifier = modifier.size(size),
    )
}

/** Dynamic icon renderer resolving Provider custom icons -> global `LindoIconRegistry` -> 157 built-in icons. */
@Composable
fun LindoIcon(
    name: String,
    contentDescription: String? = null,
    size: Dp = 16.dp,
    tint: Color = LocalContentColor.current,
    modifier: Modifier = Modifier,
) {
    val providerIcons = LocalLindoCustomIcons.current
    val vector = providerIcons[name] ?: LindoIconRegistry.find(name) ?: LindoIcons.InfoCircle
    LindoIcon(
        imageVector = vector,
        contentDescription = contentDescription,
        size = size,
        tint = tint,
        modifier = modifier,
    )
}

enum class LindoBrandVariant { AUTO, AMBER, CERAMIC, SUNSET, CHAMPAGNE }

enum class LindoBrandMarkStyle { EMBLEM, LIN }

private data class BrandMarkColors(
    val isLight: Boolean,
    val bgTop: Color,
    val bgBottom: Color,
    val border: Color,
    val ink: Color,
    val goldTop: Color,
    val goldBottom: Color,
    val flameCore: Color,
    val bloom: Color,
)

private object LindoBrandMarkTokens {
    private val darkSurface = LindoTokens.resolvePalette(isDark = true).surface
    private val lightSurface = LindoTokens.resolvePalette(isDark = false).surface
    private val charcoalSurface = LindoTokens.resolvePalette(isDark = true, preset = do_.linux.lindoui.tokens.LindoColorPreset.SOFT_CHARCOAL).surface

    fun resolve(variant: LindoBrandVariant, isDark: Boolean): BrandMarkColors {
        val resolved = if (variant == LindoBrandVariant.AUTO) {
            if (isDark) LindoBrandVariant.AMBER else LindoBrandVariant.CERAMIC
        } else {
            variant
        }
        return when (resolved) {
            LindoBrandVariant.CERAMIC -> BrandMarkColors(
                isLight = true,
                bgTop = lightSurface.elevatedSurface,
                bgBottom = lightSurface.canvas,
                border = lightSurface.hairline,
                ink = lightSurface.inkPrimary,
                goldTop = LindoBrandTheme.OFFICIAL_GOLD.darkAccent,
                goldBottom = LindoBrandTheme.OFFICIAL_GOLD.lightAccent,
                flameCore = lightSurface.elevatedSurface,
                bloom = LindoBrandTheme.OFFICIAL_GOLD.swatch.copy(alpha = 0.28f),
            )
            LindoBrandVariant.SUNSET -> BrandMarkColors(
                isLight = false,
                bgTop = LindoBrandTheme.SOFT_PURPLE.darkChipBg,
                bgBottom = darkSurface.navBarSurface,
                border = darkSurface.hairline,
                ink = darkSurface.inkPrimary,
                goldTop = LindoBrandTheme.OFFICIAL_GOLD.darkAccent,
                goldBottom = LindoBrandTheme.WARM_ORANGE.swatch,
                flameCore = darkSurface.inkPrimary,
                bloom = LindoBrandTheme.WARM_ORANGE.darkAccent.copy(alpha = 0.42f),
            )
            LindoBrandVariant.CHAMPAGNE -> BrandMarkColors(
                isLight = false,
                bgTop = charcoalSurface.elevatedSurface,
                bgBottom = charcoalSurface.navBarSurface,
                border = charcoalSurface.hairline,
                ink = charcoalSurface.inkPrimary,
                goldTop = LindoBrandTheme.OFFICIAL_GOLD.darkAccent,
                goldBottom = LindoBrandTheme.OFFICIAL_GOLD.swatch,
                flameCore = charcoalSurface.inkPrimary,
                bloom = LindoBrandTheme.OFFICIAL_GOLD.darkAccent.copy(alpha = 0.36f),
            )
            LindoBrandVariant.AMBER, LindoBrandVariant.AUTO -> BrandMarkColors(
                isLight = false,
                bgTop = darkSurface.elevatedSurface,
                bgBottom = darkSurface.navBarSurface,
                border = darkSurface.hairline,
                ink = darkSurface.inkPrimary,
                goldTop = LindoBrandTheme.OFFICIAL_GOLD.darkAccent,
                goldBottom = LindoBrandTheme.WARM_ORANGE.swatch,
                flameCore = darkSurface.inkPrimary,
                bloom = LindoBrandTheme.OFFICIAL_GOLD.swatch.copy(alpha = 0.42f),
            )
        }
    }
}

/**
 * Brand v5 `书页托光` (default, [LindoBrandMarkStyle.EMBLEM]) & preserved Brand v4 `Lin` ([LindoBrandMarkStyle.LIN]) mark (`LD-BRAND`):
 * Automatically selects dark Amber (`朝阳琥珀`) on dark surfaces and light Ceramic (`曦白琉璃`) on light surfaces.
 */
@Composable
fun LindoBrandMark(
    size: Dp = 28.dp,
    variant: LindoBrandVariant = LindoBrandVariant.AUTO,
    showWordmark: Boolean = false,
    modifier: Modifier = Modifier,
    markStyle: LindoBrandMarkStyle = LindoBrandMarkStyle.EMBLEM,
) {
    val palette = LindoTheme.palette
    val colors = LindoBrandMarkTokens.resolve(variant, palette.isDark)

    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Canvas(modifier = Modifier.size(size)) {
            val s = this.size.minDimension
            val u = s / 100f
            val radius = if (palette.isLightweight) 0f else s * 0.225f
            drawRoundRect(
                brush = Brush.linearGradient(listOf(colors.bgTop, colors.bgBottom)),
                cornerRadius = CornerRadius(radius, radius),
            )
            drawRoundRect(
                brush = Brush.radialGradient(
                    colors = listOf(colors.bloom, Color.Transparent),
                    center = Offset(35f * u, 30f * u),
                    radius = 64f * u,
                ),
                cornerRadius = CornerRadius(radius, radius),
            )
            drawRoundRect(
                color = colors.border,
                cornerRadius = CornerRadius(radius, radius),
                style = Stroke(width = (s * 0.02f).coerceAtLeast(1f)),
            )
            val goldBrush = Brush.linearGradient(
                colors = listOf(colors.goldTop, colors.goldBottom),
                start = Offset(25f * u, 16f * u),
                end = Offset(85f * u, 82f * u),
            )
            if (markStyle == LindoBrandMarkStyle.LIN) {
                val stroke = Stroke(width = s * 0.095f, cap = StrokeCap.Round, join = StrokeJoin.Round)
                val lPath = Path().apply {
                    moveTo(s * 0.24f, s * 0.28f)
                    lineTo(s * 0.24f, s * 0.72f)
                    lineTo(s * 0.45f, s * 0.72f)
                }
                drawPath(lPath, color = colors.ink, style = stroke)
                drawOval(
                    brush = goldBrush,
                    topLeft = Offset(s * 0.46f, s * 0.23f),
                    size = Size(s * 0.11f, s * 0.14f),
                )
                drawLine(
                    color = colors.ink,
                    start = Offset(s * 0.515f, s * 0.45f),
                    end = Offset(s * 0.515f, s * 0.72f),
                    strokeWidth = s * 0.088f,
                    cap = StrokeCap.Round,
                )
                val nPath = Path().apply {
                    moveTo(s * 0.62f, s * 0.72f)
                    lineTo(s * 0.62f, s * 0.47f)
                    cubicTo(s * 0.62f, s * 0.41f, s * 0.78f, s * 0.41f, s * 0.78f, s * 0.50f)
                    lineTo(s * 0.78f, s * 0.72f)
                }
                drawPath(nPath, color = colors.ink, style = stroke)
            } else {
                // Brand v5 「书页托光」: Candle (i) + Coffee Cup (n) + Open Book (L)
                // 1) Candle body + golden top melt + luminous teardrop flame
                drawRoundRect(
                    color = colors.ink,
                    topLeft = Offset(30.7f * u, 40.5f * u),
                    size = Size(8.6f * u, 21.0f * u),
                    cornerRadius = CornerRadius(3.4f * u, 3.4f * u),
                )
                drawRoundRect(
                    brush = goldBrush,
                    topLeft = Offset(30.7f * u, 40.5f * u),
                    size = Size(8.6f * u, 5.2f * u),
                    cornerRadius = CornerRadius(2.6f * u, 2.6f * u),
                    alpha = 0.92f,
                )
                val flameOuter = Path().apply {
                    moveTo(35.0f * u, 16.5f * u)
                    cubicTo(35.0f * u, 16.5f * u, 41.8f * u, 25.4f * u, 41.8f * u, 30.8f * u)
                    cubicTo(41.8f * u, 34.6f * u, 38.8f * u, 37.6f * u, 35.0f * u, 37.6f * u)
                    cubicTo(31.2f * u, 37.6f * u, 28.2f * u, 34.6f * u, 28.2f * u, 30.8f * u)
                    cubicTo(28.2f * u, 25.4f * u, 35.0f * u, 16.5f * u, 35.0f * u, 16.5f * u)
                    close()
                }
                drawPath(flameOuter, brush = goldBrush)
                val flameInner = Path().apply {
                    moveTo(35.0f * u, 25.0f * u)
                    cubicTo(35.0f * u, 25.0f * u, 37.9f * u, 29.1f * u, 37.9f * u, 31.5f * u)
                    cubicTo(37.9f * u, 33.1f * u, 36.6f * u, 34.4f * u, 35.0f * u, 34.4f * u)
                    cubicTo(33.4f * u, 34.4f * u, 32.1f * u, 33.1f * u, 32.1f * u, 31.5f * u)
                    cubicTo(32.1f * u, 29.1f * u, 35.0f * u, 25.0f * u, 35.0f * u, 25.0f * u)
                    close()
                }
                drawPath(flameInner, color = colors.flameCore, alpha = 0.92f)

                // 2) Coffee Cup body + C-handle + crema bar + steam curls
                val cupPath = Path().apply {
                    moveTo(51.3f * u, 42.4f * u)
                    lineTo(67.3f * u, 42.4f * u)
                    cubicTo(68.6f * u, 42.4f * u, 69.6f * u, 43.4f * u, 69.6f * u, 44.7f * u)
                    lineTo(69.6f * u, 53.0f * u)
                    cubicTo(69.6f * u, 57.8f * u, 65.7f * u, 61.5f * u, 60.9f * u, 61.5f * u)
                    lineTo(57.7f * u, 61.5f * u)
                    cubicTo(52.9f * u, 61.5f * u, 49.0f * u, 57.8f * u, 49.0f * u, 53.0f * u)
                    lineTo(49.0f * u, 44.7f * u)
                    cubicTo(49.0f * u, 43.4f * u, 50.0f * u, 42.4f * u, 51.3f * u, 42.4f * u)
                    close()
                }
                drawPath(cupPath, color = colors.ink)
                val handlePath = Path().apply {
                    moveTo(69.3f * u, 45.8f * u)
                    lineTo(72.0f * u, 45.8f * u)
                    cubicTo(74.7f * u, 45.8f * u, 76.8f * u, 47.8f * u, 76.8f * u, 50.4f * u)
                    cubicTo(76.8f * u, 53.0f * u, 74.7f * u, 55.0f * u, 72.0f * u, 55.0f * u)
                    lineTo(69.0f * u, 55.0f * u)
                }
                drawPath(handlePath, color = colors.ink, style = Stroke(width = 3.9f * u, cap = StrokeCap.Round))
                drawRoundRect(
                    brush = goldBrush,
                    topLeft = Offset(53.0f * u, 45.9f * u),
                    size = Size(12.6f * u, 3.1f * u),
                    cornerRadius = CornerRadius(1.55f * u, 1.55f * u),
                )
                val steam1 = Path().apply {
                    moveTo(56.2f * u, 37.4f * u)
                    cubicTo(56.2f * u, 34.5f * u, 60.0f * u, 34.0f * u, 60.0f * u, 30.8f * u)
                }
                drawPath(steam1, brush = goldBrush, alpha = 0.90f, style = Stroke(width = 2.6f * u, cap = StrokeCap.Round))
                val steam2 = Path().apply {
                    moveTo(63.2f * u, 38.0f * u)
                    cubicTo(63.2f * u, 35.8f * u, 65.8f * u, 35.4f * u, 65.8f * u, 33.0f * u)
                }
                drawPath(steam2, brush = goldBrush, alpha = 0.52f, style = Stroke(width = 2.1f * u, cap = StrokeCap.Round))

                // 3) Symmetrical Open Book cradle
                val leftWing = Path().apply {
                    moveTo(16.2f * u, 68.4f * u)
                    cubicTo(25.4f * u, 64.6f * u, 38.6f * u, 65.0f * u, 48.5f * u, 70.6f * u)
                    lineTo(48.5f * u, 80.0f * u)
                    cubicTo(38.6f * u, 74.8f * u, 25.6f * u, 74.4f * u, 17.6f * u, 77.4f * u)
                    cubicTo(16.5f * u, 77.8f * u, 15.3f * u, 77.0f * u, 15.3f * u, 75.8f * u)
                    lineTo(15.3f * u, 69.8f * u)
                    cubicTo(15.3f * u, 69.2f * u, 15.6f * u, 68.6f * u, 16.2f * u, 68.4f * u)
                    close()
                }
                drawPath(leftWing, color = colors.ink)
                val rightWing = Path().apply {
                    moveTo(83.8f * u, 68.4f * u)
                    cubicTo(74.6f * u, 64.6f * u, 61.4f * u, 65.0f * u, 51.5f * u, 70.6f * u)
                    lineTo(51.5f * u, 80.0f * u)
                    cubicTo(61.4f * u, 74.8f * u, 74.4f * u, 74.4f * u, 82.4f * u, 77.4f * u)
                    cubicTo(83.5f * u, 77.8f * u, 84.7f * u, 77.0f * u, 84.7f * u, 75.8f * u)
                    lineTo(84.7f * u, 69.8f * u)
                    cubicTo(84.7f * u, 69.2f * u, 84.4f * u, 68.6f * u, 83.8f * u, 68.4f * u)
                    close()
                }
                drawPath(rightWing, brush = goldBrush)
            }
        }
        if (showWordmark) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "Lin",
                    color = palette.surface.inkPrimary,
                    fontSize = lindoChromeSp(size.value * 0.62f),
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Do",
                    color = palette.logoDo,
                    fontSize = lindoChromeSp(size.value * 0.62f),
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

/** Physical 0.5.dp hairline divider (`LD-DIVIDER`). */
@Composable
fun LindoDivider(
    soft: Boolean = false,
    insetStart: Dp = 0.dp,
    insetEnd: Dp = 0.dp,
    vertical: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val color = if (soft) LindoTheme.palette.surface.hairlineSoft else LindoTheme.palette.surface.hairline
    if (vertical) {
        Box(
            modifier = modifier
                .fillMaxHeight()
                .width(LindoTokens.HairlineWidth)
                .background(color),
        )
    } else {
        Box(
            modifier = modifier
                .fillMaxWidth()
                .padding(start = insetStart, end = insetEnd)
                .height(LindoTokens.HairlineWidth)
                .background(color),
        )
    }
}
