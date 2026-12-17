// Jisr (جِسر) AudioWorkletProcessor — Zero-allocation PCM s16le Circular Ring Buffer
// Designed for 15-30 ms low-latency playback on secure contexts (127.0.0.1 / HTTPS)

class JisrPcmWorkletProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.sourceRate = 48000;
    this.sourceChannels = 2;
    this.gain = 1.0;

    // Pre-allocated stereo circular ring buffer (~250 ms max at 48 kHz)
    // Capacity in frames = 16384 (~341 ms at 48 kHz, power of 2 for bitmasking)
    this.capacityFrames = 16384;
    this.mask = this.capacityFrames - 1;
    this.ringL = new Float32Array(this.capacityFrames);
    this.ringR = new Float32Array(this.capacityFrames);
    this.writeIndex = 0;
    this.readIndex = 0;
    this.bufferedFrames = 0;

    // Target jitter buffer: ~20 ms, hard cap ~70 ms before catching up
    this.targetLeadFrames = Math.round(sampleRate * 0.02);
    this.maxLeadFrames = Math.round(sampleRate * 0.075);
    this.started = false;

    this.underruns = 0;
    this.overflows = 0;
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
        const channels = msg.channels === 1 ? 1 : 2;
        const srcRate = Number.isFinite(msg.sampleRate) && msg.sampleRate > 0
          ? msg.sampleRate
          : this.sourceRate;
        this.pushInt16Pcm(new Int16Array(msg.buffer), channels, srcRate);
      }
    };
  }

  resetBuffer() {
    this.writeIndex = 0;
    this.readIndex = 0;
    this.bufferedFrames = 0;
    this.started = false;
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
      // Linear resampling into AudioContext sampleRate with zero heap allocation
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

    // Trim excessive jitter backlog to stay within low-latency 15-30 ms window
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
      this.port.postMessage({
        type: "telemetry",
        bufferedFrames: this.bufferedFrames,
        bufferedMs,
        underruns: this.underruns,
        overflows: this.overflows,
      });
    }

    return true;
  }
}

registerProcessor("jisr-pcm-worklet", JisrPcmWorkletProcessor);
