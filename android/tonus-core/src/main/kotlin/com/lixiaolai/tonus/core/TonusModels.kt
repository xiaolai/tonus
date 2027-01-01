package com.lixiaolai.tonus.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonNames
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull

enum class TonusLang(val code: String, val nativeName: String, val isRtl: Boolean = false) {
    EN("en", "English"),
    ZH("zh", "简体中文"),
    ZH_HANT("zh-Hant", "繁體中文"),
    JA("ja", "日本語"),
    KO("ko", "한국어"),
    ES("es", "Español"),
    FR("fr", "Français"),
    DE("de", "Deutsch"),
    IT("it", "Italiano"),
    PT_BR("pt-BR", "Português (Brasil)"),
    RU("ru", "Русский"),
    UK("uk", "Українська"),
    PL("pl", "Polski"),
    NL("nl", "Nederlands"),
    SV("sv", "Svenska"),
    TR("tr", "Türkçe"),
    AR("ar", "العربية", isRtl = true),
    HE("he", "עברית", isRtl = true),
    HI("hi", "हिन्दी"),
    ID("id", "Bahasa Indonesia"),
    TH("th", "ไทย"),
    VI("vi", "Tiếng Việt");

    companion object {
        fun fromCode(raw: String?): TonusLang {
            val normalized = raw?.trim()?.replace('_', '-')?.lowercase() ?: return EN
            return when (normalized) {
                "zh-hans", "zh-cn", "zh-sg", "zh-hans-cn", "zh-hans-sg" -> ZH
                "zh-hant", "zh-tw", "zh-hk", "zh-mo", "zh-hant-tw", "zh-hant-hk", "zh-hant-mo" -> ZH_HANT
                "pt", "pt-br" -> PT_BR
                "iw" -> HE
                "in" -> ID
                else -> entries.firstOrNull { it.code.lowercase() == normalized } ?: EN
            }
        }
    }
}

enum class TonusThemeId(val id: String, val prefersDark: Boolean) {
    EMERALD("emerald", true),
    AMBER("amber", true),
    PAPER("paper", false),
    COBALT("cobalt", true);

    companion object {
        fun fromId(raw: String?): TonusThemeId =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: EMERALD
    }
}

enum class TonusHeadstockStyle(val id: String) {
    ACOUSTIC("acoustic"),
    ELECTRIC("electric"),
    CLASSICAL("classical"),
    MINIMAL("minimal");

    companion object {
        fun fromId(raw: String?): TonusHeadstockStyle =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: ACOUSTIC
    }
}

enum class TonusInstrumentKind(val code: Int, val id: String) {
    GUITAR(0, "guitar"),
    BASS(1, "bass"),
    UKULELE(2, "ukulele"),
    CHROMATIC(3, "chromatic");

    companion object {
        fun fromId(raw: String?): TonusInstrumentKind =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: GUITAR

        fun fromDspProfile(dspProfile: String?, instrument: String?): TonusInstrumentKind {
            val key = dspProfile?.takeIf { it.isNotEmpty() } ?: instrument
            return when (key?.lowercase()) {
                "guitar", "viola", "cello" -> GUITAR
                "bass", "double_bass" -> BASS
                "ukulele", "violin", "banjo", "mandolin", "cavaquinho", "balalaika" -> UKULELE
                "chromatic" -> CHROMATIC
                else -> GUITAR
            }
        }

        fun fromPreset(preset: TuningPresetModel?): TonusInstrumentKind =
            fromDspProfile(preset?.dspProfile, preset?.instrument)
    }
}

enum class TonusMaterialKind(val code: Int, val id: String) {
    STEEL(0, "steel"),
    NYLON(1, "nylon");

    companion object {
        fun fromId(raw: String?): TonusMaterialKind =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: STEEL
    }
}

enum class TonusTemperamentKind(val code: Int, val id: String) {
    EQUAL(0, "equal"),
    JUST(1, "just"),
    PYTHAGOREAN(2, "pythagorean"),
    MEANTONE(3, "meantone"),
    SWEETENED(4, "sweetened");

    companion object {
        fun fromId(raw: String?): TonusTemperamentKind =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: EQUAL
    }
}

enum class TonusAccidentalKind(val code: Int, val id: String) {
    AUTO(0, "auto"),
    SHARPS(1, "sharps"),
    FLATS(2, "flats");

    companion object {
        fun fromId(raw: String?): TonusAccidentalKind =
            entries.firstOrNull { it.id.equals(raw, ignoreCase = true) } ?: AUTO
    }
}

enum class TonusSignalKind(val code: Int) {
    IDLE(0), SILENT(1), MUTED(2), WEAK(3), NOISE(4), PITCH(5), IDENTIFYING(6), WRONG_STRING(7);

    companion object {
        fun fromCode(code: Int): TonusSignalKind = entries.firstOrNull { it.code == code } ?: IDLE
    }
}

enum class TonusDirectionKind(val code: Int) {
    NONE(0), LOW(1), HIGH(2), PERFECT(3);

    companion object {
        fun fromCode(code: Int): TonusDirectionKind = entries.firstOrNull { it.code == code } ?: NONE
    }
}

enum class TonusBpmRef(val code: Int, val id: String) {
    QUARTER(0, "quarter"),
    DOTTED_QUARTER(1, "dotted_quarter"),
    EIGHTH(2, "eighth")
}

enum class TonusMetroVoice(val code: Int, val id: String) {
    WOOD(0, "wood"),
    DIGITAL(1, "digital"),
    RIM(2, "rim")
}

data class TonusFrameSnapshot(
    val frameIndex: Long = 0L,
    val frequencyHz: Float = 0f,
    val targetFrequencyHz: Float = 0f,
    val cents: Float = 0f,
    val confidence: Float = 0f,
    val rms: Float = 0f,
    val db: Float = -80f,
    val detectedMidi: Int = 0,
    val matchedStringIndex: Int = -1,
    val signalState: TonusSignalKind = TonusSignalKind.IDLE,
    val direction: TonusDirectionKind = TonusDirectionKind.NONE,
    val inTune: Boolean = false,
    val chimeTriggered: Boolean = false,
    val micBlankActive: Boolean = false,
    val decayFrozen: Boolean = false,
    val metroBeatIndex: Int = 0,
    val metroBarCount: Long = 1L,
    val metroBpmMilli: Int = 100_000,
) {
    companion object {
        val EMPTY = TonusFrameSnapshot()

        fun fromDoubleArray(arr: DoubleArray): TonusFrameSnapshot {
            if (arr.size < 18) return EMPTY
            return TonusFrameSnapshot(
                frameIndex = arr[0].toLong(),
                frequencyHz = arr[1].toFloat(),
                targetFrequencyHz = arr[2].toFloat(),
                cents = arr[3].toFloat(),
                confidence = arr[4].toFloat(),
                rms = arr[5].toFloat(),
                db = arr[6].toFloat(),
                detectedMidi = arr[7].toInt(),
                matchedStringIndex = arr[8].toInt(),
                signalState = TonusSignalKind.fromCode(arr[9].toInt()),
                direction = TonusDirectionKind.fromCode(arr[10].toInt()),
                inTune = arr[11] != 0.0,
                chimeTriggered = arr[12] != 0.0,
                micBlankActive = arr[13] != 0.0,
                decayFrozen = arr[14] != 0.0,
                metroBeatIndex = arr[15].toInt(),
                metroBarCount = arr[16].toLong().coerceAtLeast(1L),
                metroBpmMilli = arr[17].toInt(),
            )
        }
    }
}

@Serializable
data class LocalizedText(
    val zh: String = "",
    val en: String = "",
    val ja: String = "",
    val es: String = "",
) {
    fun value(lang: TonusLang): String = when (lang) {
        TonusLang.ZH -> zh.ifEmpty { en }
        TonusLang.EN -> en.ifEmpty { zh }
        TonusLang.JA -> ja.ifEmpty { en }
        TonusLang.ES -> es.ifEmpty { en }
        else -> en.ifEmpty { zh }
    }
}

@Serializable
data class TuningFamilyDef(
    val id: String,
    @SerialName("name_key") val nameKey: String = "",
    val icon: String = "guitar",
    @SerialName("sort_order") val sortOrder: Int = 0,
)

@Serializable
data class InstrumentDef(
    val id: String,
    val family: String = "",
    @SerialName("dsp_profile") val dspProfile: String = "",
    val key: String = "",
    val bowed: Boolean? = null,
)

@Serializable
data class TuningStringDef(
    val id: String,
    val label: String,
    val octave: Int,
    val midi: Int,
    val side: String,
    val position: Int,
    val gauge: Int,
    @SerialName("string_number") val stringNumber: Int,
    @SerialName("course_id") val courseId: Int? = null,
    @SerialName("course_role") val courseRole: String? = null,
)

@Serializable
data class TuningPresetModel(
    val id: String,
    val instrument: String,
    val family: String = "",
    val variant: String = "",
    val category: String = "",
    @SerialName("dsp_profile") val dspProfile: String = "",
    @SerialName("string_count") val stringCount: Int = 0,
    @SerialName("paired_courses") val pairedCourses: Boolean = false,
    @SerialName("accidental_context") val accidentalContext: String = "sharps",
    @SerialName("headstock_type") val headstockType: String = "3x3",
    @SerialName("name_key") val nameKey: String? = null,
    val name: LocalizedText = LocalizedText(),
    @SerialName("short_name") val shortName: String = "",
    val strings: List<TuningStringDef> = emptyList(),
    @SerialName("is_custom") val isCustom: Boolean? = null,
    @SerialName("created_at_unix_s") val createdAtUnixS: Long? = null,
    @SerialName("updated_at_unix_s") val updatedAtUnixS: Long? = null,
)

@Serializable
data class TuningsSeedDoc(
    @SerialName("schema_version") val schemaVersion: Int,
    @SerialName("catalog_version") val catalogVersion: Int = 1,
    val families: List<TuningFamilyDef> = emptyList(),
    val instruments: List<InstrumentDef> = emptyList(),
    val presets: List<TuningPresetModel>,
)

@Serializable
data class SeedBarre(
    val fret: Int,
    @SerialName("from_string") val fromString: Int,
    @SerialName("to_string") val toString: Int,
)

@Serializable
data class SeedChordModel(
    val id: String,
    val name: String,
    @SerialName("root_pc") val rootPc: Int,
    val quality: String,
    val category: String,
    @SerialName("pitch_classes") val pitchClasses: List<Int>,
    @SerialName("required_pitch_classes") val requiredPitchClasses: List<Int>,
    val frets: List<Int>,
    val fingers: List<Int>,
    @SerialName("base_fret") val baseFret: Int,
    val barre: SeedBarre? = null,
    val tip: LocalizedText,
)

@Serializable
data class ChordsSeedDoc(
    @SerialName("schema_version") val schemaVersion: Int,
    val chords: List<SeedChordModel>,
)

@Serializable
data class RhythmStepModel(
    val label: String,
    val type: String,
    val accent: Boolean? = null,
    @SerialName("macro_accent") val macroAccent: String? = null,
    val strings: List<Int> = emptyList(),
)

@Serializable
data class RhythmPatternModel(
    val id: String,
    val category: String,
    val name: LocalizedText,
    val subtitle: LocalizedText,
    @SerialName("time_sig_num") val timeSigNum: Int,
    @SerialName("time_sig_den") val timeSigDen: Int,
    @SerialName("compound_6_8") val compound68: Boolean = false,
    @SerialName("bpm_reference") val bpmReference: String = "quarter",
    val bpm: Double,
    @SerialName("swing_bps") val swingBps: Int = 5000,
    val steps: List<RhythmStepModel>,
)

@Serializable
data class RhythmChordRef(
    val id: String,
    val label: String,
    val midi: List<Int>,
)

@Serializable
data class RhythmsSeedDoc(
    @SerialName("schema_version") val schemaVersion: Int,
    @SerialName("rhythm_chords") val rhythmChords: List<RhythmChordRef> = emptyList(),
    val chords: List<RhythmChordRef> = emptyList(),
    @SerialName("progression_loop") val progressionLoop: List<String> = emptyList(),
    val patterns: List<RhythmPatternModel>,
) {
    val effectiveChords: List<RhythmChordRef>
        get() = rhythmChords.ifEmpty { chords }
}

data class TonusChordVoicing(
    val id: String,
    val frets: List<Int>,
    val baseFret: Int,
    val barreFret: Int,
    val barreFromString: Int,
    val barreToString: Int,
    val rankScore: Int,
)

/**
 * Accepts both canonical Rust `TonusStateV1.tuned_strings` (`{"E2": true}`) and
 * legacy Android flat arrays (`["E2", "A2"]`).
 */
object TunedStringsCompatSerializer : KSerializer<List<String>> {
    private val delegate = ListSerializer(String.serializer())
    override val descriptor: SerialDescriptor = delegate.descriptor

    override fun serialize(encoder: Encoder, value: List<String>) {
        delegate.serialize(encoder, value)
    }

    override fun deserialize(decoder: Decoder): List<String> {
        val jd = decoder as? JsonDecoder ?: return delegate.deserialize(decoder)
        return when (val el = jd.decodeJsonElement()) {
            is JsonArray -> el.mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
            is JsonObject -> el.entries.mapNotNull { (k, v) ->
                val prim = v as? JsonPrimitive
                if (prim?.booleanOrNull == true) k else null
            }
            else -> emptyList()
        }
    }
}

@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class TonusPersistedState(
    @SerialName("schema_version") val schemaVersion: Int = 1,
    @SerialName("language") @JsonNames("lang", "tuner_lang_v1") val lang: String = "en",
    val theme: String = "emerald",
    @SerialName("dynamic_color") val dynamicColor: Boolean = false,
    @SerialName("headstock_style") val headstockStyle: String = "acoustic",
    @SerialName("string_material") val stringMaterial: String = "steel",
    @SerialName("left_handed") val leftHanded: Boolean = false,
    @SerialName("preset_id") val presetId: String = "guitar-standard",
    @SerialName("a4_hz") val a4Hz: Double = 440.0,
    val temperament: String = "equal",
    @SerialName("accidental_pref") val accidentalPref: String = "auto",
    @SerialName("tolerance_cents") val toleranceCents: Double = 4.0,
    @SerialName("sound_enabled") val soundEnabled: Boolean = true,
    @SerialName("chime_blank_ms") val chimeBlankMs: Int = 900,
    @SerialName("haptics_enabled") val hapticsEnabled: Boolean = true,
    @SerialName("capo_fret") val capoFret: Int = 0,
    val bpm: Double = 100.0,
    @SerialName("trainer_enabled") val trainerEnabled: Boolean = false,
    @Serializable(with = TunedStringsCompatSerializer::class)
    @SerialName("tuned_strings") val tunedStrings: List<String> = emptyList(),
    @SerialName("custom_tunings") val customTunings: List<JsonObject> = emptyList(),
)

data class PitchTrailSample(
    val id: Long,
    val cents: Float,
    val inTune: Boolean,
)

/**
 * Safe pure-Kotlin helpers used as JVM unit-test & fallback paths when the native library
 * isn't loaded (e.g., host `./gradlew testDebugUnitTest`). On Android runtime, `TonusNative`
 * handles spelling, dynamic chord solving, and `schema_version` migrations directly in Rust.
 */
object TonusTheoryBridge {
    private val SHARPS = arrayOf("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")
    private val FLATS = arrayOf("C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B")

    fun spellNote(midi: Int, accidentalPref: TonusAccidentalKind, tuningIsFlat: Boolean): String {
        if (TonusNative.isAvailable) {
            val res = TonusNative.spellNote(midi, if (tuningIsFlat) -3 else 0, accidentalPref.code, tuningIsFlat)
            if (res != "?") return res
        }
        val pc = ((midi % 12) + 12) % 12
        val useFlats = when (accidentalPref) {
            TonusAccidentalKind.FLATS -> true
            TonusAccidentalKind.SHARPS -> false
            TonusAccidentalKind.AUTO -> tuningIsFlat
        }
        return if (useFlats) FLATS[pc] else SHARPS[pc]
    }

    fun qualityCode(quality: String): Int = when (quality.lowercase()) {
        "major" -> 0
        "minor" -> 1
        "dom7", "dominant7", "seventh" -> 2
        "maj7" -> 3
        "min7" -> 4
        "sus4" -> 5
        "add9" -> 6
        else -> 0
    }

    fun solveChords(
        chord: SeedChordModel,
        capoFret: Int,
        openMidis: IntArray,
        maxStretch: Int = 4,
    ): List<TonusChordVoicing> {
        if (TonusNative.isAvailable && openMidis.size in 4..8) {
            val flat = TonusNative.solveChordsFlat(
                rootPc = chord.rootPc,
                quality = qualityCode(chord.quality),
                capoFret = capoFret.coerceIn(0, 12),
                maxStretch = maxStretch,
                openMidis = openMidis,
            )
            val stride = 14
            val count = flat.size / stride
            val parsed = (0 until count).map { i ->
                val base = i * stride
                val nStr = flat[base + 4].coerceIn(4, 8)
                val frets = (0 until nStr).map { s -> flat[base + 6 + s] }
                TonusChordVoicing(
                    id = "${chord.id}-v$i-c$capoFret",
                    frets = frets,
                    baseFret = flat[base + 0],
                    barreFret = flat[base + 1],
                    barreFromString = flat[base + 2],
                    barreToString = flat[base + 3],
                    rankScore = flat[base + 5],
                )
            }
            if (parsed.isNotEmpty()) return parsed
        }
        // Pure-Kotlin capo-shifted fallback for host JVM unit tests
        val shifted = chord.frets.map { f -> if (f < 0) -1 else f + capoFret }
        val minPositive = shifted.filter { it > capoFret }.minOrNull() ?: (capoFret + 1)
        val barreFret = chord.barre?.let { it.fret + capoFret } ?: 0
        return listOf(
            TonusChordVoicing(
                id = "${chord.id}-fb-c$capoFret",
                frets = shifted,
                baseFret = if (capoFret == 0) chord.baseFret else minPositive,
                barreFret = barreFret,
                barreFromString = chord.barre?.fromString ?: 0,
                barreToString = chord.barre?.toString ?: (shifted.size - 1).coerceAtLeast(0),
                rankScore = 1000,
            )
        )
    }

    fun migrateStoreJson(raw: String): String? {
        if (TonusNative.isAvailable) {
            val out = TonusNative.migrateStoreJson(raw)
            return out.ifEmpty { null }
        }
        return raw
    }
}
