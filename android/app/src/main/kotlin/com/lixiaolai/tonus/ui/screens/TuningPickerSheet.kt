package com.lixiaolai.tonus.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Clear
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.lixiaolai.tonus.core.TuningPresetModel
import com.lixiaolai.tonus.data.CATEGORY_ORDER
import com.lixiaolai.tonus.data.CUSTOM_INSTRUMENT_IDS
import com.lixiaolai.tonus.data.CustomTuningDraft
import com.lixiaolai.tonus.data.MAX_CUSTOM_MIDI
import com.lixiaolai.tonus.data.MAX_CUSTOM_NAME_LEN
import com.lixiaolai.tonus.data.MAX_CUSTOM_STRINGS
import com.lixiaolai.tonus.data.MIN_CUSTOM_MIDI
import com.lixiaolai.tonus.data.allCatalogPresets
import com.lixiaolai.tonus.data.blankDraftForInstrument
import com.lixiaolai.tonus.data.buildPresetChipGroups
import com.lixiaolai.tonus.data.customTunings
import com.lixiaolai.tonus.data.deleteCustomTuning
import com.lixiaolai.tonus.data.duplicatePresetToDraft
import com.lixiaolai.tonus.data.ensureOutputEngine
import com.lixiaolai.tonus.data.localizedCategoryName
import com.lixiaolai.tonus.data.localizedFamilyName
import com.lixiaolai.tonus.data.localizedInstrumentName
import com.lixiaolai.tonus.data.localizedPresetName
import com.lixiaolai.tonus.data.localizedVariantName
import com.lixiaolai.tonus.data.presetCategoryOf
import com.lixiaolai.tonus.data.presetFamilyOf
import com.lixiaolai.tonus.data.presetVariantOf
import com.lixiaolai.tonus.data.saveCustomTuning
import com.lixiaolai.tonus.data.searchCatalogPresets
import com.lixiaolai.tonus.data.selectTuningPreset
import com.lixiaolai.tonus.data.TonusStore
import com.lixiaolai.tonus.data.tuningFamilies
import com.lixiaolai.tonus.data.variantsForFamily
import com.lixiaolai.tonus.ui.theme.LocalTonusExtraColors
import com.lixiaolai.tonus.ui.theme.TonusTokens

private enum class PickerLevel { FAMILIES, FAMILY, CUSTOM_EDITOR }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TuningPickerModalSheet(
    store: TonusStore,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
    ) {
        TuningPickerContent(
            store = store,
            onDismiss = onDismiss,
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 680.dp)
                .padding(bottom = TonusTokens.spaceLG),
        )
    }
}

@Composable
fun TuningPickerContent(
    store: TonusStore,
    onDismiss: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    var level by remember { mutableStateOf(PickerLevel.FAMILIES) }
    var searchQuery by remember { mutableStateOf("") }
    var selectedFamilyId by remember { mutableStateOf("guitar") }
    var selectedVariant by remember { mutableStateOf("6-string") }
    var expandedCategories by remember { mutableStateOf(setOf("standard")) }
    var draft by remember { mutableStateOf<CustomTuningDraft?>(null) }

    val openFamily: (String) -> Unit = { famId ->
        if (famId == "chromatic") {
            val chr = store.presets.firstOrNull { it.instrument == "chromatic" || it.id == "chromatic" }
            if (chr != null) {
                store.selectTuningPreset(chr.id)
                onDismiss?.invoke()
            }
        } else {
            selectedFamilyId = famId
            level = PickerLevel.FAMILY
            val active = store.currentPreset
            val variants = store.variantsForFamily(famId)
            if (active != null && presetFamilyOf(active) == famId) {
                val activeVar = presetVariantOf(active)
                selectedVariant = if (activeVar in variants) activeVar else variants.firstOrNull().orEmpty()
                val activeCat = presetCategoryOf(active)
                expandedCategories = if (activeCat == "standard") setOf("standard") else setOf("standard", activeCat)
            } else {
                selectedVariant = variants.firstOrNull().orEmpty()
                expandedCategories = setOf("standard")
            }
        }
    }

    val openEditor: (CustomTuningDraft) -> Unit = { nextDraft ->
        draft = nextDraft
        selectedFamilyId = "custom"
        level = PickerLevel.CUSTOM_EDITOR
    }

    Column(modifier = modifier) {
        val headerTitle = when (level) {
            PickerLevel.FAMILIES -> store.t("tuningPicker", "allInstruments", "All Instruments")
            PickerLevel.FAMILY -> {
                val fam = store.tuningFamilies.firstOrNull { it.id == selectedFamilyId }
                if (fam != null) store.localizedFamilyName(fam) else selectedFamilyId
            }
            PickerLevel.CUSTOM_EDITOR -> {
                if (draft?.id != null) store.t("customTuning", "editTitle", "Edit Custom Tuning")
                else store.t("customTuning", "newTitle", "New Custom Tuning")
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceXS),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            if (level != PickerLevel.FAMILIES) {
                IconButton(
                    onClick = {
                        level = if (level == PickerLevel.CUSTOM_EDITOR) PickerLevel.FAMILY else PickerLevel.FAMILIES
                    },
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(
                        Icons.AutoMirrored.Rounded.ArrowBack,
                        contentDescription = store.t("tuningPicker", "allInstruments", "All Instruments"),
                    )
                }
            } else {
                Icon(Icons.Rounded.Tune, contentDescription = null, modifier = Modifier.padding(start = TonusTokens.spaceSM))
            }
            Text(
                text = headerTitle,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(horizontal = TonusTokens.spaceSM),
            )
            if (onDismiss != null) {
                IconButton(onClick = onDismiss, modifier = Modifier.size(TonusTokens.touchMin)) {
                    Icon(Icons.Rounded.Close, contentDescription = store.t("customTuning", "cancel", "Close"))
                }
            }
        }

        HorizontalDivider() // faber-allow: semantic-separator

        when (level) {
            PickerLevel.FAMILIES -> {
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    singleLine = true,
                    leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null) },
                    trailingIcon = if (searchQuery.isNotEmpty()) {
                        {
                            IconButton(onClick = { searchQuery = "" }) {
                                Icon(Icons.Rounded.Clear, contentDescription = store.t("tuningPicker", "clearSearch", "Clear Search"))
                            }
                        }
                    } else null,
                    placeholder = {
                        Text(
                            store.t("tuningPicker", "searchPlaceholder", "Search instruments, tunings, or notes…"),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                )

                val q = searchQuery.trim()
                if (q.isNotEmpty()) {
                    val matched = store.searchCatalogPresets(q)
                    if (matched.isEmpty()) {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(TonusTokens.spaceXL),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                        ) {
                            Text(store.t("tuningPicker", "noResults", "No matching tunings"), style = MaterialTheme.typography.titleSmall)
                            OutlinedButton(onClick = { searchQuery = "" }) {
                                Text(store.t("tuningPicker", "clearSearch", "Clear Search"))
                            }
                        }
                    } else {
                        LazyColumn(
                            contentPadding = PaddingValues(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                        ) {
                            items(matched, key = { it.id }) { preset ->
                                PickerPresetRow(
                                    store = store,
                                    preset = preset,
                                    isActive = preset.id == store.selectedPresetId,
                                    onSelect = {
                                        store.selectTuningPreset(preset.id)
                                        onDismiss?.invoke()
                                    },
                                    onDuplicateOrEdit = {
                                        if (preset.isCustom == true) {
                                            openEditor(
                                                CustomTuningDraft(
                                                    id = preset.id,
                                                    name = preset.name.en.ifEmpty { preset.shortName },
                                                    instrument = preset.instrument,
                                                    pairedCourses = preset.pairedCourses,
                                                    midis = preset.strings.map { it.midi },
                                                )
                                            )
                                        } else {
                                            openEditor(store.duplicatePresetToDraft(preset))
                                        }
                                    },
                                )
                            }
                        }
                    }
                } else {
                    val activePreset = store.currentPreset
                    val activeFamily = activePreset?.let { presetFamilyOf(it) } ?: "guitar"
                    val sortedFamilies = store.tuningFamilies.sortedBy { it.sortOrder }
                    LazyColumn(
                        contentPadding = PaddingValues(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                        verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                    ) {
                        items(sortedFamilies, key = { it.id }) { fam ->
                            val count = if (fam.id == "custom") {
                                store.customTunings.size
                            } else {
                                store.presets.count { presetFamilyOf(it) == fam.id }
                            }
                            val countLabel = if (fam.id == "custom" && count == 0) {
                                store.t("tuningPicker", "customCountEmpty", "Create your own")
                            } else {
                                store.t("tuningPicker", "presetsCount", "%d tunings").replace("%d", count.toString())
                            }
                            val isActive = fam.id == activeFamily
                            val cs = MaterialTheme.colorScheme
                            val extra = LocalTonusExtraColors.current
                            Surface(
                                shape = RoundedCornerShape(TonusTokens.radiusMD),
                                color = if (isActive) cs.secondaryContainer else cs.surfaceContainerHigh,
                                border = if (isActive) BorderStroke(TonusTokens.cardBorder, extra.accentBright) else null,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = TonusTokens.touchMin)
                                    .clickable(role = Role.Button) { openFamily(fam.id) },
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = TonusTokens.spaceLG, vertical = TonusTokens.spaceMD),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Text(
                                        text = store.localizedFamilyName(fam),
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = if (isActive) cs.onSecondaryContainer else cs.onSurface,
                                        modifier = Modifier.weight(1f),
                                    )
                                    Text(
                                        text = countLabel,
                                        style = MaterialTheme.typography.labelMedium,
                                        color = if (isActive) extra.accentBright else cs.onSurfaceVariant,
                                    )
                                    Spacer(Modifier.width(TonusTokens.spaceXS))
                                    Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = cs.onSurfaceVariant)
                                }
                            }
                        }
                        item(key = "all-included-footer") {
                            Text(
                                text = store.t("tuningPicker", "allIncludedFooter", "All instruments & tunings included"),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = TonusTokens.spaceSM),
                            )
                        }
                    }
                }
            }

            PickerLevel.FAMILY -> {
                if (selectedFamilyId == "custom") {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                        verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                    ) {
                        Button(
                            onClick = { openEditor(blankDraftForInstrument("guitar")) },
                            modifier = Modifier.fillMaxWidth().heightIn(min = TonusTokens.touchMin),
                        ) {
                            Icon(Icons.Rounded.Add, contentDescription = null)
                            Spacer(Modifier.width(TonusTokens.spaceXS))
                            Text(store.t("customTuning", "newButton", "New Custom Tuning"))
                        }
                        if (store.customTunings.isEmpty()) {
                            Column(
                                modifier = Modifier.fillMaxWidth().padding(TonusTokens.spaceXL),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
                            ) {
                                Text(store.t("customTuning", "emptyTitle", "No Custom Tunings Yet"), style = MaterialTheme.typography.titleSmall)
                                Text(
                                    store.t("customTuning", "emptyDesc", "Create a custom tuning with 1–12 strings, or customize any built-in preset."),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        } else {
                            LazyColumn(verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM)) {
                                items(store.customTunings, key = { it.id }) { custom ->
                                    PickerPresetRow(
                                        store = store,
                                        preset = custom,
                                        isActive = custom.id == store.selectedPresetId,
                                        onSelect = {
                                            store.selectTuningPreset(custom.id)
                                            onDismiss?.invoke()
                                        },
                                        onDuplicateOrEdit = {
                                            openEditor(
                                                CustomTuningDraft(
                                                    id = custom.id,
                                                    name = custom.name.en.ifEmpty { custom.shortName },
                                                    instrument = custom.instrument,
                                                    pairedCourses = custom.pairedCourses,
                                                    midis = custom.strings.map { it.midi },
                                                )
                                            )
                                        },
                                    )
                                }
                            }
                        }
                    }
                } else {
                    val famPresets = store.presets.filter { presetFamilyOf(it) == selectedFamilyId }
                    val variants = store.variantsForFamily(selectedFamilyId)
                    val activeVariant = if (selectedVariant in variants) selectedVariant else variants.firstOrNull().orEmpty()
                    val varPresets = if (activeVariant.isNotEmpty()) {
                        famPresets.filter { presetVariantOf(it) == activeVariant }
                    } else {
                        famPresets
                    }

                    if (variants.size > 1) {
                        @OptIn(ExperimentalLayoutApi::class)
                        FlowRow(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
                        ) {
                            variants.forEach { v ->
                                FilterChip(
                                    selected = v == activeVariant,
                                    onClick = {
                                        selectedVariant = v
                                        val active = store.currentPreset
                                        expandedCategories = if (active != null && presetVariantOf(active) == v && presetCategoryOf(active) != "standard") {
                                            setOf("standard", presetCategoryOf(active))
                                        } else {
                                            setOf("standard")
                                        }
                                    },
                                    label = { Text(store.localizedVariantName(v), maxLines = 1, softWrap = false) },
                                )
                            }
                        }
                    }

                    LazyColumn(
                        contentPadding = PaddingValues(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                        verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                    ) {
                        CATEGORY_ORDER.forEach { cat ->
                            val rows = varPresets.filter { presetCategoryOf(it) == cat }
                            if (rows.isNotEmpty()) {
                                if (cat == "standard") {
                                    item(key = "hdr-$cat") {
                                        Text(
                                            text = store.localizedCategoryName(cat),
                                            style = MaterialTheme.typography.labelLarge,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.padding(vertical = TonusTokens.spaceXS),
                                        )
                                    }
                                    items(rows, key = { it.id }) { preset ->
                                        PickerPresetRow(
                                            store = store,
                                            preset = preset,
                                            isActive = preset.id == store.selectedPresetId,
                                            onSelect = {
                                                store.selectTuningPreset(preset.id)
                                                onDismiss?.invoke()
                                            },
                                            onDuplicateOrEdit = { openEditor(store.duplicatePresetToDraft(preset)) },
                                        )
                                    }
                                } else {
                                    val expanded = cat in expandedCategories
                                    item(key = "collapse-$cat") {
                                        Surface(
                                            shape = RoundedCornerShape(TonusTokens.radiusSM),
                                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .heightIn(min = TonusTokens.touchMin)
                                                .clickable(role = Role.Button) {
                                                    expandedCategories = if (expanded) expandedCategories - cat else expandedCategories + cat
                                                },
                                        ) {
                                            Row(
                                                modifier = Modifier.padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
                                                verticalAlignment = Alignment.CenterVertically,
                                                horizontalArrangement = Arrangement.SpaceBetween,
                                            ) {
                                                Text(
                                                    text = "${store.localizedCategoryName(cat)} · ${rows.size}",
                                                    style = MaterialTheme.typography.titleSmall,
                                                    fontWeight = FontWeight.SemiBold,
                                                )
                                                Icon(
                                                    if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                                                    contentDescription = null,
                                                )
                                            }
                                        }
                                    }
                                    if (expanded) {
                                        items(rows, key = { it.id }) { preset ->
                                            PickerPresetRow(
                                                store = store,
                                                preset = preset,
                                                isActive = preset.id == store.selectedPresetId,
                                                onSelect = {
                                                    store.selectTuningPreset(preset.id)
                                                    onDismiss?.invoke()
                                                },
                                                onDuplicateOrEdit = { openEditor(store.duplicatePresetToDraft(preset)) },
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            PickerLevel.CUSTOM_EDITOR -> {
                val curDraft = draft ?: blankDraftForInstrument("guitar")
                CustomTuningEditorContent(
                    store = store,
                    draft = curDraft,
                    onDraftChange = { draft = it },
                    onSaved = { onDismiss?.invoke() },
                    onDeleted = {
                        draft = null
                        level = PickerLevel.FAMILY
                        selectedFamilyId = "custom"
                    },
                    onCancel = {
                        draft = null
                        level = PickerLevel.FAMILY
                        selectedFamilyId = "custom"
                    },
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PickerPresetRow(
    store: TonusStore,
    preset: TuningPresetModel,
    isActive: Boolean,
    onSelect: () -> Unit,
    onDuplicateOrEdit: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val extra = LocalTonusExtraColors.current
    val chips = store.buildPresetChipGroups(preset)

    Surface(
        shape = RoundedCornerShape(TonusTokens.radiusMD),
        color = if (isActive) cs.secondaryContainer else cs.surfaceContainerHigh,
        border = if (isActive) BorderStroke(TonusTokens.cardBorder, extra.accentBright) else null,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = TonusTokens.touchMin)
            .clickable(role = Role.Button, onClick = onSelect),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceSM),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
        ) {
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
                ) {
                    Text(
                        text = store.localizedPresetName(preset),
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (isActive) cs.onSecondaryContainer else cs.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (isActive) {
                        Icon(
                            Icons.Rounded.Check,
                            contentDescription = null,
                            tint = extra.accentBright,
                            modifier = Modifier.size(TonusTokens.iconSmall),
                        )
                    }
                }
                if (chips.isNotEmpty()) {
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
                        verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
                    ) {
                        chips.forEach { grp ->
                            Surface(
                                shape = RoundedCornerShape(TonusTokens.radiusXS),
                                color = cs.surfaceContainerLow,
                                border = BorderStroke(1.dp, cs.outlineVariant),
                            ) {
                                val text = if (grp.isPaired) {
                                    grp.items.joinToString("|") { it.text }
                                } else {
                                    grp.items.first().text
                                }
                                Text(
                                    text = text,
                                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                                    fontWeight = FontWeight.SemiBold,
                                    color = cs.onSurface,
                                    modifier = Modifier.padding(horizontal = TonusTokens.spaceTight, vertical = TonusTokens.spaceHair),
                                )
                            }
                        }
                    }
                }
            }
            if (preset.instrument != "chromatic") {
                IconButton(
                    onClick = onDuplicateOrEdit,
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(
                        if (preset.isCustom == true) Icons.Rounded.Edit else Icons.Rounded.ContentCopy,
                        contentDescription = store.t("tuningPicker", "customize", "Customize…"),
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CustomTuningEditorContent(
    store: TonusStore,
    draft: CustomTuningDraft,
    onDraftChange: (CustomTuningDraft) -> Unit,
    onSaved: () -> Unit,
    onDeleted: () -> Unit,
    onCancel: () -> Unit,
) {
    var askDelete by remember { mutableStateOf(false) }
    val evenCount = draft.midis.size in setOf(6, 8, 12)

    if (askDelete && draft.id != null) {
        AlertDialog(
            onDismissRequest = { askDelete = false },
            title = { Text(store.t("customTuning", "deleteConfirmTitle", "Delete Custom Tuning?")) },
            text = {
                Text(
                    store.t("customTuning", "deleteConfirmMessage", "Remove \"%@\" from your custom tunings?")
                        .replace("%@", draft.name)
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        askDelete = false
                        store.deleteCustomTuning(draft.id)
                        onDeleted()
                    }
                ) {
                    Text(store.t("customTuning", "delete", "Delete"), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { askDelete = false }) {
                    Text(store.t("customTuning", "cancel", "Cancel"))
                }
            },
        )
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(TonusTokens.spaceMD),
        verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceMD),
    ) {
        draft.error?.let { err ->
            Text(text = err, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }

        OutlinedTextField(
            value = draft.name,
            onValueChange = { next ->
                onDraftChange(draft.copy(name = next.take(MAX_CUSTOM_NAME_LEN), error = null))
            },
            singleLine = true,
            label = { Text(store.t("customTuning", "nameLabel", "Name")) },
            placeholder = { Text(store.t("customTuning", "namePlaceholder", "e.g. Open Dsus4")) },
            modifier = Modifier.fillMaxWidth(),
        )

        Text(
            text = store.t("customTuning", "instrumentLabel", "Instrument"),
            style = MaterialTheme.typography.labelLarge,
        )
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
        ) {
            CUSTOM_INSTRUMENT_IDS.forEach { inst ->
                FilterChip(
                    selected = draft.instrument == inst,
                    onClick = { onDraftChange(draft.copy(instrument = inst)) },
                    label = { Text(store.localizedInstrumentName(inst), maxLines = 1, softWrap = false) },
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = store.t("customTuning", "stringsLabel", "Strings"),
                style = MaterialTheme.typography.labelLarge,
            )
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
            ) {
                IconButton(
                    onClick = {
                        if (draft.midis.size > 1) {
                            val nextMidis = draft.midis.dropLast(1)
                            onDraftChange(
                                draft.copy(
                                    midis = nextMidis,
                                    pairedCourses = draft.pairedCourses && nextMidis.size in setOf(6, 8, 12),
                                )
                            )
                        }
                    },
                    enabled = draft.midis.size > 1,
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(Icons.Rounded.Remove, contentDescription = "Remove string")
                }
                Text(
                    text = "${draft.midis.size}",
                    style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace),
                )
                IconButton(
                    onClick = {
                        if (draft.midis.size < MAX_CUSTOM_STRINGS) {
                            val nextMidi = (draft.midis.lastOrNull() ?: 60) + 4
                            onDraftChange(draft.copy(midis = draft.midis + nextMidi.coerceAtMost(MAX_CUSTOM_MIDI)))
                        }
                    },
                    enabled = draft.midis.size < MAX_CUSTOM_STRINGS,
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(Icons.Rounded.Add, contentDescription = "Add string")
                }
            }
        }

        if (evenCount) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f).padding(end = TonusTokens.spaceSM)) {
                    Text(store.t("customTuning", "pairedCourses", "Paired Courses"), style = MaterialTheme.typography.titleSmall)
                    Text(
                        store.t("customTuning", "pairedCoursesDesc", "Group adjacent strings into 2-string courses"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = draft.pairedCourses,
                    onCheckedChange = { onDraftChange(draft.copy(pairedCourses = it)) },
                )
            }
        }

        draft.midis.forEachIndexed { idx, midi ->
            val noteName = "${store.spelledNoteName(midi)}${Math.floorDiv(midi, 12) - 1}"
            Surface(
                shape = RoundedCornerShape(TonusTokens.radiusSM),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = TonusTokens.spaceMD, vertical = TonusTokens.spaceXS),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
                ) {
                    Text(
                        text = "#${draft.midis.size - idx}",
                        style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        text = noteName,
                        style = MaterialTheme.typography.titleSmall.copy(fontFamily = FontFamily.Monospace),
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(
                        onClick = {
                            if (midi > MIN_CUSTOM_MIDI) {
                                val next = draft.midis.toMutableList().apply { set(idx, midi - 1) }
                                onDraftChange(draft.copy(midis = next))
                            }
                        },
                        enabled = midi > MIN_CUSTOM_MIDI,
                        modifier = Modifier.size(TonusTokens.touchMin),
                    ) {
                        Icon(Icons.Rounded.Remove, contentDescription = store.t("customTuning", "noteDown", "Lower semitone"))
                    }
                    IconButton(
                        onClick = {
                            if (midi < MAX_CUSTOM_MIDI) {
                                val next = draft.midis.toMutableList().apply { set(idx, midi + 1) }
                                onDraftChange(draft.copy(midis = next))
                            }
                        },
                        enabled = midi < MAX_CUSTOM_MIDI,
                        modifier = Modifier.size(TonusTokens.touchMin),
                    ) {
                        Icon(Icons.Rounded.Add, contentDescription = store.t("customTuning", "noteUp", "Raise semitone"))
                    }
                    IconButton(
                        onClick = {
                            if (store.ensureOutputEngine()) {
                                store.audioBackend.triggerPluck(midi, store.stringMaterial.code)
                            }
                        },
                        modifier = Modifier.size(TonusTokens.touchMin),
                    ) {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = store.t("customTuning", "playTone", "Play Reference Tone"))
                    }
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM),
        ) {
            Button(
                onClick = {
                    val res = store.saveCustomTuning(draft)
                    res.onSuccess { onSaved() }.onFailure { err ->
                        onDraftChange(draft.copy(error = err.message ?: "Invalid custom tuning"))
                    }
                },
                modifier = Modifier.weight(1f).heightIn(min = TonusTokens.touchMin),
            ) {
                Text(store.t("customTuning", "saveAndTune", "Save & Tune"))
            }
            if (draft.id != null) {
                IconButton(
                    onClick = {
                        onDraftChange(draft.copy(id = null, name = "${draft.name} (Copy)".take(MAX_CUSTOM_NAME_LEN)))
                    },
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(Icons.Rounded.ContentCopy, contentDescription = store.t("customTuning", "duplicate", "Duplicate"))
                }
                IconButton(
                    onClick = { askDelete = true },
                    modifier = Modifier.size(TonusTokens.touchMin),
                ) {
                    Icon(Icons.Rounded.Delete, contentDescription = store.t("customTuning", "delete", "Delete"), tint = MaterialTheme.colorScheme.error)
                }
            }
            OutlinedButton(
                onClick = onCancel,
                modifier = Modifier.heightIn(min = TonusTokens.touchMin),
            ) {
                Text(store.t("customTuning", "cancel", "Cancel"))
            }
        }
    }
}
