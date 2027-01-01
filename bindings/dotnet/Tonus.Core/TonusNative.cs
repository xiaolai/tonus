using System.Runtime.InteropServices;

namespace Tonus.Core;

public enum TonusStatus : int
{
    Ok = 0,
    ErrNullPtr = 1,
    ErrInvalidArg = 2,
    ErrUnsupportedSampleRate = 3,
    ErrBufferTooSmall = 4,
    ErrSchemaInvalid = 5,
    ErrSchemaUnsupported = 6,
    ErrInternalPanic = 255,
}

public enum TonusInstrument : byte
{
    Guitar = 0,
    Bass = 1,
    Ukulele = 2,
    Chromatic = 3,
}

public enum TonusStringMaterial : byte
{
    Steel = 0,
    Nylon = 1,
}

public enum TonusTemperament : byte
{
    Equal = 0,
    Just = 1,
    Pythagorean = 2,
    Meantone = 3,
    Sweetened = 4,
}

public enum TonusAccidentalPref : byte
{
    Auto = 0,
    Sharps = 1,
    Flats = 2,
}

public enum TonusSignalState : byte
{
    Idle = 0,
    Silent = 1,
    Muted = 2,
    Weak = 3,
    Noise = 4,
    Pitch = 5,
    Identifying = 6,
    WrongString = 7,
}

public enum TonusDirection : byte
{
    None = 0,
    Low = 1,
    High = 2,
    Perfect = 3,
}

public enum TonusMetroCmd : int
{
    Start = 0,
    Stop = 1,
    Reset = 2,
    Tap = 3,
}

public enum TonusBpmReference : byte
{
    Quarter = 0,
    DottedQuarter = 1,
    Eighth = 2,
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusEngineConfig
{
    public uint SampleRateHz;
    public uint MaxBlockFrames;
    public uint A4MilliHz;
    public byte Instrument;
    public byte StringMaterial;
    public byte Temperament;
    public byte RouteIsSpeaker;
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusMixConfig
{
    public float GuitarGain;
    public float MetroGain;
    public float ChimeGain;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusRuntimeConfig
{
    public uint A4MilliHz;
    public uint ToleranceCentiCents;
    public uint ChimeBlankMs;
    public float NoiseGateRms;
    public int ManualStringIndex;
    public byte Instrument;
    public byte StringMaterial;
    public byte Temperament;
    public byte AccidentalPref;
    public byte SoundEnabled;
    public byte RouteIsSpeaker;
    public byte NumStrings;
    public byte _pad0;
    public fixed int StringMidis[TonusNative.MaxStrings];
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusTunerFrame
{
    public ulong FrameIndex;
    public float FrequencyHz;
    public float TargetFrequencyHz;
    public float Cents;
    public float Confidence;
    public float Rms;
    public float Db;
    public int DetectedMidi;
    public int MatchedStringIndex;
    public byte SignalState;
    public byte Direction;
    public byte InTune;
    public byte ChimeTriggered;
    public byte MicBlankActive;
    public byte DecayFrozen;
    public byte MetroBeatIndex;
    public byte MetroSubIndex;
    public ulong MetroBarCount;
    public uint MetroBpmMilli;
    public byte MetroEventFlags;
    public byte _pad0;
    public ushort MetroPhaseQ16;
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusDebugInfo
{
    public float RawHz;
    public float SmoothedHz;
    public float RawConfidence;
    public float EnvFastRms;
    public float EnvSlowRms;
    public float NoiseFloorRms;
    public float InharmonicityB;
    public byte GateState;
    public byte RejectReason;
    public byte HopRan;
    public byte _pad0;
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusCapoEstimate
{
    public byte State;
    public byte EstimatedCapo;
    public byte RunnerUpCapo;
    public byte MatchedCount;
    public byte UnmatchedCount;
    public byte ObservationCount;
    public byte ActiveMode;
    public byte _pad0;
    public uint HuberMeanCc;
    public int Margin;
    public ushort MatchedStringMask;
    public ushort DistinguishingStringMask;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusMetroConfig
{
    public uint BpmMilli;
    public byte TimeSigNum;
    public byte TimeSigDen;
    public byte Compound68;
    public byte BpmReference;
    public byte Subdivision;
    public byte Voice;
    public ushort SwingBps;
    public fixed byte Accents[16];
    public byte TrainerEnabled;
    public byte TrainerBarsPerStep;
    public ushort _pad0;
    public uint TrainerTargetBpmMilli;
    public uint TrainerStepBpmMilli;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusMetroAdvancedConfig
{
    public byte Enabled;
    public byte BeatCount;
    public byte SubAccentLevel;
    public byte PolyEnabled;
    public byte PolyPulses;
    public byte PolySpanBeats;
    public byte PolyVoice;
    public byte GapPlayBars;
    public byte GapMuteBars;
    public byte _pad0;
    public byte _pad1;
    public byte _pad2;
    public fixed byte BeatWeights[16];
    public fixed byte BeatSubdivisions[16];
    public fixed byte BeatSubMasks[16];
    public fixed byte BeatAccents[16];
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusSpellContext
{
    public int KeySignatureFifths;
    public byte AccidentalPref;
    public byte TuningIsFlat;
    public byte _pad0;
    public byte _pad1;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusChordQuery
{
    public byte RootPc;
    public byte Quality;
    public byte CapoFret;
    public byte MaxStretch;
    public byte NumStrings;
    public byte _pad0;
    public byte _pad1;
    public byte _pad2;
    public fixed int OpenMidis[TonusNative.MaxChordStrings];
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusChordVoicing
{
    public fixed sbyte Frets[TonusNative.MaxChordStrings];
    public fixed byte Fingers[TonusNative.MaxChordStrings];
    public byte BaseFret;
    public byte BarreFret;
    public byte BarreFromString;
    public byte BarreToString;
    public byte NumStrings;
    public byte _pad0;
    public byte _pad1;
    public byte _pad2;
    public uint RankScore;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusLibraryChord
{
    public byte Instrument;
    public byte RootPc;
    public byte Quality;
    public sbyte BassPc;
    public byte Style;
    public byte Caged;
    public byte NumStrings;
    public byte BaseFret;
    public byte BarreFret;
    public byte BarreFromString;
    public byte BarreToString;
    public byte RootStringMask;
    public byte LowestBassString;
    public byte PrimaryBassString;
    public byte AltBassString;
    public byte Difficulty;
    public byte ReentrantBassExact;
    public byte _pad0;
    public byte _pad1;
    public byte _pad2;
    public fixed sbyte Frets[8];
    public fixed byte Fingers[8];
    public fixed byte Intervals[8];
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusPatternInfo
{
    public ushort Index;
    public byte Category;
    public byte InstrumentHint;
    public byte TimeSigNum;
    public byte TimeSigDen;
    public byte Compound68;
    public byte BpmRef;
    public byte Subdivision;
    public byte StepCount;
    public ushort DefaultBpm;
    public ushort SwingBps;
    public fixed byte Id[32];
    public fixed byte StepActions[32];
    public fixed byte StepAccents[32];
    public fixed byte StepFingerMasks[32];
    public fixed byte StepTargets[32];
    public fixed byte StepRoles[128];
    public byte Genre;
    public byte Difficulty;
    public fixed byte Title[40];
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusTrainerChordSlot
{
    public fixed int OpenMidis[8];
    public fixed sbyte Frets[8];
    public byte NumStrings;
    public byte RootPc;
    public sbyte BassPc;
    public byte PrimaryBassString;
    public byte AltBassString;
    public byte LowestBassString;
    public byte Beats;
    public byte _pad0;
}

[StructLayout(LayoutKind.Sequential)]
public struct TonusTrainerConfig
{
    public byte Mode;
    public ushort PatternIndex;
    public byte ChordCount;
    public byte BeatsPerChord;
    public byte CountInBars;
    public byte SpeedPct;
    public byte ClickMix;
    public byte Material;
    public byte MicCheckEnabled;
    public byte _pad0;
    public byte _pad1;
    public uint BaseBpmMilli;
    public byte RampEnabled;
    public byte RampBarsPerStep;
    public byte _pad2;
    public byte _pad3;
    public uint RampTargetBpmMilli;
    public uint RampStepBpmMilli;
    public ushort SwingBps;
    public byte _pad4;
    public byte _pad5;
    public TonusTrainerChordSlot Slot0;
    public TonusTrainerChordSlot Slot1;
    public TonusTrainerChordSlot Slot2;
    public TonusTrainerChordSlot Slot3;
    public TonusTrainerChordSlot Slot4;
    public TonusTrainerChordSlot Slot5;
    public TonusTrainerChordSlot Slot6;
    public TonusTrainerChordSlot Slot7;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct TonusTrainerFrame
{
    public byte Playing;
    public byte InCountIn;
    public byte CountInBeatsLeft;
    public byte ActiveChordSlot;
    public byte NextChordSlot;
    public byte BeatsUntilChange;
    public byte ActiveFingerMask;
    public byte ActiveAction;
    public short ActiveStep;
    public byte PluckedStringMask;
    public byte MicMatchScoreQ8;
    public uint PracticeBar;
    public uint CurrentBpmMilli;
    public short LastOnsetErrMs;
    public byte Paused;
    public byte _pad0;
    public fixed byte StringPulseQ8[8];
}

/// <summary>
/// 1-to-1 P/Invoke contract matching <c>bindings/include/tonus.h</c> (ABI v1).
/// Uses source-generated <see cref="LibraryImportAttribute"/> for zero-overhead AOT marshalling.
/// </summary>
public static partial class TonusNative
{
    public const string DllName = "tonus_ffi";
    public const uint ExpectedAbiVersion = 1u;
    public const int MaxStrings = 12;
    public const int MaxChordStrings = 8;

    private static readonly Lazy<bool> NativeAvailableLazy = new(() =>
    {
        try
        {
            return AbiVersion() == ExpectedAbiVersion;
        }
        catch (DllNotFoundException) { return false; }
        catch (EntryPointNotFoundException) { return false; }
        catch (BadImageFormatException) { return false; }
    });

    public static bool IsNativeAvailable => NativeAvailableLazy.Value;

    [LibraryImport(DllName, EntryPoint = "tonus_abi_version")]
    public static partial uint AbiVersion();

    [LibraryImport(DllName, EntryPoint = "tonus_engine_new")]
    public static unsafe partial TonusStatus EngineNew(TonusEngineConfig* cfg, nint* outEngine);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_free")]
    public static partial void EngineFree(nint engine);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_set_config")]
    public static unsafe partial TonusStatus EngineSetConfig(nint engine, TonusRuntimeConfig* cfg);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_process_block")]
    public static unsafe partial TonusStatus EngineProcessBlock(
        nint engine,
        float* micIn,
        nuint nFrames,
        float* synthOutOpt,
        TonusTunerFrame* outFrame);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_process_synth_only")]
    public static unsafe partial TonusStatus EngineProcessSynthOnly(
        nint engine,
        float* synthOut,
        nuint nFrames,
        TonusTunerFrame* outFrame);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_get_debug_info")]
    public static unsafe partial TonusStatus EngineGetDebugInfo(
        nint engine,
        TonusDebugInfo* outDebug);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_trigger_pluck")]
    public static partial TonusStatus EngineTriggerPluck(nint engine, uint midiOrFreqMilliHz, byte material);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_trigger_chuck")]
    public static partial TonusStatus EngineTriggerChuck(nint engine);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_load_sample_bank")]
    public static unsafe partial TonusStatus EngineLoadSampleBank(nint engine, byte* bytes, nuint len, byte material);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_trigger_chord")]
    public static unsafe partial TonusStatus EngineTriggerChord(
        nint engine,
        int* midis,
        nuint count,
        byte direction,
        float velocity,
        float spreadMs,
        byte material,
        byte dampPrev);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_stop_strings")]
    public static partial TonusStatus EngineStopStrings(nint engine, float fadeMs);

    [LibraryImport(DllName, EntryPoint = "tonus_metro_configure")]
    public static unsafe partial TonusStatus MetroConfigure(nint engine, TonusMetroConfig* cfg);

    [LibraryImport(DllName, EntryPoint = "tonus_metro_configure_advanced")]
    public static unsafe partial TonusStatus MetroConfigureAdvanced(nint engine, TonusMetroAdvancedConfig* cfg);

    [LibraryImport(DllName, EntryPoint = "tonus_metro_transport")]
    public static partial TonusStatus MetroTransport(nint engine, TonusMetroCmd cmd);

    [LibraryImport(DllName, EntryPoint = "tonus_theory_spell_note")]
    public static unsafe partial TonusStatus TheorySpellNote(
        int midi,
        TonusSpellContext* ctx,
        byte* outBuf,
        nuint cap);

    [LibraryImport(DllName, EntryPoint = "tonus_theory_solve_chords")]
    public static unsafe partial TonusStatus TheorySolveChords(
        TonusChordQuery* q,
        TonusChordVoicing* outArr,
        nuint maxOut,
        nuint* outCount);

    [LibraryImport(DllName, EntryPoint = "tonus_store_migrate_json")]
    public static unsafe partial TonusStatus StoreMigrateJson(
        byte* inJson,
        byte** outJson,
        nuint* outLen);

    [LibraryImport(DllName, EntryPoint = "tonus_string_free")]
    public static unsafe partial void StringFree(byte* ptr, nuint len);

    [LibraryImport(DllName, EntryPoint = "tonus_theory_query_chords")]
    public static unsafe partial TonusStatus TheoryQueryChords(
        byte instrument,
        byte rootPc,
        byte quality,
        sbyte bassPc,
        TonusLibraryChord* outArr,
        nuint maxOut,
        nuint* outCount);

    [LibraryImport(DllName, EntryPoint = "tonus_theory_pattern_count")]
    public static partial nuint TheoryPatternCount();

    [LibraryImport(DllName, EntryPoint = "tonus_theory_get_pattern")]
    public static unsafe partial TonusStatus TheoryGetPattern(
        nuint index,
        TonusPatternInfo* outInfo);

    [LibraryImport(DllName, EntryPoint = "tonus_theory_progression_json")]
    public static unsafe partial TonusStatus TheoryProgressionJson(
        byte** outJson,
        nuint* outLen);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_trigger_string_pluck")]
    public static partial TonusStatus EngineTriggerStringPluck(
        nint engine,
        int midi,
        sbyte stringIndex,
        float velocity,
        byte material);

    [LibraryImport(DllName, EntryPoint = "tonus_trainer_configure")]
    public static unsafe partial TonusStatus TrainerConfigure(
        nint engine,
        TonusTrainerConfig* cfg);

    [LibraryImport(DllName, EntryPoint = "tonus_trainer_transport")]
    public static partial TonusStatus TrainerTransport(nint engine, uint cmd);

    [LibraryImport(DllName, EntryPoint = "tonus_trainer_get_frame")]
    public static unsafe partial TonusStatus TrainerGetFrame(
        nint engine,
        TonusTrainerFrame* outFrame);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_process_block_stereo")]
    public static unsafe partial TonusStatus EngineProcessBlockStereo(
        nint engine,
        float* micIn,
        nuint nFrames,
        float* synthOutStereoOpt,
        TonusTunerFrame* outFrame);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_process_synth_only_stereo")]
    public static unsafe partial TonusStatus EngineProcessSynthOnlyStereo(
        nint engine,
        float* synthOutStereo,
        nuint nFrames,
        TonusTunerFrame* outFrame);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_has_sample_bank")]
    public static partial byte EngineHasSampleBank(nint engine, byte material);

    [LibraryImport(DllName, EntryPoint = "tonus_engine_set_mix")]
    public static unsafe partial TonusStatus EngineSetMix(nint engine, TonusMixConfig* cfg);

    [LibraryImport(DllName, EntryPoint = "tonus_capo_set_detect_mode")]
    public static partial TonusStatus CapoSetDetectMode(nint engine, byte enabled);

    [LibraryImport(DllName, EntryPoint = "tonus_capo_get_estimate")]
    public static unsafe partial TonusStatus CapoGetEstimate(nint engine, TonusCapoEstimate* outEstimate);

    [LibraryImport(DllName, EntryPoint = "tonus_capo_reset")]
    public static partial TonusStatus CapoReset(nint engine);
}
