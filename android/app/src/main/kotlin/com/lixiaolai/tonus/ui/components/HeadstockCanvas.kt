package com.lixiaolai.tonus.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lixiaolai.tonus.R
import com.lixiaolai.tonus.core.TonusHeadstockStyle
import com.lixiaolai.tonus.core.TonusSignalKind
import com.lixiaolai.tonus.core.TuningPresetModel
import com.lixiaolai.tonus.core.TuningStringDef
import com.lixiaolai.tonus.data.TonusStore
import com.lixiaolai.tonus.data.buildPresetChipGroups
import com.lixiaolai.tonus.data.localizedInstrumentName
import com.lixiaolai.tonus.data.pluckString
import com.lixiaolai.tonus.data.syncEngine
import com.lixiaolai.tonus.ui.theme.LocalTonusExtraColors
import com.lixiaolai.tonus.ui.theme.TonusStudioColors
import com.lixiaolai.tonus.ui.theme.TonusTokens
import com.lixiaolai.tonus.ui.theme.contrastInkOn

private data class PegPoint(val postX: Float, val postY: Float, val knobX: Float, val knobY: Float)

private enum class HeadstockPhotoKind(
    val resId: Int,
    val studioBg: Color,
    val dialDp: Dp,
    val leftPoints: List<PegPoint>,
    val rightPoints: List<PegPoint>,
) {
    ACOUSTIC(
        R.drawable.headstock_acoustic, TonusStudioColors.bgAcoustic, 40.dp,
        listOf(PegPoint(37.8f, 25.0f, 20.5f, 25.0f), PegPoint(39.0f, 43.3f, 21.5f, 43.3f), PegPoint(39.2f, 61.5f, 22.5f, 61.5f)),
        listOf(PegPoint(63.5f, 25.0f, 81.5f, 25.0f), PegPoint(62.4f, 43.3f, 80.5f, 43.3f), PegPoint(62.2f, 61.5f, 79.5f, 61.5f)),
    ),
    CLASSICAL(
        R.drawable.headstock_classical, TonusStudioColors.bgClassical, 40.dp,
        listOf(PegPoint(40.5f, 33.8f, 19.5f, 33.8f), PegPoint(40.5f, 48.2f, 19.9f, 48.2f), PegPoint(41.2f, 62.8f, 20.5f, 62.8f)),
        listOf(PegPoint(60.5f, 33.8f, 82.6f, 33.8f), PegPoint(60.5f, 48.2f, 81.9f, 48.2f), PegPoint(60.2f, 62.8f, 81.2f, 62.8f)),
    ),
    MINIMAL(
        R.drawable.headstock_minimal, TonusStudioColors.bgMinimal, 40.dp,
        listOf(PegPoint(38.0f, 27.0f, 20.0f, 27.0f), PegPoint(38.4f, 43.6f, 20.6f, 43.6f), PegPoint(38.0f, 60.3f, 20.0f, 60.3f)),
        listOf(PegPoint(63.0f, 27.0f, 80.9f, 27.0f), PegPoint(62.4f, 43.6f, 80.4f, 43.6f), PegPoint(62.8f, 60.3f, 80.6f, 60.3f)),
    ),
    ELECTRIC(
        R.drawable.headstock_electric, TonusStudioColors.bgElectric, 34.dp,
        listOf(
            PegPoint(56.5f, 15.2f, 40.0f, 15.2f), PegPoint(53.0f, 25.0f, 35.6f, 25.0f), PegPoint(49.2f, 35.2f, 32.0f, 35.2f),
            PegPoint(45.2f, 45.4f, 28.5f, 45.4f), PegPoint(41.2f, 55.5f, 25.0f, 55.5f), PegPoint(37.2f, 65.5f, 21.4f, 65.5f),
        ),
        emptyList(),
    ),
    BASS(
        R.drawable.headstock_bass, TonusStudioColors.bgBass, 42.dp,
        listOf(
            PegPoint(54.4f, 20.6f, 31.9f, 20.6f), PegPoint(49.4f, 36.2f, 27.2f, 36.2f),
            PegPoint(44.5f, 51.8f, 22.6f, 51.8f), PegPoint(39.5f, 67.5f, 17.4f, 67.5f),
        ),
        emptyList(),
    ),
    UKULELE(
        R.drawable.headstock_ukulele, TonusStudioColors.bgUkulele, 40.dp,
        listOf(PegPoint(37.2f, 28.5f, 17.8f, 28.5f), PegPoint(38.2f, 57.0f, 18.8f, 57.0f)),
        listOf(PegPoint(63.0f, 28.5f, 82.2f, 28.5f), PegPoint(62.0f, 57.0f, 81.2f, 57.0f)),
    );
}

private fun resolvePhotoKind(preset: TuningPresetModel?, style: TonusHeadstockStyle): HeadstockPhotoKind? {
    if (preset == null || preset.headstockType == "none" || preset.strings.isEmpty()) return null
    if (preset.instrument == "bass" && preset.headstockType == "4inline" && preset.strings.size == 4) return HeadstockPhotoKind.BASS
    if (preset.instrument == "ukulele" && preset.headstockType == "2x2" && preset.strings.size == 4) return HeadstockPhotoKind.UKULELE
    val is6StringGuitar = preset.instrument == "guitar" &&
        !preset.pairedCourses &&
        preset.strings.size == 6 &&
        (preset.headstockType == "3x3" || preset.headstockType == "6inline")
    if (!is6StringGuitar) return null
    return when (style) {
        TonusHeadstockStyle.ELECTRIC -> HeadstockPhotoKind.ELECTRIC
        TonusHeadstockStyle.CLASSICAL -> HeadstockPhotoKind.CLASSICAL
        TonusHeadstockStyle.MINIMAL -> HeadstockPhotoKind.MINIMAL
        TonusHeadstockStyle.ACOUSTIC -> HeadstockPhotoKind.ACOUSTIC
    }
}

private data class MappedPhotoPeg(val index: Int, val def: TuningStringDef, val point: PegPoint)

private fun mapPhotoPegs(preset: TuningPresetModel, kind: HeadstockPhotoKind, leftHanded: Boolean): List<MappedPhotoPeg> {
    fun mirror(pt: PegPoint) = if (leftHanded) PegPoint(100f - pt.postX, pt.postY, 100f - pt.knobX, pt.knobY) else pt
    val indexed = preset.strings.mapIndexed { idx, def -> idx to def }
    val leftStrs: List<Pair<Int, TuningStringDef>>
    val rightStrs: List<Pair<Int, TuningStringDef>>
    if (kind == HeadstockPhotoKind.ELECTRIC || kind == HeadstockPhotoKind.BASS) {
        leftStrs = indexed.sortedBy { if (it.second.stringNumber > 0) it.second.stringNumber else preset.strings.size - it.first }
        rightStrs = emptyList()
    } else {
        val byLeft = indexed.filter { it.second.side == "left" }.sortedByDescending { it.second.position }
        val byRight = indexed.filter { it.second.side != "left" }.sortedByDescending { it.second.position }
        if (byLeft.size == kind.leftPoints.size && byRight.size == kind.rightPoints.size) {
            leftStrs = byLeft; rightStrs = byRight
        } else {
            val desc = indexed.sortedByDescending { if (it.second.stringNumber > 0) it.second.stringNumber else preset.strings.size - it.first }
            val split = minOf(kind.leftPoints.size, desc.size)
            leftStrs = desc.take(split).reversed(); rightStrs = desc.drop(split)
        }
    }
    return buildList {
        leftStrs.forEachIndexed { i, (idx, def) -> if (i < kind.leftPoints.size) add(MappedPhotoPeg(idx, def, mirror(kind.leftPoints[i]))) }
        rightStrs.forEachIndexed { i, (idx, def) -> if (i < kind.rightPoints.size) add(MappedPhotoPeg(idx, def, mirror(kind.rightPoints[i]))) }
    }
}

private fun pegDisplayNote(store: TonusStore, preset: TuningPresetModel?, def: TuningStringDef): String {
    val note = store.spelledNoteName(def.midi)
    if (preset != null && (preset.pairedCourses || preset.strings.size >= 7)) {
        return "$note${Math.floorDiv(def.midi, 12) - 1}"
    }
    return if (preset?.instrument == "guitar" && def.stringNumber == 1 && note == "E") "e" else note
}

/**
 * Photorealistic bare-wood headstock ported verbatim from Apple `HeadstockView.swift`
 * for 6-string guitars (acoustic/classical/electric/minimal), 4-string bass, and 2x2 ukulele,
 * with left-handed mirroring, post halos, floating note dials, and procedural fallback for
 * 5/6-string bass and 7/8-string guitars.
 */
internal fun electricKnobCentersPct(): List<Pair<Float, Float>> =
    HeadstockPhotoKind.ELECTRIC.leftPoints.map { it.knobX to it.knobY }

internal fun computeSafePegHitDp(
    knobCentersPct: List<Pair<Float, Float>>,
    stageWidthDp: Float,
    stageHeightDp: Float,
    preferredHitDp: Float,
): Float {
    val minNeighborDistDp = knobCentersPct.indices.flatMap { i ->
        (i + 1 until knobCentersPct.size).map { j ->
            val dx = stageWidthDp * (knobCentersPct[i].first - knobCentersPct[j].first) / 100f
            val dy = stageHeightDp * (knobCentersPct[i].second - knobCentersPct[j].second) / 100f
            kotlin.math.hypot(dx, dy)
        }
    }.minOrNull() ?: Float.MAX_VALUE
    return preferredHitDp.coerceAtMost(minNeighborDistDp * 0.96f)
}

@Composable
fun HeadstockCard(store: TonusStore, modifier: Modifier = Modifier) {
    val extra = LocalTonusExtraColors.current
    val cs = MaterialTheme.colorScheme
    val preset = store.currentPreset
    val strings = preset?.strings.orEmpty()
    val style = store.headstockStyle
    val photoKind = resolvePhotoKind(preset, style)

    OutlinedCard(
        modifier = modifier,
        shape = RoundedCornerShape(TonusTokens.radiusLG),
        colors = CardDefaults.outlinedCardColors(containerColor = cs.surfaceContainerLow),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(TonusTokens.spaceXL),
            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceMD),
        ) {
            val headerTitle = when {
                preset == null -> store.t("headstock", style.id, style.id.replaceFirstChar { it.uppercase() })
                preset.instrument == "guitar" && photoKind != null -> store.t("headstock", style.id, style.id.replaceFirstChar { it.uppercase() })
                else -> store.localizedInstrumentName(preset.instrument)
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = headerTitle,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(end = TonusTokens.spaceSM),
                )
                FilterChip(
                    selected = store.autoMode,
                    onClick = { store.autoMode = !store.autoMode; store.syncEngine() },
                    label = {
                        Text(
                            text = if (store.autoMode) store.t("tuner", "autoMode", "Auto") else store.t("tuner", "manualMode", "Manual"),
                            maxLines = 1,
                            softWrap = false,
                        )
                    },
                )
            }

            if (strings.isEmpty() || preset == null) {
                Column(
                    modifier = Modifier.fillMaxWidth().height(TonusTokens.headstockMinHeight),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(store.t("instruments", "chromatic", "Chromatic"), style = MaterialTheme.typography.headlineSmall)
                    Text("C – B", style = MaterialTheme.typography.bodyLarge, color = cs.onSurfaceVariant)
                }
            } else if (photoKind != null) {
                val mappedPegs = mapPhotoPegs(preset, photoKind, store.leftHanded)
                Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    BoxWithConstraints(
                        contentAlignment = AbsoluteAlignment.TopLeft,
                        modifier = Modifier
                            .widthIn(max = TonusTokens.headstockMaxWidth)
                            .fillMaxWidth()
                            .aspectRatio(896f / 1200f)
                            .clip(RoundedCornerShape(TonusTokens.radiusLG))
                            .background(photoKind.studioBg)
                            .border(TonusTokens.cardBorder, TonusStudioColors.stageHighlight.copy(alpha = 0.14f), RoundedCornerShape(TonusTokens.radiusLG)),
                    ) {
                        val stageW = maxWidth
                        val stageH = maxHeight
                        Image(
                            painter = painterResource(id = photoKind.resId),
                            contentDescription = headerTitle,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize().graphicsLayer { scaleX = if (store.leftHanded) -1f else 1f },
                        )
                        Box(
                            modifier = Modifier.fillMaxSize().background(
                                Brush.radialGradient(
                                    0.56f to Color.Transparent,
                                    1.0f to TonusStudioColors.stageScrim.copy(alpha = 0.45f),
                                )
                            ),
                        )
                        val hitSize = computeSafePegHitDp(
                            knobCentersPct = mappedPegs.map { it.point.knobX to it.point.knobY },
                            stageWidthDp = stageW.value,
                            stageHeightDp = stageH.value,
                            preferredHitDp = maxOf(photoKind.dialDp, TonusTokens.touchMin).value,
                        ).dp
                        val dialDrawSize = photoKind.dialDp.coerceAtMost(hitSize)

                        mappedPegs.forEach { peg ->
                            val isSelected = !store.autoMode && store.selectedStringIndex == peg.index
                            val isMatched = store.frame.matchedStringIndex == peg.index && store.frame.signalState == TonusSignalKind.PITCH
                            val isTuned = store.tunedStrings.contains(peg.def.id)
                            if (isSelected || isMatched) {
                                val haloColor = if (isMatched && store.frame.inTune) extra.accentBright else if (isMatched) extra.flatIndicator else TonusStudioColors.stageHighlight
                                Box(
                                    modifier = Modifier
                                        .absoluteOffset(
                                            x = stageW * (peg.point.postX / 100f) - TonusTokens.postHaloSize / 2,
                                            y = stageH * (peg.point.postY / 100f) - TonusTokens.postHaloSize / 2,
                                        )
                                        .size(TonusTokens.postHaloSize)
                                        .border(TonusTokens.strokeMed, haloColor.copy(alpha = 0.92f), CircleShape),
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .absoluteOffset(
                                        x = stageW * (peg.point.knobX / 100f) - hitSize / 2,
                                        y = stageH * (peg.point.knobY / 100f) - hitSize / 2,
                                    )
                                    .size(hitSize)
                                    .clip(CircleShape)
                                    .clickable(role = Role.Button) { store.pluckString(peg.def, peg.index) }
                                    .semantics { contentDescription = "${peg.def.label}${peg.def.octave}" },
                                contentAlignment = Alignment.Center,
                            ) {
                                val ring = if (isMatched) extra.accentBright else if (isTuned) extra.dialTunedText else if (isSelected) TonusStudioColors.stageHighlight else TonusStudioColors.stageHighlight.copy(alpha = 0.55f)
                                val fill = if (isMatched && store.frame.inTune) extra.accentBright else if (isMatched) extra.flatIndicator else if (isSelected) TonusStudioColors.stageHighlight else TonusStudioColors.dialIdleBg
                                val textCol = when {
                                    isMatched && store.frame.inTune -> extra.onAccentBright
                                    isMatched -> contrastInkOn(extra.flatIndicator)
                                    isSelected -> TonusStudioColors.dialActiveText
                                    isTuned -> extra.dialTunedText
                                    else -> TonusStudioColors.dialIdleText
                                }
                                Box(
                                    modifier = Modifier
                                        .size(dialDrawSize)
                                        .clip(CircleShape)
                                        .background(fill)
                                        .border(if (isMatched || isSelected) 2.5.dp else 1.5.dp, ring, CircleShape),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    val pegNote = pegDisplayNote(store, preset, peg.def)
                                    Text(
                                        text = pegNote,
                                        fontSize = if (pegNote.length > 1) 12.sp else 14.sp,
                                        fontWeight = FontWeight.Bold,
                                        color = textCol,
                                    )
                                }
                            }
                        }
                    }
                }
            } else {
                CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                    ExtendedProceduralHeadstock(store = store, preset = preset, strings = strings)
                }
            }

            if (preset != null && preset.pairedCourses && strings.isNotEmpty()) {
                PairedCoursesBottomStrip(store = store, preset = preset)
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = store.t("tuner", "tapPegHint", "Tap peg to hear"),
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(end = TonusTokens.spaceSM),
                )
                if (strings.isNotEmpty()) {
                    Text(
                        text = "${store.tunedStrings.size}/${strings.size} ${store.t("tuner", "tunedProgress", "Tuned")}",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = extra.accentBright,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PairedCoursesBottomStrip(store: TonusStore, preset: TuningPresetModel) {
    val cs = MaterialTheme.colorScheme
    val extra = LocalTonusExtraColors.current
    val groups = store.buildPresetChipGroups(preset)
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM, Alignment.CenterHorizontally),
            verticalArrangement = Arrangement.spacedBy(TonusTokens.spaceXS),
        ) {
            groups.forEach { grp ->
                Surface(
                    shape = RoundedCornerShape(TonusTokens.radiusSM),
                    color = cs.surfaceContainer,
                    border = BorderStroke(TonusTokens.cardBorder, cs.outlineVariant),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        grp.items.forEachIndexed { subIdx, it ->
                            val isSel = !store.autoMode && store.selectedStringIndex == it.index
                            val isTuned = store.tunedStrings.contains(it.id)
                            Box(
                                modifier = Modifier
                                    .heightIn(min = 38.dp)
                                    .clickable(role = Role.Button) {
                                        val def = preset.strings.getOrNull(it.index) ?: return@clickable
                                        store.pluckString(def, it.index)
                                    }
                                    .background(if (isSel) cs.secondaryContainer else Color.Transparent)
                                    .padding(horizontal = TonusTokens.spaceSM, vertical = TonusTokens.spaceTight),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = it.text,
                                    style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                                    fontWeight = FontWeight.Bold,
                                    color = if (isSel) extra.accentBright else if (isTuned) cs.primary else cs.onSurface,
                                )
                            }
                            if (subIdx == 0 && grp.items.size > 1) {
                                Box(
                                    modifier = Modifier
                                        .size(width = TonusTokens.cardBorder, height = TonusTokens.spaceXL)
                                        .background(cs.outlineVariant),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ExtendedProceduralHeadstock(
    store: TonusStore,
    preset: TuningPresetModel,
    strings: List<TuningStringDef>,
) {
    val extra = LocalTonusExtraColors.current
    val cs = MaterialTheme.colorScheme
    val hs = preset.headstockType
    val isInline = hs == "4inline" || hs == "5inline" || hs == "6inline" ||
        (strings.size == 5 && hs != "4x1" && hs != "3x2") ||
        strings.all { it.side == "left" }
    val isScroll = preset.instrument in setOf("violin", "viola", "cello", "double_bass")
    val isBalalaika = hs == "2x1"
    val indexed = strings.mapIndexed { idx, def -> idx to def }
    val leftStrings = if (isInline) indexed.sortedByDescending { it.first } else indexed.filter { it.second.side == "left" }.sortedByDescending { it.second.position }
    val rightStrings = if (isInline) emptyList() else indexed.filter { it.second.side != "left" }.sortedByDescending { it.second.position }
    val leftPegs = if (store.leftHanded) rightStrings else leftStrings
    val rightPegs = if (store.leftHanded) leftStrings else rightStrings
    val compactPeg = strings.size >= 8

    // Keep physical peg columns aligned with Canvas string posts even in RTL UI locales.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(TonusTokens.spaceSM, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(if (compactPeg) TonusTokens.spaceXS else TonusTokens.spaceSM)) {
                leftPegs.forEach { (idx, def) -> PegButton(store, idx, def, compactPeg) }
            }
            val bodyColor = extra.headstockBody
            val trimColor = extra.headstockTrim
            val accentColor = cs.primary
            val accentBright = extra.accentBright
            val dimStringColor = cs.onSurface.copy(alpha = 0.42f)
            val nutColor = cs.onSurface.copy(alpha = 0.85f)
            val leftAsc = if (isInline) leftStrings.sortedBy { it.first } else leftStrings.sortedBy { it.second.position }
            val rightAsc = rightStrings.sortedBy { it.second.position }
            Canvas(modifier = Modifier.weight(1f).height(if (strings.size >= 10) 290.dp else TonusTokens.headstockMinHeight)) {
                val w = size.width; val h = size.height; val cx = w * 0.5f; val pad = 8.dp.toPx()
                val bodyPath = Path().apply {
                    if (isBalalaika) {
                        moveTo(cx - w * 0.20f, h - pad)
                        lineTo(pad + 6f, pad + 18f)
                        lineTo(w - pad - 6f, pad + 18f)
                        lineTo(cx + w * 0.20f, h - pad)
                        close()
                    } else if (isScroll) {
                        addRoundRect(androidx.compose.ui.geometry.RoundRect(cx - w * 0.26f, pad + 10f, cx + w * 0.26f, h - pad, CornerRadius(24.dp.toPx())))
                    } else {
                        addRoundRect(androidx.compose.ui.geometry.RoundRect(pad, pad, w - pad, h - pad, CornerRadius(14.dp.toPx())))
                    }
                }
                drawPath(bodyPath, color = bodyColor)
                drawPath(bodyPath, color = trimColor, style = Stroke(width = TonusTokens.strokeMed.toPx()))
                if (isScroll) {
                    drawCircle(trimColor, 14.dp.toPx(), Offset(cx, pad + 22.dp.toPx()), style = Stroke(width = TonusTokens.strokeMed.toPx()))
                }
                val nutTop = h - 24.dp.toPx(); val nutStart = 22.dp.toPx(); val nutSpan = (w - 44.dp.toPx()).coerceAtLeast(1f)
                val yMin = pad + 38.dp.toPx(); val yMax = nutTop - 28.dp.toPx(); val count = strings.size.coerceAtLeast(1)
                strings.forEachIndexed { i, sdef ->
                    val frac = if (count == 1) 0.5f else (if (store.leftHanded) count - 1 - i else i).toFloat() / (count - 1)
                    val xNut = nutStart + frac * nutSpan
                    val (t, xPost) = if (isInline) {
                        val li = leftAsc.indexOfFirst { it.first == i }.coerceAtLeast(0)
                        val tf = if (count <= 1) 0.5f else li.toFloat() / (count - 1)
                        val xs = pad + (w - pad * 2f) * (0.24f + tf * 0.08f)
                        tf to if (store.leftHanded) w - xs else xs
                    } else if (sdef.side == "left") {
                        val li = leftAsc.indexOfFirst { it.first == i }.coerceAtLeast(0)
                        (if (leftStrings.size <= 1) 0.5f else li.toFloat() / (leftStrings.size - 1)) to (cx + w * if (store.leftHanded) 0.20f else -0.20f)
                    } else {
                        val ri = rightAsc.indexOfFirst { it.first == i }.coerceAtLeast(0)
                        (if (rightStrings.size <= 1) 0.5f else ri.toFloat() / (rightStrings.size - 1)) to (cx + w * if (store.leftHanded) -0.20f else 0.20f)
                    }
                    val yPost = yMax - t * (yMax - yMin)
                    val isActive = store.frame.matchedStringIndex == i && store.frame.signalState == TonusSignalKind.PITCH
                    val col = if (isActive) accentBright else if (store.tunedStrings.contains(sdef.id)) accentColor else dimStringColor
                    drawLine(col, Offset(xNut, nutTop), Offset(xPost, yPost), (sdef.gauge * 0.45f).coerceAtLeast(1.1f).dp.toPx(), StrokeCap.Round)
                    drawCircle(if (isActive) accentBright else trimColor, if (compactPeg) 4.5.dp.toPx() else 6.dp.toPx(), Offset(xPost, yPost))
                }
                drawRoundRect(nutColor, Offset(14.dp.toPx(), nutTop), Size(w - 28.dp.toPx(), TonusTokens.nutHeight.toPx()), CornerRadius(4.dp.toPx()))
            }
            if (rightPegs.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(if (compactPeg) TonusTokens.spaceXS else TonusTokens.spaceSM)) {
                    rightPegs.forEach { (idx, def) -> PegButton(store, idx, def, compactPeg) }
                }
            }
        }
    }
}

@Composable
private fun PegButton(store: TonusStore, index: Int, def: TuningStringDef, compact: Boolean = false) {
    val extra = LocalTonusExtraColors.current
    val cs = MaterialTheme.colorScheme
    val isSelected = store.selectedStringIndex == index && !store.autoMode
    val isMatched = store.frame.matchedStringIndex == index && store.frame.signalState == TonusSignalKind.PITCH
    val isTuned = store.tunedStrings.contains(def.id)
    val ring = if (isMatched) extra.accentBright else if (isTuned) cs.primary else if (isSelected) extra.accentBright else cs.outlineVariant
    val fill = if (isMatched || isTuned) cs.primary.copy(alpha = 0.22f) else cs.surfaceContainer
    val dialSize = if (compact) 36.dp else TonusTokens.pegButtonSize
    val noteText = pegDisplayNote(store, store.currentPreset, def)
    Box(
        modifier = Modifier
            .size(dialSize)
            .clip(CircleShape)
            .background(fill)
            .border(if (isMatched || isSelected) TonusTokens.strokeMed else TonusTokens.cardBorder, ring, CircleShape)
            .clickable(role = Role.Button) { store.pluckString(def, index) }
            .semantics { contentDescription = "${def.label}${def.octave}" },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = noteText,
            style = if (noteText.length >= 3) MaterialTheme.typography.labelSmall else MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.Bold,
            color = cs.onSurface,
        )
    }
}
