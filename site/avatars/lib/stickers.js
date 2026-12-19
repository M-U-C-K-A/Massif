// Text stickers: big rounded lettering placed with the mascot, like a chat
// sticker, with an entrance timed from the start of the clip.
// A sticker is { text, place, x, y, color, entrance, delay, size, bubble }:
//   place: above, behind, left, right, or custom (x, y in the 200-unit box)
//   entrance: pop, bounce, type, wiggle; delay in seconds; size s, m or l

export const PLACES = ['above', 'behind', 'left', 'right'];
export const ENTRANCES = ['pop', 'bounce', 'type', 'wiggle'];
export const SIZES = { s: 24, m: 34, l: 46 };
export const FONT = 'Fredoka';
const INK = '#211E1B';
const HEX = /^#[0-9a-fA-F]{6}$/;

const ANCHORS = {
  above: { x: 100, y: -14, rot: -4 },
  behind: { x: 100, y: 46, rot: -6 },
  left: { x: 20, y: 44, rot: -10 },
  right: { x: 182, y: 40, rot: 9 },
};

const f1 = (v) => (Math.round(v * 100) / 100).toString();
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// Fredoka Bold's advance widths, roughly, in ems: enough to size a bubble.
export function textWidth(text) {
  let w = 0;
  for (const ch of text) {
    if ('Iil1!.,:;|\''.includes(ch)) w += 0.3;
    else if (ch === ' ') w += 0.28;
    else if ('MWmw'.includes(ch)) w += 0.86;
    else if ('?JjfrtT'.includes(ch)) w += 0.52;
    else if (ch >= 'A' && ch <= 'Z') w += 0.66;
    else w += 0.58;
  }
  return Math.max(w, 0.4);
}

export function presets(c) {
  const k = c.colors;
  const sets = {
    communication: [
      { text: 'SUP?', place: 'above', color: k.base, entrance: 'pop', bubble: true },
      { text: 'HI!', place: 'right', color: k.light, entrance: 'wiggle' },
      { text: 'LOL', place: 'above', color: k.base, entrance: 'bounce' },
      { text: 'BRB', place: 'left', color: k.light, entrance: 'type', size: 's' },
      { text: '?!', place: 'right', color: '#FFD23F', entrance: 'pop', size: 'l' },
    ],
    render: [
      { text: 'WOW', place: 'above', color: k.base, entrance: 'pop', size: 'l' },
      { text: 'OOH!', place: 'above', color: k.shade, entrance: 'type', bubble: true },
      { text: 'GG', place: 'behind', color: k.light, entrance: 'bounce', size: 'l' },
      { text: '?!', place: 'right', color: k.light, entrance: 'wiggle' },
      { text: 'NICE', place: 'left', color: k.base, entrance: 'pop', size: 's' },
    ],
    terrain: [
      { text: 'ZEN', place: 'above', color: k.base, entrance: 'type' },
      { text: 'OK', place: 'right', color: k.shade, entrance: 'pop', bubble: true },
      { text: 'GG', place: 'behind', color: k.light, entrance: 'bounce', size: 'l' },
      { text: 'CHILL', place: 'above', color: k.light, entrance: 'wiggle' },
      { text: 'HI!', place: 'left', color: k.base, entrance: 'pop' },
    ],
    world: [
      { text: 'BUILD!', place: 'above', color: k.base, entrance: 'bounce' },
      { text: 'GG', place: 'right', color: k.shade, entrance: 'pop', bubble: true },
      { text: 'OK', place: 'left', color: k.light, entrance: 'wiggle' },
      { text: 'BRB', place: 'above', color: k.base, entrance: 'type', bubble: true },
      { text: 'HI!', place: 'behind', color: k.light, entrance: 'pop', size: 'l' },
    ],
  };
  const list = sets[c.id] || [
    { text: 'HI!', place: 'above', color: k.base, entrance: 'pop', bubble: true },
    { text: 'GG', place: 'right', color: k.light, entrance: 'wiggle' },
    { text: 'WOW', place: 'above', color: k.base, entrance: 'bounce' },
    { text: 'OK', place: 'behind', color: k.light, entrance: 'pop', size: 'l' },
  ];
  return list.map((s) => normalize(s));
}

export function normalize(s) {
  const out = {
    text: String(s.text ?? 'HI!').replace(/[\u0000-\u001f]/g, '').slice(0, 24) || 'HI!',
    place: PLACES.includes(s.place) || s.place === 'custom' ? s.place : 'above',
    color: HEX.test(s.color || '') ? s.color : '#FF8946',
    entrance: ENTRANCES.includes(s.entrance) ? s.entrance : 'pop',
    delay: Math.max(0, Math.min(10, Number(s.delay) || 0)),
    size: SIZES[s.size] ? s.size : 'm',
    bubble: !!s.bubble,
  };
  if (out.place === 'custom') {
    out.x = Math.max(-40, Math.min(240, Number(s.x) || 100));
    out.y = Math.max(-60, Math.min(200, Number(s.y) || 0));
  }
  return out;
}

// The exported frame spans x -25 to 225: a sticker beside the mascot moves in
// so that its whole word stays in it.
const FRAME = [-25, 225];

export function anchor(s) {
  if (s.place === 'custom') return { x: s.x, y: s.y, rot: Math.max(-12, Math.min(12, (s.x - 100) / 10)) };
  const a = ANCHORS[s.place];
  const fs = SIZES[s.size] * (s.place === 'behind' ? 1.5 : 1);
  const half = (textWidth(s.text) * fs + fs * (s.bubble ? 1.2 : 0.6)) / 2;
  const lo = FRAME[0] + half + 4, hi = FRAME[1] - half - 4;
  return { ...a, x: lo > hi ? 100 : Math.max(lo, Math.min(hi, a.x)) };
}

const backOut = (u) => { const c = 2.2; return 1 + (c + 1) * Math.pow(u - 1, 3) + c * Math.pow(u - 1, 2); };
function bounceOut(u) {
  const n = 7.5625, d = 2.75;
  if (u < 1 / d) return n * u * u;
  if (u < 2 / d) return n * (u -= 1.5 / d) * u + 0.75;
  if (u < 2.5 / d) return n * (u -= 2.25 / d) * u + 0.9375;
  return n * (u -= 2.625 / d) * u + 0.984375;
}

// One sticker at `t` seconds from the start of what plays; '' before it comes in.
// opts.still draws it fully in, without motion; opts.grab marks it draggable.
export function stickerMarkup(s, t, index = 0, opts = {}) {
  const a = anchor(s);
  const local = opts.still ? 10 : t - s.delay;
  if (local < 0) return '';
  let scale = 1, dy = 0, rot = a.rot, text = s.text;
  if (s.entrance === 'pop') scale = local < 0.4 ? Math.max(0, backOut(local / 0.4)) : 1;
  else if (s.entrance === 'bounce') { dy = local < 0.8 ? -70 * (1 - bounceOut(local / 0.8)) : 0; scale = Math.min(1, 0.6 + local * 2); }
  else if (s.entrance === 'type') { const chars = [...s.text]; text = chars.slice(0, Math.min(chars.length, Math.floor(local / 0.09) + 1)).join(''); }
  else if (s.entrance === 'wiggle') { scale = local < 0.25 ? Math.max(0, backOut(local / 0.25)) : 1; rot += 14 * Math.sin(local * 19) * Math.exp(-local * 2.6); }
  // A slow bob once in, so that a sticker never looks pasted on.
  if (!opts.still) dy += Math.sin(local * 2.4 + index) * 1.3;
  const fs = SIZES[s.size] * (s.place === 'behind' ? 1.5 : 1);
  const body = `font-family="${FONT}, 'Arial Rounded MT Bold', sans-serif" font-weight="700" font-size="${f1(fs)}" text-anchor="middle" letter-spacing="${f1(fs * 0.02)}"`;
  const tx = esc(text);
  const y = f1(fs * 0.36);
  let bubble = '';
  if (s.bubble) {
    const h = fs * 1.42;
    const r = h / 2;
    const half = fs * 0.32; // half the tail's base
    const w = Math.max(textWidth(s.text) * fs + fs * 0.9, h + half * 2 + fs * 0.3);
    const flat = w / 2 - r; // the straight part of the bubble's bottom, each side of the middle
    // One outline for the bubble and its tail, so that they join without a seam.
    let bottom = `H${f1(-flat)}`;
    if (s.place !== 'behind') {
      // The tail points down towards the mascot.
      const dir = a.x < 70 ? 1 : a.x > 130 ? -1 : 0;
      const bx = Math.max(-(flat - half), Math.min(flat - half, dir * w * 0.22));
      bottom = `H${f1(bx + half)} L${f1(bx + dir * fs * 0.35)} ${f1(r + fs * 0.5)} L${f1(bx - half)} ${f1(r)} H${f1(-flat)}`;
    }
    const d = `M${f1(-flat)} ${f1(-r)} H${f1(flat)} A${f1(r)} ${f1(r)} 0 0 1 ${f1(flat)} ${f1(r)} ${bottom} A${f1(r)} ${f1(r)} 0 0 1 ${f1(-flat)} ${f1(-r)} Z`;
    bubble = `<path d="${d}" fill="#fff" stroke="#fff" stroke-width="${f1(fs * 0.3)}" stroke-linejoin="round"/>`
      + `<path d="${d}" fill="#fff" stroke="${INK}" stroke-width="${f1(fs * 0.1)}" stroke-linejoin="round"/>`;
  }
  const letters = (s.bubble ? '' : `<text ${body} y="${y}" fill="#fff" stroke="#fff" stroke-width="${f1(fs * 0.42)}" stroke-linejoin="round">${tx}</text>`)
    + `<text ${body} y="${y}" fill="${INK}" stroke="${INK}" stroke-width="${f1(fs * 0.2)}" stroke-linejoin="round">${tx}</text>`
    + `<text ${body} y="${y}" fill="${s.color}">${tx}</text>`;
  const grab = opts.grab ? ` data-sticker="${index}" style="cursor:move"` : '';
  return `<g transform="translate(${f1(a.x)} ${f1(a.y + dy)}) rotate(${f1(rot)}) scale(${f1(scale)})"${grab}>${bubble}${letters}</g>`;
}

export function stickersMarkup(list, t, layer, opts = {}) {
  if (!list || !list.length) return '';
  return list.map((s, i) => ((s.place === 'behind') === (layer === 'behind') ? stickerMarkup(s, t, i, opts) : '')).join('');
}

// The font, embedded in exported SVG files so that they draw the same anywhere.
export let fontCss = '';
export async function loadFont(url) {
  try {
    const buf = new Uint8Array(await (await fetch(url)).arrayBuffer());
    let bin = '';
    for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
    fontCss = `@font-face{font-family:${FONT};font-weight:300 700;src:url(data:font/woff2;base64,${btoa(bin)}) format("woff2")}`;
  } catch { fontCss = ''; }
  return fontCss;
}
