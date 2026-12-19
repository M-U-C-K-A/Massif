// Draws a character as SVG markup for a pose and a face. The same function
// draws the stage, the thumbnails, the sheets and every exported frame.

export const REST = { x: 0, y: 0, zoom: 1, rx: 0, ry: 0, rz: 0, sx: 1, sy: 1, lookX: 0, lookY: 0, blink: 0, wave: 0 };

// Eyes are drawn in each eye's own frame: centred on it, turned by the
// character's eye angle, its size the character's eye size.
//   pill: the resting eye, stretched by sx and sy
//   happy / closed: an arc up (^) or down (u)
//   line, dot, cross
// brows: 'angry', 'sad' or 'raised' (the right one only)
// mouth: none, smile, grin, o, frown, flat, wavy, tongue
export const FACES = {
  neutral: { left: { k: 'pill' }, right: { k: 'pill' }, mouth: 'none' },
  happy: { left: { k: 'happy' }, right: { k: 'happy' }, mouth: 'smile' },
  surprised: { left: { k: 'dot', s: 1.25 }, right: { k: 'dot', s: 1.25 }, brows: 'up', mouth: 'o' },
  sad: { left: { k: 'pill', sx: 0.9, sy: 0.75 }, right: { k: 'pill', sx: 0.9, sy: 0.75 }, brows: 'sad', mouth: 'frown' },
  sleepy: { left: { k: 'closed' }, right: { k: 'closed' }, mouth: 'flat' },
  squinted: { left: { k: 'line' }, right: { k: 'line' }, mouth: 'none' },
  calm: { left: { k: 'closed' }, right: { k: 'closed' }, mouth: 'smile' },
  inspecting: { left: { k: 'pill', sx: 1.1, sy: 1.1 }, right: { k: 'line' }, mouth: 'flat' },
  confused: { left: { k: 'pill', sx: 1, sy: 1 }, right: { k: 'pill', sx: 0.75, sy: 0.6 }, brows: 'raised', mouth: 'wavy' },
  angry: { left: { k: 'pill', sx: 1.05, sy: 0.8 }, right: { k: 'pill', sx: 1.05, sy: 0.8 }, brows: 'angry', mouth: 'frown' },
  joyful: { left: { k: 'happy' }, right: { k: 'happy' }, mouth: 'grin' },
  wink: { left: { k: 'pill' }, right: { k: 'happy' }, mouth: 'tongue' },
  ko: { left: { k: 'cross' }, right: { k: 'cross' }, mouth: 'wavy' },
};

export const FACE_NAMES = Object.keys(FACES);

const f1 = (v) => (Math.round(v * 100) / 100).toString();
const RAD = Math.PI / 180;

function eye(spec, w, h, color, blink) {
  const sw = w * 0.4;
  const stroke = `fill="none" stroke="${color}" stroke-width="${f1(sw)}" stroke-linecap="round" stroke-linejoin="round"`;
  switch (spec.k) {
    case 'happy':
      return `<path d="M${f1(-w * 0.62)} ${f1(h * 0.12)} Q0 ${f1(-h * 0.62)} ${f1(w * 0.62)} ${f1(h * 0.12)}" ${stroke}/>`;
    case 'closed':
      return `<path d="M${f1(-w * 0.62)} ${f1(-h * 0.05)} Q0 ${f1(h * 0.45)} ${f1(w * 0.62)} ${f1(-h * 0.05)}" ${stroke}/>`;
    case 'line':
      return `<path d="M${f1(-w * 0.6)} 0 L${f1(w * 0.6)} 0" ${stroke}/>`;
    case 'cross': {
      const a = w * 0.55;
      return `<path d="M${f1(-a)} ${f1(-a)} L${f1(a)} ${f1(a)} M${f1(a)} ${f1(-a)} L${f1(-a)} ${f1(a)}" ${stroke}/>`;
    }
    case 'dot': {
      const r = (w / 2) * (spec.s || 1) * 1.15;
      const ry = Math.max(r * (1 - blink), sw * 0.35);
      return `<ellipse cx="0" cy="0" rx="${f1(r)}" ry="${f1(ry)}" fill="${color}"/>`;
    }
    default: {
      const ew = w * (spec.sx || 1);
      const full = h * (spec.sy || 1);
      const eh = Math.max(full * (1 - blink), ew * 0.62);
      return `<rect x="${f1(-ew / 2)}" y="${f1(-eh / 2)}" width="${f1(ew)}" height="${f1(eh)}" rx="${f1(ew / 2)}" fill="${color}"/>`;
    }
  }
}

function brow(kind, side, w, h, color) {
  if (!kind) return '';
  // side: -1 for the left eye, 1 for the right one; the inner end points to the other eye.
  let angle = 0;
  let lift = 0;
  if (kind === 'angry') angle = -side * 22;
  else if (kind === 'sad') angle = side * 20;
  else if (kind === 'up') lift = h * 0.18;
  else if (kind === 'raised') {
    if (side < 0) return '';
    angle = -10;
    lift = h * 0.2;
  }
  const y = -h * 0.88 - lift;
  return `<path d="M${f1(-w * 0.7)} ${f1(y)} L${f1(w * 0.7)} ${f1(y)}" transform="rotate(${angle} 0 ${f1(y)})" fill="none" stroke="${color}" stroke-width="${f1(w * 0.32)}" stroke-linecap="round"/>`;
}

function mouth(kind, w, color) {
  const sw = w * 0.36;
  const stroke = `fill="none" stroke="${color}" stroke-width="${f1(sw)}" stroke-linecap="round" stroke-linejoin="round"`;
  const m = w * 0.55;
  switch (kind) {
    case 'smile': return `<path d="M${f1(-m)} 0 Q0 ${f1(m * 1.1)} ${f1(m)} 0" ${stroke}/>`;
    case 'frown': return `<path d="M${f1(-m)} ${f1(m * 0.7)} Q0 ${f1(-m * 0.4)} ${f1(m)} ${f1(m * 0.7)}" ${stroke}/>`;
    case 'flat': return `<path d="M${f1(-m * 0.7)} ${f1(m * 0.3)} L${f1(m * 0.7)} ${f1(m * 0.3)}" ${stroke}/>`;
    case 'wavy': return `<path d="M${f1(-m)} ${f1(m * 0.3)} Q${f1(-m / 2)} ${f1(-m * 0.3)} 0 ${f1(m * 0.3)} T${f1(m)} ${f1(m * 0.3)}" ${stroke}/>`;
    case 'o': return `<ellipse cx="0" cy="${f1(m * 0.45)}" rx="${f1(m * 0.55)}" ry="${f1(m * 0.72)}" fill="${color}"/>`;
    case 'grin': {
      const g = m * 1.25;
      return `<path d="M${f1(-g)} ${f1(-g * 0.1)} Q0 ${f1(-g * 0.25)} ${f1(g)} ${f1(-g * 0.1)} Q${f1(g * 0.9)} ${f1(g * 1.3)} 0 ${f1(g * 1.3)} Q${f1(-g * 0.9)} ${f1(g * 1.3)} ${f1(-g)} ${f1(-g * 0.1)} Z" fill="${color}"/>`
        + `<ellipse cx="0" cy="${f1(g * 0.95)}" rx="${f1(g * 0.5)}" ry="${f1(g * 0.28)}" fill="#F4788E"/>`;
    }
    case 'tongue':
      return `<path d="M${f1(m * 0.05)} ${f1(m * 0.55)} q${f1(m * 0.1)} ${f1(m * 0.9)} ${f1(m * 0.55)} ${f1(m * 0.6)} q${f1(m * 0.25)} ${f1(-m * 0.3)} ${f1(m * 0.1)} ${f1(-m * 0.65)} Z" fill="#F4788E"/>`
        + `<path d="M${f1(-m)} 0 Q0 ${f1(m * 1.1)} ${f1(m)} 0" ${stroke}/>`;
    default: return '';
  }
}

export function faceMarkup(c, face, blink) {
  const e = c.eyes;
  const col = c.colors.eyes;
  const [lx, ly] = e.left;
  const [rx, ry] = e.right;
  const one = (x, y, spec, side) => `<g transform="translate(${f1(x)} ${f1(y)}) rotate(${e.rot})">${eye(spec, e.w, e.h, col, blink)}${brow(face.brows, side, e.w, e.h, col)}</g>`;
  const mx = (lx + rx) / 2;
  const my = (ly + ry) / 2;
  // The mouth sits under the eyes, along the face's tilt.
  const angle = Math.atan2(ry - ly, rx - lx) / RAD;
  const down = e.h * 0.95;
  const ox = -Math.sin(angle * RAD) * down;
  const oy = Math.cos(angle * RAD) * down;
  const m = face.mouth && face.mouth !== 'none' ? `<g transform="translate(${f1(mx + ox)} ${f1(my + oy)}) rotate(${f1(angle)})">${mouth(face.mouth, e.w, col)}</g>` : '';
  return one(lx, ly, face.left, -1) + one(rx, ry, face.right, 1) + m;
}

const SILHOUETTE = '#1D2026';

// opts: face (a FACES entry or a face name), uid (unique in the document),
// silhouette, shadow, t (time in seconds, for the extra part's own motion)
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
  const turn = (0.74 + 0.26 * Math.abs(cy)) * flip;
  const squashX = 0.9 + 0.1 * Math.abs(cx);
  const bodyT = `translate(${f1(100 + p.x)} ${f1(172 + p.y)}) rotate(${f1(p.rz)}) scale(${f1(p.zoom * p.sx * turn)} ${f1(p.zoom * p.sy * squashX)}) translate(-100 -172)`;

  let out = '';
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
  const facets = c.facets.map((f) => `<path d="${f.d}" fill="${col(f.role)}"/>`).join('');
  let faceG = '';
  if (!opts.silhouette && cy > 0.08) {
    const fx = (c.eyes.left[0] + c.eyes.right[0]) / 2;
    const fy = (c.eyes.left[1] + c.eyes.right[1]) / 2;
    const dx = sy * 52 + p.lookX;
    const dy = sx * 30 + p.lookY;
    const ksx = Math.pow(Math.max(cy, 0), 0.8);
    const ksy = Math.pow(Math.max(cx, 0.05), 0.8);
    faceG = `<g transform="translate(${f1(fx + dx)} ${f1(fy + dy)}) scale(${f1(ksx)} ${f1(ksy)}) translate(${f1(-fx)} ${f1(-fy)})">${faceMarkup(c, face, Math.min(1, Math.max(0, p.blink)))}</g>`;
  }
  out += `<defs><clipPath id="b${uid}"><path d="${c.body}"/></clipPath></defs>`;
  out += `<g transform="${bodyT}">`;
  if (c.extra && !c.extra.inside) out += extra;
  out += `<path d="${c.body}" fill="${col('base')}"/>`;
  out += `<g clip-path="url(#b${uid})">${facets}${c.extra && c.extra.inside ? extra : ''}${faceG}</g>`;
  out += '</g>';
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
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="${vb}">${bg}${avatarMarkup(c, pose, opts)}</svg>`;
}
