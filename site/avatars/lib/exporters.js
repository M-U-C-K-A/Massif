// Turns a clip or a state into frames, and frames into files.

import { avatarMarkup, svgDocument } from './render.js';
import { Player, rng } from './player.js';
import { encodeGif, zip } from './encoders.js';
import { fontCss } from './stickers.js';

export const ANIM_VIEWBOX = '-25 -58 250 250';
export const STAGE_BG = { gradient: ['#1E2A47', '#090C15'] };

// Every frame of a clip played once, or of a state for `seconds`.
export function frames(lib, { kind, name, seconds, fps, seed = 7 }) {
  const p = new Player(lib, { random: rng(seed) });
  if (kind === 'clip') {
    p.mode = 'clip';
    p.clipName = name;
    p.clipTime = 0;
    p.from = null;
  } else {
    p.mode = 'state';
    p.stateName = name;
    p.seqIndex = 0;
    p.pickNext(true);
  }
  const duration = kind === 'clip' ? lib.clips[name].duration : seconds;
  const n = Math.max(1, Math.round(duration * fps));
  const out = [];
  let s = p.sample();
  for (let i = 0; i < n; i++) {
    out.push({ pose: s.pose, face: s.face, t: i / fps });
    s = p.tick(1 / fps);
  }
  return out;
}

function bgFor(background, character, alphaOk) {
  if (background === 'solid') return character.background;
  if (background === 'stage') return STAGE_BG;
  return alphaOk ? 'none' : character.background;
}

export function animatedSvg(character, list, { fps, size, background }) {
  const n = list.length;
  const dur = (n / fps).toFixed(3);
  const r = (v) => (Math.round(v * 1e5) / 1e5).toString();
  let body = '';
  list.forEach((f, i) => {
    let values, times;
    if (n === 1) { values = 'visible'; times = '0'; }
    else if (i === 0) { values = 'visible;hidden'; times = `0;${r(1 / n)}`; }
    else if (i === n - 1) { values = 'hidden;visible'; times = `0;${r(i / n)}`; }
    else { values = 'hidden;visible;hidden'; times = `0;${r(i / n)};${r((i + 1) / n)}`; }
    body += `<g visibility="${i === 0 ? 'visible' : 'hidden'}"><animate attributeName="visibility" values="${values}" keyTimes="${times}" dur="${dur}s" calcMode="discrete" repeatCount="indefinite"/>${avatarMarkup(character, f.pose, { face: f.face, uid: `f${i}`, t: f.t, shadow: true, stickers: character.stickers })}</g>`;
  });
  const bg = bgFor(background, character, true);
  let bgm = '';
  if (bg !== 'none') {
    bgm = typeof bg === 'object'
      ? `<defs><radialGradient id="bg" cx="50%" cy="55%" r="70%"><stop offset="0" stop-color="${bg.gradient[0]}"/><stop offset="1" stop-color="${bg.gradient[1]}"/></radialGradient></defs><rect x="-25" y="-58" width="250" height="250" fill="url(#bg)"/>`
      : `<rect x="-25" y="-58" width="250" height="250" fill="${bg}"/>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="${ANIM_VIEWBOX}"><title>${character.name}</title>${character.stickers?.length && fontCss ? `<style>${fontCss}</style>` : ''}${bgm}${body}</svg>`;
}

function loadImage(svg) {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    const img = new Image();
    img.onload = () => { URL.revokeObjectURL(url); resolve(img); };
    img.onerror = () => { URL.revokeObjectURL(url); reject(new Error('A frame could not be drawn.')); };
    img.src = url;
  });
}

export async function rasterFrames(character, list, { size, background, alphaOk, onProgress }) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  const bg = bgFor(background, character, alphaOk);
  const out = [];
  for (let i = 0; i < list.length; i++) {
    const f = list[i];
    const svg = svgDocument(character, f.pose, { face: f.face, uid: `r${i}`, t: f.t, shadow: true, size, viewBox: ANIM_VIEWBOX, background: bg, stickers: character.stickers });
    const img = await loadImage(svg);
    ctx.clearRect(0, 0, size, size);
    ctx.drawImage(img, 0, 0, size, size);
    out.push(ctx.getImageData(0, 0, size, size));
    if (onProgress) onProgress((i + 1) / list.length);
  }
  return out;
}

function imageDataToPng(data) {
  const c = document.createElement('canvas');
  c.width = data.width; c.height = data.height;
  c.getContext('2d').putImageData(data, 0, 0);
  return new Promise((res) => c.toBlob(res, 'image/png'));
}

export async function svgToPng(svg, size) {
  const img = await loadImage(svg);
  const c = document.createElement('canvas');
  c.width = c.height = size;
  c.getContext('2d').drawImage(img, 0, 0, size, size);
  return new Promise((res) => c.toBlob(res, 'image/png'));
}

export async function pngSequence(images, base, onProgress) {
  const files = [];
  for (let i = 0; i < images.length; i++) {
    const blob = await imageDataToPng(images[i]);
    files.push({ name: `${base}/${base}_${String(i).padStart(4, '0')}.png`, data: new Uint8Array(await blob.arrayBuffer()) });
    if (onProgress) onProgress((i + 1) / images.length);
  }
  return new Blob([zip(files)], { type: 'application/zip' });
}

export function gif(images, fps, transparent, onProgress) {
  return new Blob([encodeGif(images, { fps: Math.min(fps, 50), transparent, onProgress })], { type: 'image/gif' });
}

const VIDEO_TYPES = {
  webm: ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm'],
  mp4: ['video/mp4;codecs=avc1.42E01F', 'video/mp4;codecs=avc1', 'video/mp4'],
};

export function videoSupport(kind) {
  if (typeof MediaRecorder === 'undefined') return null;
  return VIDEO_TYPES[kind].find((t) => MediaRecorder.isTypeSupported(t)) || null;
}

// Records the frames in real time from a canvas; WebM keeps the alpha.
export async function video(images, fps, kind, onProgress) {
  const mime = videoSupport(kind);
  if (!mime) throw new Error(kind === 'mp4' ? 'This browser cannot record MP4. Chrome 126+, Edge and Safari can; WebM works in every other.' : 'This browser cannot record WebM.');
  const { width, height } = images[0];
  const canvas = document.createElement('canvas');
  canvas.width = width; canvas.height = height;
  const ctx = canvas.getContext('2d', { alpha: true });
  const bitmaps = await Promise.all(images.map((d) => createImageBitmap(d)));
  const stream = canvas.captureStream(0);
  const track = stream.getVideoTracks()[0];
  const rec = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: Math.round(width * height * fps * 0.35) });
  const chunks = [];
  rec.ondataavailable = (e) => { if (e.data.size) chunks.push(e.data); };
  const stopped = new Promise((res) => { rec.onstop = res; });
  const draw = (i) => { ctx.clearRect(0, 0, width, height); ctx.drawImage(bitmaps[i], 0, 0); track.requestFrame(); };
  draw(0);
  rec.start();
  const t0 = performance.now();
  for (let i = 0; i < bitmaps.length; i++) {
    const due = t0 + (i * 1000) / fps;
    const wait = due - performance.now();
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    draw(i);
    if (onProgress) onProgress((i + 1) / bitmaps.length);
  }
  await new Promise((r) => setTimeout(r, 1000 / fps));
  rec.stop();
  await stopped;
  track.stop();
  bitmaps.forEach((b) => b.close());
  return new Blob(chunks, { type: mime.split(';')[0] });
}
