// Draws a character as SVG markup for a pose and a face. The same function
// draws the stage, the thumbnails, the sheets and every exported frame.

import { stickersMarkup, fontCss } from './stickers.js';

export const REST = { x: 0, y: 0, zoom: 1, rx: 0, ry: 0, rz: 0, sx: 1, sy: 1, lookX: 0, lookY: 0, blink: 0, wave: 0 };

// Eyes are drawn in each eye's own frame: centred on it, turned by the
// character's eye angle, its size the character's eye size.
//   pill: the resting eye, stretched by sx and sy; lid cuts its top, by
//         `cut` of its height, tilted 'angry' (inner end down), 'sad'
//         (outer end down) or 'flat'
//   happy / closed: a thick arc up (^) or down (u)
//   round: a wide open eye with a highlight
//   line, cross
// brows: 'angry', 'sad', 'up' or 'raised' (the right one only)
// mouth: none, smile, grin, o, small, frown, flat, wavy, tongue
// blush: pink cheeks
export const FACES = {
  neutral: { left: { k: 'pill' }, right: { k: 'pill' }, mouth: 'none' },
  happy: { left: { k: 'happy' }, right: { k: 'happy' }, mouth: 'smile', blush: true },
  surprised: { left: { k: 'round' }, right: { k: 'round' }, brows: 'up', mouth: 'o' },
  sad: { left: { k: 'pill', sy: 0.9, lid: 'sad', cut: 0.34 }, right: { k: 'pill', sy: 0.9, lid: 'sad', cut: 0.34 }, brows: 'sad', mouth: 'frown' },
  sleepy: { left: { k: 'pill', sy: 0.85, lid: 'flat', cut: 0.56 }, right: { k: 'pill', sy: 0.85, lid: 'flat', cut: 0.56 }, mouth: 'small' },
  squinted: { left: { k: 'line' }, right: { k: 'line' }, mouth: 'flat' },
  calm: { left: { k: 'closed' }, right: { k: 'closed' }, mouth: 'smile', blush: true },
  inspecting: { left: { k: 'pill', sx: 1.1, sy: 1.05 }, right: { k: 'pill', lid: 'flat', cut: 0.48 }, brows: 'raised-left', mouth: 'flat' },
  confused: { left: { k: 'round', s: 0.85 }, right: { k: 'pill', sx: 0.85, sy: 0.7 }, brows: 'raised', mouth: 'wavy' },
  angry: { left: { k: 'pill', lid: 'angry', cut: 0.4 }, right: { k: 'pill', lid: 'angry', cut: 0.4 }, brows: 'angry', mouth: 'frown' },
  joyful: { left: { k: 'happy' }, right: { k: 'happy' }, mouth: 'grin', blush: true },
  wink: { left: { k: 'pill' }, right: { k: 'happy' }, mouth: 'tongue', blush: true },
  ko: { left: { k: 'cross' }, right: { k: 'cross' }, mouth: 'wavy' },
};

export const FACE_NAMES = Object.keys(FACES);

const f1 = (v) => (Math.round(v * 100) / 100).toString();
const RAD = Math.PI / 180;
const PINK = '#F4788E';

function eye(spec, w, h, color, blink, side, clipId) {
  const sw = w * 0.5;
  const stroke = `fill="none" stroke="${color}" stroke-width="${f1(sw)}" stroke-linecap="round" stroke-linejoin="round"`;
  switch (spec.k) {
    case 'happy':
      return `<path d="M${f1(-w * 0.66)} ${f1(h * 0.14)} C${f1(-w * 0.5)} ${f1(-h * 0.36)} ${f1(w * 0.5)} ${f1(-h * 0.36)} ${f1(w * 0.66)} ${f1(h * 0.14)}" ${stroke}/>`;
    case 'closed':
      return `<path d="M${f1(-w * 0.66)} ${f1(-h * 0.1)} C${f1(-w * 0.5)} ${f1(h * 0.34)} ${f1(w * 0.5)} ${f1(h * 0.34)} ${f1(w * 0.66)} ${f1(-h * 0.1)}" ${stroke}/>`;
    case 'line':
      return `<path d="M${f1(-w * 0.55)} 0 L${f1(w * 0.55)} 0" ${stroke}/>`;
    case 'cross': {
      const a = w * 0.48;
      return `<path d="M${f1(-a)} ${f1(-a)} L${f1(a)} ${f1(a)} M${f1(a)} ${f1(-a)} L${f1(-a)} ${f1(a)}" fill="none" stroke="${color}" stroke-width="${f1(w * 0.5)}" stroke-linecap="round"/>`;
    }
    case 'round': {
      const r = w * 0.8 * (spec.s || 1);
      const ry = Math.max(r * 1.08 * (1 - blink), w * 0.22);
      const hl = blink < 0.5 ? `<circle cx="${f1(r * 0.3)}" cy="${f1(-ry * 0.36)}" r="${f1(r * 0.3)}" fill="#fff"/><circle cx="${f1(-r * 0.28)}" cy="${f1(ry * 0.34)}" r="${f1(r * 0.12)}" fill="#fff" opacity=".85"/>` : '';
      return `<ellipse cx="0" cy="0" rx="${f1(r)}" ry="${f1(ry)}" fill="${color}"/>${hl}`;
    }
    default: {
      const ew = w * (spec.sx || 1);
      const full = h * (spec.sy || 1);
      const eh = Math.max(full * (1 - blink), ew * 0.62);
      const pill = `<rect x="${f1(-ew / 2)}" y="${f1(-eh / 2)}" width="${f1(ew)}" height="${f1(eh)}" rx="${f1(ew / 2)}" fill="${color}"/>`;
      if (!spec.lid || blink > 0.6) return pill;
      // The lid: what stays of the eye is under a line across its top.
      const y = -eh / 2 + eh * (spec.cut || 0.4);
      const angle = spec.lid === 'angry' ? -side * 26 : spec.lid === 'sad' ? side * 22 : 0;
      return `<clipPath id="${clipId}"><rect x="${f1(-ew * 2)}" y="${f1(y)}" width="${f1(ew * 4)}" height="${f1(eh * 2)}" transform="rotate(${angle} 0 ${f1(y)})"/></clipPath><g clip-path="url(#${clipId})">${pill}</g>`;
    }
  }
}

function brow(kind, side, w, h, color) {
  if (!kind) return '';
  // side: -1 for the left eye, 1 for the right one; the inner end points to the other eye.
  let angle = 0;
  let lift = 0;
  if (kind === 'angry') { angle = -side * 24; lift = -h * 0.08; }
  else if (kind === 'sad') angle = side * 22;
  else if (kind === 'up') lift = h * 0.22;
  else if (kind === 'raised' || kind === 'raised-left') {
    if ((kind === 'raised') !== (side > 0)) return '';
    angle = side * -12;
    lift = h * 0.24;
  }
  const y = -h * 0.86 - lift;
  return `<path d="M${f1(-w * 0.5)} ${f1(y)} L${f1(w * 0.5)} ${f1(y)}" transform="rotate(${angle} 0 ${f1(y)})" fill="none" stroke="${color}" stroke-width="${f1(w * 0.36)}" stroke-linecap="round"/>`;
}

function mouth(kind, w, color) {
  const sw = w * 0.4;
  const stroke = `fill="none" stroke="${color}" stroke-width="${f1(sw)}" stroke-linecap="round" stroke-linejoin="round"`;
  const m = w * 0.6;
  switch (kind) {
    case 'smile': return `<path d="M${f1(-m)} ${f1(-m * 0.1)} Q0 ${f1(m * 1.15)} ${f1(m)} ${f1(-m * 0.1)}" ${stroke}/>`;
    case 'frown': return `<path d="M${f1(-m * 0.85)} ${f1(m * 0.65)} Q0 ${f1(-m * 0.35)} ${f1(m * 0.85)} ${f1(m * 0.65)}" ${stroke}/>`;
    case 'flat': return `<path d="M${f1(-m * 0.6)} ${f1(m * 0.3)} L${f1(m * 0.6)} ${f1(m * 0.3)}" ${stroke}/>`;
    case 'wavy': return `<path d="M${f1(-m)} ${f1(m * 0.35)} Q${f1(-m / 2)} ${f1(-m * 0.25)} 0 ${f1(m * 0.35)} T${f1(m)} ${f1(m * 0.35)}" ${stroke}/>`;
    case 'o': return `<ellipse cx="0" cy="${f1(m * 0.5)}" rx="${f1(m * 0.5)}" ry="${f1(m * 0.66)}" fill="${color}"/><ellipse cx="0" cy="${f1(m * 0.82)}" rx="${f1(m * 0.28)}" ry="${f1(m * 0.2)}" fill="${PINK}"/>`;
    case 'small': return `<ellipse cx="0" cy="${f1(m * 0.4)}" rx="${f1(m * 0.28)}" ry="${f1(m * 0.34)}" fill="${color}"/>`;
    case 'grin': {
      const g = m * 1.15;
      return `<path d="M${f1(-g)} ${f1(-g * 0.12)} Q0 ${f1(-g * 0.22)} ${f1(g)} ${f1(-g * 0.12)} Q${f1(g * 0.92)} ${f1(g * 1.25)} 0 ${f1(g * 1.25)} Q${f1(-g * 0.92)} ${f1(g * 1.25)} ${f1(-g)} ${f1(-g * 0.12)} Z" fill="${color}" stroke="${color}" stroke-width="${f1(sw * 0.5)}" stroke-linejoin="round"/>`
        + `<path d="M${f1(-g * 0.5)} ${f1(g * 1.02)} Q0 ${f1(g * 0.5)} ${f1(g * 0.5)} ${f1(g * 1.02)} Q0 ${f1(g * 1.22)} ${f1(-g * 0.5)} ${f1(g * 1.02)} Z" fill="${PINK}"/>`;
    }
    case 'tongue':
      return `<path d="M${f1(m * 0.02)} ${f1(m * 0.45)} q${f1(m * 0.02)} ${f1(m * 0.95)} ${f1(m * 0.5)} ${f1(m * 0.75)} q${f1(m * 0.3)} ${f1(-m * 0.2)} ${f1(m * 0.15)} ${f1(-m * 0.8)} Z" fill="${PINK}" stroke="${color}" stroke-width="${f1(sw * 0.35)}" stroke-linejoin="round"/>`
        + `<path d="M${f1(-m)} ${f1(-m * 0.1)} Q0 ${f1(m * 1.1)} ${f1(m)} ${f1(-m * 0.1)}" ${stroke}/>`;
    default: return '';
  }
}

export function faceMarkup(c, face, blink, uid = 'a') {
  const e = c.eyes;
  const col = c.colors.eyes;
  const [lx, ly] = e.left;
  const [rx, ry] = e.right;
  const cheek = (side) => (face.blush ? `<ellipse cx="${f1(side * e.w * 0.2)}" cy="${f1(e.h * 0.62)}" rx="${f1(e.w * 0.62)}" ry="${f1(e.w * 0.34)}" fill="#FF9DB8" opacity=".6"/>` : '');
  const one = (x, y, spec, side) => `<g transform="translate(${f1(x)} ${f1(y)}) rotate(${e.rot})">${cheek(side)}${eye(spec, e.w, e.h, col, blink, side, `l${uid}${side > 0 ? 'r' : 'l'}`)}${brow(face.brows, side, e.w, e.h, col)}</g>`;
  const mx = (lx + rx) / 2;
  const my = (ly + ry) / 2;
  // The mouth sits under the eyes, along the face's tilt.
  // Half the eyes' tilt, so that a slanted face keeps its mouth under its middle.
  const angle = Math.atan2(ry - ly, rx - lx) / RAD / 2;
  const down = e.h * 0.95;
  const ox = -Math.sin(angle * RAD) * down;
  const oy = Math.cos(angle * RAD) * down;
  const m = face.mouth && face.mouth !== 'none' ? `<g transform="translate(${f1(mx + ox)} ${f1(my + oy)}) rotate(${f1(angle)})">${mouth(face.mouth, e.w, col)}</g>` : '';
  return one(lx, ly, face.left, -1) + one(rx, ry, face.right, 1) + m;
}

const SILHOUETTE = '#1D2026';

// opts: face (a FACES entry or a face name), uid (unique in the document),
// silhouette, shadow, t (time in seconds, for the extra part's own motion),
// stickers with stickerT (seconds into their entrance) and stickerOpts
export function avatarMarkup(c, pose = REST, opts = {}) {
  const p = { ...REST, ...pose };
  const face = typeof opts.face === 'string' ? FACES[opts.face] || FACES.neutral : opts.face || FACES.neutral;
  const uid = opts.uid || 'a';
  const col = (role) => (opts.silhouette ? SILHOUETTE : c.colors[role] || c.colors.base);
  const cy = Math.cos(p.ry * RAD);
  const sy = Math.sin(p.ry * RAD);
  const cx = Math.cos(p.rx * RAD);
  const sx = Math.sin(p.rx * RAD);
  const flip = cy < 0 ? -1 : 1;
  // Narrower side on, so that the mirror image of the back takes over unseen.
  const turn = (0.58 + 0.42 * Math.abs(cy)) * flip;
  const stretch = 1 + 0.05 * (1 - Math.abs(cy));
  const squashX = 0.9 + 0.1 * Math.abs(cx);
  const bodyT = `translate(${f1(100 + p.x)} ${f1(172 + p.y)}) rotate(${f1(p.rz)}) scale(${f1(p.zoom * p.sx * turn)} ${f1(p.zoom * p.sy * squashX * stretch)}) translate(-100 -172)`;

  const stT = opts.stickerT ?? opts.t ?? 0;
  let out = opts.stickers ? stickersMarkup(opts.stickers, stT, 'behind', opts.stickerOpts) : '';
  if (opts.shadow) {
    const lift = Math.min(1, Math.max(0, -p.y / 90));
    const w = 50 * p.zoom * (1 - lift * 0.45) * Math.max(0.6, Math.abs(turn));
    out += `<ellipse cx="${f1(100 + p.x)}" cy="176" rx="${f1(w)}" ry="${f1(w * 0.16)}" fill="#000" opacity="${f1(0.22 * (1 - lift * 0.6))}"/>`;
  }
  const t = opts.t || 0;
  let extra = '';
  if (c.extra) {
    const [px, py] = c.extra.pivot;
    let tf;
    if (c.extra.motion === 'twinkle') {
      const s = 0.85 + 0.3 * Math.pow(Math.sin(t * 2.2), 2) + p.wave * 0.3;
      tf = `translate(${px} ${py}) scale(${f1(s)}) rotate(${f1(p.wave * 30)}) translate(${-px} ${-py})`;
    } else {
      const a = Math.sin(t * 2.6) * 7 + p.wave * 18;
      tf = `rotate(${f1(a)} ${px} ${py})`;
    }
    extra = `<path d="${c.extra.d}" fill="${col(c.extra.role)}" transform="${tf}"/>`;
  }
  // A light parallax: as the mascot turns, its side facets slide further than
  // the ones facing us, and the ridge the face stops at slides with them.
  const DEPTH = { shade: 1, mid: 0.6, light: 0.35, accent: 0.5, base: 0 };
  const par = (role) => sy * 7 * (DEPTH[role] ?? 0);
  const shift = (role) => (Math.abs(par(role)) > 0.01 ? ` transform="translate(${f1(par(role))} 0)"` : '');
  const facets = c.facets.map((f) => `<path d="${f.d}" fill="${col(f.role)}"${shift(f.role)}/>`).join('');
  let faceG = '';
  if (!opts.silhouette && cy > 0.08) {
    const fx = (c.eyes.left[0] + c.eyes.right[0]) / 2;
    const fy = (c.eyes.left[1] + c.eyes.right[1]) / 2;
    const dx = sy * (c.faceSlide ?? 34) + p.lookX;
    const dy = sx * 30 + p.lookY;
    const ksx = Math.pow(Math.max(cy, 0), 0.8);
    const ksy = Math.pow(Math.max(cx, 0.05), 0.8);
    faceG = `<g transform="translate(${f1(fx + dx)} ${f1(fy + dy)}) scale(${f1(ksx)} ${f1(ksy)}) translate(${f1(-fx)} ${f1(-fy)})">${faceMarkup(c, face, Math.min(1, Math.max(0, p.blink)), uid)}</g>`;
    // A face that belongs to one side of the body stays on it.
    if (c.faceArea) faceG = `<g clip-path="url(#f${uid})">${faceG}</g>`;
  }
  out += `<defs><clipPath id="b${uid}"><path d="${c.body}"/></clipPath>${c.faceArea ? `<clipPath id="f${uid}"><path d="${c.faceArea}"${shift('shade')}/></clipPath>` : ''}</defs>`;
  out += `<g transform="${bodyT}">`;
  if (c.extra && !c.extra.inside) out += extra;
  out += `<path d="${c.body}" fill="${col('base')}"/>`;
  out += `<g clip-path="url(#b${uid})">${facets}${c.extra && c.extra.inside ? extra : ''}${faceG}</g>`;
  out += '</g>';
  if (opts.stickers) out += stickersMarkup(opts.stickers, stT, 'front', opts.stickerOpts);
  return out;
}

// A whole SVG file: size in pixels, background 'none', a colour, or
// { gradient: [inner, outer] } for the stage's radial light.
export function svgDocument(c, pose, opts = {}) {
  const size = opts.size || 512;
  const vb = opts.viewBox || '0 0 200 200';
  let bg = '';
  if (opts.background && opts.background !== 'none') {
    if (typeof opts.background === 'object') {
      const [a, b] = opts.background.gradient;
      bg = `<defs><radialGradient id="bg${opts.uid || 'a'}" cx="50%" cy="55%" r="70%"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></radialGradient></defs><rect x="-1000" y="-1000" width="3000" height="3000" fill="url(#bg${opts.uid || 'a'})"/>`;
    } else {
      bg = `<rect x="-1000" y="-1000" width="3000" height="3000" fill="${opts.background}"/>`;
    }
  }
  const font = opts.stickers?.length && fontCss ? `<style>${fontCss}</style>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="${vb}">${font}${bg}${avatarMarkup(c, pose, opts)}</svg>`;
}
