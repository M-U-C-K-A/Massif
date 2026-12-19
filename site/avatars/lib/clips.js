// Clips are keyframes on a few channels; states play clips one after another.
// A key is [time, value, ease], the ease shaping the way into that key:
// 'io' (default) in and out, 'l' linear, 'o' out, 'i' in, 'b' out with an overshoot.

import { REST } from './render.js';

export const CHANNELS = ['x', 'y', 'zoom', 'rx', 'ry', 'rz', 'sx', 'sy', 'lookX', 'lookY', 'blink', 'wave'];
const MULTIPLY = new Set(['zoom', 'sx', 'sy']);
export const LANES = [
  { name: 'Position', channels: ['x', 'y'] },
  { name: 'Rotation', channels: ['rx', 'ry', 'rz'] },
  { name: 'Zoom', channels: ['zoom', 'sx', 'sy'] },
  { name: 'Face', channels: [] },
];

const EASE = {
  l: (u) => u,
  i: (u) => u * u * u,
  o: (u) => 1 - Math.pow(1 - u, 3),
  io: (u) => (u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2),
  b: (u) => { const c = 1.70158; return 1 + (c + 1) * Math.pow(u - 1, 3) + c * Math.pow(u - 1, 2); },
};

function sampleTrack(keys, t) {
  if (t <= keys[0][0]) return keys[0][1];
  for (let i = 1; i < keys.length; i++) {
    const [t1, v1, e] = keys[i];
    if (t <= t1) {
      const [t0, v0] = keys[i - 1];
      const u = t1 > t0 ? (t - t0) / (t1 - t0) : 1;
      return v0 + (v1 - v0) * (EASE[e || 'io'] || EASE.io)(u);
    }
  }
  return keys[keys.length - 1][1];
}

export function sampleClip(clip, t) {
  const pose = {};
  for (const [ch, keys] of Object.entries(clip.tracks)) if (keys.length) pose[ch] = sampleTrack(keys, t);
  let face = null;
  for (const [ft, name] of clip.faces || []) if (t >= ft) face = name;
  return { pose, face, blinks: !!clip.tracks.blink };
}

// Puts an overlay (nod, bounce, spin) on top of a pose.
export function addPose(base, over) {
  const out = { ...base };
  for (const [ch, v] of Object.entries(over)) {
    const rest = REST[ch];
    if (MULTIPLY.has(ch)) out[ch] = (out[ch] ?? rest) * (v / rest);
    else out[ch] = (out[ch] ?? rest) + (v - rest);
  }
  return out;
}

export function mixPose(a, b, u) {
  const out = {};
  for (const ch of CHANNELS) {
    const va = a[ch] ?? REST[ch];
    const vb = b[ch] ?? REST[ch];
    out[ch] = va + (vb - va) * u;
  }
  return out;
}

const k = (t, v, e) => (e ? [t, v, e] : [t, v]);

export const BUILT_IN_CLIPS = {
  Idle_A: {
    duration: 4,
    tracks: {
      zoom: [k(0, 1), k(1, 1.035), k(2, 1), k(3, 1.035), k(4, 1)],
      sy: [k(0, 1), k(1, 1.02), k(2, 1), k(3, 1.02), k(4, 1)],
      ry: [k(0, 0), k(0.9, 0), k(1.3, -24), k(2.1, -24), k(2.6, 18), k(3.3, 18), k(3.8, 0), k(4, 0)],
    },
    faces: [[0, 'neutral']],
  },
  Idle_B: {
    duration: 4,
    tracks: {
      rz: [k(0, 0), k(1, -3), k(2, 0), k(3, 3), k(4, 0)],
      y: [k(0, 0), k(0.5, -3), k(1, 0), k(1.5, -3), k(2, 0), k(2.5, -3), k(3, 0), k(3.5, -3), k(4, 0)],
      ry: [k(0, 0), k(1.2, 14), k(2.8, 14), k(4, 0)],
      wave: [k(0, 0), k(1.5, 0), k(1.8, 1), k(2.1, 0), k(2.4, 1), k(2.7, 0), k(4, 0)],
    },
    faces: [[0, 'neutral'], [1.6, 'happy'], [2.8, 'neutral']],
  },
  Idle_C: {
    duration: 6,
    tracks: {
      zoom: [k(0, 1), k(1.5, 1.03), k(3, 1), k(4.5, 1.03), k(6, 1)],
      ry: [k(0, 0), k(1, -32), k(2.2, -32), k(2.8, 0), k(4.6, 0), k(5.2, 26), k(5.7, 26), k(6, 0)],
      rx: [k(0, 0), k(2.8, 0), k(3.3, -16), k(4.4, -16), k(4.8, 0), k(6, 0)],
    },
    faces: [[0, 'neutral'], [3.2, 'inspecting'], [4.6, 'neutral']],
  },
  Look_around: {
    duration: 4,
    tracks: {
      ry: [k(0, 0), k(0.6, -38, 'o'), k(1.4, -38), k(2.1, 38, 'io'), k(2.9, 38), k(3.5, 0), k(4, 0)],
      rx: [k(0, 0), k(1.4, 0), k(1.75, -8), k(2.1, 0), k(4, 0)],
      rz: [k(0, 0), k(0.6, -3), k(1.4, -3), k(2.1, 3), k(2.9, 3), k(3.5, 0), k(4, 0)],
    },
    faces: [[0, 'neutral'], [0.7, 'inspecting'], [3.4, 'neutral']],
  },
  Jump: {
    duration: 1.3,
    tracks: {
      y: [k(0, 0), k(0.25, 4), k(0.6, -62, 'o'), k(0.95, 0, 'i'), k(1.1, 3), k(1.3, 0)],
      sx: [k(0, 1), k(0.25, 1.14), k(0.4, 0.9), k(0.85, 0.96), k(1.0, 1.16), k(1.3, 1)],
      sy: [k(0, 1), k(0.25, 0.84), k(0.4, 1.14), k(0.85, 1.04), k(1.0, 0.84), k(1.3, 1, 'b')],
    },
    faces: [[0, 'neutral'], [0.3, 'joyful'], [1.05, 'happy']],
  },
  Bounce: {
    duration: 0.9,
    tracks: {
      y: [k(0, 0), k(0.2, -22, 'o'), k(0.4, 0, 'i'), k(0.6, -12, 'o'), k(0.78, 0, 'i'), k(0.9, 0)],
      sy: [k(0, 1), k(0.2, 1.06), k(0.4, 0.88), k(0.55, 1.04), k(0.78, 0.92), k(0.9, 1)],
      sx: [k(0, 1), k(0.2, 0.96), k(0.4, 1.1), k(0.55, 0.98), k(0.78, 1.06), k(0.9, 1)],
    },
    faces: [],
  },
  Spin: {
    duration: 1.2,
    tracks: {
      ry: [k(0, 0), k(1.0, 360), k(1.2, 360)],
      y: [k(0, 0), k(0.5, -16, 'o'), k(1.0, 0, 'i'), k(1.2, 0)],
      sy: [k(0, 1), k(0.1, 0.92), k(0.3, 1.05), k(1.0, 1), k(1.08, 0.94), k(1.2, 1)],
    },
    faces: [],
  },
  Nod: {
    duration: 0.9,
    tracks: {
      rx: [k(0, 0), k(0.2, 22), k(0.4, -4), k(0.6, 16), k(0.9, 0)],
      y: [k(0, 0), k(0.2, 3), k(0.4, 0), k(0.6, 2), k(0.9, 0)],
    },
    faces: [],
  },
  Blink: {
    duration: 0.6,
    tracks: { blink: [k(0, 0), k(0.1, 1, 'i'), k(0.2, 0, 'o'), k(0.32, 1, 'i'), k(0.45, 0, 'o'), k(0.6, 0)] },
    faces: [],
  },
  Close_eyes: {
    duration: 3,
    tracks: {
      blink: [k(0, 0), k(0.4, 1), k(2.4, 1), k(2.7, 0), k(3, 0)],
      zoom: [k(0, 1), k(1.4, 1.03), k(2.4, 1), k(3, 1)],
      rx: [k(0, 0), k(0.5, 8), k(2.4, 8), k(2.8, 0), k(3, 0)],
    },
    faces: [[0, 'neutral'], [0.4, 'calm'], [2.5, 'neutral']],
  },
  Happy: {
    duration: 2,
    tracks: {
      y: [k(0, 0), k(0.25, -14, 'o'), k(0.5, 0, 'i'), k(0.75, -14, 'o'), k(1, 0, 'i'), k(2, 0)],
      rz: [k(0, 0), k(1, 0), k(1.25, -6), k(1.5, 6), k(1.75, -3), k(2, 0)],
      sy: [k(0, 1), k(0.5, 0.92), k(0.6, 1), k(1, 0.92), k(1.15, 1), k(2, 1)],
      wave: [k(0, 0), k(0.3, 1), k(0.6, 0), k(0.9, 1), k(1.2, 0), k(2, 0)],
    },
    faces: [[0, 'happy'], [0.9, 'joyful'], [1.6, 'happy']],
  },
  Sad: {
    duration: 3.2,
    tracks: {
      y: [k(0, 0), k(0.8, 6), k(2.6, 6), k(3.2, 0)],
      rx: [k(0, 0), k(0.8, 14), k(2.6, 14), k(3.2, 0)],
      rz: [k(0, 0), k(0.8, -5), k(1.7, -2), k(2.6, -5), k(3.2, 0)],
      sy: [k(0, 1), k(0.8, 0.94), k(2.6, 0.94), k(3.2, 1)],
    },
    faces: [[0, 'sad']],
  },
  Angry: {
    duration: 2,
    tracks: {
      rz: [k(0, 0), k(0.1, -4, 'l'), k(0.2, 4, 'l'), k(0.3, -4, 'l'), k(0.4, 4, 'l'), k(0.5, -3, 'l'), k(0.6, 3, 'l'), k(0.7, 0), k(2, 0)],
      sy: [k(0, 1), k(0.3, 0.9), k(1.6, 0.92), k(2, 1)],
      sx: [k(0, 1), k(0.3, 1.06), k(1.6, 1.05), k(2, 1)],
      rx: [k(0, 0), k(0.3, -6), k(1.6, -6), k(2, 0)],
    },
    faces: [[0, 'angry']],
  },
  Surprised: {
    duration: 1.6,
    tracks: {
      y: [k(0, 0), k(0.15, -16, 'o'), k(0.45, 0, 'i'), k(1.6, 0)],
      zoom: [k(0, 1), k(0.15, 1.08), k(1.2, 1.05), k(1.6, 1)],
      sy: [k(0, 1), k(0.15, 1.12), k(0.45, 0.9), k(0.6, 1.02), k(1.6, 1)],
      rx: [k(0, 0), k(0.15, -10), k(1.2, -6), k(1.6, 0)],
    },
    faces: [[0, 'surprised']],
  },
  Sleepy: {
    duration: 5,
    tracks: {
      rz: [k(0, 0), k(2, 9), k(2.4, 9), k(2.7, 0, 'o'), k(4.5, 7), k(5, 0)],
      y: [k(0, 0), k(2, 4), k(2.4, 4), k(2.7, 0), k(4.5, 3), k(5, 0)],
      zoom: [k(0, 1), k(1.2, 1.04), k(2.4, 1), k(3.7, 1.04), k(5, 1)],
      rx: [k(0, 0), k(2, 12), k(2.4, 12), k(2.7, -4), k(3, 0), k(4.5, 10), k(5, 0)],
    },
    faces: [[0, 'sleepy'], [2.5, 'surprised'], [2.9, 'squinted'], [3.4, 'sleepy']],
  },
  Think: {
    duration: 3,
    tracks: {
      ry: [k(0, 0), k(0.5, 22), k(2.5, 22), k(3, 0)],
      rx: [k(0, 0), k(0.5, -14), k(2.5, -14), k(3, 0)],
      rz: [k(0, 0), k(0.5, 5), k(1.5, 3), k(2.5, 5), k(3, 0)],
    },
    faces: [[0, 'neutral'], [0.4, 'inspecting'], [1.6, 'confused'], [2.6, 'neutral']],
  },
  Join: {
    duration: 1.2,
    tracks: {
      zoom: [k(0, 0), k(0.55, 1.12, 'o'), k(0.8, 0.96), k(1.2, 1)],
      ry: [k(0, -180), k(0.8, 0, 'o'), k(1.2, 0)],
      y: [k(0, 0), k(0.5, -24, 'o'), k(0.85, 0, 'i'), k(1.2, 0)],
    },
    faces: [[0, 'happy'], [0.9, 'neutral']],
  },
  Celebrate: {
    duration: 1.8,
    tracks: {
      y: [k(0, 0), k(0.2, 4), k(0.6, -70, 'o'), k(1.0, 0, 'i'), k(1.2, 3), k(1.8, 0)],
      ry: [k(0, 0), k(0.25, 0), k(1.0, 360, 'io'), k(1.8, 360)],
      sy: [k(0, 1), k(0.2, 0.85), k(0.4, 1.12), k(1.0, 1), k(1.1, 0.86), k(1.8, 1, 'b')],
      sx: [k(0, 1), k(0.2, 1.12), k(0.4, 0.92), k(1.0, 1), k(1.1, 1.12), k(1.8, 1)],
      wave: [k(0, 0), k(0.6, 1), k(1.1, 0), k(1.4, 1), k(1.8, 0)],
    },
    faces: [[0, 'happy'], [0.25, 'joyful'], [1.3, 'wink']],
  },
  Dizzy: {
    duration: 2.4,
    tracks: {
      rz: [k(0, 0), k(0.4, 10), k(0.8, -10), k(1.2, 8), k(1.6, -6), k(2, 3), k(2.4, 0)],
      x: [k(0, 0), k(0.4, 6), k(0.8, -6), k(1.2, 5), k(1.6, -3), k(2.4, 0)],
      sy: [k(0, 1), k(0.4, 0.94), k(1.2, 0.96), k(2.4, 1)],
    },
    faces: [[0, 'ko'], [2.1, 'squinted']],
  },
};

export const BUILT_IN_STATES = {
  idle: { mode: 'shuffle', clips: [['Idle_A', 1], ['Idle_B', 2], ['Idle_C', 1], ['Blink', 1]] },
  happy: { mode: 'shuffle', clips: [['Happy', 2], ['Bounce', 1], ['Idle_B', 1]] },
  celebrating: { mode: 'sequence', clips: [['Jump', 1], ['Celebrate', 1], ['Happy', 1]] },
  sad: { mode: 'sequence', clips: [['Sad', 1]] },
  angry: { mode: 'sequence', clips: [['Angry', 1]] },
  surprised: { mode: 'sequence', clips: [['Surprised', 1], ['Look_around', 1]] },
  sleepy: { mode: 'sequence', clips: [['Close_eyes', 1], ['Sleepy', 2]] },
  thinking: { mode: 'shuffle', clips: [['Think', 2], ['Look_around', 1]] },
  waving: { mode: 'sequence', clips: [['Idle_B', 1], ['Nod', 1]] },
  dizzy: { mode: 'sequence', clips: [['Spin', 2], ['Dizzy', 1]] },
  joining: { mode: 'sequence', clips: [['Join', 1], ['Idle_A', 1]] },
};

export const OVERLAYS = { nod: 'Nod', bounce: 'Bounce', spin: 'Spin' };

// A clip of one's own is a list of steps, each a clip and maybe a face that
// replaces the step's own faces; it is flattened into keyframes here.
export function composeClip(steps, clips) {
  const tracks = {};
  const faces = [];
  let t0 = 0;
  for (const step of steps) {
    const src = clips[step.clip];
    if (!src) continue;
    for (const [ch, keys] of Object.entries(src.tracks)) {
      if (!tracks[ch]) tracks[ch] = t0 > 0 ? [[0, REST[ch]], [t0, REST[ch]]] : [];
      // Each step starts and ends at rest, so the steps join without a jump.
      if (tracks[ch].length && tracks[ch][tracks[ch].length - 1][0] < t0) tracks[ch].push([t0, REST[ch]]);
      for (const key of keys) tracks[ch].push([t0 + key[0], key[1], key[2]]);
    }
    if (step.face) faces.push([t0, step.face]);
    else {
      if (!(src.faces || []).some(([ft]) => ft === 0)) faces.push([t0, 'neutral']);
      for (const [ft, name] of src.faces || []) faces.push([t0 + ft, name]);
    }
    t0 += src.duration;
  }
  for (const keys of Object.values(tracks)) if (keys.length && keys[keys.length - 1][0] < t0) keys.push([t0, keys[keys.length - 1][1]]);
  return { duration: Math.max(t0, 0.1), tracks, faces };
}
