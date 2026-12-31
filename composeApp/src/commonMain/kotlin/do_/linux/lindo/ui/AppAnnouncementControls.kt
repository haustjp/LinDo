package do_.linux.lindo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import do_.linux.lindo.core.update.AppUpdateManager
import do_.linux.lindo.ui.components.LinDoIcons
import do_.linux.lindo.ui.theme.LocalPalette

@Composable
internal fun AppAnnouncementBannerCard(
    info: AppUpdateManager.AppAnnouncementInfo,
    onOpenTopic: (Int, String) -> Unit,
    onDismiss: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val p = LocalPalette.current
    val isWarning = info.level == "warning"
    val accent = if (isWarning) Color(0xFFD97706) else p.accent
    val shape = if (p.isLightweight) RectangleShape else RoundedCornerShape(12.dp)
    val bg = if (isWarning) {
        Color(0xFFD97706).copy(alpha = if (p.isDark) 0.13f else 0.09f)
    } else {
        p.subtleSurface
    }
    val borderCol = if (isWarning) {
        Color(0xFFD97706).copy(alpha = 0.34f)
    } else {
        p.hairline
    }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 6.dp)
            .clip(shape)
            .background(bg, shape)
            .border(0.5.dp, borderCol, shape)
            .padding(start = 13.dp, end = 2.dp, top = 9.dp, bottom = 9.dp),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(3.dp)
        ) {
            Text(
                text = info.title,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                lineHeight = 18.sp,
                color = p.inkPrimary
            )
            Text(
                text = info.body,
                fontSize = 12.sp,
                lineHeight = 17.sp,
                color = p.inkSecondary
            )
            if (info.topicId > 0) {
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable { onOpenTopic(info.topicId, info.title) }
                        .padding(vertical = 3.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp)
                ) {
                    Text(
                        text = info.actionText.ifBlank { "查看详情" },
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = accent
                    )
                    Icon(
                        imageVector = LinDoIcons.ChevronRight,
                        contentDescription = null,
                        modifier = Modifier.size(13.dp),
                        tint = accent
                    )
                }
            }
        }
        Box(
            modifier = Modifier
                .size(44.dp)
                .clip(RoundedCornerShape(10.dp))
                .semantics {
                    role = Role.Button
                    contentDescription = "关闭公告"
                }
                .clickable { onDismiss(info.id) }
                .padding(top = 1.dp),
            contentAlignment = Alignment.TopCenter
        ) {
            Icon(
                imageVector = LinDoIcons.Close,
                contentDescription = null,
                modifier = Modifier.size(16.dp),
                tint = p.inkTertiary
            )
        }
    }
}

@Composable
internal fun AppAnnouncementModalDialog(
    info: AppUpdateManager.AppAnnouncementInfo,
    onOpenTopic: (Int, String) -> Unit,
    onDismiss: (String) -> Unit
) {
    val p = LocalPalette.current
    val isWarning = info.level == "warning"
    val accent = if (isWarning) Color(0xFFD97706) else p.accent
    AlertDialog(
        onDismissRequest = { onDismiss(info.id) },
        containerColor = p.cardSurface,
        titleContentColor = p.inkPrimary,
        textContentColor = p.inkSecondary,
        title = {
            Text(
                text = info.title,
                fontSize = 16.sp,
                lineHeight = 22.sp,
                fontWeight = FontWeight.SemiBold,
                color = p.inkPrimary,
                modifier = Modifier.fillMaxWidth()
            )
        },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 280.dp)
                    .verticalScroll(rememberScrollState())
            ) {
                Text(
                    text = info.body,
                    fontSize = 13.5.sp,
                    lineHeight = 20.sp,
                    color = p.inkSecondary
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { onDismiss(info.id) }) {
                Text(
                    text = "知道了",
                    fontWeight = FontWeight.SemiBold,
                    color = accent
                )
            }
        },
        dismissButton = if (info.topicId > 0) {
            {
                TextButton(
                    onClick = {
                        onDismiss(info.id)
                        onOpenTopic(info.topicId, info.title)
                    }
                ) {
                    Text(
                        text = info.actionText.ifBlank { "查看详情" },
                        color = p.inkSecondary
                    )
                }
            }
        } else {
            null
        }
    )
}
