package com.lixiaolai.tonus.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import com.lixiaolai.tonus.core.TonusThemeId

data class TonusExtraColors(
    val accentBright: Color,
    val onAccentBright: Color,
    val dialTunedText: Color,
    val flatIndicator: Color,
    val sharpIndicator: Color,
    val limeIndicator: Color,
    val coralIndicator: Color,
    val headstockBody: Color,
    val headstockTrim: Color,
    val swatch: Color,
)

fun contrastInkOn(background: Color): Color =
    if (background.luminance() > 0.179f) TonusStudioColors.dialActiveText else Color.White

private val EmeraldScheme: ColorScheme = darkColorScheme(
    primary = Color(0xFF1FC78F),
    onPrimary = Color(0xFF042117),
    primaryContainer = Color(0xFF0E4A36),
    onPrimaryContainer = Color(0xFFA7F3D0),
    secondary = Color(0xFF4FD1A5),
    onSecondary = Color(0xFF06261B),
    secondaryContainer = Color(0xFF18362B),
    onSecondaryContainer = Color(0xFFB7F4DC),
    tertiary = Color(0xFFF5A32E),
    onTertiary = Color(0xFF2B1900),
    background = Color(0xFF0E1714),
    onBackground = Color(0xFFE7F0EC),
    surface = Color(0xFF0E1714),
    onSurface = Color(0xFFE7F0EC),
    surfaceVariant = Color(0xFF1A2621),
    onSurfaceVariant = Color(0xFFA9B9B2),
    surfaceContainerLowest = Color(0xFF09100E),
    surfaceContainerLow = Color(0xFF121C18),
    surfaceContainer = Color(0xFF16211D),
    surfaceContainerHigh = Color(0xFF1C2924),
    surfaceContainerHighest = Color(0xFF23332D),
    outline = Color(0xFF3E524A),
    outlineVariant = Color(0xFF2A3A34),
)

private val AmberScheme: ColorScheme = darkColorScheme(
    primary = Color(0xFFE09938),
    onPrimary = Color(0xFF2B1700),
    primaryContainer = Color(0xFF57370F),
    onPrimaryContainer = Color(0xFFFFDDA9),
    secondary = Color(0xFFF4BC57),
    onSecondary = Color(0xFF2A1800),
    secondaryContainer = Color(0xFF3B2916),
    onSecondaryContainer = Color(0xFFFEE4B2),
    tertiary = Color(0xFF7EC98F),
    onTertiary = Color(0xFF0A2411),
    background = Color(0xFF19120D),
    onBackground = Color(0xFFF4ECE3),
    surface = Color(0xFF19120D),
    onSurface = Color(0xFFF4ECE3),
    surfaceVariant = Color(0xFF291F18),
    onSurfaceVariant = Color(0xFFC2B2A2),
    surfaceContainerLowest = Color(0xFF110C09),
    surfaceContainerLow = Color(0xFF1F1711),
    surfaceContainer = Color(0xFF251B14),
    surfaceContainerHigh = Color(0xFF2E2219),
    surfaceContainerHighest = Color(0xFF382A20),
    outline = Color(0xFF634B36),
    outlineVariant = Color(0xFF423225),
)

private val PaperScheme: ColorScheme = lightColorScheme(
    primary = Color(0xFF047857),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFD1FAE5),
    onPrimaryContainer = Color(0xFF064E3B),
    secondary = Color(0xFF066B4E),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFDCF2E8),
    onSecondaryContainer = Color(0xFF0B3D2C),
    tertiary = Color(0xFF9A4E04),
    onTertiary = Color(0xFFFFFFFF),
    background = Color(0xFFF5F3EE),
    onBackground = Color(0xFF1A1C1B),
    surface = Color(0xFFF5F3EE),
    onSurface = Color(0xFF1A1C1B),
    surfaceVariant = Color(0xFFE7E3DA),
    onSurfaceVariant = Color(0xFF535049),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFFAF8F4),
    surfaceContainer = Color(0xFFF2EFE9),
    surfaceContainerHigh = Color(0xFFEAE6DE),
    surfaceContainerHighest = Color(0xFFE2DDD3),
    outline = Color(0xFFB5AEA1),
    outlineVariant = Color(0xFFD5CFC3),
)

private val CobaltScheme: ColorScheme = darkColorScheme(
    primary = Color(0xFF38ADF5),
    onPrimary = Color(0xFF002036),
    primaryContainer = Color(0xFF104069),
    onPrimaryContainer = Color(0xFFC2E7FF),
    secondary = Color(0xFF5CCBFF),
    onSecondary = Color(0xFF002033),
    secondaryContainer = Color(0xFF192B44),
    onSecondaryContainer = Color(0xFFD4EFFF),
    tertiary = Color(0xFFF5A838),
    onTertiary = Color(0xFF2B1800),
    background = Color(0xFF0C1422),
    onBackground = Color(0xFFE6EEF8),
    surface = Color(0xFF0C1422),
    onSurface = Color(0xFFE6EEF8),
    surfaceVariant = Color(0xFF182438),
    onSurfaceVariant = Color(0xFFA7B8CE),
    surfaceContainerLowest = Color(0xFF080E18),
    surfaceContainerLow = Color(0xFF10192A),
    surfaceContainer = Color(0xFF141F33),
    surfaceContainerHigh = Color(0xFF1A2842),
    surfaceContainerHighest = Color(0xFF223352),
    outline = Color(0xFF3B547A),
    outlineVariant = Color(0xFF283A57),
)

fun staticColorSchemeFor(themeId: TonusThemeId): ColorScheme = when (themeId) {
    TonusThemeId.EMERALD -> EmeraldScheme
    TonusThemeId.AMBER -> AmberScheme
    TonusThemeId.PAPER -> PaperScheme
    TonusThemeId.COBALT -> CobaltScheme
}

fun extraColorsFor(themeId: TonusThemeId): TonusExtraColors = when (themeId) {
    TonusThemeId.EMERALD -> TonusExtraColors(
        accentBright = Color(0xFF3CE6AD),
        onAccentBright = Color(0xFF042117),
        dialTunedText = Color(0xFF3CE6AD),
        flatIndicator = Color(0xFFF5A32E),
        sharpIndicator = Color(0xFFF2615C),
        limeIndicator = Color(0xFF99CC5C),
        coralIndicator = Color(0xFFDB5E5E),
        headstockBody = Color(0xFF232B27),
        headstockTrim = Color(0xFF475C52),
        swatch = Color(0xFF1FC78F),
    )
    TonusThemeId.AMBER -> TonusExtraColors(
        accentBright = Color(0xFFF5BC57),
        onAccentBright = Color(0xFF2B1700),
        dialTunedText = Color(0xFFF5BC57),
        flatIndicator = Color(0xFFF2A83D),
        sharpIndicator = Color(0xFFEB5C47),
        limeIndicator = Color(0xFFC2CE56),
        coralIndicator = Color(0xFFEB5C47),
        headstockBody = Color(0xFF382417),
        headstockTrim = Color(0xFF8A5C2E),
        swatch = Color(0xFFE09938),
    )
    TonusThemeId.PAPER -> TonusExtraColors(
        accentBright = Color(0xFF057052),
        onAccentBright = Color(0xFFFFFFFF),
        dialTunedText = Color(0xFF3CE6AD),
        flatIndicator = Color(0xFF9A5500),
        sharpIndicator = Color(0xFFB92626),
        limeIndicator = Color(0xFF4D7411),
        coralIndicator = Color(0xFFB92626),
        headstockBody = Color(0xFFDBD1C2),
        headstockTrim = Color(0xFF9E8F7A),
        swatch = Color(0xFF047857),
    )
    TonusThemeId.COBALT -> TonusExtraColors(
        accentBright = Color(0xFF5CCCFF),
        onAccentBright = Color(0xFF002036),
        dialTunedText = Color(0xFF5CCCFF),
        flatIndicator = Color(0xFFF5A838),
        sharpIndicator = Color(0xFFF5666B),
        limeIndicator = Color(0xFF8AD47A),
        coralIndicator = Color(0xFFF5666B),
        headstockBody = Color(0xFF1C2B47),
        headstockTrim = Color(0xFF476BA3),
        swatch = Color(0xFF38ADF5),
    )
}

object TonusStudioColors {
    const val systemBarScrim: Int = android.graphics.Color.TRANSPARENT
    val bgAcoustic = Color(0xFF1C1816)
    val bgClassical = Color(0xFF14191B)
    val bgMinimal = Color(0xFF131619)
    val bgElectric = Color(0xFF1A1B1C)
    val bgBass = Color(0xFF1A1B1C)
    val bgUkulele = Color(0xFF121518)
    val stageHighlight = Color(0xFFFFFFFF)
    val stageScrim = Color(0xFF000000)
    val dialIdleBg = Color(0xDD111816)
    val dialIdleText = Color(0xFFF1F5F9)
    val dialActiveText = Color(0xFF061812)
}
