// Massif's four mascots, one per workspace, as vector parts that can be posed:
// a body outline, facets clipped to it, an optional extra part, and two eyes
// the faces are drawn on. Coordinates are in a 200 × 200 box, the feet near y 172.

import { normalize as normalizeSticker } from './stickers.js';

export const FORMAT = 'massif-avatar';
export const FORMAT_VERSION = 1;

export const BUILT_IN = [
  {
    id: 'communication',
    name: 'Communication',
    tagline: 'The talkative one, waving its little flag.',
    background: '#35251E',
    colors: { base: '#FF8946', shade: '#E66736', mid: '#F07A3E', light: '#FFC07D', accent: '#FFE3C2', eyes: '#211E1B' },
    body: 'M34 146 Q31 142 35 132 L57 78 Q60 70 67 63 L104 29 Q109 24 114 27 L139 41 Q145 44 147 51 L152 74 L137 87 L155 83 L166 130 Q168 137 162 143 L144 160 Q140 165 130 166 L67 175 Q61 176 55 171 Z',
    facets: [
      { role: 'shade', d: 'M116 26 L143 39 L154 72 L137 87 L156 81 L169 130 L164 147 L140 168 L117 171 L137 137 L128 87 Z' },
      { role: 'light', d: 'M52 91 L67 60 L107 24 L116 25 L98 54 Z' },
    ],
    extra: { role: 'base', d: 'M154 45 L163 28 Q165 25 168 27 L178 33 Q181 36 178 38 L158 49 Q154 51 154 45 Z', pivot: [155, 47], motion: 'wave' },
    eyes: { left: [81, 102], right: [108, 97], w: 16, h: 27, rot: 13 },
    // The face stops at the ridge with the shaded side, so that it goes round it in profile.
    faceArea: 'M10 20 L116 26 L128 87 L137 137 L117 171 L10 190 Z',
  },
  {
    id: 'render',
    name: 'Render',
    tagline: 'The dreamer, a spark of light on its brow.',
    background: '#2C233C',
    colors: { base: '#B392FA', shade: '#8062D4', mid: '#9A7AE8', light: '#D2BDFF', accent: '#F5EEFF', eyes: '#211E1B' },
    body: 'M38 124 Q36 118 40 112 L85 39 Q88 34 93 32 L122 21 Q128 19 131 25 L156 83 Q158 88 156 95 L143 144 Q142 150 136 153 L93 176 Q88 179 82 175 L46 151 Q42 149 41 144 Z',
    facets: [
      { role: 'shade', d: 'M116 71 L128 17 L164 83 L155 134 L141 152 L87 180 Z' },
      { role: 'light', d: 'M35 119 L86 34 L127 18 L115 71 Z' },
      { role: 'mid', d: 'M116 71 L128 17 L158 87 Z' },
      { role: 'shade', d: 'M116 71 L158 87 L139 149 L89 178 Z' },
    ],
    extra: { role: 'accent', d: 'M112 71 Q119 69 121 60 Q121 68 126 71 Q121 72 119 80 Q119 73 112 71 Z', pivot: [119, 70], motion: 'twinkle', inside: true },
    eyes: { left: [66, 111], right: [89, 104], w: 14, h: 24, rot: 14 },
    faceArea: 'M10 20 L128 17 L116 71 L89 178 L10 190 Z',
  },
  {
    id: 'terrain',
    name: 'Terrain',
    tagline: 'The calm hill, layered like a slope.',
    background: '#25321C',
    colors: { base: '#A5D34A', shade: '#6E9E31', mid: '#86B43B', light: '#C8EF75', accent: '#E9FFC2', eyes: '#211E1B' },
    body: 'M18 146 Q15 141 21 132 L42 99 Q45 94 52 89 L76 74 Q80 72 83 66 L98 38 Q101 32 108 34 L126 39 Q132 41 136 49 L151 78 L174 115 Q178 122 174 129 L162 150 Q158 158 147 160 L63 175 Q55 176 48 171 Z',
    facets: [
      { role: 'light', d: 'M18 119 Q48 118 68 99 Q86 78 96 75 Q110 68 128 68 L137 78 Q111 77 103 83 Q92 88 80 103 Q61 127 26 132 Z' },
      { role: 'mid', d: 'M17 136 Q49 135 70 122 Q85 112 94 100 Q107 82 133 84 L139 91 Q117 90 106 103 Q95 120 79 131 Q54 148 18 148 Z' },
      // The side face goes over the stripes, so they stop at the ridge as on the 3D mascot.
      { role: 'shade', d: 'M107 33 L128 86 L147 121 L147 160 L178 153 L185 90 L136 27 Z' },
    ],
    extra: null,
    eyes: { left: [100, 109], right: [123, 105], w: 14, h: 24, rot: 12 },
    faceArea: 'M0 20 L107 33 L128 86 L147 121 L147 190 L0 190 Z',
  },
  {
    id: 'world',
    name: 'World',
    tagline: 'The builder, a block with a step cut in it.',
    background: '#182942',
    colors: { base: '#6EA9FF', shade: '#4174D4', mid: '#5A8FE8', light: '#A0CAFF', accent: '#DCEBFF', eyes: '#211E1B' },
    body: 'M28 66 Q27 60 34 57 L88 36 Q94 34 101 36 L145 48 Q150 50 150 56 L150 76 L168 81 Q172 82 172 88 L170 142 Q170 149 164 152 L110 175 Q104 178 98 175 L37 153 Q30 151 30 143 Z',
    facets: [
      { role: 'shade', d: 'M111 83 L150 66 L150 76 L173 82 L170 154 L107 181 Z' },
      { role: 'light', d: 'M20 59 L87 32 L152 47 L154 57 L111 78 L29 68 Z' },
      { role: 'shade', d: 'M111 78 L151 60 L151 76 L111 93 Z' },
      { role: 'light', d: 'M111 92 L151 75 L173 81 L170 87 L124 107 L111 103 Z' },
    ],
    extra: null,
    eyes: { left: [60, 103], right: [84, 110], w: 14, h: 24, rot: 8 },
    // The face belongs to the cube's front: it slides little as it turns, and stays on that side.
    faceArea: 'M29 68 L111 78 L111 181 L30 151 Z',
    faceSlide: 34,
  },
];

const ROLES = ['base', 'shade', 'mid', 'light', 'accent', 'eyes'];
const HEX = /^#[0-9a-fA-F]{6}$/;
const PATH = /^[MLQCZHVSTAmlqczhvsta0-9.,\s-]+$/;

// The file a creator downloads: everything needed to draw the character again.
export function toAvatarJson(c) {
  return {
    format: FORMAT,
    version: FORMAT_VERSION,
    id: c.id,
    name: c.name,
    background: c.background,
    colors: { ...c.colors },
    body: c.body,
    facets: c.facets.map((f) => ({ role: f.role, d: f.d })),
    extra: c.extra ? { role: c.extra.role, d: c.extra.d, pivot: [...c.extra.pivot], motion: c.extra.motion, inside: !!c.extra.inside } : null,
    eyes: { left: [...c.eyes.left], right: [...c.eyes.right], w: c.eyes.w, h: c.eyes.h, rot: c.eyes.rot },
    ...(c.faceArea ? { faceArea: c.faceArea } : {}),
    ...(c.faceSlide !== undefined ? { faceSlide: c.faceSlide } : {}),
    stickers: (c.stickers || []).map(normalizeSticker),
  };
}

// Reads a .avatar.json back, refusing anything that would not draw.
export function fromAvatarJson(data) {
  if (!data || data.format !== FORMAT) throw new Error('Not a Massif .avatar.json file.');
  if (typeof data.version !== 'number' || data.version > FORMAT_VERSION) throw new Error('This file is from a newer Avatar Lab.');
  const name = String(data.name || 'Imported').slice(0, 40);
  const colors = {};
  for (const r of ROLES) {
    const v = data.colors?.[r];
    if (!HEX.test(v || '')) throw new Error(`Colour "${r}" is missing or not #RRGGBB.`);
    colors[r] = v;
  }
  const path = (d, what) => {
    if (typeof d !== 'string' || !PATH.test(d) || d.length > 4000) throw new Error(`${what} is not a plain SVG path.`);
    return d;
  };
  const num = (v, what) => {
    if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`${what} is not a number.`);
    return v;
  };
  const pt = (p, what) => {
    if (!Array.isArray(p) || p.length !== 2) throw new Error(`${what} is not a point.`);
    return [num(p[0], what), num(p[1], what)];
  };
  const e = data.eyes || {};
  return {
    id: String(data.id || name).toLowerCase().replace(/[^a-z0-9-]+/g, '-').slice(0, 40) || 'imported',
    name,
    tagline: 'Imported from a .avatar.json file.',
    background: HEX.test(data.background || '') ? data.background : '#1B2233',
    colors,
    body: path(data.body, 'The body'),
    facets: (Array.isArray(data.facets) ? data.facets : []).slice(0, 12).map((f, i) => ({
      role: ROLES.includes(f.role) ? f.role : 'shade',
      d: path(f.d, `Facet ${i + 1}`),
    })),
    extra: data.extra ? {
      role: ROLES.includes(data.extra.role) ? data.extra.role : 'base',
      d: path(data.extra.d, 'The extra part'),
      pivot: pt(data.extra.pivot, 'The extra part pivot'),
      motion: data.extra.motion === 'twinkle' ? 'twinkle' : 'wave',
      inside: !!data.extra.inside,
    } : null,
    eyes: {
      left: pt(e.left, 'The left eye'),
      right: pt(e.right, 'The right eye'),
      w: num(e.w, 'The eye width'),
      h: num(e.h, 'The eye height'),
      rot: num(e.rot, 'The eye angle'),
    },
    ...(data.faceArea !== undefined ? { faceArea: path(data.faceArea, 'The face area') } : {}),
    ...(data.faceSlide !== undefined ? { faceSlide: Math.max(0, Math.min(80, num(data.faceSlide, 'The face slide'))) } : {}),
    stickers: (Array.isArray(data.stickers) ? data.stickers : []).slice(0, 8).map(normalizeSticker),
  };
}

export function cloneCharacter(c) {
  return fromAvatarJson(toAvatarJson(c));
}
