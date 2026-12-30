package do_.linux.lindo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import do_.linux.lindo.core.network.EchRoutingMode
import do_.linux.lindo.ui.components.LinDoIcons
import do_.linux.lindo.ui.theme.LocalPalette

const val FORCE_DIRECT_WARNING_TITLE = "切换内置直连提示（不推荐）"
const val FORCE_DIRECT_WARNING_MESSAGE =
    "不推荐使用内置直连模式。为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证。如必须切换使用，请配合直连和代理自行切换配合使用。"
const val FORCE_DIRECT_INLINE_NOTICE =
    "不推荐：为了完全合规、不踩红线，部分数据（如阅读计数、阅读时长）上报无法通过验证；如必须使用，请配合直连和代理自行切换配合使用。"

object ForceDirectDialogTestTags {
    const val DIALOG = "force_direct_confirm_dialog"
    const val ACCEPT = "force_direct_confirm_accept"
    const val CANCEL = "force_direct_confirm_cancel"
    const val INLINE_NOTICE = "force_direct_inline_notice"
}

@Composable
fun ForceDirectConfirmDialog(
    currentMode: EchRoutingMode = EchRoutingMode.SMART_AUTO,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit
) {
    val p = LocalPalette.current
    val cancelLabel = if (currentMode == EchRoutingMode.SMART_AUTO) "保持代理优先" else "保持当前模式"
    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.testTag(ForceDirectDialogTestTags.DIALOG),
        containerColor = p.cardSurface,
        titleContentColor = p.inkPrimary,
        textContentColor = p.inkSecondary,
        title = {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Icon(
                    imageVector = LinDoIcons.AlertTriangle,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                    tint = Color(0xFFD97706)
                )
                Text(
                    text = FORCE_DIRECT_WARNING_TITLE,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = p.inkPrimary
                )
            }
        },
        text = {
            Text(
                text = FORCE_DIRECT_WARNING_MESSAGE,
                fontSize = 13.sp,
                lineHeight = 19.sp,
                color = p.inkSecondary
            )
        },
        confirmButton = {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag(ForceDirectDialogTestTags.CANCEL)
            ) {
                Text(
                    text = cancelLabel,
                    fontWeight = FontWeight.SemiBold,
                    color = p.accent
                )
            }
        },
        dismissButton = {
            TextButton(
                onClick = onConfirm,
                modifier = Modifier.testTag(ForceDirectDialogTestTags.ACCEPT)
            ) {
                Text(
                    text = "仍要切换直连",
                    color = p.inkSecondary
                )
            }
        }
    )
}

@Composable
fun ForceDirectInlineNotice(modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    val amber = Color(0xFFD97706)
    val shape = if (p.isLightweight) RectangleShape else RoundedCornerShape(10.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(amber.copy(alpha = if (p.isDark) 0.14f else 0.10f), shape)
            .border(0.5.dp, amber.copy(alpha = 0.38f), shape)
            .padding(horizontal = 10.dp, vertical = 8.dp)
            .testTag(ForceDirectDialogTestTags.INLINE_NOTICE),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(7.dp)
    ) {
        Icon(
            imageVector = LinDoIcons.AlertTriangle,
            contentDescription = null,
            modifier = Modifier.size(14.dp).padding(top = 1.dp),
            tint = amber
        )
        Text(
            text = FORCE_DIRECT_INLINE_NOTICE,
            fontSize = 11.5.sp,
            lineHeight = 16.5.sp,
            color = p.inkSecondary,
            modifier = Modifier.weight(1f)
        )
    }
}
