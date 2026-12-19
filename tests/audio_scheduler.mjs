// Run with node --test tests/audio_scheduler.mjs. No audio device required.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const js = readFileSync(new URL("../web/app.js", import.meta.url), "utf8");
const playerCode = js.slice(js.indexOf("const JS_IMA_INDEX_TABLE"), js.indexOf("audioPlayer = new JisrAudioPlayer()"));
const events = { addEventListener() {} };
const Player = runInNewContext(playerCode + "\nJisrAudioPlayer", {
  els: {}, window: events, document: events, navigator: {}, console,
});

function setup() {
  const starts = [];
  const player = new Player();
  player.playing = true;
  player.gainNode = {};
  player.ctx = {
    currentTime: 1,
    state: "running",
    suspend() { this.state = "suspended"; return Promise.resolve(); },
    resume() { this.state = "running"; return Promise.resolve(); },
    createBuffer(channels, frames, rate) {
      const data = Array.from({length: channels}, () => new Float32Array(frames));
      return { duration: frames / rate, getChannelData: i => data[i] };
    },
    createGain() {
      const ramps = [];
      return {
        connect() {}, disconnect() { this.disconnected = true; },
        gain: {
          ramps,
          setValueAtTime() {},
          linearRampToValueAtTime(value, time) { ramps.push({value, time}); },
          cancelScheduledValues(time) {
            while (ramps.length && ramps.at(-1).time >= time) ramps.pop();
          },
        },
      };
    },
    createBufferSource() {
      return {
        connect(dest) { this.dest = dest; },
        start(time) { starts.push({time, end: time + this.buffer.duration, dest: this.dest}); },
      };
    },
  };
  return { player, starts };
}

function packet(codec) {
  // Stereo, 960 frames (20 ms at 48 kHz). ADPCM includes two initial predictors.
  const bytes = new Uint8Array(4 + (codec ? 12 + 959 : 960 * 4));
  bytes.set([0x4a, 0x41, codec, 0]);
  if (codec) bytes.set([2, 0, 0xc0, 3], 4);
  return bytes.buffer;
}

for (const codec of [0, 1]) {
  test((codec ? "ADPCM" : "PCM") + " bursts stay bounded without overlapping queued sources", () => {
    const { player, starts } = setup();
    const audio = packet(codec);
    for (let i = 0; i < 12; i++) player.scheduleFallbackPcm(audio);
    for (let i = 1; i < starts.length; i++) assert.ok(starts[i].time >= starts[i-1].end);
    assert.ok(starts.length > 1 && starts.length < 12);
    assert.equal(player.fallbackDrops, 12 - starts.length);
    assert.ok(starts.at(-1).time <= player.ctx.currentTime + player.maxDriftSec);
    player.ctx.currentTime += 0.04;
    const end = starts.at(-1).end;
    player.scheduleFallbackPcm(audio);
    assert.equal(starts.at(-1).time, end);
  });
}

test("stable preset absorbs variable delivery without gaps or fades between packets", () => {
  const { player, starts } = setup();
  player.targetLeadSec = 0.055;
  player.maxDriftSec = 0.14;
  const audio = packet(1);
  for (let i = 0; i < 100; i++) {
    player.ctx.currentTime = 1 + Math.floor(i / 3) * 0.06;
    player.scheduleFallbackPcm(audio);
  }
  assert.equal(starts.length, 100);
  assert.equal(starts[0].time, 1.055);
  for (let i = 1; i < starts.length; i++) assert.equal(starts[i].time, starts[i-1].end);
  assert.deepEqual(starts[0].dest.gain.ramps.map(r => r.value), [1, 0]);
  player.ctx.currentTime = 4;
  player.scheduleFallbackPcm(audio);
  assert.equal(starts.at(-1).time, 4.055);
  assert.deepEqual(starts.at(-1).dest.gain.ramps.map(r => r.value), [1, 0, 1, 0]);
});

test("pause and stop discard queued audio and ignore paused arrivals", async () => {
  const { player, starts } = setup();
  const audio = packet(0);
  player.scheduleFallbackPcm(audio);
  player.pausePlayback();
  player.scheduleFallbackPcm(audio);
  assert.equal(starts.length, 1);
  assert.ok(starts[0].dest.disconnected);
  player.resumePlayback();
  player.scheduleFallbackPcm(audio);
  assert.equal(starts[1].time, starts[0].time);
  await player.stop(false);
  assert.ok(starts[1].dest.disconnected);
});
