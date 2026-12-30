/* Tonus Web AudioWorkletProcessor — runs `tonus-core` WASM directly on the audio thread.
 * Zero ScriptProcessorNode, zero per-quantum heap allocations. */
class TonusProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.wasm = null;
    this.mem = null;
    this.handle = 0;
    this.inPtr = 0;
    this.outPtr = 0;
    this.snapPtr = 0;
    this.trainerPtr = 0;
    this.frameCap = 512;
    this.lastSnapSend = 0;
    this.capoRevision = 0;

    const wasmBytes = options.processorOptions && options.processorOptions.wasmBytes;
    if (wasmBytes) {
      WebAssembly.instantiate(wasmBytes, {}).then(({ instance }) => {
        this.wasm = instance.exports;
        this.mem = instance.exports.memory;
        const sr = sampleRate;
        this.handle = this.wasm.tonus_wasm_new(sr, 440000, 0, 0, 0, 1);
        if (!this.handle) throw new Error(`Unsupported audio sample rate: ${sr} Hz`);
        this.inPtr = this.wasm.tonus_wasm_alloc(this.frameCap * 4);
        this.outPtr = this.wasm.tonus_wasm_alloc(this.frameCap * 4);
        this.hasSnapV2 = typeof this.wasm.tonus_wasm_process_block_v2 === "function";
        this.snapLen = this.hasSnapV2 ? 14 : 13;
        // Always allocate 14 f64 (112 B) so even a cached pre-fix v1 WASM cannot overrun.
        this.snapPtr = this.wasm.tonus_wasm_alloc(14 * 8);
        this.trainerPtr = this.wasm.tonus_wasm_alloc(32);
        this.hasChorda = typeof this.wasm.tonus_wasm_set_chorda === "function" && typeof this.wasm.tonus_wasm_chorda_capo === "function" && typeof this.wasm.tonus_wasm_chorda_string_cents === "function";
        this.port.postMessage({ type: "ready", abi: this.wasm.tonus_wasm_abi_version(), sr, hasChorda: this.hasChorda, hasStringCents: this.hasChorda });
      }).catch((err) => {
        this.port.postMessage({ type: "error", message: String(err) });
      });
    }

    this.port.onmessage = (event) => {
      const msg = event.data;
      if (!this.wasm || !this.handle || !msg) return;
      if (msg.type === "pluck") {
        this.wasm.tonus_wasm_trigger_pluck(this.handle, msg.midi | 0, msg.material | 0);
      } else if (msg.type === "chuck") {
        this.wasm.tonus_wasm_trigger_chuck(this.handle);
      } else if (msg.type === "loadBank" && msg.bytes) {
        const src = new Uint8Array(msg.bytes);
        const ptr = src.length ? this.wasm.tonus_wasm_alloc(src.length) : 0;
        if (ptr) {
          new Uint8Array(this.mem.buffer, ptr, src.length).set(src);
          const rc = this.wasm.tonus_wasm_load_sample_bank(this.handle, ptr, src.length, msg.material | 0);
          this.wasm.tonus_wasm_dealloc(ptr, src.length);
          this.port.postMessage({ type: "bankLoaded", material: msg.material | 0, ok: rc === 0, rc });
        }
      } else if (msg.type === "chord") {
        const midis = Array.isArray(msg.midis) ? msg.midis.slice(0, 12) : [];
        const ptr = midis.length ? this.wasm.tonus_wasm_alloc(midis.length * 4) : 0;
        if (ptr) {
          new Int32Array(this.mem.buffer, ptr, midis.length).set(midis);
          this.wasm.tonus_wasm_trigger_chord(
            this.handle,
            ptr,
            midis.length,
            msg.direction | 0,
            Number(msg.velocity ?? 0.85),
            Number(msg.spreadMs ?? 0.0),
            msg.material | 0,
            msg.dampPrev === false ? 0 : 1
          );
          this.wasm.tonus_wasm_dealloc(ptr, midis.length * 4);
        }
      } else if (msg.type === "stopStrings") {
        this.wasm.tonus_wasm_stop_strings(this.handle, Number(msg.fadeMs ?? 22.0));
      } else if (msg.type === "stringPluck") {
        if (this.wasm.tonus_wasm_trigger_string_pluck) {
          this.wasm.tonus_wasm_trigger_string_pluck(
            this.handle,
            msg.midi | 0,
            msg.stringIndex | 0,
            Number(msg.velocity ?? 0.85),
            msg.material | 0
          );
        }
      } else if (msg.type === "trainerConfigure" && msg.buffer) {
        if (this.wasm.tonus_wasm_trainer_configure) {
          const bytes = new Uint8Array(msg.buffer);
          const ptr = this.wasm.tonus_wasm_alloc(bytes.length);
          if (ptr) {
            new Uint8Array(this.mem.buffer, ptr, bytes.length).set(bytes);
            this.wasm.tonus_wasm_trainer_configure(this.handle, ptr, bytes.length);
            this.wasm.tonus_wasm_dealloc(ptr, bytes.length);
          }
        }
      } else if (msg.type === "trainerTransport") {
        if (this.wasm.tonus_wasm_trainer_transport) {
          this.wasm.tonus_wasm_trainer_transport(this.handle, msg.cmd | 0);
        }
      } else if (msg.type === "metroCmd") {
        this.wasm.tonus_wasm_metro_transport(this.handle, msg.cmd | 0);
      } else if (msg.type === "metroConfig") {
        this.wasm.tonus_wasm_metro_configure(
          this.handle,
          msg.bpmMilli | 0,
          msg.timeSigNum | 0,
          msg.timeSigDen | 0,
          msg.compound68 ? 1 : 0,
          msg.bpmRef | 0,
          msg.subdivision | 0,
          msg.voice | 0,
          msg.swingBps | 0,
          msg.trainerEnabled ? 1 : 0,
          msg.trainerBarsPerStep | 0,
          msg.trainerTargetBpmMilli | 0,
          msg.trainerStepBpmMilli | 0
        );
      } else if (msg.type === "config") {
        this.frameRevision = msg.frameRevision;
        const midis = Array.isArray(msg.stringMidis) ? msg.stringMidis.slice(0, 12) : [];
        const ptr = midis.length ? this.wasm.tonus_wasm_alloc(midis.length * 4) : 0;
        if (ptr) {
          new Int32Array(this.mem.buffer, ptr, midis.length).set(midis);
        }
        this.wasm.tonus_wasm_set_config(
          this.handle,
          msg.a4MilliHz | 0,
          msg.tolCentiCents | 0,
          msg.chimeBlankMs | 0,
          Number(msg.noiseGateRms || 0.0040),
          msg.manualStringIndex | 0,
          msg.instrument | 0,
          msg.material | 0,
          msg.temperament | 0,
          msg.accidentalPref | 0,
          msg.soundEnabled ? 1 : 0,
          msg.routeIsSpeaker ? 1 : 0,
          ptr,
          midis.length
        );
        // set_chorda(1) clears all evidence. Do not call it on peg selection.
        if (this.hasChorda && msg.capoRevision !== undefined && msg.capoRevision !== this.capoRevision) {
          this.capoRevision = msg.capoRevision;
          this.stringCents = new Array(midis.length);
          this.wasm.tonus_wasm_set_chorda(this.handle, msg.smartTuning ? 1 : 0);
        }
        if (ptr) {
          this.wasm.tonus_wasm_dealloc(ptr, midis.length * 4);
        }
      }
    };
  }

  process(inputs, outputs) {
    const outChannels = outputs[0];
    const outChan = outChannels && outChannels[0];
    if (!this.wasm || !this.handle || !outChan) {
      return true;
    }
    const n = Math.min(outChan.length, this.frameCap);
    const inChan = inputs[0] && inputs[0][0];
    const inView = new Float32Array(this.mem.buffer, this.inPtr, n);
    if (inChan && inChan.length >= n) {
      inView.set(inChan.subarray(0, n));
    } else {
      inView.fill(0);
    }
    const rc = this.hasSnapV2
      ? this.wasm.tonus_wasm_process_block_v2(this.handle, this.inPtr, n, this.outPtr, this.snapPtr)
      : this.wasm.tonus_wasm_process_block(this.handle, this.inPtr, n, this.outPtr, this.snapPtr);
    if (rc === 0) {
      const outView = new Float32Array(this.mem.buffer, this.outPtr, n);
      outChan.set(outView);
      for (let c = 1; c < outChannels.length; c++) {
        outChannels[c].set(outView);
      }
      const now = currentTime;
      if (now - this.lastSnapSend >= 0.016) {
        this.lastSnapSend = now;
        const snap = new Float64Array(this.mem.buffer, this.snapPtr, this.snapLen);
        let trainer = null;
        if (this.wasm.tonus_wasm_trainer_read_frame && this.trainerPtr) {
          if (this.wasm.tonus_wasm_trainer_read_frame(this.handle, this.trainerPtr) === 0) {
            const tb = new Uint8Array(this.mem.buffer, this.trainerPtr, 32);
            const dv = new DataView(this.mem.buffer, this.trainerPtr, 32);
            trainer = {
              playing: tb[0] !== 0,
              inCountIn: tb[1] !== 0,
              countInBeatsLeft: tb[2],
              activeChordSlot: tb[3],
              nextChordSlot: tb[4],
              beatsUntilChange: tb[5],
              activeFingerMask: tb[6],
              activeAction: tb[7],
              activeStep: dv.getInt16(8, true),
              pluckedStringMask: tb[10],
              micMatchScoreQ8: tb[11],
              practiceBar: dv.getUint32(12, true),
              currentBpmMilli: dv.getUint32(16, true),
              lastOnsetErrMs: dv.getInt16(20, true),
              paused: tb[22] !== 0,
              stringPulseQ8: [tb[24], tb[25], tb[26], tb[27], tb[28], tb[29], tb[30], tb[31]]
            };
          }
        }
        const frame = {
          type: "frame",
          frameIndex: snap[0],
          frameRevision: this.frameRevision,
          frequencyHz: snap[1],
          targetFrequencyHz: snap[2],
          cents: snap[3],
          confidence: snap[4],
          rms: snap[5],
          detectedMidi: snap[6],
          matchedStringIndex: snap[7],
          signalState: snap[8],
          direction: snap[9],
          inTune: snap[10] !== 0,
          metroBeatIndex: snap[11],
          decayFrozen: snap[12] !== 0,
          micBlankActive: this.snapLen >= 14 && snap[13] !== 0,
          trainer
        };
        if (this.capoRevision) {
          frame.capoRevision = this.capoRevision;
          frame.tunerCapo = this.wasm.tonus_wasm_chorda_capo(this.handle);
          if (frame.tunerCapo >= 0) {
            for (let i = 0; i < this.stringCents.length; i++) {
              const cents = this.wasm.tonus_wasm_chorda_string_cents(this.handle, i);
              this.stringCents[i] = Number.isFinite(cents) ? cents : null;
            }
            frame.stringCents = this.stringCents;
          }
        }
        this.port.postMessage(frame);
      }
    } else {
      for (let c = 0; c < outChannels.length; c++) {
        outChannels[c].fill(0);
      }
    }
    return true;
  }
}

registerProcessor("tonus-processor", TonusProcessor);
