package do_.linux.lindo.ui

import do_.linux.lindo.ui.components.*
import do_.linux.lindo.ui.theme.*
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import do_.linux.lindo.core.copy.LinDoCommonCopy
import do_.linux.lindo.core.copy.LinDoComposerCopy
import do_.linux.lindo.core.copy.LinDoFeedCopy
import do_.linux.lindo.core.discourse.ComposerTagChoices
import do_.linux.lindo.core.discourse.ComposerTagOption
import do_.linux.lindo.core.discourse.LinuxDoCategoryMeta
import do_.linux.lindo.core.network.LinuxDoRepository
import do_.linux.lindo.core.site.LinuxDoSiteRules
import do_.linux.lindo.ui.components.LinDoIcons

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ComposerCategoryPicker(
    categories: List<LinuxDoCategoryMeta>,
    selectedId: Int?,
    enabled: Boolean,
    onSelect: (LinuxDoCategoryMeta) -> Unit,
    onFocusSelectParent: ((LinuxDoCategoryMeta) -> Unit)? = null,
    onDismiss: () -> Unit
) {
    val palette = LocalPalette.current
    if (do_.linux.lindo.ui.components.LocalIsWebModalActive.current) return
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = palette.cardSurface,
        contentColor = palette.inkPrimary
    ) {
        ComposerCategoryPickerContent(
            categories = categories,
            selectedId = selectedId,
            enabled = enabled,
            onSelect = onSelect,
            onFocusSelectParent = onFocusSelectParent,
            onDismiss = onDismiss
        )
    }
}

@Composable
internal fun ComposerCategoryPickerContent(
    categories: List<LinuxDoCategoryMeta>,
    selectedId: Int?,
    enabled: Boolean,
    onSelect: (LinuxDoCategoryMeta) -> Unit,
    onFocusSelectParent: ((LinuxDoCategoryMeta) -> Unit)? = null,
    onDismiss: () -> Unit
) {
    val palette = LocalPalette.current
    val catalogVersion = LinuxDoRepository.categoryCatalogVersion
    val postableCategories = remember(categories, catalogVersion) {
        categories.filter { it.id > 0 && (it.isVerifiedFromServer || !it.readRestricted) }
            .ifEmpty { categories.filter { it.id > 0 } }
    }
    val initialParentId = remember(selectedId, postableCategories, catalogVersion) {
        LinuxDoRepository.resolveParentCategoryId(selectedId) ?: postableCategories.firstOrNull()?.id
    }
    var focusedParentId by remember(initialParentId) { mutableStateOf(initialParentId) }
    val focusedParent = remember(focusedParentId, postableCategories, catalogVersion) {
        postableCategories.firstOrNull { it.id == focusedParentId } ?: postableCategories.firstOrNull()
    }
    val focusedSubCategories = remember(focusedParent?.id, catalogVersion) {
        focusedParent?.id?.let { LinuxDoRepository.getPostableSubCategoriesForParent(it) }.orEmpty()
    }

    LinDoScaledPopupContent {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 20.dp)
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = LinDoComposerCopy.PICKER_SELECT_CATEGORY_TITLE.text,
                    color = palette.inkPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f)
                )
                Box(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(palette.subtleSurface)
                        .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                        .clickable(onClick = onDismiss)
                        .padding(horizontal = 14.dp, vertical = 6.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = LinDoComposerCopy.PICKER_DONE.text,
                        color = palette.inkPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold
                    )
                }
            }

            HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)

            // 二级子版块 / 信任等级单行内联选择条（仅预览聚焦，点选后才真正确认切换，避免误清已选标签）
            if (focusedParent != null && focusedSubCategories.isNotEmpty()) {
                ComposerCategorySubcategoryBar(
                    focusedParent = focusedParent,
                    focusedSubCategories = focusedSubCategories,
                    selectedId = selectedId,
                    enabled = enabled,
                    onSelect = onSelect
                )
                HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)
            }

            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val minimumCellWidth = 148 * LocalDensity.current.fontScale.coerceAtLeast(1f)
                val columns = (maxWidth.value / minimumCellWidth).toInt().coerceIn(2, 3)
                val categoryRows = postableCategories.chunked(columns)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 340.dp, max = 520.dp)
                        .verticalScroll(rememberScrollState())
                        .selectableGroup()
                ) {
                    categoryRows.forEachIndexed { rowIdx, group ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            group.forEachIndexed { colIdx, category ->
                                val subCats = LinuxDoRepository.getPostableSubCategoriesForParent(category.id)
                                val activeSubOfThisParent = subCats.firstOrNull { it.id == selectedId }
                                val selected = selectedId == category.id || activeSubOfThisParent != null
                                val dotColor = LinuxDoSiteRules.parseHexColor(category.colorHex)
                                val (catIcon, officialColor, isRestricted) = resolveOfficialCategoryVisual(
                                    categoryName = category.name,
                                    fallbackColor = dotColor,
                                    iconNameOverride = category.icon,
                                    restrictedOverride = category.readRestricted
                                )
                                Row(
                                    modifier = Modifier
                                        .weight(1f)
                                        .heightIn(min = 46.dp)
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(palette.cardSurface)
                                        .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                                        .selectable(selected, enabled = enabled, role = Role.RadioButton) {
                                            if (subCats.isNotEmpty() && focusedParentId != category.id) {
                                                // Non-destructive preview: expand subcategories first without prematurely wiping tags
                                                focusedParentId = category.id
                                            } else {
                                                onSelect(category)
                                            }
                                        }
                                        .padding(horizontal = 10.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                ) {
                                    Icon(
                                        imageVector = catIcon,
                                        contentDescription = null,
                                        modifier = Modifier.size(14.dp),
                                        tint = officialColor
                                    )
                                    if (isRestricted) {
                                        Icon(
                                            imageVector = LinDoIcons.FaLock,
                                            contentDescription = null,
                                            modifier = Modifier.size(11.dp),
                                            tint = palette.inkSecondary
                                        )
                                    }
                                    Text(
                                        text = category.name,
                                        color = if (selected) palette.activeChipText else palette.inkPrimary,
                                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                        fontSize = 13.5.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f)
                                    )
                                    if (activeSubOfThisParent != null) {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(2.dp)
                                        ) {
                                            Icon(
                                                imageVector = LinDoIcons.FaLock,
                                                contentDescription = null,
                                                modifier = Modifier.size(9.5.dp),
                                                tint = palette.activeChipText
                                            )
                                            Text(
                                                text = activeSubOfThisParent.subLabel ?: LinDoComposerCopy.SUBCATEGORY_LV_FALLBACK.text,
                                                fontSize = 11.sp,
                                                fontWeight = FontWeight.Bold,
                                                color = palette.activeChipText
                                            )
                                        }
                                    } else if (subCats.isNotEmpty()) {
                                        val lvs = subCats.mapNotNull { it.trustLevel }.sorted()
                                        val hint = if (lvs.size >= 2) {
                                            LinDoFeedCopy.SUBCATEGORY_LV_RANGE.format(lvs.first(), lvs.last())
                                        } else {
                                            LinDoComposerCopy.SUBCATEGORY_LV_FALLBACK.text
                                        }
                                        Text(
                                            text = hint,
                                            fontSize = 10.5.sp,
                                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                            color = if (selected) palette.activeChipText else palette.inkTertiary
                                        )
                                    } else if (selectedId == category.id) {
                                        Icon(
                                            imageVector = LinDoIcons.Check,
                                            contentDescription = LinDoCommonCopy.SELECTED.text,
                                            modifier = Modifier.size(15.dp),
                                            tint = palette.activeChipText
                                        )
                                    }
                                }
                                if (colIdx < columns - 1) {
                                    Box(
                                        modifier = Modifier
                                            .width(0.5.dp)
                                            .height(22.dp)
                                            .background(palette.hairline)
                                    )
                                }
                            }
                            repeat(columns - group.size) { emptyIdx ->
                                Spacer(Modifier.weight(1f))
                                if (group.size + emptyIdx < columns - 1) {
                                    Spacer(Modifier.width(0.5.dp))
                                }
                            }
                        }
                        if (rowIdx < categoryRows.lastIndex) {
                            HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ComposerCategorySubcategoryBar(
    focusedParent: LinuxDoCategoryMeta,
    focusedSubCategories: List<LinuxDoCategoryMeta>,
    selectedId: Int?,
    enabled: Boolean,
    onSelect: (LinuxDoCategoryMeta) -> Unit
) {
    val palette = LocalPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 2.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            text = LinDoComposerCopy.PARENT_CATEGORY_COLON.format(focusedParent.name),
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            color = palette.inkSecondary,
            maxLines = 1
        )
        val parentSelected = selectedId == focusedParent.id
        ComposerSubcategoryChip(
            label = LinDoComposerCopy.MAIN_CATEGORY_CHIP.text,
            selected = parentSelected,
            restricted = focusedParent.readRestricted,
            enabled = enabled,
            onClick = { onSelect(focusedParent) }
        )
        focusedSubCategories.forEach { subCat ->
            val subSelected = selectedId == subCat.id
            val subLabel = subCat.subLabel ?: subCat.name.substringAfter(",", subCat.name).trim()
            ComposerSubcategoryChip(
                label = subLabel,
                selected = subSelected,
                restricted = subCat.readRestricted || subCat.trustLevel != null,
                enabled = enabled,
                onClick = { onSelect(subCat) }
            )
        }
    }
}

@Composable
private fun ComposerSubcategoryChip(
    label: String,
    selected: Boolean,
    restricted: Boolean,
    enabled: Boolean,
    onClick: () -> Unit
) {
    val palette = LocalPalette.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier
            .clip(CircleShape)
            .background(if (selected) palette.brandGold.copy(alpha = 0.14f) else palette.subtleSurface)
            .border(
                width = 0.5.dp,
                color = if (selected) palette.brandGold.copy(alpha = 0.55f) else palette.hairline,
                shape = CircleShape
            )
            .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 5.dp)
    ) {
        if (restricted) {
            Icon(
                imageVector = LinDoIcons.FaLock,
                contentDescription = null,
                modifier = Modifier.size(10.dp),
                tint = if (selected) palette.activeChipText else palette.inkTertiary
            )
        }
        Text(
            text = label,
            fontSize = 12.5.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            color = if (selected) palette.activeChipText else palette.inkPrimary
        )
        if (selected) {
            Icon(
                imageVector = LinDoIcons.Check,
                contentDescription = null,
                modifier = Modifier.size(12.dp),
                tint = palette.activeChipText
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ComposerTagPicker(
    query: String,
    onQueryChange: (String) -> Unit,
    selected: List<String>,
    choices: ComposerTagChoices,
    limit: Int,
    canCreateTag: Boolean = false,
    loading: Boolean,
    refreshing: Boolean = false,
    error: String?,
    enabled: Boolean,
    imeVisible: Boolean,
    onToggle: (ComposerTagOption) -> Unit,
    onClearAll: () -> Unit = {},
    onRetry: () -> Unit,
    onDismiss: () -> Unit
) {
    val palette = LocalPalette.current
    if (do_.linux.lindo.ui.components.LocalIsWebModalActive.current) return
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var feedbackMessage by remember { mutableStateOf<String?>(null) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = palette.cardSurface,
        contentColor = palette.inkPrimary
    ) {
        LinDoScaledPopupContent {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 20.dp)
            ) {
                ComposerTagPickerHeader(
                    selectedCount = selected.size,
                    limit = limit,
                    refreshing = refreshing,
                    headerHint = choices.forbiddenMessage
                        ?: choices.requiredGroup?.let { LinDoComposerCopy.REQUIRED_TAG_GROUP_HINT.format(it) },
                    onDone = onDismiss
                )

                if (selected.isNotEmpty()) {
                    ComposerSelectedTagsTray(
                        selected = selected,
                        enabled = enabled,
                        onRemove = { name ->
                            feedbackMessage = null
                            onToggle(ComposerTagOption(name))
                        },
                        onClearAll = {
                            feedbackMessage = null
                            onClearAll()
                        }
                    )
                }

                HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)
                Spacer(modifier = Modifier.height(10.dp))

                ComposerTagSearchBar(
                    query = query,
                    enabled = enabled,
                    onQueryChange = onQueryChange
                )

                if (feedbackMessage != null) {
                    Spacer(modifier = Modifier.height(8.dp))
                    Text(
                        text = feedbackMessage!!,
                        color = androidx.compose.material3.MaterialTheme.colorScheme.error,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier.fillMaxWidth()
                    )
                }

                Spacer(modifier = Modifier.height(10.dp))
                HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)

                val cleanQuery = query.trim().removePrefix("#").trim()
                val baseOptions = remember(selected, choices.options) {
                    (selected.map { name ->
                        choices.options.find { it.name.equals(name, ignoreCase = true) } ?: ComposerTagOption(name)
                    } + choices.options).distinctBy { it.name.lowercase() }
                }
                val filteredOptions = remember(baseOptions, cleanQuery, selected) {
                    if (cleanQuery.isEmpty()) {
                        baseOptions
                    } else {
                        baseOptions
                            .filter { it.name.contains(cleanQuery, ignoreCase = true) }
                            .sortedWith(
                                compareByDescending<ComposerTagOption> { it.name.equals(cleanQuery, ignoreCase = true) }
                                    .thenByDescending { it.name.startsWith(cleanQuery, ignoreCase = true) }
                                    .thenByDescending { it.name in selected }
                            )
                    }
                }
                val hasExactMatch = baseOptions.any { it.name.equals(cleanQuery, ignoreCase = true) }
                val canCreateNewTag = canCreateTag &&
                    cleanQuery.isNotEmpty() &&
                    !hasExactMatch &&
                    choices.forbiddenMessage == null &&
                    choices.requiredGroup == null &&
                    selected.size < limit

                when {
                    loading && baseOptions.isEmpty() -> {
                        Box(
                            modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            LinDoLoadingIndicator(label = LinDoComposerCopy.LOADING_AVAILABLE_TAGS.text, compactInline = true)
                        }
                    }
                    error != null && baseOptions.isEmpty() -> {
                        LinDoLoadFailure(error, onRetry)
                    }
                    else -> {
                        ComposerTagChipFlowBody(
                            options = filteredOptions,
                            selected = selected,
                            limit = limit,
                            cleanQuery = cleanQuery,
                            canCreateTag = canCreateTag,
                            canCreateNewTag = canCreateNewTag,
                            enabled = enabled,
                            imeVisible = imeVisible,
                            onOptionClick = { option, checked ->
                                feedbackMessage = null
                                when {
                                    !checked && option.disabled -> {
                                        feedbackMessage = option.reason
                                            ?: LinDoComposerCopy.TAG_OPTION_UNAVAILABLE.format(option.name)
                                    }
                                    !checked && selected.size >= limit -> {
                                        feedbackMessage = LinDoComposerCopy.TAG_LIMIT_REACHED.format(limit)
                                    }
                                    else -> {
                                        onToggle(option)
                                        if (!checked && cleanQuery.isNotEmpty()) {
                                            onQueryChange("")
                                        }
                                    }
                                }
                            },
                            onCreateNewTag = { newName ->
                                feedbackMessage = null
                                onToggle(ComposerTagOption(newName))
                                onQueryChange("")
                            }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ComposerTagPickerHeader(
    selectedCount: Int,
    limit: Int,
    refreshing: Boolean,
    headerHint: String?,
    onDone: () -> Unit
) {
    val palette = LocalPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text(
                    text = LinDoComposerCopy.PICKER_SELECT_TAGS_TITLE.text,
                    color = palette.inkPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold
                )
                Text(
                    text = LinDoComposerCopy.PICKER_SELECTED_TAGS_COUNT.format(selectedCount, limit),
                    color = palette.inkSecondary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
                if (refreshing) {
                    Text(
                        text = LinDoComposerCopy.SYNCING_TAG_RULES.text,
                        color = palette.inkTertiary,
                        fontSize = 11.5.sp
                    )
                }
            }
            if (headerHint != null) {
                Text(
                    text = headerHint,
                    color = palette.brandGold,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Box(
            modifier = Modifier
                .clip(CircleShape)
                .background(palette.accent)
                .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                .clickable(onClick = onDone)
                .padding(horizontal = 16.dp, vertical = 7.dp),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = LinDoComposerCopy.PICKER_DONE.text,
                color = palette.onAccent,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold
            )
        }
    }
}

@Composable
private fun ComposerSelectedTagsTray(
    selected: List<String>,
    enabled: Boolean,
    onRemove: (String) -> Unit,
    onClearAll: () -> Unit
) {
    val palette = LocalPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            selected.forEach { tag ->
                val tagVisual = remember(tag) { resolveOfficialTagVisual(tag) }
                Row(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(palette.brandGold.copy(alpha = 0.14f))
                        .border(0.5.dp, palette.brandGold.copy(alpha = 0.45f), CircleShape)
                        .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                        .clickable(enabled = enabled) { onRemove(tag) }
                        .padding(horizontal = 10.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    if (tagVisual != null) {
                        Icon(tagVisual.first, null, Modifier.size(11.dp), tint = tagVisual.second)
                    } else {
                        Icon(LinDoIcons.FaTag, null, Modifier.size(10.dp), tint = palette.brandGold)
                    }
                    Text(
                        text = tag,
                        color = palette.brandGold,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1
                    )
                    Icon(
                        imageVector = LinDoIcons.Close,
                        contentDescription = LinDoComposerCopy.REMOVE_TAG_DESC.text,
                        modifier = Modifier.size(11.dp),
                        tint = palette.brandGold.copy(alpha = 0.8f)
                    )
                }
            }
        }
        Text(
            text = LinDoComposerCopy.CLEAR_SELECTED_TAGS.text,
            color = palette.inkSecondary,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            modifier = Modifier
                .clip(RoundedCornerShape(6.dp))
                .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                .clickable(enabled = enabled, onClick = onClearAll)
                .padding(horizontal = 6.dp, vertical = 4.dp)
        )
    }
}

@Composable
private fun ComposerTagSearchBar(
    query: String,
    enabled: Boolean,
    onQueryChange: (String) -> Unit
) {
    val palette = LocalPalette.current
    val searchStyle = TextStyle(
        fontSize = 13.5.sp,
        lineHeight = 18.sp,
        color = palette.inkPrimary,
        fontWeight = FontWeight.Medium
    )
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 38.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(palette.subtleSurface.copy(alpha = 0.75f))
            .border(0.5.dp, palette.hairline, RoundedCornerShape(10.dp))
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = "#",
            color = palette.brandGold,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold
        )
        Spacer(modifier = Modifier.width(8.dp))
        var queryField by remember { mutableStateOf(TextFieldValue(query, TextRange(query.length))) }
        val syncedQueryField = if (queryField.composition != null || queryField.text == query) {
            queryField
        } else {
            TextFieldValue(query, TextRange(query.length))
        }
        BasicTextField(
            value = syncedQueryField,
            onValueChange = { next ->
                do_.linux.lindo.core.network.NetworkPolicyEngine.noteUserTyping(
                    imeComposing = next.composition != null
                )
                val normalized = ImeInputGuard.normalizeSingleLine(next)
                queryField = normalized
                val committed = ImeInputGuard.resolveCommittedQuery(query, normalized)
                if (committed != query) onQueryChange(committed)
            },
            enabled = enabled,
            singleLine = true,
            textStyle = searchStyle,
            cursorBrush = SolidColor(palette.brandGold),
            modifier = Modifier.weight(1f),
            decorationBox = { inner ->
                LinDoInputDecoration(
                    empty = syncedQueryField.text.isEmpty(),
                    placeholder = LinDoComposerCopy.SEARCH_TAGS_PLACEHOLDER.text,
                    textStyle = searchStyle,
                    placeholderColor = palette.inkSecondary,
                    modifier = Modifier.fillMaxWidth().padding(vertical = 7.dp),
                    innerTextField = inner
                )
            }
        )
        if (syncedQueryField.text.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .size(24.dp)
                    .clickable {
                        queryField = TextFieldValue("")
                        onQueryChange("")
                    },
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    imageVector = LinDoIcons.Close,
                    contentDescription = LinDoCommonCopy.CLEAR.text,
                    modifier = Modifier.size(13.dp),
                    tint = palette.inkTertiary
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ComposerTagChipFlowBody(
    options: List<ComposerTagOption>,
    selected: List<String>,
    limit: Int,
    cleanQuery: String,
    canCreateTag: Boolean,
    canCreateNewTag: Boolean,
    enabled: Boolean,
    imeVisible: Boolean,
    onOptionClick: (ComposerTagOption, Boolean) -> Unit,
    onCreateNewTag: (String) -> Unit
) {
    val palette = LocalPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 260.dp, max = if (imeVisible) 320.dp else 460.dp)
            .verticalScroll(rememberScrollState())
            .padding(top = 12.dp, bottom = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        if (canCreateNewTag) {
            val normalizedNewTag = cleanQuery.take(20)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 42.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.brandGold.copy(alpha = 0.10f))
                    .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                    .clickable(enabled = enabled) { onCreateNewTag(normalizedNewTag) }
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Icon(
                    imageVector = LinDoIcons.Plus,
                    contentDescription = LinDoComposerCopy.CREATE_TAG_DESC.text,
                    modifier = Modifier.size(15.dp),
                    tint = palette.brandGold
                )
                Text(
                    text = LinDoComposerCopy.CREATE_TAG_LABEL.format(normalizedNewTag),
                    color = palette.brandGold,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.5.sp,
                    modifier = Modifier.weight(1f)
                )
            }
        }

        if (options.isEmpty() && !canCreateNewTag) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 36.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(
                    text = if (cleanQuery.isEmpty()) {
                        LinDoComposerCopy.NO_AVAILABLE_TAGS_IN_CATEGORY.text
                    } else {
                        LinDoComposerCopy.NO_MATCHING_TAGS.format(cleanQuery)
                    },
                    color = palette.inkSecondary,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Medium
                )
                if (cleanQuery.isNotEmpty() && !canCreateTag) {
                    Text(
                        text = LinDoComposerCopy.ONLY_EXISTING_TAGS_ALLOWED.text,
                        color = palette.inkTertiary,
                        fontSize = 11.8.sp
                    )
                }
            }
        } else {
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                options.forEach { option ->
                    val checked = selected.any { it.equals(option.name, ignoreCase = true) }
                    val atLimit = !checked && selected.size >= limit
                    val unavailable = !checked && (option.disabled || atLimit)
                    val tagVisual = resolveOfficialTagVisual(option.name)
                    Row(
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(
                                if (checked) palette.brandGold.copy(alpha = 0.14f)
                                else palette.subtleSurface
                            )
                            .border(
                                width = 0.5.dp,
                                color = if (checked) palette.brandGold.copy(alpha = 0.55f) else palette.hairline,
                                shape = CircleShape
                            )
                            .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                            .selectable(
                                selected = checked,
                                enabled = enabled,
                                role = Role.Checkbox
                            ) { onOptionClick(option, checked) }
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp)
                    ) {
                        if (tagVisual != null) {
                            Icon(
                                imageVector = tagVisual.first,
                                contentDescription = null,
                                modifier = Modifier.size(12.5.dp),
                                tint = if (unavailable) palette.inkTertiary.copy(alpha = 0.45f) else tagVisual.second
                            )
                        } else {
                            Icon(
                                imageVector = LinDoIcons.FaTag,
                                contentDescription = null,
                                modifier = Modifier.size(11.dp),
                                tint = when {
                                    checked -> palette.brandGold
                                    unavailable -> palette.inkTertiary.copy(alpha = 0.45f)
                                    else -> palette.inkTertiary
                                }
                            )
                        }
                        Text(
                            text = option.name,
                            color = when {
                                checked -> palette.brandGold
                                unavailable -> palette.inkTertiary.copy(alpha = 0.6f)
                                else -> palette.inkPrimary
                            },
                            fontWeight = if (checked) FontWeight.Bold else FontWeight.Medium,
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        if (checked) {
                            Icon(
                                imageVector = LinDoIcons.Check,
                                contentDescription = LinDoCommonCopy.SELECTED.text,
                                modifier = Modifier.size(13.5.dp),
                                tint = palette.brandGold
                            )
                        } else if (option.count != null && option.count > 0) {
                            Text(
                                text = formatTagTopicCount(option.count),
                                color = palette.inkTertiary.copy(alpha = if (unavailable) 0.5f else 1f),
                                fontSize = 11.sp
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun ComposerQuickRecommendedTagsRow(
    options: List<ComposerTagOption>,
    selected: List<String>,
    enabled: Boolean,
    onQuickAdd: (ComposerTagOption) -> Unit,
    onOpenMore: () -> Unit
) {
    val palette = LocalPalette.current
    val quickOptions = remember(options, selected) {
        val selectedLower = selected.map { it.lowercase() }.toSet()
        options.filter { !it.disabled && it.name.lowercase() !in selectedLower }.take(7)
    }
    if (quickOptions.isEmpty()) return

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 16.dp)
            .padding(bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Text(
            text = LinDoComposerCopy.QUICK_TAGS_PREFIX.text,
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
            color = palette.inkTertiary
        )
        quickOptions.forEach { option ->
            val tagVisual = remember(option.name) { resolveOfficialTagVisual(option.name) }
            Row(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(palette.subtleSurface)
                    .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                    .clickable(enabled = enabled) { onQuickAdd(option) }
                    .padding(horizontal = 9.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                if (tagVisual != null) {
                    Icon(tagVisual.first, null, Modifier.size(11.dp), tint = tagVisual.second)
                } else {
                    Icon(LinDoIcons.FaTag, null, Modifier.size(10.dp), tint = palette.inkTertiary)
                }
                Text(
                    text = option.name,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    color = palette.inkSecondary,
                    maxLines = 1
                )
            }
        }
        Text(
            text = LinDoComposerCopy.MORE_TAGS_LABEL.text,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Medium,
            color = palette.brandGold,
            modifier = Modifier
                .clip(CircleShape)
                .pointerHoverIcon(androidx.compose.ui.input.pointer.PointerIcon.Hand)
                .clickable(enabled = enabled, onClick = onOpenMore)
                .padding(horizontal = 6.dp, vertical = 4.dp)
        )
    }
}

private fun formatTagTopicCount(count: Int): String = when {
    count >= 10_000 -> String.format("%.1fw", count / 10_000.0)
    count >= 1_000 -> String.format("%.1fk", count / 1_000.0)
    else -> count.toString()
}
