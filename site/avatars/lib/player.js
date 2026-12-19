// Plays a state (clips one after another) or a single clip, with blinks,
// one-shot overlays (nod, bounce, spin) and a pose set by hand on top.

import { REST } from './render.js';
import { sampleClip, addPose, mixPose } from './clips.js';

export function rng(seed) {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13; s >>>= 0;
    s ^= s >> 17;
    s ^= s << 5; s >>>= 0;
    return s / 4294967296;
  };
}

const BLEND = 0.28;

export class Player {
  constructor(lib, { random = Math.random } = {}) {
    this.lib = lib; // { clips, states }
    this.random = random;
    this.mode = 'state';
    this.stateName = 'idle';
    this.clipName = null;
    this.clipTime = 0;
    this.time = 0;
    this.playing = true;
    this.faceOverride = null;
    this.overlays = [];
    this.handPose = null; // a pose set by hand: replaces the clip's until play resumes
    this.from = null; // the pose a new clip blends from
    this.fromAt = 0;
    this.seqIndex = 0;
    this.repeatLeft = 0;
    this.nextBlink = 1.8;
    this.blinkAt = -1;
    this.last = { pose: { ...REST }, face: 'neutral' };
    this.pickNext(true);
  }

  get clip() { return this.lib.clips[this.clipName]; }

  playState(name) {
    this.mode = 'state';
    this.stateName = name;
    this.seqIndex = 0;
    this.repeatLeft = 0;
    this.handPose = null;
    this.playing = true;
    this.pickNext(false);
  }

  playClip(name) {
    this.mode = 'clip';
    this.handPose = null;
    this.playing = true;
    this.start(name);
  }

  start(name) {
    this.from = this.last.pose;
    this.fromAt = this.time;
    this.clipName = name;
    this.clipTime = 0;
  }

  pickNext(first) {
    if (this.mode === 'clip') { this.start(this.clipName); return; }
    const st = this.lib.states[this.stateName] || this.lib.states.idle;
    const entries = st.clips.filter(([c]) => this.lib.clips[c]);
    if (!entries.length) return;
    if (this.repeatLeft > 0 && this.clipName) { this.repeatLeft--; this.start(this.clipName); return; }
    let pick;
    if (st.mode === 'shuffle') {
      const pool = entries.length > 1 ? entries.filter(([c]) => c !== this.clipName) : entries;
      pick = pool[Math.floor(this.random() * pool.length)];
    } else {
      pick = entries[this.seqIndex % entries.length];
      this.seqIndex++;
    }
    this.repeatLeft = Math.max(0, (pick[1] || 1) - 1);
    this.start(pick[0]);
    if (first) this.from = null;
  }

  stop() {
    this.playing = false;
    this.handPose = null;
    this.overlays = [];
    this.clipTime = 0;
    this.from = null;
  }

  overlay(name) {
    if (this.lib.clips[name]) this.overlays.push({ name, t: 0 });
  }

  tick(dt) {
    this.time += dt;
    if (this.playing && !this.handPose) {
      this.clipTime += dt;
      const c = this.clip;
      if (c && this.clipTime >= c.duration) {
        const over = this.clipTime - c.duration;
        this.pickNext(false);
        this.clipTime = over;
      }
    }
    for (const o of this.overlays) o.t += dt;
    this.overlays = this.overlays.filter((o) => o.t < this.lib.clips[o.name].duration);
    return this.sample();
  }

  sample() {
    const c = this.clip;
    let pose = { ...REST };
    let face = 'neutral';
    let blinks = false;
    if (c) {
      const s = sampleClip(c, Math.min(this.clipTime, c.duration));
      pose = { ...REST, ...s.pose };
      face = s.face || 'neutral';
      blinks = s.blinks;
    }
    if (this.from && this.playing) {
      const u = (this.time - this.fromAt) / BLEND;
      if (u < 1) pose = mixPose(this.from, pose, u * u * (3 - 2 * u));
      else this.from = null;
    }
    if (this.handPose) pose = { ...pose, ...this.handPose };
    for (const o of this.overlays) {
      const s = sampleClip(this.lib.clips[o.name], o.t);
      pose = addPose(pose, s.pose);
    }
    if (this.faceOverride) face = this.faceOverride;
    // A change of face hides under a blink.
    if (this.prevFace && face !== this.prevFace && this.time - this.blinkAt > 0.18) this.blinkAt = this.time - 0.07;
    this.prevFace = face;
    if (!blinks) {
      if (this.time >= this.nextBlink) {
        this.blinkAt = this.time;
        this.nextBlink = this.time + 2.4 + this.random() * 2.8;
      }
      const u = (this.time - this.blinkAt) / 0.18;
      if (u >= 0 && u < 1) pose.blink = Math.max(pose.blink, 1 - Math.abs(u * 2 - 1));
    }
    this.last = { pose, face };
    return this.last;
  }
}
