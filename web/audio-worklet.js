// Jisr (جِسر) AudioWorkletProcessors:
// 1. `jisr-pcm-worklet`: Zero-allocation playback ring buffer (PCM s16le & Pure-Rust IMA-ADPCM 4:1)
//    with adaptive drift/frame-drop and live VU/latency telemetry
// 2. `jisr-mic-worklet`: Zero-Ghost-Mic mono capture + linear resampler for Tablet -> PC Uplink

const IMA_INDEX_TABLE = new Int8Array([-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8]);
const IMA_STEP_TABLE = new Uint16Array([
  7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
  73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
  494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
  2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
  10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
]);

function decodeImaNibble(nibble, state) {
  const step = IMA_STEP_TABLE[state.index];
  let delta = step >> 3;
  if (nibble & 4) delta += step;
  if (nibble & 2) delta += step >> 1;
  if (nibble & 1) delta += step >> 2;
  let pred = state.pred + (nibble & 8 ? -delta : delta);
  if (pred > 32767) pred = 32767;
  else if (pred < -32768) pred = -32768;
  state.pred = pred;
  let nextIdx = state.index + IMA_INDEX_TABLE[nibble & 0x0f];
  if (nextIdx < 0) nextIdx = 0;
  else if (nextIdx > 88) nextIdx = 88;
  state.index = nextIdx;
  return pred;
}

function decodeImaAdpcmPacket(packetBytes) {
  if (!packetBytes || packetBytes.length < 4) return null;
  const ch = packetBytes[0] === 1 ? 1 : 2;
  const frames = packetBytes[2] | (packetBytes[3] << 8);
  if (frames <= 0) return { int16: new Int16Array(0), channels: ch };
  const headerEnd = 4 + ch * 4;
  if (packetBytes.length < headerEnd) return null;

  const view = new DataView(packetBytes.buffer, packetBytes.byteOffset, packetBytes.byteLength);
  const states = [
    { pred: view.getInt16(4, true), index: Math.min(88, packetBytes[6]) },
    ch === 2
      ? { pred: view.getInt16(8, true), index: Math.min(88, packetBytes[10]) }
      : { pred: 0, index: 0 },
  ];

  const out = new Int16Array(frames * ch);
  out[0] = states[0].pred;
  if (ch === 2) {
    out[1] = states[1].pred;
    const need = frames - 1;
    if (packetBytes.length < headerEnd + need) return null;
    for (let f = 1; f < frames; f++) {
      const b = packetBytes[headerEnd + f - 1];
      out[f * 2] = decodeImaNibble(b & 0x0f, states[0]);
      out[f * 2 + 1] = decodeImaNibble((b >> 4) & 0x0f, states[1]);
    }
  } else {
    let outIdx = 1;
    let pOff = headerEnd;
    while (outIdx < frames && pOff < packetBytes.length) {
      const b = packetBytes[pOff++];
      out[outIdx++] = decodeImaNibble(b & 0x0f, states[0]);
      if (outIdx < frames) {
        out[outIdx++] = decodeImaNibble((b >> 4) & 0x0f, states[0]);
      }
    }
  }

  return { int16: out, channels: ch };
}

class JisrPcmWorkletProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.sourceRate = 48000;
    this.sourceChannels = 2;
    this.gain = 1.0;

    // Pre-allocated stereo circular ring buffer (~341 ms at 48 kHz)
    this.capacityFrames = 16384;
    this.mask = this.capacityFrames - 1;
    this.ringL = new Float32Array(this.capacityFrames);
    this.ringR = new Float32Array(this.capacityFrames);
    this.writeIndex = 0;
    this.readIndex = 0;
    this.bufferedFrames = 0;

    this.targetLeadFrames = Math.round(sampleRate * 0.025);
    this.maxLeadFrames = Math.round(sampleRate * 0.075);
    this.started = false;

    this.underruns = 0;
    this.overflows = 0;
    this.peakLevel = 0;
    this.framesSinceReport = 0;
    this.reportIntervalFrames = Math.round(sampleRate * 0.25);

    this.port.onmessage = (event) => {
      const msg = event.data;
      if (!msg || typeof msg !== "object") return;

      if (msg.type === "meta") {
        if (Number.isFinite(msg.sampleRate) && msg.sampleRate > 0) {
          this.sourceRate = msg.sampleRate;
        }
        if (Number.isFinite(msg.channels) && msg.channels > 0) {
          this.sourceChannels = msg.channels === 1 ? 1 : 2;
        }
        if (Number.isFinite(msg.targetLeadMs) && msg.targetLeadMs > 0) {
          this.targetLeadFrames = Math.max(128, Math.round(sampleRate * (msg.targetLeadMs / 1000)));
        }
        if (Number.isFinite(msg.maxLeadMs) && msg.maxLeadMs > 0) {
          this.maxLeadFrames = Math.max(
            this.targetLeadFrames + 256,
            Math.round(sampleRate * (msg.maxLeadMs / 1000))
          );
        }
        return;
      }

      if (msg.type === "gain") {
        const g = Number(msg.value);
        if (Number.isFinite(g)) {
          this.gain = Math.max(0, Math.min(2.0, g));
        }
        return;
      }

      if (msg.type === "reset") {
        this.resetBuffer();
        return;
      }

      if (msg.type === "pcm" && msg.buffer instanceof ArrayBuffer) {
        const srcRate = Number.isFinite(msg.sampleRate) && msg.sampleRate > 0
          ? msg.sampleRate
          : this.sourceRate;
        const u8 = new Uint8Array(msg.buffer);
        if (u8.length >= 4 && u8[0] === 0x4a && u8[1] === 0x41) {
          const codecId = u8[2];
          if (codecId === 1) {
            const decoded = decodeImaAdpcmPacket(u8.subarray(4));
            if (decoded && decoded.int16.length > 0) {
              this.pushInt16Pcm(decoded.int16, decoded.channels, srcRate);
            }
          } else {
            const channels = msg.channels === 1 ? 1 : 2;
            const pcmLen = Math.floor((msg.buffer.byteLength - 4) / 2);
            if (pcmLen > 0) {
              this.pushInt16Pcm(new Int16Array(msg.buffer, 4, pcmLen), channels, srcRate);
            }
          }
        } else {
          const channels = msg.channels === 1 ? 1 : 2;
          this.pushInt16Pcm(new Int16Array(msg.buffer), channels, srcRate);
        }
      }
    };
  }

  resetBuffer() {
    this.writeIndex = 0;
    this.readIndex = 0;
    this.bufferedFrames = 0;
    this.started = false;
    this.peakLevel = 0;
  }

  pushInt16Pcm(int16, channels, srcRate) {
    const srcFrames = Math.floor(int16.length / channels);
    if (srcFrames <= 0) return;

    const invScale = 1.0 / 32768.0;

    if (srcRate === sampleRate) {
      for (let i = 0; i < srcFrames; i++) {
        const base = i * channels;
        const l = int16[base] * invScale;
        const r = channels === 2 ? int16[base + 1] * invScale : l;
        this.writeFrame(l, r);
      }
    } else {
      const ratio = srcRate / sampleRate;
      const outFrames = Math.max(1, Math.round(srcFrames / ratio));
      for (let i = 0; i < outFrames; i++) {
        const srcPos = i * ratio;
        const idx0 = Math.min(srcFrames - 1, Math.floor(srcPos));
        const idx1 = Math.min(srcFrames - 1, idx0 + 1);
        const frac = srcPos - idx0;
        const b0 = idx0 * channels;
        const b1 = idx1 * channels;

        const l0 = int16[b0] * invScale;
        const l1 = int16[b1] * invScale;
        const l = l0 + (l1 - l0) * frac;

        const r0 = channels === 2 ? int16[b0 + 1] * invScale : l0;
        const r1 = channels === 2 ? int16[b1 + 1] * invScale : l1;
        const r = r0 + (r1 - r0) * frac;
        this.writeFrame(l, r);
      }
    }

    if (this.bufferedFrames > this.maxLeadFrames) {
      const drop = this.bufferedFrames - this.targetLeadFrames;
      this.readIndex = (this.readIndex + drop) & this.mask;
      this.bufferedFrames -= drop;
      this.overflows += 1;
    }
  }

  writeFrame(l, r) {
    if (this.bufferedFrames >= this.capacityFrames - 1) {
      this.readIndex = (this.readIndex + 1) & this.mask;
      this.bufferedFrames -= 1;
      this.overflows += 1;
    }
    this.ringL[this.writeIndex] = l;
    this.ringR[this.writeIndex] = r;
    this.writeIndex = (this.writeIndex + 1) & this.mask;
    this.bufferedFrames += 1;
  }

  process(_inputs, outputs) {
    const output = outputs[0];
    if (!output || output.length === 0) return true;

    const outL = output[0];
    const outR = output.length > 1 ? output[1] : null;
    const blockLen = outL.length;

    if (!this.started) {
      if (this.bufferedFrames < this.targetLeadFrames) {
        outL.fill(0);
        if (outR) outR.fill(0);
        return true;
      }
      this.started = true;
    }

    const available = this.bufferedFrames;
    const toRead = available < blockLen ? available : blockLen;
    const g = this.gain;

    for (let i = 0; i < toRead; i++) {
      const idx = (this.readIndex + i) & this.mask;
      const l = this.ringL[idx] * g;
      const r = this.ringR[idx] * g;
      outL[i] = l;
      if (outR) outR[i] = r;
      const absMax = Math.max(Math.abs(l), Math.abs(r));
      if (absMax > this.peakLevel) this.peakLevel = absMax;
    }

    this.readIndex = (this.readIndex + toRead) & this.mask;
    this.bufferedFrames -= toRead;

    if (toRead < blockLen) {
      for (let i = toRead; i < blockLen; i++) {
        outL[i] = 0;
        if (outR) outR[i] = 0;
      }
      this.underruns += 1;
      this.started = false;
    }

    this.framesSinceReport += blockLen;
    if (this.framesSinceReport >= this.reportIntervalFrames) {
      this.framesSinceReport = 0;
      const bufferedMs = Math.round((this.bufferedFrames / sampleRate) * 1000);
      const vuLevel = Math.min(100, Math.round(this.peakLevel * 100));
      this.peakLevel = 0;
      this.port.postMessage({
        type: "telemetry",
        bufferedFrames: this.bufferedFrames,
        bufferedMs,
        underruns: this.underruns,
        overflows: this.overflows,
        vuLevel,
      });
    }

    return true;
  }
}

class JisrMicWorkletProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.targetRate = 48000;
    this.chunkSamples = Math.round((this.targetRate * 20) / 1000);
    this.acc = new Int16Array(4096);
    this.accLen = 0;
    this.peak = 0;
    this.active = true;

    this.port.onmessage = (event) => {
      const msg = event.data;
      if (!msg || typeof msg !== "object") return;
      if (msg.type === "config") {
        const sr = Number(msg.targetRate);
        if ([16000, 24000, 48000].includes(sr)) {
          this.targetRate = sr;
          this.chunkSamples = Math.max(160, Math.round((sr * 20) / 1000));
          this.accLen = 0;
        }
      } else if (msg.type === "stop") {
        this.active = false;
        this.accLen = 0;
      }
    };
  }

  flushChunk() {
    const sr = this.targetRate;
    const count = this.accLen;
    if (count <= 0) return;

    const buf = new ArrayBuffer(4 + count * 2);
    const hdr = new Uint8Array(buf, 0, 4);
    hdr[0] = 0x4a; // 'J'
    hdr[1] = 0x4d; // 'M'
    hdr[2] = sr & 0xff;
    hdr[3] = (sr >> 8) & 0xff;

    const pcmView = new Int16Array(buf, 4, count);
    pcmView.set(this.acc.subarray(0, count));
    const vuLevel = Math.min(100, Math.round(this.peak * 100));
    this.peak = 0;
    this.accLen = 0;

    this.port.postMessage({ type: "mic_chunk", buffer: buf, vuLevel }, [buf]);
  }

  process(inputs) {
    if (!this.active) return false;
    const input = inputs[0];
    if (!input || input.length === 0 || !input[0]) return true;
    const mono = input[0];
    const inLen = mono.length;
    if (inLen === 0) return true;

    const dstRate = this.targetRate;
    if (dstRate === sampleRate) {
      for (let i = 0; i < inLen; i++) {
        const s = mono[i];
        const abs = Math.abs(s);
        if (abs > this.peak) this.peak = abs;
        const clamped = s > 1 ? 1 : s < -1 ? -1 : s;
        this.acc[this.accLen++] = Math.round(clamped * 32767);
        if (this.accLen >= this.chunkSamples) this.flushChunk();
      }
    } else {
      const ratio = sampleRate / dstRate;
      const outFrames = Math.max(1, Math.round(inLen / ratio));
      for (let i = 0; i < outFrames; i++) {
        const pos = i * ratio;
        const idx0 = Math.min(inLen - 1, Math.floor(pos));
        const idx1 = Math.min(inLen - 1, idx0 + 1);
        const frac = pos - idx0;
        const s = mono[idx0] + (mono[idx1] - mono[idx0]) * frac;
        const abs = Math.abs(s);
        if (abs > this.peak) this.peak = abs;
        const clamped = s > 1 ? 1 : s < -1 ? -1 : s;
        this.acc[this.accLen++] = Math.round(clamped * 32767);
        if (this.accLen >= this.chunkSamples) this.flushChunk();
      }
    }

    return true;
  }
}

registerProcessor("jisr-pcm-worklet", JisrPcmWorkletProcessor);
registerProcessor("jisr-mic-worklet", JisrMicWorkletProcessor);
